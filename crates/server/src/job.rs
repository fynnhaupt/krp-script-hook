//! Keeps a server that doesn't run yet from outliving the launcher: nobody else would let it run or
//! end it, and it has no window.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::null;

use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// While this exists, Windows ends everything that the launcher starts together with it. The
/// launcher itself is in the job, so a new process is in it from its first moment.
pub struct Tied(Option<OwnedHandle>);

impl Tied {
    /// Does nothing if Windows refuses: it matters only if the launcher ends at a bad moment.
    pub fn new() -> Self {
        // SAFETY: the new handle has one owner.
        let job = unsafe {
            let job = CreateJobObjectW(null(), null());
            if job.is_null() {
                return Self(None);
            }
            OwnedHandle::from_raw_handle(job)
        };
        // SAFETY: always safe to call.
        let is_tied = unsafe { AssignProcessToJobObject(job.as_raw_handle(), GetCurrentProcess()) }
            != 0
            && limit(&job, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE);
        Self(is_tied.then_some(job))
    }
}

impl Drop for Tied {
    fn drop(&mut self) {
        if let Some(job) = self.0.take()
            && !limit(&job, 0)
        {
            // Closing it would end the launcher
            std::mem::forget(job);
        }
    }
}

fn limit(job: &OwnedHandle, flags: u32) -> bool {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = flags;
    // SAFETY: the structure fits the kind of information and has the size given.
    unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        ) != 0
    }
}
