//! OS process adapter for engines: spawns the command, writes from its own thread (a slow engine
//! never blocks the caller) and reports stdout, stderr and the exit through a sink with the
//! instance id. Ending a process sends `quit`, waits up to three seconds and then kills it
//! (Java `Leelaz.normalQuit`: quit, destroy, destroyForcibly). A launch with a remote command
//! goes to the SSH connector instead.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::gtp::LaunchSpec;
use super::runtime::{EngineInput, EngineIo, InstanceId, Launcher, QueuedGtp, ReadingPermit};
use super::ssh::SshConnector;
use super::cloud::CloudConnector;

pub type Sink = Arc<dyn Fn(InstanceId, EngineInput) + Send + Sync>;

const QUIT_GRACE: Duration = Duration::from_secs(3);

pub struct ProcessLauncher {
    sink: Sink,
    endings: Arc<Mutex<Vec<JoinHandle<()>>>>,
    ssh: Option<SshConnector>,
    cloud: Option<CloudConnector>,
}

/// Waits for the processes a [`ProcessLauncher`] is ending (application exit), without access to
/// the launcher itself.
#[derive(Clone)]
pub struct ProcessWaiter {
    endings: Arc<Mutex<Vec<JoinHandle<()>>>>,
}

impl ProcessLauncher {
    pub fn new(sink: Sink) -> ProcessLauncher {
        ProcessLauncher {
            sink,
            endings: Arc::new(Mutex::new(Vec::new())),
            ssh: None,
            cloud: None,
        }
    }

    /// Remote engine commands run through `ssh`; without it they fail to start.
    pub fn with_ssh(mut self, ssh: SshConnector) -> ProcessLauncher {
        self.ssh = Some(ssh);
        self
    }

    pub fn with_cloud(mut self, cloud: CloudConnector) -> ProcessLauncher {
        self.cloud = Some(cloud);
        self
    }

    pub fn waiter(&self) -> ProcessWaiter {
        ProcessWaiter {
            endings: self.endings.clone(),
        }
    }
}

impl ProcessWaiter {
    /// Waits until every ending process is gone, at most `timeout` (each is killed after the
    /// quit grace period anyway).
    pub fn wait(&self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        let handles: Vec<JoinHandle<()>> = std::mem::take(&mut *self.endings.lock().unwrap());
        for h in handles {
            while !h.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            if h.is_finished() {
                let _ = h.join();
            }
        }
    }
}
enum Write_ {
    Line(QueuedGtp),
    Quit,
}

struct ProcessIo {
    tx: Sender<Write_>,
    child: Arc<Mutex<Child>>,
    endings: Arc<Mutex<Vec<JoinHandle<()>>>>,
    ended: bool,
    verified_import_local: bool,
}

fn read_lines(stream: impl Read, mut each: impl FnMut(String)) {
    let mut reader = BufReader::new(stream);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                while buf.last().is_some_and(|b| *b == b'\n' || *b == b'\r') {
                    buf.pop();
                }
                each(String::from_utf8_lossy(&buf).into_owned());
            }
        }
    }
}

#[cfg(unix)]
fn write_reading(stdin: &mut std::process::ChildStdin, mut line: String, permit: ReadingPermit) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    let fd = stdin.as_raw_fd();
    // The writer thread owns the pipe. Do not hold the permit across a blocking write, or
    // let a full pipe keep a revoked line pending in the kernel waiting for space.
    let status = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if status == -1 || unsafe { libc::fcntl(fd, libc::F_SETFL, status | libc::O_NONBLOCK) } == -1 {
        return Err(std::io::Error::last_os_error());
    }
    line.push('\n');
    let bytes = line.as_bytes();
    let written = loop {
        match permit.handoff(|| stdin.write(bytes)) {
            None => break Ok(None),
            Some(Ok(0)) => break Err(std::io::ErrorKind::WriteZero.into()),
            Some(Ok(n)) => break Ok(Some(n)),
            Some(Err(error)) if error.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(5)),
            Some(Err(error)) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Some(Err(error)) => break Err(error),
        }
    };
    if unsafe { libc::fcntl(fd, libc::F_SETFL, status) } == -1 { return Err(std::io::Error::last_os_error()); }
    if let Some(n) = written? { stdin.write_all(&bytes[n..])?; }
    Ok(())
}

#[cfg(not(unix))]
fn write_reading(stdin: &mut std::process::ChildStdin, mut line: String, permit: ReadingPermit) -> std::io::Result<()> {
    line.push('\n');
    if let Some(result) = permit.handoff(|| stdin.write_all(line.as_bytes())) { result?; }
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn trusted_executable(path: &std::path::Path) -> bool {
    use crate::resources::Catalog;
    use std::sync::LazyLock;
    static CATALOG: LazyLock<Catalog> = LazyLock::new(|| Catalog::embedded().expect("embedded resource catalog"));
    let Ok(metadata) = path.metadata() else { return false; };
    let candidates = || CATALOG.assets.values().filter(|asset| asset.executable_size_bytes == metadata.len());
    metadata.is_file() && candidates().next().is_some()
        && super::tuning::sha256(path).is_ok_and(|sha| candidates().any(|asset| asset.executable_sha256 == sha))
}

#[cfg(target_os = "linux")]
fn verified_linux_image(program: Option<&std::fs::Metadata>, pid: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    // The kernel pins the actual executable while it is running. Matching the explicitly
    // configured file as well rules out a script/interpreter or a PATH-based wrapper.
    let image = std::path::PathBuf::from(format!("/proc/{pid}/exe"));
    program.is_some_and(|program| image.metadata().is_ok_and(|live| {
        program.ino() == live.ino() && program.dev() == live.dev() && trusted_executable(&image)
    }))
}

#[cfg(windows)]
fn pinned_windows_executable(path: &std::path::Path) -> Option<(std::path::PathBuf, std::fs::File)> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
    // Use an exact executable path and deny file substitution or writes until CreateProcess
    // has opened the authenticated image. Never attest PATH or shell/batch launches.
    if !path.is_absolute() || !path.extension().and_then(std::ffi::OsStr::to_str).is_some_and(|ext| ext.eq_ignore_ascii_case("exe")) { return None; }
    let path = path.canonicalize().ok()?;
    let handle = std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(&path).ok()?;
    trusted_executable(&path).then_some((path, handle))
}

#[cfg(target_os = "macos")]
fn verified_mac_image(expected: Option<std::fs::Metadata>, pid: u32) -> bool {
    use std::os::unix::{ffi::OsStrExt, fs::MetadataExt};
    let Some(expected) = expected else { return false };
    let mut path = [0u8; 4096];
    // SAFETY: proc_pidpath receives a writable buffer and its actual size.
    let n = unsafe { libc::proc_pidpath(pid as i32, path.as_mut_ptr().cast(), path.len() as u32) };
    if n <= 0 || n as usize >= path.len() { return false; }
    let image = std::path::Path::new(std::ffi::OsStr::from_bytes(&path[..n as usize]));
    image.metadata().is_ok_and(|live| live.dev() == expected.dev() && live.ino() == expected.ino())
        && trusted_executable(image)
}

impl Launcher for ProcessLauncher {
    fn launch(&self, instance: InstanceId, spec: &LaunchSpec) -> std::io::Result<Box<dyn EngineIo>> {
        if let Some(launch) = &spec.cloud {
            return match &self.cloud {
                Some(cloud) => cloud.launch_after(instance, launch, spec.cloud_wait, self.sink.clone(), self.endings.clone()),
                None => Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "cloud engines are not available")),
            };
        }
        if let Some(remote) = &spec.remote {
            return match &self.ssh {
                Some(ssh) => ssh.launch(instance, remote, self.sink.clone(), self.endings.clone()),
                None => Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "remote engines are not available")),
            };
        }
        let program = std::path::Path::new(&spec.program);
        #[cfg(target_os = "macos")]
        let expected_mac = program.is_absolute().then(|| program.metadata().ok()).flatten();
        #[cfg(target_os = "linux")]
        let expected = program.is_absolute().then(|| program.metadata().ok()).flatten();
        #[cfg(windows)]
        let pinned = pinned_windows_executable(program);
        #[cfg(windows)]
        let program = pinned.as_ref().map_or(program, |(path, _)| path.as_path());
        let mut cmd = Command::new(program);
        cmd.args(&spec.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = &spec.working_dir {
            cmd.current_dir(dir);
        }
        #[cfg(windows)]
        if !spec.library_dirs.is_empty() {
            let mut paths = spec.library_dirs.clone();
            paths.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
            if let Ok(path) = std::env::join_paths(paths) {
                cmd.env("PATH", path);
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn()?;
        #[cfg(target_os = "linux")]
        let verified_import_local = verified_linux_image(expected.as_ref(), child.id());
        #[cfg(windows)]
        let verified_import_local = pinned.is_some();
        #[cfg(target_os = "macos")]
        let verified_import_local = verified_mac_image(expected_mac, child.id());
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        let verified_import_local = false;
        let mut stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let child = Arc::new(Mutex::new(child));
        let (tx, rx) = mpsc::channel::<Write_>();
        std::thread::Builder::new()
            .name(format!("engine-{instance}-in"))
            .spawn(move || {
                for msg in rx {
                    let line = match msg {
                        Write_::Line(QueuedGtp { line, permit: Some(permit) }) => {
                            if write_reading(&mut stdin, line, permit).is_err() { return; }
                            continue;
                        }
                        Write_::Line(QueuedGtp { line, permit: None }) => line,
                        Write_::Quit => "quit".to_string(),
                    };
                    let quit = line == "quit";
                    if writeln!(stdin, "{line}").and_then(|_| stdin.flush()).is_err() || quit {
                        return; // dropping stdin closes the pipe
                    }
                }
            })?;
        let sink = self.sink.clone();
        // The exit is reported after the error output too, so its last lines (the reason a process
        // stopped) precede it; a descendant still holding the stream only delays it by the grace.
        let (drained, stderr_done) = mpsc::channel::<()>();
        std::thread::Builder::new()
            .name(format!("engine-{instance}-err"))
            .spawn(move || {
                read_lines(stderr, |l| sink(instance, EngineInput::Stderr(l)));
                drop(drained);
            })?;
        let sink = self.sink.clone();
        let waiter = child.clone();
        std::thread::Builder::new()
            .name(format!("engine-{instance}-out"))
            .spawn(move || {
                read_lines(stdout, |l| sink(instance, EngineInput::Stdout(l)));
                let _ = stderr_done.recv_timeout(QUIT_GRACE);
                // Output closed: report the exit once the process is gone.
                let deadline = Instant::now() + QUIT_GRACE;
                loop {
                    let status = waiter.lock().unwrap().try_wait();
                    match status {
                        Ok(Some(s)) => return sink(instance, EngineInput::Exited(s.code())),
                        Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
                        _ => return sink(instance, EngineInput::Exited(None)),
                    }
                }
            })?;
        Ok(Box::new(ProcessIo {
            tx,
            child,
            endings: self.endings.clone(),
            ended: false,
            verified_import_local,
        }))
    }
}

impl ProcessIo {
    fn end(&mut self) {
        if self.ended {
            return;
        }
        self.ended = true;
        let _ = self.tx.send(Write_::Quit);
        let child = self.child.clone();
        let handle = std::thread::spawn(move || {
            let deadline = Instant::now() + QUIT_GRACE;
            loop {
                let mut c = child.lock().unwrap();
                match c.try_wait() {
                    Ok(Some(_)) => return,
                    Ok(None) if Instant::now() < deadline => {
                        drop(c);
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    _ => {
                        let _ = c.kill();
                        let _ = c.wait();
                        return;
                    }
                }
            }
        });
        let mut endings = self.endings.lock().unwrap();
        endings.retain(|h| !h.is_finished());
        endings.push(handle);
    }
}

impl EngineIo for ProcessIo {
    fn send(&mut self, line: &str) -> std::io::Result<()> {
        self.enqueue(line, None)
    }

    fn send_reading(&mut self, line: &str, permit: &ReadingPermit) -> std::io::Result<()> {
        self.enqueue(line, Some(permit))
    }

    fn verified_import_local(&self) -> bool { self.verified_import_local }

    fn terminate(mut self: Box<Self>) {
        self.end();
    }
}

impl ProcessIo {
    fn enqueue(&self, line: &str, permit: Option<&ReadingPermit>) -> std::io::Result<()> {
        self.tx
            .send(Write_::Line(QueuedGtp::new(line, permit)))
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::BrokenPipe, "engine input closed"))
    }
}

impl Drop for ProcessIo {
    fn drop(&mut self) {
        self.end();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// The reason a process stopped is often its last error line; it must reach the consumer
    /// before the exit, even when it is written after standard output closed.
    #[test]
    fn the_exit_follows_the_last_error_line() {
        let (tx, rx) = mpsc::channel::<String>();
        let tx = Mutex::new(tx);
        let launcher = ProcessLauncher::new(Arc::new(move |_, input| {
            let text = match input {
                EngineInput::Stderr(line) => format!("err {line}"),
                EngineInput::Exited(_) => "exited".to_string(),
                _ => return,
            };
            let _ = tx.lock().unwrap().send(text);
        }));
        let spec = LaunchSpec {
            program: "sh".into(),
            args: vec!["-c".into(), "exec 1>&-; (sleep 0.3; echo reason >&2) & exit 0".into()],
            ..LaunchSpec::default()
        };
        let io = launcher.launch(1, &spec).unwrap();
        let first = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let second = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!((first.as_str(), second.as_str()), ("err reason", "exited"));
        drop(io);
    }
}
