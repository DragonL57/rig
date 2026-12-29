//! A job object: every process started in it, however deep, belongs to it, and it ends them all at
//! once, or when its last handle closes, so nothing a command started outlives a rig that was
//! itself killed. A process is put in its job while suspended, then let run ([`resume`]).

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::process::Child;
use std::ptr;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicAccountingInformation,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
    TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};

use crate::shell::ending::watched;

/// The code a process its job ended exits with; no one reads it: the ending is told by who ended it.
const ENDED: u32 = 1;

/// A job, which ends what is in it when dropped, unless it was let go.
#[derive(Debug)]
pub(super) struct Job(OwnedHandle);

impl Job {
    pub(super) fn new() -> io::Result<Self> {
        // SAFETY: no attributes and no name.
        let made = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        // SAFETY: the handle is new.
        let job = Self(unsafe { owned(made) }?);
        job.limit(JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE)?;
        Ok(job)
    }

    /// Put `child`, suspended still, in the job.
    pub(super) fn take(&self, child: &Child) -> io::Result<()> {
        // SAFETY: both handles are open for the call.
        done(unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), child.as_raw_handle()) })
    }

    /// End everything in the job, waited for at most `wait`; whether nothing is left in it.
    pub(super) fn end(&self, wait: Duration) -> bool {
        // SAFETY: the job's handle is open; ending its processes touches nothing in this one.
        unsafe { TerminateJobObject(self.0.as_raw_handle(), ENDED) };
        watched(Instant::now() + wait, || {
            self.running().map(|left| left == 0)
        })
    }

    /// What is in the job stays when its handle closes.
    pub(super) fn let_go(&self) {
        let _ = self.limit(0);
    }

    fn limit(&self, flags: JOB_OBJECT_LIMIT) -> io::Result<()> {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = flags;
        // SAFETY: the struct is of the class named and lives through the call, which copies it.
        done(unsafe {
            SetInformationJobObject(
                self.0.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size(&limits),
            )
        })
    }

    /// How many processes are in the job; `None` when it cannot be read.
    fn running(&self) -> Option<u32> {
        let mut told = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        let size = size(&told);
        // SAFETY: the struct is of the class named, writable, and lives through the call.
        let read = done(unsafe {
            QueryInformationJobObject(
                self.0.as_raw_handle(),
                JobObjectBasicAccountingInformation,
                (&raw mut told).cast(),
                size,
                ptr::null_mut(),
            )
        });
        read.is_ok().then_some(told.ActiveProcesses)
    }
}

/// Let the process `pid`, started suspended, run: std keeps no handle of its first thread, so it is
/// found among the system's.
pub(super) fn resume(pid: u32) -> io::Result<()> {
    // SAFETY: a snapshot of the threads, by plain numbers.
    let made = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    // SAFETY: the handle is new.
    let threads = unsafe { owned(made) }?;
    let mut entry = THREADENTRY32::default();
    entry.dwSize = size(&entry);
    // SAFETY: `entry` says its own size and lives through the call, which fills it.
    let mut more = unsafe { Thread32First(threads.as_raw_handle(), &raw mut entry) };
    while more != 0 {
        if entry.th32OwnerProcessID == pid {
            // SAFETY: the suspended child's thread, by its number.
            let opened = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
            // SAFETY: the handle is new.
            let thread = unsafe { owned(opened) }?;
            // SAFETY: the thread's handle is open and may resume it.
            return match unsafe { ResumeThread(thread.as_raw_handle()) } {
                u32::MAX => Err(io::Error::last_os_error()),
                _ => Ok(()),
            };
        }
        // SAFETY: as for the first.
        more = unsafe { Thread32Next(threads.as_raw_handle(), &raw mut entry) };
    }
    Err(io::Error::from_raw_os_error(ERROR_NOT_FOUND.cast_signed()))
}

/// A struct's size as the system takes it.
fn size<T>(of: &T) -> u32 {
    u32::try_from(size_of_val(of)).unwrap_or(0)
}

/// A call that says it failed with 0.
fn done(said: i32) -> io::Result<()> {
    match said {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

/// `handle`, which a call just made, owned; its failure when it made none.
///
/// # Safety
/// `handle` is null, invalid, or open with no other owner.
unsafe fn owned(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the caller's word: it is open, and nothing else closes it.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}
