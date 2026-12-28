//! One job object for the programs the runtime starts: Windows ends them when the app ends, even when it is ended
//! at once and no clean-up runs.

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::*;

fn job() -> Option<isize> {
    static JOB: std::sync::OnceLock<Option<isize>> = std::sync::OnceLock::new();
    // SAFETY: plain Win32 calls on a job this process owns for its whole life; the handle is never closed.
    *JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(None, None).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = size_of_val(&info) as u32;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as *const _, size).ok()?;
        Some(job.0 as isize)
    })
}

/// Puts `child` in the job. shortcut: a child that cannot be put there still ends on a clean Quit (kill_on_drop).
pub fn tie(child: &tokio::process::Child) {
    if let (Some(j), Some(h)) = (job(), child.raw_handle()) {
        // SAFETY: a job handle this process owns and a live child handle.
        let _ = unsafe { AssignProcessToJobObject(HANDLE(j as _), HANDLE(h)) };
    }
}
