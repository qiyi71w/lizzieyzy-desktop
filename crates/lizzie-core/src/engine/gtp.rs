//! GTP text: command lines, response framing, analysis lines and vertices.
//!
//! Every command this client writes carries a numeric id. The framer reports each response under
//! the id of the command that produced it, and `info` lines of an analysis stream under the id of
//! the analysis command that started the stream, so their owner is known exactly.

use std::path::{Path, PathBuf};

use super::dialect::EngineCategory;
use crate::record::{BoardSize, Point};

/// `Utils.splitCommand`: tokens separated by single spaces; `'…'` and `"…"` group text, and a
/// quoted empty string is kept as an empty token.
pub fn split_command(line: &str) -> Vec<String> {
    command_tokens(line).into_iter().map(|t| t.value).collect()
}

/// One token of a command line: its text as [`split_command`] gives it, and the bytes of the line
/// it was read from, quotes included.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CommandToken {
    pub value: String,
    pub span: std::ops::Range<usize>,
}

/// The tokens of [`split_command`] with where each stands in `line`.
pub(crate) fn command_tokens(line: &str) -> Vec<CommandToken> {
    #[derive(PartialEq)]
    enum State {
        Normal,
        Quote,
        Double,
    }
    let mut out: Vec<CommandToken> = Vec::new();
    let mut param = String::new();
    let mut quoted = false;
    let mut start = None;
    let mut state = State::Normal;
    for (at, c) in line.char_indices() {
        match state {
            State::Quote if c == '\'' => {
                state = State::Normal;
                quoted = true;
            }
            State::Double if c == '"' => {
                state = State::Normal;
                quoted = true;
            }
            State::Quote | State::Double => param.push(c),
            State::Normal => {
                if c != ' ' {
                    start.get_or_insert(at);
                }
                match c {
                    '\'' => state = State::Quote,
                    '"' => state = State::Double,
                    ' ' => {
                        if quoted || !param.is_empty() {
                            let token = std::mem::take(&mut param);
                            out.push(CommandToken {
                                value: if out.is_empty() {
                                    token.trim().to_string()
                                } else {
                                    token
                                },
                                span: start.unwrap_or(at)..at,
                            });
                        }
                        start = None;
                    }
                    _ => param.push(c),
                }
                quoted = false;
            }
        }
    }
    if quoted || !param.is_empty() {
        out.push(CommandToken {
            value: param,
            span: start.unwrap_or(line.len())..line.len(),
        });
    }
    out
}

/// The inverse of [`split_command`]: tokens with spaces or quotes are quoted. `None` when a
/// token holds both kinds of quote, which the Java syntax cannot express.
pub fn join_command(tokens: &[String]) -> Option<String> {
    let mut out = Vec::with_capacity(tokens.len());
    for t in tokens {
        let needs_quotes = t.is_empty() || t.contains([' ', '"', '\'']);
        out.push(match (needs_quotes, t.contains('"'), t.contains('\'')) {
            (false, _, _) => t.clone(),
            (true, false, _) => format!("\"{t}\""),
            (true, true, false) => format!("'{t}'"),
            (true, true, true) => return None,
        });
    }
    Some(out.join(" "))
}

/// Options whose value is a file path (`CommandLaunchHelper.FILE_PATH_OPTIONS`).
pub(crate) const FILE_PATH_OPTIONS: [&str; 12] = [
    "-model",
    "--model",
    "-config",
    "--config",
    "-human-model",
    "--human-model",
    "-analysis-model",
    "--analysis-model",
    "-evaluation-model",
    "--evaluation-model",
    "-cacerts",
    "--cacerts",
];

/// The program, its arguments and working directory for one engine command line, or the remote
/// command an SSH engine runs (`remote`; the local fields are then unused).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LaunchSpec {
    pub program: String,
    pub args: Vec<String>,
    pub working_dir: Option<PathBuf>,
    /// Java NVIDIA runtime directories, prepended to PATH on Windows only.
    pub library_dirs: Vec<PathBuf>,
    pub remote: Option<super::ssh::RemoteLaunch>,
    pub cloud: Option<super::cloud::CloudLaunch>,
    /// How long a cloud transport waits before it connects: the pause before a lost 智子 session
    /// is reconnected. Ending the engine ends the wait.
    pub cloud_wait: std::time::Duration,
}

impl LaunchSpec {
    /// The launch of `command` on the SSH host `ssh` (Java `session.execCommand(engineCommand)`:
    /// the command line goes to the remote shell unchanged).
    pub fn remote(command: &str, ssh: &super::ssh::SshSettings) -> LaunchSpec {
        LaunchSpec {
            remote: Some(ssh.launch(command)),
            ..LaunchSpec::default()
        }
    }

    /// KataGo's setting `key` as this launch gives it, in KataGo's order: the last
    /// `-override-config` entry, else the last `-config` file setting it (later files override
    /// earlier ones; a `key = value` line up to a `#` comment); `None` when none sets it, which a
    /// launch without `-config` (KataGo's own `default_gtp.cfg`), a value from an `@include`d file,
    /// and a remote or cloud launch also give here.
    pub fn katago_setting(&self, key: &str) -> Option<String> {
        let value = |item: &str| {
            let (k, v) = item.split_once('=')?;
            (k.trim() == key && !v.trim().is_empty()).then(|| v.trim().to_string())
        };
        let pairs = |option: &str| {
            let option = option.to_string();
            self.args.windows(2).filter(move |w| w[0].strip_prefix("--").or_else(|| w[0].strip_prefix('-')) == Some(option.as_str())).map(|w| &w[1])
        };
        let from_overrides = pairs("override-config").flat_map(|o| o.split(',')).filter_map(value).last();
        from_overrides.or_else(|| {
            pairs("config")
                .filter_map(|file| std::fs::read_to_string(self.resolve(Path::new(file))).ok())
                .filter_map(|text| text.lines().find_map(|line| value(line.split('#').next().unwrap_or(""))))
                .last()
        })
    }

    /// `path` as the engine opens it: a relative one from its working directory.
    pub fn resolve(&self, path: &Path) -> PathBuf {
        match &self.working_dir {
            Some(dir) if path.is_relative() => dir.join(path),
            _ => path.to_path_buf(),
        }
    }
}

/// `CommandLaunchHelper.looksLikeRelativeFileToken`: a relative token that names a file — it holds
/// a path separator or ends like an engine, model, config or library file. A bare program name
/// such as `katago` is not one: the system looks it up on `PATH`.
fn looks_relative_file(token: &str) -> bool {
    const FILE_ENDINGS: [&str; 10] = [
        ".exe", ".bat", ".cmd", ".jar", ".cfg", ".txt", ".pem", ".bin", ".bin.gz", ".dll",
    ];
    let t = token.trim();
    if t.is_empty() || Path::new(t).is_absolute() || t.starts_with('-') {
        return false;
    }
    let lower = t.to_lowercase();
    t.contains(['/', '\\']) || FILE_ENDINGS.iter().any(|e| lower.ends_with(e))
}

/// `Utils.isJavaCommand`: the program is `java` / `javaw` (with or without `.exe`).
fn is_java_command(program: &str) -> bool {
    let name = program.trim().rsplit(['/', '\\']).next().unwrap_or("").to_lowercase();
    matches!(name.as_str(), "java" | "java.exe" | "javaw" | "javaw.exe")
}

/// `CommandLaunchHelper.prepare`: the candidate root where most relative files of the command
/// exist (a relative executable must exist there; +6, each file option +3, a Java engine's `-jar`
/// file +4) becomes the working directory and those paths are resolved against it; otherwise
/// the directory of the absolute executable, or the common parent of the executable and absolute
/// file options when that is the executable's parent. `roots` are the candidate roots in Java's
/// order (current directory, then the application location and its ancestors). `None` for an
/// empty command line.
pub fn prepare_launch(command: &str, roots: &[PathBuf]) -> Option<LaunchSpec> {
    let mut parts = split_command(command.trim());
    if parts.is_empty() || parts[0].is_empty() {
        return None;
    }
    let java = is_java_command(&parts[0]);
    // Relative files of `parts` that exist under `root`: (token position, score).
    let relative_files = |root: &Path, parts: &[String]| -> Vec<(usize, i32)> {
        (0..parts.len().saturating_sub(1))
            .filter_map(|i| {
                let value = &parts[i + 1];
                if !looks_relative_file(value) {
                    return None;
                }
                let target = root.join(value);
                if FILE_PATH_OPTIONS.contains(&parts[i].as_str()) && target.exists() {
                    Some((i + 1, 3))
                } else if java && parts[i] == "-jar" && target.is_file() {
                    Some((i + 1, 4))
                } else {
                    None
                }
            })
            .collect()
    };
    let mut best: Option<(&PathBuf, i32)> = None;
    for root in roots {
        let mut score = 0;
        if looks_relative_file(&parts[0]) {
            if !root.join(&parts[0]).is_file() {
                continue;
            }
            score += 6;
        }
        score += relative_files(root, &parts).iter().map(|(_, s)| s).sum::<i32>();
        if best.is_none_or(|(_, s)| score > s) {
            best = Some((root, score));
        }
    }
    let working_dir = match best {
        Some((root, score)) if score > 0 => {
            for (at, _) in relative_files(root, &parts) {
                parts[at] = root.join(&parts[at]).to_string_lossy().into_owned();
            }
            if looks_relative_file(&parts[0]) {
                parts[0] = root.join(&parts[0]).to_string_lossy().into_owned();
            }
            Some(root.clone())
        }
        _ => infer_from_absolute(&parts),
    };
    let program = parts.remove(0);
    Some(LaunchSpec {
        program,
        args: parts,
        working_dir,
        ..LaunchSpec::default()
    })
}

fn absolute_dir(token: &str) -> Option<PathBuf> {
    let p = Path::new(token.trim());
    if !p.is_absolute() {
        return None;
    }
    if p.is_dir() {
        return Some(p.to_path_buf());
    }
    p.parent().filter(|d| d.is_dir()).map(Path::to_path_buf)
}

fn infer_from_absolute(parts: &[String]) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut add = |d: Option<PathBuf>| {
        if let Some(d) = d {
            if !dirs.contains(&d) {
                dirs.push(d);
            }
        }
    };
    add(absolute_dir(&parts[0]));
    for w in parts.windows(2) {
        if FILE_PATH_OPTIONS.contains(&w[0].as_str()) || w[0] == "-jar" {
            add(absolute_dir(&w[1]));
        }
    }
    let first = dirs.first()?.clone();
    let mut common = Some(first.clone());
    for d in &dirs[1..] {
        common = common.and_then(|c| c.ancestors().find(|a| d.starts_with(a)).map(Path::to_path_buf));
    }
    match common {
        Some(c) if c.parent().is_some() && first.parent() == Some(c.as_path()) => Some(c),
        _ => Some(first),
    }
}

// ------------------------------------------------------------------------ vertices

const COLUMNS: &[u8] = b"ABCDEFGHJKLMNOPQRSTUVWXYZ";

/// GTP vertex of a point: column letter without `I`, row counted from the bottom.
pub fn vertex(size: BoardSize, p: Point) -> String {
    let col = COLUMNS.get(p.x as usize).map(|&c| c as char).unwrap_or('?');
    format!("{col}{}", size.height - p.y)
}

/// Text that is neither `pass` nor a point of this board.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InvalidVertex;

/// A GTP vertex on this board; `Ok(None)` for `pass`.
pub fn parse_vertex(size: BoardSize, text: &str) -> Result<Option<Point>, InvalidVertex> {
    let t = text.trim();
    if t.eq_ignore_ascii_case("pass") {
        return Ok(None);
    }
    let mut chars = t.chars();
    let letter = chars.next().ok_or(InvalidVertex)?.to_ascii_uppercase();
    let x = COLUMNS.iter().position(|&c| c as char == letter).ok_or(InvalidVertex)? as u16;
    let row: u16 = chars.as_str().parse().map_err(|_| InvalidVertex)?;
    if row == 0 || row > size.height || x >= size.width {
        return Err(InvalidVertex);
    }
    Ok(Some(Point {
        x,
        y: size.height - row,
    }))
}

// ------------------------------------------------------------------------ framing

#[derive(Clone, Debug, PartialEq)]
pub enum Frame {
    /// The engine began answering command `id` (everything written before it is consumed).
    Header { id: u64 },
    /// One `info …` line of the analysis stream answering command `id`.
    Info { id: u64, line: String },
    /// A complete response (or the end of an analysis stream).
    Response { id: u64, ok: bool, text: String },
}

/// Splits engine stdout into frames attributed to command ids.
#[derive(Default)]
pub struct Framer {
    current: Option<(u64, bool)>,
    text: String,
    /// The open response is an analysis stream (it reported `info` lines).
    streaming: bool,
    /// A response that began inside the open stream, before the blank line ending that stream
    /// (Java reads such an answer by its id and lets its own blank line end it:
    /// `AnalysisEngine.handleRemoteGtpLine`); the stream stays open behind it.
    inner: Option<(u64, bool, String)>,
}

impl Framer {
    pub fn feed(&mut self, line: &str, out: &mut Vec<Frame>) {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() {
            self.finish(out);
            return;
        }
        let Some((id, _)) = self.current else {
            let Some((id, ok, text)) = header(line) else {
                return; // output outside a response is not attributable
            };
            self.current = Some((id, ok));
            self.text = text;
            self.streaming = false;
            out.push(Frame::Header { id });
            return;
        };
        if let Some((_, _, text)) = self.inner.as_mut() {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(line);
            return;
        }
        if line.starts_with("info ") {
            self.streaming = true;
            out.push(Frame::Info {
                id,
                line: line.to_string(),
            });
            return;
        }
        if self.streaming {
            if let Some((inner, ok, text)) = header(line).filter(|&(inner, _, _)| inner != 0 && inner != id) {
                self.inner = Some((inner, ok, text));
                out.push(Frame::Header { id: inner });
                return;
            }
        }
        if !self.text.is_empty() {
            self.text.push('\n');
        }
        self.text.push_str(line);
    }

    /// Ends the innermost open response, if any (blank line or end of output).
    pub fn finish(&mut self, out: &mut Vec<Frame>) {
        if let Some((id, ok, text)) = self.inner.take() {
            out.push(Frame::Response { id, ok, text });
        } else if let Some((id, ok)) = self.current.take() {
            self.streaming = false;
            out.push(Frame::Response {
                id,
                ok,
                text: std::mem::take(&mut self.text),
            });
        }
    }
}

/// A response's first line: `=`/`?`, its id (0 when it has none) and the rest of the line.
fn header(line: &str) -> Option<(u64, bool, String)> {
    let (ok, rest) = match line.as_bytes().first()? {
        b'=' => (true, &line[1..]),
        b'?' => (false, &line[1..]),
        _ => return None,
    };
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let id = rest[..digits].parse().unwrap_or(0);
    Some((id, ok, rest[digits..].trim().to_string()))
}

// ------------------------------------------------------------------------ analysis lines

/// The engine's analysis wire format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    /// KataGo: win rate and prior as fractions, score fields present.
    Kata,
    /// Leela Zero family: win rate and prior in hundredths of a percent.
    Leela,
    /// Sai: Leela percentages and an `areas` score in ten-thousandths of a point.
    Sai,
    /// Sayuri: Leela percentages and a side-to-move `scoreLead`.
    Sayuri,
    /// Leela 0.11: stderr summary tables, with percentages already in 0–100.
    Leela011,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PvError { Outside, Illegal, Terminal }

pub(super) fn pv_error(token: &str) -> PvError {
    let bytes = token.as_bytes();
    if token.eq_ignore_ascii_case("resign") { PvError::Terminal }
    else if bytes.len() > 1 && bytes[0].is_ascii_alphabetic() && bytes[1..].iter().all(u8::is_ascii_digit) {
        PvError::Outside
    } else { PvError::Illegal }
}

/// One candidate move (`MoveData`). Percentages are 0–100 for the side to move.
#[derive(Clone, Debug, PartialEq)]
pub struct CandidateLine {
    /// `None` for a pass.
    pub point: Option<Point>,
    pub visits: u64,
    /// Root allocation (`edgeVisits`), else `visits` (`MoveData.allocationVisits`).
    pub allocation_visits: u64,
    pub winrate: f64,
    pub score_lead: Option<f64>,
    pub score_stdev: Option<f64>,
    /// 和棋率, 0–100 (the same for both sides): a Gomoku or Caro engine's `scoreLead` /
    /// `scoreMean` (GTP) or `drawrate` (analysis JSON). `None` from a Go engine.
    pub draw_rate: Option<f64>,
    pub prior: f64,
    pub lcb: Option<f64>,
    pub order: u32,
    pub is_symmetry: bool,
    pub pv: Vec<Option<Point>>,
    pub pv_error: Option<PvError>,
    pub pv_visits: Vec<u64>,
    /// KataGo `movesOwnership`, row-major from the top-left. Reading lease reports contain
    /// this only when its perspective is known, with positive values favoring the root player.
    pub ownership: Option<Vec<f64>>,
}

/// Candidates of one analysis line, sorted by `order`, and the `rootInfo` values if present.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InfoLine {
    pub candidates: Vec<CandidateLine>,
    pub root_visits: Option<u64>,
    /// `rootInfo winrate` (0–100) and `scoreLead`, the position's own evaluation.
    pub root_winrate: Option<f64>,
    pub root_score_lead: Option<f64>,
    /// KataGo `ownership` (side-to-move-positive, row-major from the top-left).
    pub ownership: Option<Vec<f64>>,
}

const STREAM_TAGS: [&str; 6] = [
    "ownership",
    "ownershipStdev",
    "pvVisits",
    "pvEdgeVisits",
    "movesOwnership",
    "movesOwnershipStdev",
];

/// The `points` numbers after the stream tag `tag`, or nothing when the line has fewer.
fn ownership_after(toks: &[&str], tag: &str, points: usize) -> Option<Vec<f64>> {
    let start = toks.iter().position(|t| *t == tag)? + 1;
    let values: Vec<f64> = toks.get(start..start + points)?.iter().map(|t| t.parse().ok()).collect::<Option<_>>()?;
    Some(values)
}

fn reading_ownership(toks: &[&str], points: usize, sign: f64) -> Option<Vec<f64>> {
    let at = toks.iter().position(|&t| t == "movesOwnership")? + 1;
    let mut values = toks[at..].iter().take_while(|t| !STREAM_TAGS.contains(t));
    let mut ownership = Vec::with_capacity(points);
    for _ in 0..points {
        let value: f64 = values.next()?.parse().ok()?;
        if !(-1.0..=1.0).contains(&value) {
            return None;
        }
        ownership.push(value * sign);
    }
    values.next().is_none().then_some(ownership)
}

#[derive(Clone, Copy)]
enum InfoPurpose {
    Ordinary,
    Reading(Option<f64>),
}

pub(super) fn parse_reading_info(line: &str, size: BoardSize, ownership_sign: Option<f64>) -> InfoLine {
    parse_stream_info(line, Dialect::Kata, EngineCategory::Go, size, InfoPurpose::Reading(ownership_sign))
}

/// One analysis line of `dialect` (`kata-analyze`, `lz-analyze` and the like) from an engine of
/// `category`. Every kind of line comes through here. A Gomoku or Caro engine (KataGomo) puts the
/// draw rate (0–100) in `scoreLead` and `scoreMean`: it is read as the draw rate, the score stays
/// empty, and neither `scoreStdev` nor ownership is read from it.
pub fn parse_info(line: &str, dialect: Dialect, category: EngineCategory, size: BoardSize) -> InfoLine {
    parse_stream_info(line, dialect, category, size, InfoPurpose::Ordinary)
}

fn parse_stream_info(line: &str, dialect: Dialect, category: EngineCategory, size: BoardSize, purpose: InfoPurpose) -> InfoLine {
    let points = size.width as usize * size.height as usize;
    let go = category.is_go();
    let kata_ownership = dialect == Dialect::Kata && go;
    // The root ownership follows the last candidate (or `rootInfo`); a candidate's own is
    // `movesOwnership`, a different tag.
    let ownership = (kata_ownership && matches!(purpose, InfoPurpose::Ordinary))
        .then(|| ownership_after(&line.split_whitespace().collect::<Vec<_>>(), "ownership", points))
        .flatten();
    let (infos, root) = match line.split_once(" rootInfo ") {
        Some((a, b)) => (a, Some(b)),
        None => (line, None),
    };
    let root_tokens: Vec<&str> = root.map(|r| r.split_whitespace().collect()).unwrap_or_default();
    let root_token = |key: &str| {
        let at = root_tokens.iter().position(|x| *x == key)?;
        root_tokens.get(at + 1).copied()
    };
    let root_value = |key: &str| root_token(key)?.parse::<f64>().ok();
    let root_visits = match purpose {
        InfoPurpose::Ordinary => root_value("visits").map(|v| v as u64),
        InfoPurpose::Reading(_) => root_token("visits").and_then(|v| v.parse().ok()),
    };
    let scale = match dialect {
        Dialect::Kata => 100.0,
        Dialect::Leela | Dialect::Sai | Dialect::Sayuri => 0.01,
        Dialect::Leela011 => 1.0,
    };
    let root_winrate = root_value("winrate").map(|w| w * scale);
    let root_score_lead = root_value("scoreLead").filter(|_| go);
    let mut candidates = Vec::new();
    for chunk in infos.split("info ").filter(|c| !c.trim().is_empty()) {
        let toks: Vec<&str> = chunk.split_whitespace().collect();
        // Streams follow the PV and may follow other streams. Keep their boundaries separate
        // from the scalar parser, which deliberately stops at `pv`.
        let pv_visits = toks.iter().position(|t| *t == "pvVisits").map(|start| {
            toks[start + 1..].iter().take_while(|t| !STREAM_TAGS.contains(t))
                .map_while(|t| t.parse::<u64>().ok()).collect()
        }).unwrap_or_default();
        let mut point = Err(InvalidVertex);
        let mut c = CandidateLine {
            point: None,
            visits: 0,
            allocation_visits: 0,
            winrate: 0.0,
            score_lead: None,
            score_stdev: None,
            draw_rate: None,
            prior: 0.0,
            lcb: None,
            order: 0,
            is_symmetry: false,
            pv: Vec::new(),
            pv_error: None,
            pv_visits: Vec::new(),
            ownership: None,
        };
        let mut edge = None;
        let mut i = 0;
        while i + 1 < toks.len() {
            let (key, v) = (toks[i], toks[i + 1]);
            if key == "pv" {
                for &token in toks[i + 1..].iter().take_while(|t| !STREAM_TAGS.contains(t)) {
                    match parse_vertex(size, token) {
                        Ok(point) => c.pv.push(point),
                        Err(_) => {
                            if matches!(purpose, InfoPurpose::Reading(_)) {
                                c.pv_error = Some(pv_error(token));
                            }
                            break;
                        }
                    }
                }
                break;
            }
            let num = || v.parse::<f64>().ok();
            match key {
                "move" => point = parse_vertex(size, v),
                "visits" => c.visits = v.parse().unwrap_or(0),
                "edgeVisits" => edge = v.parse().ok(),
                "winrate" => c.winrate = num().unwrap_or(0.0) * scale,
                "scoreLead" if go => c.score_lead = num(),
                "scoreMean" if go && c.score_lead.is_none() => c.score_lead = num(),
                "scoreLead" => c.draw_rate = num(),
                "scoreMean" if c.draw_rate.is_none() => c.draw_rate = num(),
                "areas" if dialect == Dialect::Sai => c.score_lead = num().map(|x| x / 10000.0),
                "scoreStdev" if go => c.score_stdev = num(),
                "prior" => c.prior = num().unwrap_or(0.0) * scale,
                "lcb" => c.lcb = num().map(|x| x * scale),
                "order" => c.order = v.parse().unwrap_or(0),
                "isSymmetryOf" => c.is_symmetry = true,
                _ => {}
            }
            i += 2;
        }
        let Ok(p) = point else { continue };
        c.point = p;
        c.pv_visits = pv_visits;
        c.allocation_visits = edge.unwrap_or(c.visits);
        if kata_ownership {
            c.ownership = match purpose {
                InfoPurpose::Ordinary => ownership_after(&toks, "movesOwnership", points),
                InfoPurpose::Reading(sign) => sign.and_then(|sign| reading_ownership(&toks, points, sign)),
            };
        }
        candidates.push(c);
    }
    candidates.sort_by_key(|c| c.order);
    InfoLine {
        candidates,
        root_visits,
        root_winrate,
        root_score_lead,
        ownership,
    }
}

/// `MoveData.fromSummaryLeela0110`: a candidate in a pondering summary table.
/// Other diagnostic lines (including malformed candidates) are not moves.
pub fn parse_leela011_summary(line: &str, size: BoardSize) -> Option<CandidateLine> {
    let (coordinate, rest) = line.trim_start().split_once(" -> ")?;
    let point = parse_vertex(size, coordinate).ok()?;
    let (visits, rest) = rest.trim_start().split_once(" (W: ")?;
    let visits = visits.parse().ok()?;
    let (winrate, rest) = rest.split_once("%)")?;
    let (_, rest) = rest.rsplit_once(" (N: ")?;
    let (prior, pv) = rest.split_once("%) PV: ")?;
    let pv: Vec<_> = pv
        .split_whitespace()
        .map_while(|v| parse_vertex(size, v).ok())
        .collect();
    if pv.is_empty() {
        return None;
    }
    Some(CandidateLine {
        pv_error: None,
        point,
        visits,
        allocation_visits: visits,
        winrate: winrate.trim().parse().ok()?,
        score_lead: None,
        score_stdev: None,
        draw_rate: None,
        prior: prior.trim().parse().ok()?,
        lcb: None,
        order: 0,
        is_symmetry: false,
        pv,
        pv_visits: Vec::new(),
        ownership: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_follows_java_quoting() {
        assert_eq!(
            split_command(r#""/a b/katago" gtp -model "/m x.bin.gz" -config c.cfg"#),
            vec!["/a b/katago", "gtp", "-model", "/m x.bin.gz", "-config", "c.cfg"]
        );
        assert_eq!(split_command("a  'b c'd \"\" e"), vec!["a", "b cd", "", "e"]);
    }

    #[test]
    fn vertices_skip_i_and_count_rows_from_the_bottom() {
        let s = BoardSize::STANDARD;
        assert_eq!(vertex(s, Point { x: 8, y: 0 }), "J19");
        assert_eq!(parse_vertex(s, "q16"), Ok(Some(Point { x: 15, y: 3 })));
        assert_eq!(parse_vertex(s, "pass"), Ok(None));
        assert!(parse_vertex(BoardSize { width: 9, height: 9 }, "K5").is_err());
    }
}
