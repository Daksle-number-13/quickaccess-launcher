//! Hand files to other apps the way Explorer does: as a shell data object,
//! either dragged (OLE drag and drop) or put on the clipboard (Ctrl+C).
//!
//! The data object comes from the shell, so it carries `CF_HDROP`, the shell
//! ID list and file contents formats that mail clients, messengers, browsers
//! and Explorer all accept as an attachment or a copy.

use std::cell::Cell;

use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::{
    OleFlushClipboard, OleInitialize, OleSetClipboard, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK,
    DROPEFFECT_NONE,
};
use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName, SHDoDragDrop, BHID_DataObject};

use crate::pyish::wide;

thread_local! {
    static OLE_READY: Cell<bool> = const { Cell::new(false) };
}

/// Drag and drop and the OLE clipboard need OLE on the UI thread; COM is
/// already initialised there as an STA, which OLE accepts.
fn ensure_ole() -> Result<(), String> {
    if OLE_READY.with(Cell::get) {
        return Ok(());
    }
    // SAFETY: called on the UI thread, which stays alive for the process.
    unsafe { OleInitialize(None) }.map_err(|error| error.to_string())?;
    OLE_READY.with(|ready| ready.set(true));
    Ok(())
}

fn data_object(path: &str) -> Result<IDataObject, String> {
    let wide_path = wide(path);
    // SAFETY: the path is NUL-terminated and outlives both calls.
    unsafe {
        let item: IShellItem =
            SHCreateItemFromParsingName(PCWSTR(wide_path.as_ptr()), None).map_err(|error| error.to_string())?;
        item.BindToHandler(None, &BHID_DataObject).map_err(|error| error.to_string())
    }
}

/// Drag `path` out of the window until the button is released. Returns
/// whether a target accepted it. Runs a modal loop, so the caller must not
/// hold any application borrow.
pub fn drag_file(owner: HWND, path: &str) -> Result<bool, String> {
    ensure_ole()?;
    let data = data_object(path)?;
    // SAFETY: a null drop source lets the shell supply its default one (with
    // the drag image); `data` lives until the call returns.
    let effect: DROPEFFECT = unsafe {
        SHDoDragDrop(Some(owner), &data, None, DROPEFFECT_COPY | DROPEFFECT_LINK)
    }
    .map_err(|error| error.to_string())?;
    Ok(effect != DROPEFFECT_NONE)
}

/// Put `path` on the clipboard as a file, like Ctrl+C in Explorer, so that
/// Ctrl+V attaches it in a mail or messenger window.
pub fn copy_file(path: &str) -> Result<(), String> {
    ensure_ole()?;
    let data = data_object(path)?;
    // SAFETY: OLE is initialised on this thread; flushing renders the data so
    // it stays on the clipboard after this process lets go of the object.
    unsafe {
        OleSetClipboard(&data).map_err(|error| error.to_string())?;
        OleFlushClipboard().map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;

    #[test]
    fn copies_a_file_as_a_drop_list() {
        const CF_HDROP: u32 = 15;
        let path = std::env::temp_dir().join(format!("dockfind-copy-{}.txt", std::process::id()));
        std::fs::write(&path, "첨부 테스트").unwrap();
        copy_file(&path.to_string_lossy()).expect("copy to clipboard");
        // SAFETY: a read-only query of the clipboard formats.
        assert!(unsafe { IsClipboardFormatAvailable(CF_HDROP) }.is_ok());
        let _ = std::fs::remove_file(&path);
        assert!(copy_file(r"C:\없는\경로\없음.txt").is_err());
    }
}
