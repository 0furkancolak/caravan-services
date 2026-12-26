//! A Windows job object: a process together with everything that it starts.

use std::io;
use std::mem;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};
use std::ptr;
use std::time::Duration;

use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOBOBJECTINFOCLASS,
    JobObjectBasicAccountingInformation, JobObjectBasicProcessIdList, JobObjectExtendedLimitInformation,
    QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{
    CREATE_SUSPENDED, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
};
use windows_sys::core::BOOL;

const EXIT_CODE_OF_KILLED: u32 = 1;
const RESUME_FAILED: u32 = u32::MAX;
/// Windows leaves the processes beyond this number out of the list.
const MAX_LISTED_PROCESSES: usize = 1024;
/// Windows counts processor time in units of 100 nanoseconds.
const NANOSECONDS_PER_TIME_UNIT: u64 = 100;

/// `JOBOBJECT_BASIC_PROCESS_ID_LIST` with room for more than one process.
#[repr(C)]
struct ProcessIdList {
    assigned: u32,
    listed: u32,
    ids: [usize; MAX_LISTED_PROCESSES],
}

/// Windows ends all processes of the job when the last handle to it is closed. That also happens
/// when this program is killed.
pub struct Job(OwnedHandle);

impl Job {
    /// The process starts suspended, so that it cannot start another one before it is in the job.
    pub fn spawn(command: &mut Command, creation_flags: u32) -> io::Result<(Self, Child)> {
        let job = Self::new()?;
        let mut child = command.creation_flags(creation_flags | CREATE_SUSPENDED).spawn()?;
        if let Err(cause) = job.add(&child).and_then(|()| resume(&child)) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(cause);
        }
        Ok((job, child))
    }

    fn new() -> io::Result<Self> {
        // SAFETY: both pointers may be null. The new handle belongs to nobody else.
        let job = unsafe {
            let handle = CreateJobObjectW(ptr::null(), ptr::null());
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            Self(OwnedHandle::from_raw_handle(handle))
        };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the pointer and the size describe `limits`, which has the type of this class.
        check(unsafe {
            SetInformationJobObject(
                job.handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_u32(&limits),
            )
        })?;
        Ok(job)
    }

    fn add(&self, child: &Child) -> io::Result<()> {
        // SAFETY: both handles stay open during the call.
        check(unsafe { AssignProcessToJobObject(self.handle(), child.as_raw_handle()) })
    }

    /// The processes that still run.
    pub fn process_ids(&self) -> io::Result<Vec<u32>> {
        let mut list = ProcessIdList { assigned: 0, listed: 0, ids: [0; MAX_LISTED_PROCESSES] };
        // SAFETY: `ProcessIdList` has the layout that this class asks for.
        let result = unsafe { self.query(JobObjectBasicProcessIdList, &mut list) };
        let is_cut_off = |error: &io::Error| error.raw_os_error() == Some(ERROR_MORE_DATA.cast_signed());
        result.or_else(|error| if is_cut_off(&error) { Ok(()) } else { Err(error) })?;
        let ids = list.ids.iter().take(list.listed as usize);
        Ok(ids.filter_map(|id| u32::try_from(*id).ok()).collect())
    }

    /// Also counts the processes that have already ended.
    pub fn processor_time(&self) -> io::Result<Duration> {
        let mut usage = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        // SAFETY: `usage` has the type of this class.
        unsafe { self.query(JobObjectBasicAccountingInformation, &mut usage) }?;
        let units = (usage.TotalUserTime + usage.TotalKernelTime).unsigned_abs();
        Ok(Duration::from_nanos(units * NANOSECONDS_PER_TIME_UNIT))
    }

    /// # Safety
    /// `answer` must have the type that Windows writes for `class`.
    unsafe fn query<T>(&self, class: JOBOBJECTINFOCLASS, answer: &mut T) -> io::Result<()> {
        let size = size_of_u32(answer);
        // SAFETY: the pointer and the size describe `answer`, whose type the caller vouches for.
        check(unsafe {
            QueryInformationJobObject(
                self.handle(),
                class,
                ptr::from_mut(answer).cast(),
                size,
                ptr::null_mut(),
            )
        })
    }

    /// Ends every process of the job at once.
    pub fn kill(&self) -> io::Result<()> {
        // SAFETY: the handle stays open during the call.
        check(unsafe { TerminateJobObject(self.handle(), EXIT_CODE_OF_KILLED) })
    }

    fn handle(&self) -> HANDLE {
        self.0.as_raw_handle()
    }
}

/// The standard library does not give access to the first thread of a process, so it is looked up.
fn resume(child: &Child) -> io::Result<()> {
    // SAFETY: the call takes no pointers. The new handle belongs to nobody else.
    let snapshot = unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        OwnedHandle::from_raw_handle(handle)
    };
    let mut entry = THREADENTRY32 { dwSize: size_of_u32(&THREADENTRY32::default()), ..Default::default() };
    let mut is_resumed = false;
    // SAFETY: `entry` carries its own size and outlives the calls.
    let mut has_entry = unsafe { Thread32First(snapshot.as_raw_handle(), &mut entry) };
    while has_entry != 0 {
        if entry.th32OwnerProcessID == child.id() {
            resume_thread(entry.th32ThreadID)?;
            is_resumed = true;
        }
        // SAFETY: as above.
        has_entry = unsafe { Thread32Next(snapshot.as_raw_handle(), &mut entry) };
    }
    match is_resumed {
        true => Ok(()),
        false => Err(io::Error::other("the new process has no thread")),
    }
}

fn resume_thread(id: u32) -> io::Result<()> {
    // SAFETY: the calls take no pointers. The new handle belongs to nobody else.
    unsafe {
        let handle = OpenThread(THREAD_SUSPEND_RESUME, 0, id);
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let thread = OwnedHandle::from_raw_handle(handle);
        match ResumeThread(thread.as_raw_handle()) {
            RESUME_FAILED => Err(io::Error::last_os_error()),
            _ => Ok(()),
        }
    }
}

fn size_of_u32<T>(value: &T) -> u32 {
    u32::try_from(mem::size_of_val(value)).unwrap_or(u32::MAX)
}

fn check(result: BOOL) -> io::Result<()> {
    match result {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}
