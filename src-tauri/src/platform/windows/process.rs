use std::process::{Child, Command};

/// Starts a program without a console window.
pub fn spawn(command: &mut Command) -> std::io::Result<Child> {
    use std::os::windows::process::CommandExt;
    command.creation_flags(0x08000000).spawn()
}

/// Closes an app-owned process tree even when Windows terminates Riplet abruptly.
pub struct ProcessTree(windows_sys::Win32::Foundation::HANDLE);

// A job handle is an owned kernel handle. Moving ownership to the warm
// speech-server cache is safe, while access remains protected by its mutex.
unsafe impl Send for ProcessTree {}

impl ProcessTree {
    pub fn attach(child: &Child) -> Result<Self, String> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::*;
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err("Could not supervise the local model process.".into());
            }
            let owner = Self(job);
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of_val(&info) as u32,
            ) == 0
                || AssignProcessToJobObject(job, child.as_raw_handle()) == 0
            {
                return Err("Could not supervise the local model process.".into());
            }
            Ok(owner)
        }
    }
}

impl Drop for ProcessTree {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}
