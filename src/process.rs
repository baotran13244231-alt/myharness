use std::{
    io::Read,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const CAPTURE_LIMIT: usize = 256 * 1024;

pub fn run(command: &mut Command, timeout: Duration) -> Result<std::process::Output, String> {
    run_inner(command, timeout, true)
}

pub fn run_captured(
    command: &mut Command,
    timeout: Duration,
) -> Result<std::process::Output, String> {
    run_inner(command, timeout, false)
}

fn run_inner(
    command: &mut Command,
    timeout: Duration,
    echo: bool,
) -> Result<std::process::Output, String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("start build command: {error}"))?;
    let job = match Job::attach(&child) {
        Ok(job) => job,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    let stdout = child.stdout.take().ok_or("build stdout unavailable")?;
    let stderr = child.stderr.take().ok_or("build stderr unavailable")?;
    let out = thread::spawn(move || capture(stdout));
    let err = thread::spawn(move || capture(stderr));
    let started = Instant::now();
    let result = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if started.elapsed() < timeout => thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                job.terminate();
                break Err("build command timed out; owned process tree terminated".to_string());
            }
            Err(error) => break Err(format!("wait for build command: {error}")),
        }
    };
    // Stop owned descendants before waiting or joining pipe readers; they can
    // otherwise keep inherited stdout/stderr handles open after the parent exits.
    drop(job);
    let _ = child.wait();
    let stdout = out.join().map_err(|_| "build stdout reader panicked")??;
    let stderr = err.join().map_err(|_| "build stderr reader panicked")??;
    if echo && !stdout.is_empty() {
        print!("{}", String::from_utf8_lossy(&stdout));
    }
    if echo && !stderr.is_empty() {
        eprint!("{}", String::from_utf8_lossy(&stderr));
    }
    Ok(std::process::Output {
        status: result?,
        stdout,
        stderr,
    })
}

fn capture(mut stream: impl Read) -> Result<Vec<u8>, String> {
    let mut captured = Vec::new();
    let mut chunk = [0; 8192];
    loop {
        let count = stream
            .read(&mut chunk)
            .map_err(|error| format!("read build output: {error}"))?;
        if count == 0 {
            break;
        }
        let keep = count.min(CAPTURE_LIMIT.saturating_sub(captured.len()));
        captured.extend_from_slice(&chunk[..keep]);
    }
    Ok(captured)
}

#[cfg(windows)]
use std::{ffi::c_void, os::windows::io::AsRawHandle};

#[cfg(windows)]
struct Job(*mut c_void);

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct BasicLimits {
    process_time: i64,
    job_time: i64,
    flags: u32,
    min_working_set: usize,
    max_working_set: usize,
    active_processes: u32,
    affinity: usize,
    priority: u32,
    scheduling: u32,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct ExtendedLimits {
    basic: BasicLimits,
    io_counters: [u64; 6],
    process_memory: usize,
    job_memory: usize,
    peak_process_memory: usize,
    peak_job_memory: usize,
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> *mut c_void;
    fn SetInformationJobObject(
        job: *mut c_void,
        class: i32,
        info: *const c_void,
        length: u32,
    ) -> i32;
    fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
    fn TerminateJobObject(job: *mut c_void, exit_code: u32) -> i32;
    fn CloseHandle(handle: *mut c_void) -> i32;
}

#[cfg(windows)]
impl Job {
    fn terminate(&self) {
        unsafe {
            TerminateJobObject(self.0, 1);
        }
    }

    fn attach(child: &Child) -> Result<Self, String> {
        // Windows closes these handles even if the foreground harness is cancelled.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err("cannot create a Windows build job".into());
        }
        let job = Self(handle);
        let mut limits = ExtendedLimits::default();
        limits.basic.flags = 0x2000; // JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        let configured = unsafe {
            SetInformationJobObject(
                handle,
                9,
                (&limits as *const ExtendedLimits).cast(),
                std::mem::size_of::<ExtendedLimits>() as u32,
            )
        };
        if configured == 0
            || unsafe { AssignProcessToJobObject(handle, child.as_raw_handle()) } == 0
        {
            return Err("cannot attach the build process to its Windows job".into());
        }
        Ok(job)
    }
}

#[cfg(windows)]
impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

#[cfg(not(windows))]
struct Job;
#[cfg(not(windows))]
impl Job {
    fn terminate(&self) {}

    fn attach(_: &Child) -> Result<Self, String> {
        Err("build process containment is currently Windows-only".into())
    }
}
