//! 开局库 (GLOSSARY.md): sets of Gomoku openings that 人机对弈 and 引擎对战 start from. The program
//! ships KataGomo's 982 Renju openings ([`builtin`]); the user imports others from SGF (the main
//! line of each game) or from KataGomo's text format, one opening per line:
//!
//! ```text
//! # size  Black White Black …   (GTP coordinates, column I skipped)
//! 15 H8 J9 H9 J8 G7  # an optional comment
//! ```
//!
//! A library records its 五子棋规则. An import checks every opening on an empty square board of
//! 15–20 lines under that rule, Black first: each move must be a point of the board, on an empty
//! point, not a 禁手点 under 有禁手 ([`GameRules::forbidden`]) and not end the game with a five. The
//! first opening that fails rejects the whole file, naming its line (text) or game (SGF); nothing
//! of a rejected file is kept. Imported libraries live in one JSON file beside the settings.

use std::path::Path;
use std::sync::{Arc, LazyLock};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::engine::gtp;
use crate::formats::sgf::{self, LineMove};
use crate::record::{BoardSize, ForbiddenKind, GameRules, GameType, GomokuRule, Point, Position, Stone, GOMOKU_SIZES};

/// The id of the built-in library.
pub const BUILTIN_ID: &str = "builtin-renju5-982";
const BUILTIN_TEXT: &str = include_str!("../resources/openings/renju5_982.txt");
/// The licence of the built-in library (KataGomo's repository licence), shown by 查看许可.
pub const BUILTIN_LICENSE: &str = include_str!("../resources/openings/LICENSE-KataGomo.txt");

/// One opening: moves on an empty square board of `size` lines, Black first, then alternating.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opening {
    pub size: u16,
    pub moves: Vec<Point>,
}

impl Opening {
    pub fn board(&self) -> BoardSize {
        BoardSize { width: self.size, height: self.size }
    }

    /// The colour of the `n`th move (from 0).
    pub fn color(n: usize) -> Stone {
        if n.is_multiple_of(2) {
            Stone::Black
        } else {
            Stone::White
        }
    }

    /// The opening as a line of the text format.
    fn line(&self) -> String {
        let board = self.board();
        let mut line = self.size.to_string();
        for &p in &self.moves {
            line.push(' ');
            line.push_str(&gtp::vertex(board, p));
        }
        line
    }
}

/// A library: the built-in one (no `file`) or one the user imported from `file`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpeningLibrary {
    pub id: String,
    pub name: String,
    pub rule: GomokuRule,
    pub file: Option<String>,
    pub openings: Vec<Opening>,
}

impl OpeningLibrary {
    /// Whether a record of `game_type` and `rule` can start from this library's openings.
    pub fn fits(&self, game_type: GameType, rule: GomokuRule) -> bool {
        game_type == GameType::Gomoku && rule == self.rule
    }
}

static BUILTIN: LazyLock<Arc<OpeningLibrary>> = LazyLock::new(|| {
    let openings = parse_text(BUILTIN_TEXT, GomokuRule::Renju).expect("the bundled opening library is valid");
    Arc::new(OpeningLibrary {
        id: BUILTIN_ID.into(),
        name: "renju5_982".into(),
        rule: GomokuRule::Renju,
        file: None,
        openings,
    })
});

/// The built-in library: KataGomo `renju5_982.txt`, 有禁手 on 15 lines.
pub fn builtin() -> Arc<OpeningLibrary> {
    BUILTIN.clone()
}

/// Where in an imported file a problem is: a line of a text file, a game of an SGF file (both
/// from 1), or the file as a whole.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum OpeningPlace {
    Line { line: u32 },
    Game { game: u32 },
    File,
}

/// What is wrong there. `text` is the move as the file writes it (an SGF point as its GTP
/// coordinate).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
pub enum OpeningFault {
    /// Not an SGF file that can be read, or a text line that does not start with a board size.
    Unreadable,
    /// The file holds no opening.
    NoOpenings,
    /// A board size other than 15–20 lines (square), as written.
    BoardSize { size: String },
    /// An opening without moves.
    NoMoves,
    /// SGF: setup stones, or moves not alternating from Black.
    NotAlternating,
    /// SGF: the games name different 五子棋规则.
    MixedRules,
    /// Not a point of the board (a pass included).
    Point { text: String },
    /// A point that already holds a stone.
    Occupied { text: String },
    /// Black's 禁手点 under 有禁手.
    Forbidden { text: String, forbidden: ForbiddenKind },
    /// The move makes a five: the opening is a finished game.
    Five { text: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct OpeningProblem {
    pub place: OpeningPlace,
    pub fault: OpeningFault,
}

/// Why a file was not imported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportError {
    /// The file names no 五子棋规则 (a text file, an SGF without `GM[4]` and a known `RU`): the
    /// caller asks the user for one and imports again with it.
    NeedsRule,
    Rejected(OpeningProblem),
}

/// A file's openings and the rule they were checked under: an SGF's own rule when its games name
/// one, else `rule`. A file whose name ends in `.sgf` is SGF, any other is the text format.
pub fn read(file_name: &str, bytes: &[u8], rule: Option<GomokuRule>) -> Result<(GomokuRule, Vec<Opening>), ImportError> {
    let text = crate::formats::decode(bytes);
    if file_name.to_ascii_lowercase().ends_with(".sgf") {
        return read_sgf(&text, rule);
    }
    let rule = rule.ok_or(ImportError::NeedsRule)?;
    parse_text(&text, rule).map(|openings| (rule, openings)).map_err(ImportError::Rejected)
}

fn problem(place: OpeningPlace, fault: OpeningFault) -> OpeningProblem {
    OpeningProblem { place, fault }
}

/// Plays `moves` (each with what the file writes for it) on an empty board of `size`, checking
/// each as the module says.
fn play<'a>(
    rules: GameRules,
    size: u16,
    moves: impl Iterator<Item = (Result<Point, ()>, &'a str)>,
) -> Result<Opening, OpeningFault> {
    let board = BoardSize { width: size, height: size };
    let mut pos = Position::new(board);
    let mut played = Vec::new();
    for (n, (point, text)) in moves.enumerate() {
        let text = || text.to_string();
        let color = Opening::color(n);
        let Ok(p) = point else {
            return Err(OpeningFault::Point { text: text() });
        };
        if pos.at(p).is_some() {
            return Err(OpeningFault::Occupied { text: text() });
        }
        if let Some(forbidden) = rules.forbidden(&pos, color, p) {
            return Err(OpeningFault::Forbidden { text: text(), forbidden });
        }
        rules.play(&mut pos, color, p);
        if rules.five(&pos, p) {
            return Err(OpeningFault::Five { text: text() });
        }
        played.push(p);
    }
    if played.is_empty() {
        return Err(OpeningFault::NoMoves);
    }
    Ok(Opening { size, moves: played })
}

/// The text format: blank lines and everything after `#` are ignored; every other line is a
/// board size and the moves.
fn parse_text(text: &str, rule: GomokuRule) -> Result<Vec<Opening>, OpeningProblem> {
    let rules = GameRules::Gomoku(rule);
    let mut openings = Vec::new();
    for (n, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let place = || OpeningPlace::Line { line: n as u32 + 1 };
        let content = line.split('#').next().unwrap_or("");
        let mut tokens = content.split_whitespace();
        let Some(size) = tokens.next() else { continue };
        if !size.bytes().all(|b| b.is_ascii_digit()) {
            return Err(problem(place(), OpeningFault::Unreadable));
        }
        let size = match size.parse::<u16>() {
            Ok(n) if GOMOKU_SIZES.contains(&n) => n,
            _ => return Err(problem(place(), OpeningFault::BoardSize { size: size.into() })),
        };
        let board = BoardSize { width: size, height: size };
        let moves = tokens.map(|t| (gtp::parse_vertex(board, t).ok().flatten().ok_or(()), t));
        openings.push(play(rules, size, moves).map_err(|fault| problem(place(), fault))?);
    }
    if openings.is_empty() {
        return Err(problem(OpeningPlace::File, OpeningFault::NoOpenings));
    }
    Ok(openings)
}

/// SGF: the main line of every game, each from an empty board.
fn read_sgf(text: &str, rule: Option<GomokuRule>) -> Result<(GomokuRule, Vec<Opening>), ImportError> {
    let reject = |place, fault| ImportError::Rejected(problem(place, fault));
    let games = sgf::main_lines(text).map_err(|_| reject(OpeningPlace::File, OpeningFault::Unreadable))?;
    let mut named = None;
    for (n, game) in games.iter().enumerate() {
        match (named, game.rule) {
            (Some(a), Some(b)) if a != b => {
                return Err(reject(OpeningPlace::Game { game: n as u32 + 1 }, OpeningFault::MixedRules))
            }
            (None, Some(b)) => named = Some(b),
            _ => {}
        }
    }
    let rule = named.or(rule).ok_or(ImportError::NeedsRule)?;
    let rules = GameRules::Gomoku(rule);
    let mut openings = Vec::new();
    for (n, game) in games.iter().enumerate() {
        let place = OpeningPlace::Game { game: n as u32 + 1 };
        let size = match &game.size {
            Ok(size) if size.width == size.height && GOMOKU_SIZES.contains(&size.width) => *size,
            Ok(size) => {
                let written = if size.width == size.height { size.width.to_string() } else { format!("{}:{}", size.width, size.height) };
                return Err(reject(place, OpeningFault::BoardSize { size: written }));
            }
            Err(written) => return Err(reject(place, OpeningFault::BoardSize { size: written.clone() })),
        };
        let alternating = game.moves.iter().enumerate().all(|(k, m)| {
            let color = match m {
                LineMove::Play(c, _) | LineMove::Pass(c) | LineMove::Invalid(c, _) => *c,
            };
            color == Opening::color(k)
        });
        if game.setup || !alternating {
            return Err(reject(place, OpeningFault::NotAlternating));
        }
        let texts: Vec<(Result<Point, ()>, String)> = game
            .moves
            .iter()
            .map(|m| match m {
                LineMove::Play(_, p) => (Ok(*p), gtp::vertex(size, *p)),
                LineMove::Pass(_) => (Err(()), "pass".to_string()),
                LineMove::Invalid(_, text) => (Err(()), text.clone()),
            })
            .collect();
        let moves = texts.iter().map(|(p, t)| (*p, t.as_str()));
        openings.push(play(rules, size.width, moves).map_err(|fault| reject(place, fault))?);
    }
    Ok((rule, openings))
}

/// The imported libraries as stored: each opening as a line of the text format.
#[derive(Serialize, Deserialize)]
struct Stored {
    id: String,
    name: String,
    rule: GomokuRule,
    file: String,
    openings: Vec<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct StoreFile {
    /// How many imports were numbered so far (`imported-1` …), deleted ones included.
    #[serde(default)]
    issued: u64,
    libraries: Vec<Stored>,
}

/// The imported libraries, and how many imports have been numbered: an id is never given twice,
/// so a game or match still holding a deleted library's id never starts from a later import.
#[derive(Clone, Debug, Default)]
pub struct Imported {
    pub libraries: Vec<Arc<OpeningLibrary>>,
    issued: u64,
}

impl Imported {
    /// The id of the next import.
    pub fn next_id(&mut self) -> String {
        self.issued += 1;
        format!("imported-{}", self.issued)
    }
}

fn import_number(id: &str) -> Option<u64> {
    id.strip_prefix("imported-")?.parse().ok()
}

/// The imported libraries saved at `path`. A missing or unreadable file holds none; a library
/// that no longer reads as valid (edited by hand) is left out.
pub fn load(path: &Path) -> Imported {
    let Ok(bytes) = std::fs::read(path) else { return Imported::default() };
    let Ok(file) = serde_json::from_slice::<StoreFile>(&bytes) else { return Imported::default() };
    // A file written before the count was kept: its own ids are taken.
    let issued = file.libraries.iter().filter_map(|s| import_number(&s.id)).fold(file.issued, u64::max);
    let libraries = file
        .libraries
        .into_iter()
        .filter_map(|s| {
            let openings = parse_text(&s.openings.join("\n"), s.rule).ok()?;
            Some(Arc::new(OpeningLibrary { id: s.id, name: s.name, rule: s.rule, file: Some(s.file), openings }))
        })
        .collect();
    Imported { libraries, issued }
}

/// Writes the imported libraries to `path` (replacing it whole).
pub fn save(path: &Path, imported: &Imported) -> std::io::Result<()> {
    let file = StoreFile {
        issued: imported.issued,
        libraries: imported
            .libraries
            .iter()
            .map(|l| Stored {
                id: l.id.clone(),
                name: l.name.clone(),
                rule: l.rule,
                file: l.file.clone().unwrap_or_default(),
                openings: l.openings.iter().map(Opening::line).collect(),
            })
            .collect(),
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_vec_pretty(&file).map_err(std::io::Error::other)?;
    crate::formats::write_file_atomic(path, &json)
}
