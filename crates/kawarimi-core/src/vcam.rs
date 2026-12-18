//! Virtual camera output: streams processed RGB frames to a v4l2loopback device
//! through an `ffmpeg` child process, so meeting apps (Zoom, Meet, Discord, ...)
//! can pick "Kawarimi Cam" as their camera.
//!
//! The camera worker just calls [`VcamService::submit`], which copies the latest frame
//! and returns immediately. A background thread owns the ffmpeg child, writes frames to
//! its stdin, drains stderr into a bounded tail buffer for diagnostics, and retries
//! detection/opening every second while enabled.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::frame::RgbFrame;

/// Card label exposed by the loopback device (matched by [`find_device`]).
pub const CARD_LABEL: &str = "Kawarimi Cam";

/// modprobe options to create the loopback device (used by the app's setup button / docs).
pub const MODPROBE_OPTIONS: &str = "video_nr=10 card_label=\"Kawarimi Cam\" exclusive_caps=1";

/// Persistent modprobe.d line for loading the device automatically at boot.
pub const PERMANENT_CONFIG: &str =
    "options v4l2loopback video_nr=10 card_label=\"Kawarimi Cam\" exclusive_caps=1";

/// Path of the persistent modprobe.d file for docs/UI hints.
pub fn permanent_config_path() -> &'static str {
    "/etc/modprobe.d/kawarimi-vcam.conf"
}

/// Shell snippet (to run as root) that loads the module now.
pub fn modprobe_shell_command() -> String {
    format!("modprobe v4l2loopback {MODPROBE_OPTIONS}")
}

/// Scan `/sys/class/video4linux/video*/name` for a device whose name contains
/// "kawarimi" (case-insensitive); return `/dev/videoN` for the first match.
pub fn find_device() -> Option<PathBuf> {
    let entries = fs::read_dir("/sys/class/video4linux").ok()?;
    let mut names: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        if name.starts_with("video") {
            names.push(name.into_owned());
        }
    }
    names.sort();
    for name in names {
        let sys_name = format!("/sys/class/video4linux/{name}/name");
        let Ok(card) = fs::read_to_string(sys_name) else {
            continue;
        };
        if card.to_ascii_lowercase().contains("kawarimi") {
            let dev = PathBuf::from(format!("/dev/{name}"));
            if dev.exists() {
                return Some(dev);
            }
        }
    }
    None
}

/// Current state of the virtual camera service.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VcamStatus {
    pub enabled: bool,
    /// ffmpeg writer running and streaming frames.
    pub active: bool,
    pub device: Option<PathBuf>,
    /// `Some("no_device")` when enabled but no loopback device found; `Some(detail)` on ffmpeg failure.
    pub error: Option<String>,
}

fn ffmpeg_args(device: &Path, width: usize, height: usize) -> Vec<String> {
    vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-f".to_string(),
        "rawvideo".to_string(),
        "-pixel_format".to_string(),
        "rgb24".to_string(),
        "-video_size".to_string(),
        format!("{width}x{height}"),
        "-framerate".to_string(),
        "30".to_string(),
        "-i".to_string(),
        "-".to_string(),
        "-f".to_string(),
        "v4l2".to_string(),
        "-pix_fmt".to_string(),
        "yuyv422".to_string(),
        device.to_string_lossy().into_owned(),
    ]
}

const WAIT_TIMEOUT: Duration = Duration::from_millis(50);
const RETRY_INTERVAL: Duration = Duration::from_secs(1);
const STOP_GRACE: Duration = Duration::from_millis(300);
const STDERR_TAIL_MAX: usize = 2048;

fn lock_or_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct SharedState {
    enabled: bool,
    active: bool,
    device: Option<PathBuf>,
    error: Option<String>,
    latest: Option<Vec<u8>>,
    shutdown: bool,
}

struct Shared {
    state: Mutex<SharedState>,
    cv: Condvar,
}

impl Shared {
    fn new() -> Self {
        Self {
            state: Mutex::new(SharedState {
                enabled: false,
                active: false,
                device: None,
                error: None,
                latest: None,
                shutdown: false,
            }),
            cv: Condvar::new(),
        }
    }
}

struct ChildProc {
    child: Child,
    stdin: ChildStdin,
    stderr_thread: Option<JoinHandle<()>>,
}

/// Drop stdin so ffmpeg sees EOF, wait briefly for a graceful exit, then kill and reap it.
fn stop_child(proc: ChildProc) {
    let ChildProc {
        mut child,
        stdin,
        stderr_thread,
    } = proc;
    drop(stdin);
    let deadline = Instant::now() + STOP_GRACE;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                thread::sleep(Duration::from_millis(5));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
        }
    }
    if let Some(handle) = stderr_thread {
        let _ = handle.join();
    }
}

fn append_stderr_tail(tail: &Mutex<Vec<u8>>, chunk: &[u8]) {
    let mut buf = lock_or_recover(tail);
    buf.extend_from_slice(chunk);
    if buf.len() > STDERR_TAIL_MAX {
        let drop_n = buf.len() - STDERR_TAIL_MAX;
        buf.drain(..drop_n);
    }
}

fn stderr_tail_text(tail: &Mutex<Vec<u8>>) -> String {
    let buf = lock_or_recover(tail);
    String::from_utf8_lossy(&buf).trim().to_string()
}

fn with_stderr_detail(base: String, tail: &str) -> String {
    if tail.is_empty() {
        base
    } else {
        format!("{base}: {tail}")
    }
}

fn spawn_child(
    device: &Path,
    width: usize,
    height: usize,
    stderr_tail: Arc<Mutex<Vec<u8>>>,
) -> io::Result<ChildProc> {
    lock_or_recover(&stderr_tail).clear();
    let mut command = Command::new("ffmpeg");
    command
        .args(ffmpeg_args(device, width, height))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = command.spawn()?;
    let stdin = match child.stdin.take() {
        Some(stdin) => stdin,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::Other,
                "ffmpeg stdin pipe unavailable",
            ));
        }
    };
    let mut stderr = match child.stderr.take() {
        Some(stderr) => stderr,
        None => {
            drop(stdin);
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::Other,
                "ffmpeg stderr pipe unavailable",
            ));
        }
    };
    let tail_for_reader = Arc::clone(&stderr_tail);
    let spawn_result = thread::Builder::new()
        .name("vcam-stderr".to_string())
        .spawn(move || {
            let mut chunk = [0u8; 1024];
            loop {
                match stderr.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => append_stderr_tail(&tail_for_reader, &chunk[..n]),
                    Err(ref e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        });
    let stderr_thread = match spawn_result {
        Ok(handle) => handle,
        Err(e) => {
            drop(stdin);
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
    };
    Ok(ChildProc {
        child,
        stdin,
        stderr_thread: Some(stderr_thread),
    })
}

struct Supervisor {
    width: usize,
    height: usize,
    device_override: Option<PathBuf>,
    shared: Arc<Shared>,
    stderr_tail: Arc<Mutex<Vec<u8>>>,
    child: Option<ChildProc>,
    current_device: Option<PathBuf>,
    next_retry: Instant,
}

impl Supervisor {
    fn set_status_disabled(&self) {
        let mut state = lock_or_recover(&self.shared.state);
        state.active = false;
        state.device = None;
        state.error = None;
        state.latest = None;
    }

    fn mark_active(&self) {
        let mut state = lock_or_recover(&self.shared.state);
        if state.enabled {
            state.active = true;
            state.device = self.current_device.clone();
            state.error = None;
        }
    }

    fn report_failure(&mut self, base: String, tail: &str) {
        self.next_retry = Instant::now() + RETRY_INTERVAL;
        let message = with_stderr_detail(base, tail);
        let mut state = lock_or_recover(&self.shared.state);
        if state.enabled {
            state.active = false;
            state.device = self.current_device.clone();
            state.error = Some(message);
        }
    }

    fn try_start(&mut self) {
        let now = Instant::now();
        let device = match &self.device_override {
            Some(path) => Some(path.clone()),
            None => find_device(),
        };
        let Some(device) = device else {
            self.next_retry = now + RETRY_INTERVAL;
            let mut state = lock_or_recover(&self.shared.state);
            if state.enabled {
                state.active = false;
                state.device = None;
                state.error = Some("no_device".to_string());
            }
            return;
        };
        match spawn_child(
            &device,
            self.width,
            self.height,
            Arc::clone(&self.stderr_tail),
        ) {
            Ok(proc) => {
                let mut state = lock_or_recover(&self.shared.state);
                if !state.enabled {
                    drop(state);
                    stop_child(proc);
                    return;
                }
                self.child = Some(proc);
                self.current_device = Some(device.clone());
                state.active = true;
                state.device = Some(device);
                state.error = None;
            }
            Err(e) => {
                self.next_retry = now + RETRY_INTERVAL;
                let mut state = lock_or_recover(&self.shared.state);
                if state.enabled {
                    state.active = false;
                    state.device = Some(device);
                    state.error = Some(format!("failed to spawn ffmpeg: {e}"));
                }
            }
        }
    }

    fn run(mut self) {
        loop {
            let (enabled, shutdown) = {
                let state = lock_or_recover(&self.shared.state);
                (state.enabled, state.shutdown)
            };
            if shutdown {
                break;
            }
            if !enabled {
                if let Some(proc) = self.child.take() {
                    stop_child(proc);
                }
                self.current_device = None;
                self.next_retry = Instant::now();
                self.set_status_disabled();
                let state = lock_or_recover(&self.shared.state);
                if !state.shutdown && !state.enabled {
                    let _ = self.shared.cv.wait_timeout(state, WAIT_TIMEOUT);
                }
                continue;
            }

            if self.child.is_none() && Instant::now() >= self.next_retry {
                self.try_start();
            }

            if self.child.is_some() {
                let frame = {
                    let mut state = lock_or_recover(&self.shared.state);
                    state.latest.take()
                };
                if let Some(data) = frame {
                    let write_result = match self.child.as_mut() {
                        Some(proc) => proc.stdin.write_all(&data),
                        None => Ok(()),
                    };
                    match write_result {
                        Ok(()) => self.mark_active(),
                        Err(e) => {
                            if let Some(proc) = self.child.take() {
                                stop_child(proc);
                            }
                            let base = format!("ffmpeg write failed: {e}");
                            let tail = stderr_tail_text(&self.stderr_tail);
                            self.report_failure(base, &tail);
                            continue;
                        }
                    }
                } else {
                    let exit_result = match self.child.as_mut() {
                        Some(proc) => proc.child.try_wait(),
                        None => Ok(None),
                    };
                    match exit_result {
                        Ok(None) => {}
                        Ok(Some(status)) => {
                            if let Some(proc) = self.child.take() {
                                stop_child(proc);
                            }
                            let base = format!("ffmpeg exited ({status})");
                            let tail = stderr_tail_text(&self.stderr_tail);
                            self.report_failure(base, &tail);
                        }
                        Err(e) => {
                            if let Some(proc) = self.child.take() {
                                stop_child(proc);
                            }
                            let base = format!("ffmpeg status check failed: {e}");
                            let tail = stderr_tail_text(&self.stderr_tail);
                            self.report_failure(base, &tail);
                        }
                    }
                }
            }

            let state = lock_or_recover(&self.shared.state);
            if state.shutdown || !state.enabled {
                continue;
            }
            if self.child.is_some() && state.latest.is_some() {
                drop(state);
                continue;
            }
            let _ = self.shared.cv.wait_timeout(state, WAIT_TIMEOUT);
        }

        if let Some(proc) = self.child.take() {
            stop_child(proc);
        }
        let mut state = lock_or_recover(&self.shared.state);
        state.active = false;
    }
}

/// Virtual camera background service. Disabled by default; toggle with [`set_enabled`](Self::set_enabled).
pub struct VcamService {
    width: usize,
    height: usize,
    shared: Arc<Shared>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl VcamService {
    /// Spawn the background thread, disabled by default, output size fixed to width x height.
    pub fn start(width: usize, height: usize) -> Self {
        Self::start_with_device(width, height, None)
    }

    /// Like `start()` but forces the device path (`None` = auto-detect via [`find_device`]).
    pub fn start_with_device(width: usize, height: usize, device: Option<PathBuf>) -> Self {
        let shared = Arc::new(Shared::new());
        let supervisor = Supervisor {
            width,
            height,
            device_override: device,
            shared: Arc::clone(&shared),
            stderr_tail: Arc::new(Mutex::new(Vec::new())),
            child: None,
            current_device: None,
            next_retry: Instant::now(),
        };
        let thread = match thread::Builder::new()
            .name("vcam".to_string())
            .spawn(move || supervisor.run())
        {
            Ok(handle) => Some(handle),
            Err(e) => {
                let mut state = lock_or_recover(&shared.state);
                state.error = Some(format!("failed to spawn vcam thread: {e}"));
                None
            }
        };
        Self {
            width,
            height,
            shared,
            thread: Mutex::new(thread),
        }
    }

    pub fn set_enabled(&self, on: bool) {
        let mut state = lock_or_recover(&self.shared.state);
        if state.enabled == on {
            return;
        }
        state.enabled = on;
        state.active = false;
        state.device = None;
        state.error = None;
        if !on {
            state.latest = None;
        }
        drop(state);
        self.shared.cv.notify_all();
    }

    /// Non-blocking: store a copy of the newest frame and wake the background thread.
    /// Frames whose dimensions differ from the service size are ignored.
    pub fn submit(&self, frame: &RgbFrame) {
        if frame.width != self.width || frame.height != self.height {
            return;
        }
        if frame.data.len() != self.width.saturating_mul(self.height).saturating_mul(3) {
            return;
        }
        let mut state = lock_or_recover(&self.shared.state);
        if !state.enabled || state.shutdown {
            return;
        }
        state.latest = Some(frame.data.clone());
        drop(state);
        self.shared.cv.notify_all();
    }

    pub fn status(&self) -> VcamStatus {
        let state = lock_or_recover(&self.shared.state);
        VcamStatus {
            enabled: state.enabled,
            active: state.active,
            device: state.device.clone(),
            error: state.error.clone(),
        }
    }
}

impl Drop for VcamService {
    fn drop(&mut self) {
        {
            let mut state = lock_or_recover(&self.shared.state);
            state.shutdown = true;
            state.enabled = false;
            state.active = false;
            state.latest = None;
        }
        self.shared.cv.notify_all();
        let handle = {
            let mut thread = lock_or_recover(&self.thread);
            thread.take()
        };
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_device_returns_none_or_existing_dev_node() {
        if let Some(path) = find_device() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            assert!(name.starts_with("video"), "unexpected device name: {}", path.display());
            assert!(path.exists(), "find_device returned missing path: {}", path.display());
            let sys_name = format!("/sys/class/video4linux/{name}/name");
            let card = std::fs::read_to_string(&sys_name)
                .unwrap_or_else(|e| panic!("failed to read {sys_name}: {e}"));
            assert!(
                card.to_ascii_lowercase().contains("kawarimi"),
                "device card label mismatch: {card}"
            );
        }
    }

    #[test]
    fn modprobe_command_and_constants_are_complete() {
        let cmd = modprobe_shell_command();
        for needle in [
            "v4l2loopback",
            "video_nr=10",
            "Kawarimi Cam",
            "exclusive_caps=1",
        ] {
            assert!(cmd.contains(needle), "modprobe command missing {needle:?}: {cmd}");
        }
        assert!(MODPROBE_OPTIONS.contains("card_label=\"Kawarimi Cam\""));
        assert!(CARD_LABEL.eq("Kawarimi Cam"));
        assert!(PERMANENT_CONFIG.starts_with("options v4l2loopback "));
        assert!(PERMANENT_CONFIG.contains("video_nr=10"));
        assert!(PERMANENT_CONFIG.contains("exclusive_caps=1"));
        assert_eq!(permanent_config_path(), "/etc/modprobe.d/kawarimi-vcam.conf");
    }

    #[test]
    fn status_defaults_and_enable_disable_without_device() {
        let service = VcamService::start(64, 48);
        let initial = service.status();
        assert!(!initial.enabled);
        assert!(!initial.active);
        assert_eq!(initial.device, None);
        assert_eq!(initial.error, None);

        service.set_enabled(true);
        let deadline = Instant::now() + Duration::from_millis(1500);
        loop {
            let st = service.status();
            if st.enabled && !st.active && st.error.as_deref() == Some("no_device") {
                assert_eq!(st.device, None);
                break;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for no_device status, last: {st:?}"
            );
            thread::sleep(Duration::from_millis(15));
        }

        service.set_enabled(false);
        let deadline = Instant::now() + Duration::from_millis(800);
        loop {
            let st = service.status();
            if !st.enabled && !st.active && st.device.is_none() && st.error.is_none() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for disabled status, last: {st:?}"
            );
            thread::sleep(Duration::from_millis(10));
        }
        drop(service);
    }

    #[test]
    fn forced_bad_device_reports_ffmpeg_error() {
        // /dev/null exists but is not a v4l2 device, so ffmpeg fails on it.
        let service = VcamService::start_with_device(64, 48, Some(PathBuf::from("/dev/null")));
        service.set_enabled(true);
        let frame = RgbFrame::filled(64, 48, [12, 34, 56]);
        let deadline = Instant::now() + Duration::from_millis(2000);
        loop {
            service.submit(&frame);
            let st = service.status();
            if st.enabled && !st.active {
                if let Some(err) = st.error.as_deref() {
                    if !err.is_empty() && err != "no_device" {
                        assert!(
                            err.to_ascii_lowercase().contains("ffmpeg"),
                            "error should mention ffmpeg: {err}"
                        );
                        break;
                    }
                }
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for ffmpeg failure, last: {st:?}"
            );
            thread::sleep(Duration::from_millis(15));
        }
        service.set_enabled(false);
        let st = service.status();
        assert!(!st.enabled);
        assert!(!st.active);
        assert_eq!(st.device, None);
        assert_eq!(st.error, None);
        drop(service);
    }

    #[test]
    fn mismatched_frame_dimensions_are_ignored() {
        let service = VcamService::start(64, 48);
        // Submitting while disabled must not panic or change state.
        service.submit(&RgbFrame::filled(32, 24, [1, 2, 3]));
        let st = service.status();
        assert!(!st.enabled);
        assert!(!st.active);

        service.set_enabled(true);
        service.submit(&RgbFrame::filled(64, 47, [1, 2, 3]));
        service.submit(&RgbFrame::filled(63, 48, [4, 5, 6]));
        service.submit(&RgbFrame::new(64, 48)); // right dims, empty data buffer: ignored
        thread::sleep(Duration::from_millis(80));
        let st = service.status();
        assert!(st.enabled);
        assert!(!st.active);
        service.set_enabled(false);
        drop(service);
    }

    #[test]
    fn ffmpeg_args_include_rawvideo_and_v4l2_output() {
        let device = Path::new("/dev/video10");
        let args = ffmpeg_args(device, 640, 480);
        let joined = args.join(" ");
        for needle in [
            "rawvideo",
            "rgb24",
            "640x480",
            "framerate",
            "30",
            "v4l2",
            "yuyv422",
            "/dev/video10",
            "-hide_banner",
            "-loglevel",
        ] {
            assert!(joined.contains(needle), "ffmpeg args missing {needle:?}: {joined}");
        }
        let has_pair = |a: &str, b: &str| args.windows(2).any(|w| w[0] == a && w[1] == b);
        assert!(has_pair("-f", "rawvideo"));
        assert!(has_pair("-pixel_format", "rgb24"));
        assert!(has_pair("-video_size", "640x480"));
        assert!(has_pair("-framerate", "30"));
        assert!(has_pair("-i", "-"));
        assert!(has_pair("-f", "v4l2"));
        assert!(has_pair("-pix_fmt", "yuyv422"));
        assert_eq!(args.last().map(String::as_str), Some("/dev/video10"));
    }
}
