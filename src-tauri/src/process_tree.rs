//! Keep ownership of a terminal's children until shutdown is confirmed.
use portable_pty::Child;
use std::time::{Duration, Instant};

pub struct ProcessTree {
    #[cfg(windows)]
    job: Option<windows::Job>,
    #[cfg(unix)]
    group: Option<i32>,
}

impl ProcessTree {
    pub fn attach(pid: Option<u32>) -> Self {
        Self {
            #[cfg(windows)]
            job: pid.and_then(windows::Job::attach),
            #[cfg(unix)]
            group: pid
                .and_then(|pid| i32::try_from(pid).ok())
                .filter(|&pid| pid > 0 && unsafe { libc::getpgid(pid) } == pid),
        }
    }

    pub fn terminate(&self, child: &mut dyn Child) -> Result<(), String> {
        let exited = |child: &mut dyn Child| {
            child
                .try_wait()
                .map(|s| s.is_some())
                .map_err(|e| e.to_string())
        };
        #[cfg(windows)]
        if let Some(job) = &self.job {
            if !job.empty()? {
                job.terminate()?;
            }
        } else if !exited(child)? {
            let pid = child.process_id().ok_or("无法定位终端进程")?;
            let mut cmd = std::process::Command::new("taskkill.exe");
            cmd.args(["/PID", &pid.to_string(), "/T", "/F"]);
            crate::platform::apply_no_window(&mut cmd);
            cmd.stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            let mut helper = cmd.spawn().map_err(|e| format!("无法关闭进程树：{e}"))?;
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                if let Some(status) = helper.try_wait().map_err(|e| e.to_string())? {
                    if !status.success() && !exited(child)? {
                        return Err(format!("终端进程树未关闭（{pid}）"));
                    }
                    break;
                }
                if Instant::now() >= deadline {
                    let _ = helper.kill();
                    return Err("等待系统关闭终端超时，请重试。".into());
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
        #[cfg(unix)]
        if let Some(group) = self.group {
            if unsafe { libc::kill(-group, libc::SIGKILL) } != 0 {
                let err = std::io::Error::last_os_error();
                if err.raw_os_error() != Some(libc::ESRCH) {
                    return Err(err.to_string());
                }
            }
        } else if !exited(child)? {
            child.kill().map_err(|e| e.to_string())?;
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if exited(child)? && self.empty()? {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("等待终端及其子进程退出超时，请重试。".into());
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    pub fn reap(&self, child: &mut dyn Child) -> bool {
        matches!(child.try_wait(), Ok(Some(_)))
            && (matches!(self.empty(), Ok(true)) || self.terminate(child).is_ok())
    }

    fn empty(&self) -> Result<bool, String> {
        #[cfg(windows)]
        if let Some(job) = &self.job {
            return job.empty();
        }
        #[cfg(unix)]
        if let Some(group) = self.group {
            return Ok(unsafe { libc::kill(-group, 0) } == -1
                && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH));
        }
        Ok(true)
    }
}

#[cfg(windows)]
pub(crate) mod windows {
    use std::io;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::JobObjects::*;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
    };

    pub struct Job(OwnedHandle);

    impl Job {
        pub fn attach(pid: u32) -> Option<Self> {
            unsafe {
                let raw_job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if raw_job.is_null() {
                    return None;
                }
                let job = OwnedHandle::from_raw_handle(raw_job);
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                if SetInformationJobObject(
                    raw_job,
                    JobObjectExtendedLimitInformation,
                    (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                    std::mem::size_of_val(&info) as u32,
                ) == 0
                {
                    return None;
                }
                let raw_process = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
                if raw_process.is_null() {
                    return None;
                }
                let process = OwnedHandle::from_raw_handle(raw_process);
                (AssignProcessToJobObject(raw_job, process.as_raw_handle()) != 0)
                    .then_some(Self(job))
            }
        }

        pub fn terminate(&self) -> Result<(), String> {
            if unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) } == 0 {
                return Err(io::Error::last_os_error().to_string());
            }
            Ok(())
        }

        pub fn empty(&self) -> Result<bool, String> {
            unsafe {
                let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = std::mem::zeroed();
                if QueryInformationJobObject(
                    self.0.as_raw_handle(),
                    JobObjectBasicAccountingInformation,
                    (&mut info as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
                    std::mem::size_of_val(&info) as u32,
                    std::ptr::null_mut(),
                ) == 0
                {
                    return Err(io::Error::last_os_error().to_string());
                }
                Ok(info.ActiveProcesses == 0)
            }
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::ProcessTree;
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::process::{Command, Stdio};
    use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };

    #[test]
    fn closing_a_terminal_waits_for_its_shell_and_child() {
        let mut cmd = Command::new("powershell.exe");
        crate::platform::apply_no_window(&mut cmd);
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", concat!(
            "$null = [Console]::ReadLine(); ",
            "$p = Start-Process powershell.exe -ArgumentList '-NoProfile -NonInteractive -Command Start-Sleep -Seconds 25' ",
            "-WindowStyle Hidden -PassThru; [Console]::WriteLine($p.Id); $p.WaitForExit()"
        )]).stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut shell = cmd.spawn().expect("start isolated test shell");
        let tree = ProcessTree::attach(Some(shell.id()));
        writeln!(shell.stdin.take().unwrap()).unwrap();
        let mut line = String::new();
        BufReader::new(shell.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let pid = line.trim().parse().expect("child reports its PID");
        let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
        assert!(!handle.is_null());
        let child = unsafe { OwnedHandle::from_raw_handle(handle) };
        assert_eq!(
            unsafe { WaitForSingleObject(child.as_raw_handle(), 0) },
            WAIT_TIMEOUT
        );

        tree.terminate(&mut shell)
            .expect("close shell and descendants");
        assert!(shell.try_wait().unwrap().is_some());
        assert_eq!(
            unsafe { WaitForSingleObject(child.as_raw_handle(), 0) },
            WAIT_OBJECT_0
        );
        tree.terminate(&mut shell)
            .expect("retry an already closed terminal");
    }
}
