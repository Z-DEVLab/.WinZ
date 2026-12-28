use crate::core::module::{same_path, CommandSpec};
use crate::platform::windows_api;
use std::ffi::OsString;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use winz_shared::{tf, WinZError, WinZResult};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
const POLL_INTERVAL: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleProcess {
    pub pid: u32,
    pub args: Vec<OsString>,
}

pub fn find_by_exe(exes: &[&Path]) -> Vec<Vec<ModuleProcess>> {
    let mut system = System::new();
    let exe_only = ProcessRefreshKind::nothing().with_exe(UpdateKind::Always);
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, exe_only);

    let matches: Vec<Vec<Pid>> = exes
        .iter()
        .map(|exe| {
            system
                .processes()
                .iter()
                .filter(|(_, process)| process.exe().is_some_and(|path| is_exe(path, exe)))
                .map(|(pid, _)| *pid)
                .collect()
        })
        .collect();

    let pids: Vec<Pid> = matches.iter().flatten().copied().collect();
    if !pids.is_empty() {
        let with_args = ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always);
        system.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), false, with_args);
    }

    matches
        .into_iter()
        .map(|pids| {
            pids.into_iter()
                .map(|pid| ModuleProcess {
                    pid: pid.as_u32(),
                    args: system
                        .process(pid)
                        .map(|process| process.cmd().to_vec())
                        .unwrap_or_default(),
                })
                .collect()
        })
        .collect()
}

pub fn find_one(exe: &Path) -> Vec<ModuleProcess> {
    find_by_exe(&[exe]).pop().unwrap_or_default()
}

pub fn running_inside(dir: &Path) -> Vec<String> {
    let mut system = System::new();
    let exe_only = ProcessRefreshKind::nothing().with_exe(UpdateKind::Always);
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, exe_only);
    system
        .processes()
        .values()
        .filter_map(|process| process.exe())
        .filter(|exe| {
            exe.ancestors()
                .skip(1)
                .any(|folder| same_folder(folder, dir))
        })
        .filter_map(|exe| exe.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect()
}

fn same_folder(left: &Path, right: &Path) -> bool {
    left.file_name()
        .zip(right.file_name())
        .is_some_and(|(left, right)| left.eq_ignore_ascii_case(right))
        && same_path(left, right)
}

fn is_exe(running: &Path, wanted: &Path) -> bool {
    match (running.file_name(), wanted.file_name()) {
        (Some(left), Some(right)) => left.eq_ignore_ascii_case(right) && same_path(running, wanted),
        _ => false,
    }
}

pub fn terminate_all(exe: &Path) -> WinZResult<u32> {
    let mut stopped = 0;
    for process in find_one(exe) {
        if windows_api::terminate_exact(process.pid, exe)? {
            stopped += 1;
        }
    }
    Ok(stopped)
}

pub fn wait_until_gone(exe: &Path, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if find_one(exe).is_empty() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(POLL_INTERVAL * 4);
    }
}

pub fn spawn(spec: &CommandSpec) -> WinZResult<Child> {
    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    if let Some(dir) = spec.program.parent() {
        command.current_dir(dir);
    }
    command.spawn().map_err(|err| {
        WinZError::Platform(tf("không mở được {}: {}", &[&spec.program.display(), &err]))
    })
}

pub fn exited_within(child: &mut Child, timeout: Duration) -> WinZResult<Option<i32>> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status.code().unwrap_or(-1)));
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

pub fn run_to_end(spec: &CommandSpec, timeout: Duration) -> WinZResult<()> {
    let mut child = spawn(spec)?;
    let action = spec.args.first().copied().unwrap_or("command");
    match exited_within(&mut child, timeout)? {
        Some(0) => Ok(()),
        Some(code) => Err(WinZError::Platform(tf(
            "{} kết thúc với mã {}",
            &[&action, &code],
        ))),
        None => {
            let _ = child.kill();
            let _ = child.wait();
            Err(WinZError::Platform(tf(
                "{} chưa xong sau {} giây",
                &[&action, &timeout.as_secs()],
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn copy_long_running_exe(dir: &Path) -> PathBuf {
        let windir = std::env::var_os("WINDIR").expect("WINDIR");
        let exe = dir.join("z-bar.exe");
        fs::copy(PathBuf::from(windir).join(r"System32\waitfor.exe"), &exe).expect("copy");
        exe
    }

    #[test]
    fn stops_only_the_copy_with_the_exact_path() {
        let ours = TempDir::new().expect("ours");
        let foreign = TempDir::new().expect("foreign");
        let our_exe = copy_long_running_exe(ours.path());
        let foreign_exe = copy_long_running_exe(foreign.path());
        let start = |program: &Path, signal: &'static str| {
            spawn(&CommandSpec {
                program: program.to_path_buf(),
                args: vec!["/T", "60", signal],
            })
            .expect("spawn")
        };
        let mut our_child = start(&our_exe, "winzhubtesta");
        let mut foreign_child = start(&foreign_exe, "winzhubtestb");

        let inside = running_inside(ours.path());
        let found = find_one(&our_exe);
        let stopped = terminate_all(&our_exe).expect("terminate");
        let ours_gone = wait_until_gone(&our_exe, Duration::from_secs(5));
        let foreign_alive = foreign_child.try_wait().expect("status").is_none();
        let _ = foreign_child.kill();
        let _ = foreign_child.wait();
        let _ = our_child.wait();

        assert_eq!(inside, ["z-bar.exe"]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].pid, our_child.id());
        assert!(found[0].args.iter().any(|arg| arg == "winzhubtesta"));
        assert_eq!(stopped, 1);
        assert!(ours_gone);
        assert!(running_inside(ours.path()).is_empty());
        assert!(foreign_alive);
    }

    #[test]
    fn reports_a_missing_program_as_platform_error() {
        let spec = CommandSpec {
            program: PathBuf::from(r"C:\missing\z-bar.exe"),
            args: vec!["--restore"],
        };
        assert!(matches!(
            run_to_end(&spec, Duration::from_secs(1)),
            Err(WinZError::Platform(_))
        ));
    }
}
