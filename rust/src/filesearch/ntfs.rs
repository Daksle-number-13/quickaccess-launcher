//! Raw NTFS access: read every file name from the MFT through the USN
//! interface, then follow the change journal. Opening a volume handle needs
//! administrator rights.

use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_HANDLE_EOF, ERROR_JOURNAL_DELETE_IN_PROGRESS,
    ERROR_JOURNAL_ENTRY_DELETED, ERROR_JOURNAL_NOT_ACTIVE, GENERIC_READ, HANDLE,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW, FILE_FLAGS_AND_ATTRIBUTES,
    FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Ioctl::{
    CREATE_USN_JOURNAL_DATA, FSCTL_CREATE_USN_JOURNAL, FSCTL_ENUM_USN_DATA, FSCTL_QUERY_USN_JOURNAL,
    FSCTL_READ_USN_JOURNAL, MFT_ENUM_DATA_V0, READ_USN_JOURNAL_DATA_V0, USN_JOURNAL_DATA_V0,
};
use windows::Win32::System::IO::DeviceIoControl;

use crate::pyish::wide;

const DRIVE_FIXED: u32 = 3;
const BUFFER_BYTES: usize = 1 << 20;
const USN_REASON_FILE_DELETE: u32 = 0x0000_0200;
const USN_REASON_RENAME_OLD_NAME: u32 = 0x0000_1000;
const USN_REASON_RENAME_NEW_NAME: u32 = 0x0000_2000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    /// Raw volume access is reserved for administrators.
    AccessDenied,
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// The journal was reset or wrapped; the index must be rebuilt.
    Rescan,
    Other(String),
}

/// One USN record reduced to what the index needs.
pub struct Change<'a> {
    pub file: u64,
    pub parent: u64,
    pub attributes: u32,
    pub reason: u32,
    pub name: &'a [u16],
}

impl Change<'_> {
    pub fn is_delete(&self) -> bool {
        self.reason & USN_REASON_FILE_DELETE != 0
    }

    /// The old-name half of a rename carries a name that no longer exists.
    pub fn is_stale_name(&self) -> bool {
        self.reason & USN_REASON_RENAME_OLD_NAME != 0 && self.reason & USN_REASON_RENAME_NEW_NAME == 0
    }
}

fn read_u16(buffer: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(buffer.get(at..at + 2)?.try_into().ok()?))
}

fn read_u32(buffer: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(buffer.get(at..at + 4)?.try_into().ok()?))
}

fn read_u64(buffer: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(buffer.get(at..at + 8)?.try_into().ok()?))
}

/// Parse packed USN_RECORD_V2/V3 entries, skipping anything malformed.
pub fn parse_records(buffer: &[u8], mut visit: impl FnMut(Change<'_>)) {
    let mut offset = 0_usize;
    let mut name_units: Vec<u16> = Vec::new();
    while offset + 8 <= buffer.len() {
        let Some(length) = read_u32(buffer, offset).map(|value| value as usize) else { break };
        if length < 8 || offset + length > buffer.len() {
            break;
        }
        let record = &buffer[offset..offset + length];
        offset += length;
        let Some(major) = read_u16(record, 4) else { continue };
        // V3 widens the file IDs to 128 bits; NTFS only uses the low 64.
        let (file_at, parent_at, reason_at, attributes_at, name_len_at, name_off_at) = match major {
            2 => (8, 16, 40, 52, 56, 58),
            3 => (8, 24, 56, 68, 72, 74),
            _ => continue,
        };
        let (Some(file), Some(parent), Some(reason), Some(attributes), Some(name_len), Some(name_off)) = (
            read_u64(record, file_at),
            read_u64(record, parent_at),
            read_u32(record, reason_at),
            read_u32(record, attributes_at),
            read_u16(record, name_len_at),
            read_u16(record, name_off_at),
        ) else {
            continue;
        };
        let Some(bytes) = record.get(name_off as usize..name_off as usize + name_len as usize) else {
            continue;
        };
        name_units.clear();
        name_units.extend(bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])));
        visit(Change { file, parent, attributes, reason, name: &name_units });
    }
}

/// Fixed NTFS drives such as `C:`, `D:`.
pub fn ntfs_fixed_drives() -> Vec<String> {
    // SAFETY: GetLogicalDrives has no arguments.
    let mask = unsafe { GetLogicalDrives() };
    let mut drives = Vec::new();
    for bit in 0..26_u32 {
        if mask & (1 << bit) == 0 {
            continue;
        }
        let letter = char::from(b'A' + bit as u8);
        let root = wide(&format!("{letter}:\\"));
        // SAFETY: the root string is NUL-terminated and outlives the calls.
        unsafe {
            if GetDriveTypeW(PCWSTR(root.as_ptr())) != DRIVE_FIXED {
                continue;
            }
            let mut filesystem = [0_u16; 32];
            if GetVolumeInformationW(PCWSTR(root.as_ptr()), None, None, None, None, Some(&mut filesystem))
                .is_err()
            {
                continue;
            }
            let end = filesystem.iter().position(|&unit| unit == 0).unwrap_or(filesystem.len());
            if String::from_utf16_lossy(&filesystem[..end]) == "NTFS" {
                drives.push(format!("{letter}:"));
            }
        }
    }
    drives
}

pub struct Volume {
    handle: HANDLE,
    pub journal_id: u64,
    pub next_usn: i64,
    buffer: Vec<u8>,
}

// SAFETY: a volume handle is a process-wide kernel handle; each `Volume` is
// used by one thread at a time.
unsafe impl Send for Volume {}

impl Drop for Volume {
    fn drop(&mut self) {
        // SAFETY: the handle came from CreateFileW and is closed once.
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

fn ioctl<I>(handle: HANDLE, code: u32, input: Option<&I>, output: &mut [u8]) -> Result<usize, u32> {
    let mut returned = 0_u32;
    // SAFETY: the input points to a live `I`, the output slice is writable for
    // its whole length, and the call is synchronous.
    let result = unsafe {
        DeviceIoControl(
            handle,
            code,
            input.map(|value| value as *const I as *const core::ffi::c_void),
            input.map_or(0, |_| std::mem::size_of::<I>() as u32),
            Some(output.as_mut_ptr().cast()),
            output.len() as u32,
            Some(&mut returned),
            None,
        )
    };
    match result {
        Ok(()) => Ok(returned as usize),
        // SAFETY: reading this thread's last error right after the call.
        Err(_) => Err(unsafe { GetLastError() }.0),
    }
}

impl Volume {
    pub fn open(drive: &str) -> Result<Self, OpenError> {
        let path = wide(&format!("\\\\.\\{drive}"));
        // SAFETY: the path is NUL-terminated; the handle is owned by `Volume`.
        let handle = unsafe {
            CreateFileW(
                PCWSTR(path.as_ptr()),
                GENERIC_READ.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
        };
        let handle = match handle {
            Ok(handle) => handle,
            Err(error) => {
                // SAFETY: reading this thread's last error right after the call.
                return Err(if unsafe { GetLastError() } == ERROR_ACCESS_DENIED {
                    OpenError::AccessDenied
                } else {
                    OpenError::Other(error.to_string())
                });
            }
        };
        let mut volume = Self { handle, journal_id: 0, next_usn: 0, buffer: vec![0; BUFFER_BYTES] };
        volume.query_journal().map_err(OpenError::Other)?;
        Ok(volume)
    }

    /// Read the journal position, creating the journal if it is switched off.
    fn query_journal(&mut self) -> Result<(), String> {
        let mut data = [0_u8; std::mem::size_of::<USN_JOURNAL_DATA_V0>() + 64];
        let mut result = ioctl::<()>(self.handle, FSCTL_QUERY_USN_JOURNAL, None, &mut data);
        if matches!(result, Err(code) if code == ERROR_JOURNAL_NOT_ACTIVE.0 || code == ERROR_JOURNAL_DELETE_IN_PROGRESS.0) {
            // Windows enables this journal on system drives by default; these
            // sizes match what Windows itself uses.
            let create = CREATE_USN_JOURNAL_DATA { MaximumSize: 32 << 20, AllocationDelta: 8 << 20 };
            ioctl(self.handle, FSCTL_CREATE_USN_JOURNAL, Some(&create), &mut [])
                .map_err(|code| format!("변경 기록을 켜지 못했습니다 (오류 {code})"))?;
            result = ioctl::<()>(self.handle, FSCTL_QUERY_USN_JOURNAL, None, &mut data);
        }
        result.map_err(|code| format!("변경 기록을 읽지 못했습니다 (오류 {code})"))?;
        // SAFETY: the buffer holds at least one USN_JOURNAL_DATA_V0; the read
        // is unaligned-safe.
        let journal: USN_JOURNAL_DATA_V0 = unsafe { std::ptr::read_unaligned(data.as_ptr().cast()) };
        self.journal_id = journal.UsnJournalID;
        self.next_usn = journal.NextUsn;
        Ok(())
    }

    /// Visit every file and folder record in the MFT.
    pub fn enumerate(&mut self, mut visit: impl FnMut(Change<'_>)) -> Result<(), String> {
        self.query_journal()?;
        let mut request = MFT_ENUM_DATA_V0 { StartFileReferenceNumber: 0, LowUsn: 0, HighUsn: self.next_usn };
        loop {
            let returned = match ioctl(self.handle, FSCTL_ENUM_USN_DATA, Some(&request), &mut self.buffer) {
                Ok(returned) => returned,
                Err(code) if code == ERROR_HANDLE_EOF.0 => return Ok(()),
                Err(code) => return Err(format!("파일 목록을 읽지 못했습니다 (오류 {code})")),
            };
            if returned <= 8 {
                return Ok(());
            }
            let Some(next) = read_u64(&self.buffer, 0) else { return Ok(()) };
            parse_records(&self.buffer[8..returned], &mut visit);
            if next == request.StartFileReferenceNumber {
                return Ok(());
            }
            request.StartFileReferenceNumber = next;
        }
    }

    /// Visit journal entries written since the last call; never blocks.
    pub fn read_changes(&mut self, mut visit: impl FnMut(Change<'_>)) -> Result<usize, ReadError> {
        let mut count = 0;
        loop {
            let request = READ_USN_JOURNAL_DATA_V0 {
                StartUsn: self.next_usn,
                ReasonMask: u32::MAX,
                ReturnOnlyOnClose: 0,
                Timeout: 0,
                BytesToWaitFor: 0,
                UsnJournalID: self.journal_id,
            };
            let returned = match ioctl(self.handle, FSCTL_READ_USN_JOURNAL, Some(&request), &mut self.buffer) {
                Ok(returned) => returned,
                Err(code)
                    if code == ERROR_JOURNAL_ENTRY_DELETED.0
                        || code == ERROR_JOURNAL_DELETE_IN_PROGRESS.0
                        || code == ERROR_JOURNAL_NOT_ACTIVE.0 =>
                {
                    return Err(ReadError::Rescan)
                }
                Err(code) => return Err(ReadError::Other(format!("변경 기록 오류 {code}"))),
            };
            let Some(next) = read_u64(&self.buffer, 0) else { return Ok(count) };
            if returned <= 8 || next as i64 == self.next_usn {
                self.next_usn = next as i64;
                return Ok(count);
            }
            parse_records(&self.buffer[8..returned], |change| {
                count += 1;
                visit(change);
            });
            self.next_usn = next as i64;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record_v2(file: u64, parent: u64, reason: u32, attributes: u32, name: &str) -> Vec<u8> {
        let units: Vec<u16> = name.encode_utf16().collect();
        let length = (60 + units.len() * 2 + 7) & !7;
        let mut bytes = vec![0_u8; length];
        bytes[0..4].copy_from_slice(&(length as u32).to_le_bytes());
        bytes[4..6].copy_from_slice(&2_u16.to_le_bytes());
        bytes[8..16].copy_from_slice(&file.to_le_bytes());
        bytes[16..24].copy_from_slice(&parent.to_le_bytes());
        bytes[40..44].copy_from_slice(&reason.to_le_bytes());
        bytes[52..56].copy_from_slice(&attributes.to_le_bytes());
        bytes[56..58].copy_from_slice(&((units.len() * 2) as u16).to_le_bytes());
        bytes[58..60].copy_from_slice(&60_u16.to_le_bytes());
        for (index, unit) in units.iter().enumerate() {
            bytes[60 + index * 2..62 + index * 2].copy_from_slice(&unit.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn parses_packed_v2_records_and_stops_at_garbage() {
        let mut buffer = record_v2(42, 5, 0x100, 0x10, "폴더");
        buffer.extend(record_v2(43, 42, USN_REASON_FILE_DELETE, 0x20, "a.txt"));
        buffer.extend([0xFF; 5]);
        let mut seen = Vec::new();
        parse_records(&buffer, |change| {
            seen.push((change.file, change.parent, String::from_utf16_lossy(change.name), change.is_delete()));
        });
        assert_eq!(seen, [(42, 5, "폴더".to_string(), false), (43, 42, "a.txt".to_string(), true)]);
    }

    #[test]
    fn recognizes_the_stale_half_of_a_rename() {
        let buffer = record_v2(42, 5, USN_REASON_RENAME_OLD_NAME, 0, "old");
        parse_records(&buffer, |change| assert!(change.is_stale_name()));
        let buffer = record_v2(42, 5, USN_REASON_RENAME_NEW_NAME | 0x8000_0000, 0, "new");
        parse_records(&buffer, |change| assert!(!change.is_stale_name()));
    }
}
