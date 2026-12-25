use std::collections::HashSet;
use std::io::{BufRead, BufReader};
use std::process::{Child, ExitStatus};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

pub const VERIFY_TIMEOUT: Duration = Duration::from_secs(60);
pub const VERIFY_POLL_INTERVAL: Duration = Duration::from_millis(500);
pub const SETTLE_DELAY: Duration = Duration::from_millis(1500);
pub const INITIAL_PROCESS_POLL_INTERVAL: Duration = Duration::from_millis(50);
pub const INITIAL_FAST_POLL_WINDOW: Duration = Duration::from_secs(1);
pub const PROCESS_POLL_INTERVAL: Duration = Duration::from_millis(200);
pub const TREE_EMPTY_DEBOUNCE: Duration = Duration::from_millis(150);
pub const ELEVATED_PID_MARKER: &str = "AETHER_ELEVATED_PID:";

#[derive(Debug, Clone)]
pub struct SpawnWaitResult {
    pub cancelled: bool,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerificationOutcome {
    Verified,
    TimedOut,
    Cancelled,
}

/// Computes the transitive closure of `roots` and all descendant PIDs from a `(pid, ppid)` snapshot.
pub fn collect_tree_descendants(roots: &HashSet<u32>, snapshot: &[(u32, u32)]) -> HashSet<u32> {
    let mut tree = roots.clone();
    loop {
        let mut added = false;
        for &(pid, ppid) in snapshot {
            if pid != 0 && tree.contains(&ppid) && tree.insert(pid) {
                added = true;
            }
        }
        if !added {
            break;
        }
    }
    tree
}

/// Sleeps for `duration` in short slices, returning `false` promptly when `cancel` is set.
pub fn cancellable_sleep(duration: Duration, cancel: &AtomicBool) -> bool {
    let deadline = Instant::now() + duration;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        let now = Instant::now();
        if now >= deadline {
            return true;
        }
        let remaining = deadline.saturating_duration_since(now);
        thread::sleep(remaining.min(Duration::from_millis(100)));
    }
}

#[cfg(target_os = "windows")]
mod os {
    use std::collections::HashSet;
    use std::ffi::c_void;
    use std::mem;
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;
    use std::ptr;

    type Handle = *mut c_void;
    type Bool = i32;

    const JOB_OBJECT_BASIC_ACCOUNTING_INFORMATION: u32 = 1;
    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;

    #[repr(C)]
    #[derive(Default)]
    struct JobObjectBasicAccountingInformation {
        total_user_time: i64,
        total_kernel_time: i64,
        this_period_total_user_time: i64,
        this_period_total_kernel_time: i64,
        total_page_fault_count: u32,
        total_processes: u32,
        active_processes: u32,
        total_terminated_processes: u32,
    }

    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct FileTime {
        dw_low_date_time: u32,
        dw_high_date_time: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(lp_job_attributes: *mut c_void, lp_name: *const u16) -> Handle;
        fn AssignProcessToJobObject(h_job: Handle, h_process: Handle) -> Bool;
        fn QueryInformationJobObject(
            h_job: Handle,
            job_object_information_class: u32,
            lp_job_object_information: *mut c_void,
            cb_job_object_information_length: u32,
            lp_return_length: *mut u32,
        ) -> Bool;
        fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> Handle;
        fn Process32FirstW(h_snapshot: Handle, lppe: *mut ProcessEntry32W) -> Bool;
        fn Process32NextW(h_snapshot: Handle, lppe: *mut ProcessEntry32W) -> Bool;
        fn OpenProcess(dw_desired_access: u32, b_inherit_handle: Bool, dw_process_id: u32)
            -> Handle;
        fn GetProcessTimes(
            h_process: Handle,
            lp_creation_time: *mut FileTime,
            lp_exit_time: *mut FileTime,
            lp_kernel_time: *mut FileTime,
            lp_user_time: *mut FileTime,
        ) -> Bool;
        fn GetSystemTimeAsFileTime(lp_system_time_as_file_time: *mut FileTime);
        fn CloseHandle(h_object: Handle) -> Bool;
    }

    /// Passive RAII Windows Job Object guard.
    /// Intentionally does NOT set `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` so closing the handle
    /// (including when the user cancels waiting) never terminates the uninstaller or its children.
    pub struct WinJobObject {
        handle: Handle,
    }

    impl WinJobObject {
        pub fn attach(child: &Child) -> Option<Self> {
            unsafe {
                let handle = CreateJobObjectW(ptr::null_mut(), ptr::null());
                if handle.is_null() {
                    return None;
                }
                let ok = AssignProcessToJobObject(handle, child.as_raw_handle());
                if ok == 0 {
                    let _ = CloseHandle(handle);
                    return None;
                }
                Some(Self { handle })
            }
        }

        pub fn active_process_count(&self) -> Option<usize> {
            let mut info = JobObjectBasicAccountingInformation::default();
            let ok = unsafe {
                QueryInformationJobObject(
                    self.handle,
                    JOB_OBJECT_BASIC_ACCOUNTING_INFORMATION,
                    (&mut info as *mut JobObjectBasicAccountingInformation).cast::<c_void>(),
                    mem::size_of::<JobObjectBasicAccountingInformation>() as u32,
                    ptr::null_mut(),
                )
            };
            if ok != 0 {
                Some(info.active_processes as usize)
            } else {
                None
            }
        }
    }

    impl Drop for WinJobObject {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                unsafe {
                    let _ = CloseHandle(self.handle);
                }
            }
        }
    }

    fn filetime_to_u64(ft: FileTime) -> u64 {
        (u64::from(ft.dw_high_date_time) << 32) | u64::from(ft.dw_low_date_time)
    }

    pub fn current_timestamp_threshold() -> u64 {
        let mut ft = FileTime::default();
        unsafe {
            GetSystemTimeAsFileTime(&mut ft);
        }
        // Allow 2s slack (in 100ns FILETIME ticks) for clock/launch timing jitter.
        filetime_to_u64(ft).saturating_sub(20_000_000)
    }

    fn get_process_creation_time(pid: u32) -> Option<u64> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            let mut creation = FileTime::default();
            let mut exit = FileTime::default();
            let mut kernel = FileTime::default();
            let mut user = FileTime::default();
            let ok = GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user);
            let _ = CloseHandle(handle);
            if ok != 0 {
                Some(filetime_to_u64(creation))
            } else {
                None
            }
        }
    }

    pub fn snapshot_processes() -> Vec<(u32, u32)> {
        let mut list = Vec::new();
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap.is_null() || snap == INVALID_HANDLE_VALUE {
                return list;
            }
            let mut entry = ProcessEntry32W {
                dw_size: mem::size_of::<ProcessEntry32W>() as u32,
                cnt_usage: 0,
                th32_process_id: 0,
                th32_default_heap_id: 0,
                th32_module_id: 0,
                cnt_threads: 0,
                th32_parent_process_id: 0,
                pc_pri_class_base: 0,
                dw_flags: 0,
                sz_exe_file: [0u16; 260],
            };
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    list.push((entry.th32_process_id, entry.th32_parent_process_id));
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
        list
    }

    pub fn update_and_count_active(
        known_tree_pids: &mut HashSet<u32>,
        start_ft_threshold: u64,
        job: Option<&WinJobObject>,
    ) -> usize {
        let snapshot = snapshot_processes();
        let live_pids: HashSet<u32> = snapshot.iter().map(|&(pid, _)| pid).collect();

        loop {
            let mut added = false;
            for &(pid, ppid) in &snapshot {
                if pid == 0 || known_tree_pids.contains(&pid) || !known_tree_pids.contains(&ppid) {
                    continue;
                }
                let parent_still_alive = live_pids.contains(&ppid);
                let created_after_launch = !parent_still_alive
                    && get_process_creation_time(pid).is_some_and(|ct| ct >= start_ft_threshold);
                if parent_still_alive || created_after_launch {
                    known_tree_pids.insert(pid);
                    added = true;
                }
            }
            if !added {
                break;
            }
        }

        let tree_active = known_tree_pids
            .iter()
            .filter(|pid| live_pids.contains(pid))
            .count();
        let job_active = job.and_then(WinJobObject::active_process_count).unwrap_or(0);
        job_active.max(tree_active)
    }
}

#[cfg(not(target_os = "windows"))]
mod os {
    use std::collections::HashSet;
    use std::process::Child;

    use super::collect_tree_descendants;

    pub struct WinJobObject;

    impl WinJobObject {
        pub fn attach(_child: &Child) -> Option<Self> {
            None
        }
    }

    pub fn current_timestamp_threshold() -> u64 {
        0
    }

    #[cfg(target_os = "linux")]
    pub fn snapshot_processes() -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return out;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(pid_str) = name.to_str() else {
                continue;
            };
            let Ok(pid) = pid_str.parse::<u32>() else {
                continue;
            };
            let stat_path = entry.path().join("stat");
            let Ok(stat) = std::fs::read_to_string(stat_path) else {
                continue;
            };
            if let Some(after_comm) = stat.rfind(')') {
                let mut fields = stat[after_comm + 1..].split_whitespace();
                // Field 0 is state, field 1 is ppid.
                if let Some(ppid_str) = fields.nth(1) {
                    if let Ok(ppid) = ppid_str.parse::<u32>() {
                        out.push((pid, ppid));
                    }
                }
            }
        }
        out
    }

    #[cfg(target_os = "macos")]
    pub fn snapshot_processes() -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        let Ok(output) = std::process::Command::new("ps")
            .args(["-axo", "pid=,ppid="])
            .output()
        else {
            return out;
        };
        if !output.status.success() {
            return out;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            if let (Some(pid_s), Some(ppid_s)) = (parts.next(), parts.next()) {
                if let (Ok(pid), Ok(ppid)) = (pid_s.parse::<u32>(), ppid_s.parse::<u32>()) {
                    out.push((pid, ppid));
                }
            }
        }
        out
    }

    pub fn update_and_count_active(
        known_tree_pids: &mut HashSet<u32>,
        _start_ft_threshold: u64,
        _job: Option<&WinJobObject>,
    ) -> usize {
        let snapshot = snapshot_processes();
        let live_pids: HashSet<u32> = snapshot.iter().map(|&(pid, _)| pid).collect();
        let expanded = collect_tree_descendants(known_tree_pids, &snapshot);
        *known_tree_pids = expanded;
        known_tree_pids
            .iter()
            .filter(|pid| live_pids.contains(pid))
            .count()
    }
}

fn spawn_pipe_reader<R: std::io::Read + Send + 'static>(
    pipe: R,
    elevated_pid: Option<Arc<AtomicU32>>,
) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut reader = BufReader::new(pipe);
        let mut collected = String::new();
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if let Some(ref pid_slot) = elevated_pid {
                        let trimmed = line.trim();
                        if let Some(rest) = trimmed.strip_prefix(ELEVATED_PID_MARKER) {
                            if let Ok(pid) = rest.trim().parse::<u32>() {
                                pid_slot.store(pid, Ordering::SeqCst);
                                continue;
                            }
                        }
                    }
                    collected.push_str(&line);
                }
            }
        }
        collected
    })
}

/// Waits for a spawned uninstaller and its full descendant process tree to finish.
///
/// If `cancel` becomes `true`, returns immediately with `cancelled: true` **without** terminating
/// the uninstaller process or any of its children.
pub fn wait_for_spawned_process<F>(
    mut child: Child,
    cancel: &AtomicBool,
    capture_elevated_pid: bool,
    mut on_tick: F,
) -> SpawnWaitResult
where
    F: FnMut(usize, u64),
{
    let job = os::WinJobObject::attach(&child);
    let start_ft_threshold = os::current_timestamp_threshold();
    let elevated_pid = capture_elevated_pid.then(|| Arc::new(AtomicU32::new(0)));

    let mut stdout_handle = child
        .stdout
        .take()
        .map(|out| spawn_pipe_reader(out, elevated_pid.clone()));
    let stderr_handle = child.stderr.take().map(|err| spawn_pipe_reader(err, None));

    let mut known_tree_pids = HashSet::new();
    known_tree_pids.insert(child.id());

    let started = Instant::now();
    let mut direct_exit: Option<ExitStatus> = None;
    let mut captured_stdout: Option<String> = None;

    loop {
        if cancel.load(Ordering::Relaxed) {
            // Drop `child` and `job` without killing the process tree.
            return SpawnWaitResult {
                cancelled: true,
                exit_code: None,
                stdout: String::new(),
                stderr: String::new(),
            };
        }

        if let Some(ref pid_slot) = elevated_pid {
            let pid = pid_slot.load(Ordering::SeqCst);
            if pid != 0 {
                known_tree_pids.insert(pid);
            }
        }

        if direct_exit.is_none() {
            match child.try_wait() {
                Ok(Some(status)) => {
                    direct_exit = Some(status);
                    if capture_elevated_pid {
                        if let Some(handle) = stdout_handle.take() {
                            captured_stdout = handle.join().ok();
                        }
                        if let Some(ref pid_slot) = elevated_pid {
                            let pid = pid_slot.load(Ordering::SeqCst);
                            if pid != 0 {
                                known_tree_pids.insert(pid);
                            }
                        }
                    }
                }
                Ok(None) => {}
                Err(_) => {
                    direct_exit = child.wait().ok();
                }
            }
        }

        let tree_active =
            os::update_and_count_active(&mut known_tree_pids, start_ft_threshold, job.as_ref());
        let active_count = tree_active.max(usize::from(direct_exit.is_none()));
        let elapsed_secs = started.elapsed().as_secs();
        on_tick(active_count, elapsed_secs);

        if direct_exit.is_some() && active_count == 0 {
            if !cancellable_sleep(TREE_EMPTY_DEBOUNCE, cancel) {
                return SpawnWaitResult {
                    cancelled: true,
                    exit_code: None,
                    stdout: String::new(),
                    stderr: String::new(),
                };
            }
            if let Some(ref pid_slot) = elevated_pid {
                let pid = pid_slot.load(Ordering::SeqCst);
                if pid != 0 {
                    known_tree_pids.insert(pid);
                }
            }
            let recheck =
                os::update_and_count_active(&mut known_tree_pids, start_ft_threshold, job.as_ref());
            if recheck == 0 {
                break;
            }
        }

        let poll_interval = if started.elapsed() < INITIAL_FAST_POLL_WINDOW {
            INITIAL_PROCESS_POLL_INTERVAL
        } else {
            PROCESS_POLL_INTERVAL
        };
        if !cancellable_sleep(poll_interval, cancel) {
            return SpawnWaitResult {
                cancelled: true,
                exit_code: None,
                stdout: String::new(),
                stderr: String::new(),
            };
        }
    }

    let stdout = match captured_stdout {
        Some(text) => text,
        None => stdout_handle
            .and_then(|h| h.join().ok())
            .unwrap_or_default(),
    };
    let stderr = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    SpawnWaitResult {
        cancelled: false,
        exit_code: direct_exit.and_then(|s| s.code()),
        stdout: stdout.trim().to_string(),
        stderr: stderr.trim().to_string(),
    }
}

/// Polls `is_removed` until it returns `true` (or `timeout` expires), then waits `settle_delay`
/// so filesystem and registry writes finish settling before leftover scanning starts.
///
/// Calls `on_stage(is_settling, elapsed_secs, timeout_secs)` during verification and before settling.
pub fn verify_and_settle<Check, OnStage>(
    cancel: &AtomicBool,
    timeout: Duration,
    poll_interval: Duration,
    settle_delay: Duration,
    mut is_removed: Check,
    mut on_stage: OnStage,
) -> VerificationOutcome
where
    Check: FnMut() -> bool,
    OnStage: FnMut(bool, u64, u64),
{
    let started = Instant::now();
    let timeout_secs = timeout.as_secs();

    loop {
        if cancel.load(Ordering::Relaxed) {
            return VerificationOutcome::Cancelled;
        }
        if is_removed() {
            break;
        }
        let elapsed = started.elapsed();
        on_stage(false, elapsed.as_secs(), timeout_secs);
        if elapsed >= timeout {
            return VerificationOutcome::TimedOut;
        }
        let remaining = timeout.saturating_sub(elapsed);
        if !cancellable_sleep(poll_interval.min(remaining), cancel) {
            return VerificationOutcome::Cancelled;
        }
    }

    on_stage(true, 0, 0);
    if !cancellable_sleep(settle_delay, cancel) {
        return VerificationOutcome::Cancelled;
    }

    VerificationOutcome::Verified
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn collects_multi_level_descendants_and_ignores_unrelated_pids() {
        let mut roots = HashSet::new();
        roots.insert(100);
        let snapshot = vec![(100, 1), (200, 100), (300, 200), (400, 1), (500, 400)];
        let tree = collect_tree_descendants(&roots, &snapshot);
        assert!(tree.contains(&100));
        assert!(tree.contains(&200));
        assert!(tree.contains(&300));
        assert!(!tree.contains(&400));
        assert!(!tree.contains(&500));
    }

    #[test]
    fn verify_and_settle_succeeds_after_condition_clears_and_applies_settle_delay() {
        let cancel = AtomicBool::new(false);
        let mut checks = 0usize;
        let mut settle_called = false;
        let started = Instant::now();
        let outcome = verify_and_settle(
            &cancel,
            Duration::from_secs(2),
            Duration::from_millis(25),
            Duration::from_millis(120),
            || {
                checks += 1;
                checks >= 3
            },
            |is_settling, _, _| {
                if is_settling {
                    settle_called = true;
                }
            },
        );
        assert_eq!(outcome, VerificationOutcome::Verified);
        assert!(settle_called);
        assert!(checks >= 3);
        assert!(started.elapsed() >= Duration::from_millis(120));
    }

    #[test]
    fn verify_and_settle_times_out_when_app_remains_present() {
        let cancel = AtomicBool::new(false);
        let mut settle_called = false;
        let outcome = verify_and_settle(
            &cancel,
            Duration::from_millis(90),
            Duration::from_millis(20),
            Duration::from_millis(50),
            || false,
            |is_settling, _, _| {
                if is_settling {
                    settle_called = true;
                }
            },
        );
        assert_eq!(outcome, VerificationOutcome::TimedOut);
        assert!(!settle_called);
    }

    #[test]
    fn verify_and_settle_cancels_promptly() {
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let canceller = thread::spawn(move || {
            thread::sleep(Duration::from_millis(60));
            flag.store(true, Ordering::SeqCst);
        });
        let started = Instant::now();
        let outcome = verify_and_settle(
            &cancel,
            Duration::from_secs(10),
            Duration::from_millis(25),
            Duration::from_millis(500),
            || false,
            |_, _, _| {},
        );
        canceller.join().unwrap();
        assert_eq!(outcome, VerificationOutcome::Cancelled);
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[cfg(unix)]
    #[test]
    fn waits_for_spawned_child_after_parent_exits_early() {
        let cancel = AtomicBool::new(false);
        let child = Command::new("sh")
            .args(["-c", "(sleep 1.1) & sleep 0.3; exit 0"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn sh parent");

        let started = Instant::now();
        let res = wait_for_spawned_process(child, &cancel, false, |_, _| {});
        let elapsed = started.elapsed();

        assert!(!res.cancelled);
        assert_eq!(res.exit_code, Some(0));
        assert!(
            elapsed >= Duration::from_millis(900),
            "expected wait to track detached child (~1.1s), returned after {elapsed:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn cancel_wait_returns_promptly_without_killing_running_process() {
        let temp = tempfile::TempDir::new().unwrap();
        let pid_file = temp.path().join("child.pid");
        let cmd = format!("echo $$ > '{}'; sleep 5", pid_file.display());
        let child = Command::new("sh")
            .args(["-c", &cmd])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn sleeper");

        let pid = child.id();
        let deadline = Instant::now() + Duration::from_secs(2);
        while !pid_file.exists() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }

        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let trigger = thread::spawn(move || {
            thread::sleep(Duration::from_millis(120));
            flag.store(true, Ordering::SeqCst);
        });

        let started = Instant::now();
        let res = wait_for_spawned_process(child, &cancel, false, |_, _| {});
        let elapsed = started.elapsed();
        trigger.join().unwrap();

        assert!(res.cancelled);
        assert!(elapsed < Duration::from_secs(2));

        let still_alive = Command::new("kill")
            .args(["-0", &pid.to_string()])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
        assert!(still_alive, "cancel_wait must not terminate the running process");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn waits_for_spawned_child_after_parent_exits_early() {
        let cancel = AtomicBool::new(false);
        let child = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Start-Process -FilePath 'cmd.exe' -ArgumentList '/c','ping -n 3 127.0.0.1 >nul' -WindowStyle Hidden; Start-Sleep -Milliseconds 300; exit 0",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn powershell parent");

        let started = Instant::now();
        let res = wait_for_spawned_process(child, &cancel, false, |_, _| {});
        let elapsed = started.elapsed();

        assert!(!res.cancelled);
        assert_eq!(res.exit_code, Some(0));
        assert!(
            elapsed >= Duration::from_millis(1200),
            "expected wait to track spawned child (~2s), returned after {elapsed:?}"
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn cancel_wait_returns_promptly_without_killing_running_process() {
        let child = Command::new("cmd.exe")
            .args(["/c", "ping -n 6 127.0.0.1 >nul"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn windows sleeper");
        let pid = child.id();

        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let trigger = thread::spawn(move || {
            thread::sleep(Duration::from_millis(180));
            flag.store(true, Ordering::SeqCst);
        });

        let started = Instant::now();
        let res = wait_for_spawned_process(child, &cancel, false, |_, _| {});
        let elapsed = started.elapsed();
        trigger.join().unwrap();

        assert!(res.cancelled);
        assert!(elapsed < Duration::from_secs(2));

        let output = Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .expect("tasklist");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let _ = Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .status();
        assert!(
            stdout.contains(&pid.to_string()),
            "cancel_wait must not kill the running process; tasklist={stdout}"
        );
    }
}
