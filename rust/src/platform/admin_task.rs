//! "Start as administrator" without a UAC prompt at every logon.
//!
//! Windows never elevates a Run-key program, so PC file search (which reads
//! the MFT) would need a manual restart after each sign-in. Instead, one
//! elevated step registers a Task Scheduler task that runs this EXE with the
//! highest privileges. The task has no trigger of its own: the normal Run
//! entry starts DockFind unelevated with `--startup`, which asks Task
//! Scheduler to run the task and then exits, so the elevated copy takes over.
//! Running an already registered task on demand needs no further prompt.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

use crate::pyish::wide;

/// The task's name in Task Scheduler (root folder).
pub const TASK_NAME: &str = "DAKSLE DockFind Elevated";
/// Arguments the task starts the EXE with: take over from any running copy.
pub const TASK_ARGUMENTS: &str = "--replace --startup";

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// The Task Scheduler 1.2 definition: no trigger, highest privileges, no
/// time limit, runs on battery, one instance at a time.
pub fn task_xml(executable: &str, user: &str) -> String {
    let user_line = if user.is_empty() {
        String::new()
    } else {
        format!("      <UserId>{}</UserId>\r\n", xml_escape(user))
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n\
<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\r\n\
  <RegistrationInfo>\r\n\
    <Author>DAKSLE DockFind</Author>\r\n\
    <Description>DAKSLE DockFind를 관리자 권한으로 시작합니다(PC 파일 검색용). DockFind 설정에서 끄면 지워집니다.</Description>\r\n\
  </RegistrationInfo>\r\n\
  <Principals>\r\n\
    <Principal id=\"Author\">\r\n\
{user_line}      <LogonType>InteractiveToken</LogonType>\r\n\
      <RunLevel>HighestAvailable</RunLevel>\r\n\
    </Principal>\r\n\
  </Principals>\r\n\
  <Settings>\r\n\
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\r\n\
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\r\n\
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\r\n\
    <AllowHardTerminate>false</AllowHardTerminate>\r\n\
    <StartWhenAvailable>false</StartWhenAvailable>\r\n\
    <AllowStartOnDemand>true</AllowStartOnDemand>\r\n\
    <Enabled>true</Enabled>\r\n\
    <Hidden>false</Hidden>\r\n\
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\r\n\
    <Priority>4</Priority>\r\n\
  </Settings>\r\n\
  <Actions Context=\"Author\">\r\n\
    <Exec>\r\n\
      <Command>{}</Command>\r\n\
      <Arguments>{}</Arguments>\r\n\
    </Exec>\r\n\
  </Actions>\r\n\
</Task>\r\n",
        xml_escape(executable),
        xml_escape(TASK_ARGUMENTS),
    )
}

fn schtasks() -> PathBuf {
    let windir = std::env::var_os("WINDIR").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    windir.join("System32").join("schtasks.exe")
}

fn run_schtasks(arguments: &[&str]) -> Result<(), String> {
    let output = Command::new(schtasks())
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| format!("작업 스케줄러를 실행하지 못했습니다: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let code = output.status.code().unwrap_or(-1);
        crate::log_warn!(
            "schtasks {:?} failed ({code}): {}",
            arguments.first(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
        Err(format!("작업 스케줄러가 요청을 거부했습니다 (코드 {code})"))
    }
}

/// `DOMAIN\user` of this process, for the task's principal.
pub fn current_user() -> String {
    let user = std::env::var("USERNAME").unwrap_or_default();
    match std::env::var("USERDOMAIN") {
        Ok(domain) if !domain.is_empty() && !user.is_empty() => format!("{domain}\\{user}"),
        _ => user,
    }
}

/// Create or overwrite the task. Needs an elevated process.
pub fn register(executable: &str, user: &str) -> Result<(), String> {
    let path = std::env::temp_dir().join(format!("DockFind-task-{}.xml", std::process::id()));
    // Task Scheduler expects UTF-16 with a byte order mark for this header.
    let mut bytes = vec![0xFF, 0xFE];
    for unit in task_xml(executable, user).encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    std::fs::write(&path, bytes).map_err(|error| format!("작업 정의를 쓰지 못했습니다: {error}"))?;
    let file = path.to_string_lossy().to_string();
    let result = run_schtasks(&["/Create", "/TN", TASK_NAME, "/XML", &file, "/F"]);
    let _ = std::fs::remove_file(&path);
    result
}

/// Delete the task; a task that is already gone counts as removed.
pub fn unregister() -> Result<(), String> {
    if !exists() {
        return Ok(());
    }
    run_schtasks(&["/Delete", "/TN", TASK_NAME, "/F"])
}

pub fn exists() -> bool {
    run_schtasks(&["/Query", "/TN", TASK_NAME]).is_ok()
}

/// Ask Task Scheduler to start the elevated copy. Needs no prompt.
pub fn start() -> Result<(), String> {
    run_schtasks(&["/Run", "/TN", TASK_NAME])
}

/// Run this EXE elevated with `arguments` and wait for its exit code.
/// One UAC prompt; cancelling it is an error.
fn run_self_elevated(arguments: &str) -> Result<u32, String> {
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    let file = wide(&executable.to_string_lossy());
    let parameters = wide(arguments);
    let verb = wide("runas");
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: every string is NUL-terminated and outlives the call; the
    // returned process handle is closed below.
    unsafe {
        if ShellExecuteExW(&mut info).is_err() || info.hProcess.is_invalid() {
            return Err("관리자 권한 요청이 취소되었습니다".to_string());
        }
        let waited = WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1_u32;
        let read = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        if waited != WAIT_OBJECT_0 || read.is_err() {
            return Err("관리자 권한 작업의 결과를 확인하지 못했습니다".to_string());
        }
        Ok(code)
    }
}

/// Turn the task on (for `executable`) or off, elevating once if needed.
/// Blocks until done, so call it off the UI thread.
pub fn configure(enable: bool, executable: &str) -> Result<(), String> {
    if crate::filesearch::is_elevated() {
        return if enable { register(executable, &current_user()) } else { unregister() };
    }
    let arguments = if enable {
        format!("--admin-task on \"{}\"", current_user().replace('"', ""))
    } else {
        "--admin-task off".to_string()
    };
    match run_self_elevated(&arguments)? {
        0 => Ok(()),
        code => Err(format!("작업 스케줄러 등록에 실패했습니다 (코드 {code})")),
    }
}

/// Entry point of `--admin-task on <user>|off` in the elevated helper.
pub fn helper_main(mode: &str, user: &str) -> i32 {
    let executable = match std::env::current_exe() {
        Ok(path) => path.to_string_lossy().to_string(),
        Err(_) => return 3,
    };
    let result = match mode {
        "on" => register(&executable, user),
        "off" => unregister(),
        _ => return 2,
    };
    match result {
        Ok(()) => 0,
        Err(error) => {
            crate::log_error!("admin task {mode} failed: {error}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_escapes_paths_and_names_the_user() {
        let xml = task_xml(r"C:\R&D <x>\QuickAccess.exe", r"PC\me");
        assert!(xml.contains(r"<Command>C:\R&amp;D &lt;x&gt;\QuickAccess.exe</Command>"));
        assert!(xml.contains(r"<UserId>PC\me</UserId>"));
        assert!(xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(xml.contains("<Arguments>--replace --startup</Arguments>"));
        assert!(!xml.contains("<Triggers>"));
    }

    #[test]
    fn xml_omits_an_unknown_user() {
        assert!(!task_xml(r"C:\a.exe", "").contains("<UserId>"));
    }
}
