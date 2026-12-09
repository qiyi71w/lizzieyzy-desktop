//! 棋盘同步工具(简易版): the Java board synchronization tool (`readboard-1.6.2-shaded.jar`, source
//! `yzyray/readboard_Boofcv`) that macOS and Linux offer, run by the Java runtime packaged with
//! the program (Java `ReadBoard.startEngine`'s `javaReadBoard` branch,
//! `wimi321/lizzieyzy-next` `f718484e95d803247ea9a15b14e36de83595fa66`).
//!
//! The tool lives in a `readboard_java` directory next to the program, searched like the native
//! helper's `readboard` (`javaReadBoardDirectoryCandidatesForBase`): `<base>/readboard_java`, then
//! `<base>/app/readboard_java`. It holds the jar, its help documents and `runtime/`, a Java
//! runtime made for it. The tool reads and writes its own settings
//! (`readboard_boofcv_config.txt`) in its working directory, which is `readboard_java/` in the
//! user data directory, so they survive program updates.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::HelperLaunch;

/// Java `JAVA_READBOARD_DIRECTORY`.
pub const TOOL_DIR: &str = "readboard_java";
/// Java `JAVA_READBOARD_JAR`.
pub const JAR: &str = "readboard-1.6.2-shaded.jar";
/// Java `JAVA_READBOARD_SUPPORT_FILES`: the tool's help button opens these from its working
/// directory.
pub const HELP_FILES: [&str; 3] = ["help.docx", "help_en.docx", "help_jp.docx"];

/// The packaged Java runtime's launcher, relative to the tool directory.
fn runtime_java() -> PathBuf {
    let exe = if cfg!(windows) { "java.exe" } else { "java" };
    Path::new("runtime").join("bin").join(exe)
}

/// Java `defaultJavaReadBoardDirectoryCandidates` for the given base directories (absolute, in
/// order of preference), without repeats.
pub fn candidates(base_dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = Vec::new();
    for base in base_dirs {
        for candidate in [base.join(TOOL_DIR), base.join("app").join(TOOL_DIR)] {
            if !all.contains(&candidate) {
                all.push(candidate);
            }
        }
    }
    all
}

fn readable(file: &Path) -> bool {
    file.is_file() && fs::File::open(file).is_ok()
}

/// The tool can run from `dir`: its runtime's launcher and its jar exist and can be read.
pub fn available(dir: &Path) -> bool {
    readable(&dir.join(runtime_java())) && readable(&dir.join(JAR))
}

/// The first candidate the tool can run from.
pub fn tool_dir(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|dir| available(dir)).cloned()
}

/// Whether the tool's Robot goes through the RemoteDesktop portal: only on Linux in a Wayland
/// session (`XDG_SESSION_TYPE` is `wayland`, or `WAYLAND_DISPLAY` names a display; the values as
/// the program's environment has them, `None` when unset). There the runtime's default (ScreenCast
/// capture, XTEST input) can capture other windows, but its two-way sync clicks stay inside
/// XWayland; through the portal they reach Wayland windows too, after the desktop's remote desktop
/// permission. X11 sessions and macOS keep Java's arguments, so they are not asked for it.
pub fn remote_desktop_robot(os: &str, session_type: Option<&str>, wayland_display: Option<&str>) -> bool {
    os == "linux" && (session_type == Some("wayland") || wayland_display.is_some_and(|d| !d.is_empty()))
}

/// What a launch takes from the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchParams {
    /// The tool's UI language (`ReadBoard.language`: `cn`, `en`, `jp` or `kr`).
    pub language: String,
    /// Java `Math.round(Config.frameFontSize * Lizzie.javaScaleFactor)`.
    pub font_size: i32,
    /// The current record's board (Java `Board.boardWidth` / `boardHeight`).
    pub width: u16,
    pub height: u16,
    /// The tool's java.awt.Robot works through the desktop's RemoteDesktop portal
    /// (`-Dawt.robot.screenshotMethod=dbusRemoteDesktop`), see [`remote_desktop_robot`].
    pub remote_desktop_robot: bool,
}

/// Java `startEngine` (`javaReadBoard`): the packaged runtime runs
/// `-Dsun.java2d.uiScale=1.0 --add-opens … -jar <jar> <language> true <fontSize> <width> <height>`
/// in `work_dir`. The runtime is newer than 17, so the three `--add-opens` are always given;
/// `true` is Java's `useJavaLooks` default off Windows. With
/// [`LaunchParams::remote_desktop_robot`] the Robot property comes first, a JVM argument Java did
/// not give.
pub fn launch_spec(dir: &Path, work_dir: &Path, params: &LaunchParams) -> HelperLaunch {
    let mut args: Vec<String> = Vec::new();
    if params.remote_desktop_robot {
        args.push("-Dawt.robot.screenshotMethod=dbusRemoteDesktop".to_string());
    }
    args.extend(
        [
            "-Dsun.java2d.uiScale=1.0",
            "--add-opens",
            "java.desktop/sun.awt=ALL-UNNAMED",
            "--add-opens",
            "java.desktop/java.awt=ALL-UNNAMED",
            "--add-opens",
            "java.base/java.lang=ALL-UNNAMED",
            "-jar",
        ]
        .map(String::from),
    );
    args.push(dir.join(JAR).display().to_string());
    args.extend([
        params.language.clone(),
        "true".to_string(),
        params.font_size.to_string(),
        params.width.to_string(),
        params.height.to_string(),
    ]);
    HelperLaunch { program: dir.join(runtime_java()), dir: work_dir.to_path_buf(), args }
}

/// Makes the working directory (Java `resolveJavaReadBoardWorkingDirectory` when the jar's own
/// directory cannot be written, which is always the case for an installed program) and copies
/// each help document into it that is missing there or differs from the packaged one
/// (`copyJavaReadBoardSupportFiles`). A help document that cannot be copied only costs its
/// help button, as in Java; the error is returned for the log.
pub fn prepare_work_dir(dir: &Path, work_dir: &Path) -> io::Result<Vec<io::Error>> {
    fs::create_dir_all(work_dir)?;
    let mut failures = Vec::new();
    for name in HELP_FILES {
        let source = dir.join(name);
        let packaged = match fs::read(&source) {
            Ok(bytes) => bytes,
            Err(e) => {
                failures.push(io::Error::new(e.kind(), format!("{}: {e}", source.display())));
                continue;
            }
        };
        let target = work_dir.join(name);
        if fs::read(&target).is_ok_and(|existing| existing == packaged) {
            continue;
        }
        if let Err(e) = fs::write(&target, &packaged) {
            failures.push(io::Error::new(e.kind(), format!("{}: {e}", target.display())));
        }
    }
    Ok(failures)
}
