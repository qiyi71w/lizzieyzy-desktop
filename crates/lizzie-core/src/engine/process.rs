//! OS process adapter for engines: spawns the command, writes from its own thread (a slow engine
//! never blocks the caller) and reports stdout, stderr and the exit through a sink with the
//! instance id. Ending a process sends `quit`, waits up to three seconds and then kills it
//! (Java `Leelaz.normalQuit`: quit, destroy, destroyForcibly). A launch with a remote command
//! goes to the SSH connector instead.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::gtp::LaunchSpec;
use super::runtime::{EngineInput, EngineIo, InstanceId, Launcher};
use super::ssh::SshConnector;
use super::cloud::CloudConnector;

pub type Sink = Arc<dyn Fn(InstanceId, EngineInput) + Send + Sync>;

const QUIT_GRACE: Duration = Duration::from_secs(3);

pub struct ProcessLauncher {
    sink: Sink,
    endings: Arc<Mutex<Vec<JoinHandle<()>>>>,
    local: LocalEndings,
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
            local: LocalEndings::default(),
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

/// The processes on this computer that were told to end and have not ended yet.
#[derive(Clone, Default)]
pub struct LocalEndings(Arc<AtomicUsize>);

impl LocalEndings {
    /// Every one of them is gone.
    pub fn is_over(&self) -> bool {
        self.0.load(Ordering::Acquire) == 0
    }

    fn begin(&self) -> LocalEnding {
        self.0.fetch_add(1, Ordering::AcqRel);
        LocalEnding(self.0.clone())
    }
}

/// One of [`LocalEndings`], until it is dropped.
struct LocalEnding(Arc<AtomicUsize>);

impl Drop for LocalEnding {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

enum Write_ {
    Line(String),
    Quit,
}

struct ProcessIo {
    tx: Sender<Write_>,
    child: Arc<Mutex<Child>>,
    endings: Arc<Mutex<Vec<JoinHandle<()>>>>,
    local: LocalEndings,
    ended: bool,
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

impl Launcher for ProcessLauncher {
    fn local_endings(&self) -> LocalEndings {
        self.local.clone()
    }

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
        let mut cmd = Command::new(&spec.program);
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
                        Write_::Line(l) => l,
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
            local: self.local.clone(),
            ended: false,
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
        let ending = self.local.begin();
        let handle = std::thread::spawn(move || {
            let _ending = ending;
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
        self.tx
            .send(Write_::Line(line.to_string()))
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::BrokenPipe, "engine input closed"))
    }

    fn terminate(mut self: Box<Self>) {
        self.end();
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
