//! 引擎与棋谱文件夹: what belongs to it and where each kind of file is in it.
//!
//! By default it is `resources/` in the local data root; the code and the settings file's
//! `{resources}` keep that name. This is the one place that names its content: every reader and
//! writer of an engine, a model, a contribution file or an automatically saved game takes the path
//! from here ([`ResourcesFolder`]) or from [`crate::resources::ResourceStore`], which uses these
//! names.

use std::path::{Path, PathBuf};

/// The file in the folder's root that says the folder is this program's.
pub const MARKER: &str = ".lizzieyzy-next-data";

/// The file in the folder's root that says which unfinished move ([`super::moving`]) the folder is
/// a side of.
pub const MOVE_MARK: &str = ".lizzieyzy-next-move";

/// The file in the folder's root that a move writes each copy into before the copy gets its name.
pub(super) const MOVE_PART: &str = ".lizzieyzy-next-move.part";

/// What [`MARKER`] holds, for a user who opens it.
pub(super) const MARKER_TEXT: &[u8] =
    b"This folder holds the engines, weights and automatically saved games of LizzieYzy Next.\n";

/// Engine packages.
pub(crate) const ENGINES: &str = "engines";
/// Weights.
pub(crate) const WEIGHTS: &str = "weights";
/// Engine configurations.
pub(crate) const CONFIGS: &str = "configs";
/// HumanSL models.
pub(crate) const HUMAN_SL_MODELS: &str = "human-sl-models";
/// 快速曲线's lightweight models.
pub(crate) const QUICK_MODELS: &str = "quick-analysis-models";
/// Runtime libraries.
pub(crate) const RUNTIME: &str = "runtime";
/// Downloads under way.
pub(crate) const DOWNLOADS: &str = "downloads";
/// Engine files copied from LizzieYzy Next (Java).
pub(crate) const JAVA_IMPORT: &str = "java-import";
const STRENGTH_MODELS: &str = "strength-models";
const STRENGTH_CACHE: &str = "strength-humansl40-policy-cache";
const CONTRIBUTION: &str = "contribution";
const GAMES: &str = "games";

/// The subfolders that belong to the folder, each with everything in it. Nothing else in the
/// folder but [`ROOT_FILES`] is the program's.
pub const SUBFOLDERS: [&str; 12] = [
    ENGINES,
    WEIGHTS,
    CONFIGS,
    HUMAN_SL_MODELS,
    QUICK_MODELS,
    RUNTIME,
    DOWNLOADS,
    JAVA_IMPORT,
    STRENGTH_MODELS,
    STRENGTH_CACHE,
    CONTRIBUTION,
    GAMES,
];

/// The program's own files directly in the folder.
pub const ROOT_FILES: [&str; 2] = [MARKER, MOVE_MARK];

/// The subfolders that were directly in the local data root before they came here.
pub(super) const FROM_LOCAL_DATA: [&str; 3] = [STRENGTH_MODELS, STRENGTH_CACHE, CONTRIBUTION];

const MY_GAMES: &str = "MyGames";
const ENGINE_GAMES: &str = "EngineGames";
const ANALYZED_GAMES: &str = "AnalyzedGames";
const CONTRIBUTE_GAMES: &str = "ContributeGames";

/// The folders of automatically saved games, in [`ResourcesFolder::games`]; they too were directly
/// in the local data root.
pub(super) const GAME_FOLDERS: [&str; 4] = [MY_GAMES, ENGINE_GAMES, ANALYZED_GAMES, CONTRIBUTE_GAMES];

/// The 引擎与棋谱文件夹 at a path: a plain view of it that reads nothing by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResourcesFolder<'a> {
    root: &'a Path,
}

impl<'a> ResourcesFolder<'a> {
    pub fn new(root: &'a Path) -> Self {
        Self { root }
    }

    pub fn root(self) -> &'a Path {
        self.root
    }

    /// The marker file ([`MARKER`]).
    pub fn marker(self) -> PathBuf {
        self.root.join(MARKER)
    }

    /// 棋力评估's imported models.
    pub fn strength_models(self) -> PathBuf {
        self.root.join(STRENGTH_MODELS)
    }

    /// 棋力评估's HumanSL 40 policy cache.
    pub fn strength_cache(self) -> PathBuf {
        self.root.join(STRENGTH_CACHE)
    }

    /// KataGo's working folder during 跑谱贡献.
    pub fn contribution(self) -> PathBuf {
        self.root.join(CONTRIBUTION)
    }

    /// The automatically saved games, one folder for each kind.
    pub fn games(self) -> PathBuf {
        self.root.join(GAMES)
    }

    /// 人机对局's games.
    pub fn my_games(self) -> PathBuf {
        self.games().join(MY_GAMES)
    }

    /// 引擎对局's games.
    pub fn engine_games(self) -> PathBuf {
        self.games().join(ENGINE_GAMES)
    }

    /// 自动分析's records that had no file of their own.
    pub fn analyzed_games(self) -> PathBuf {
        self.games().join(ANALYZED_GAMES)
    }

    /// 跑谱贡献's games.
    pub fn contribute_games(self) -> PathBuf {
        self.games().join(CONTRIBUTE_GAMES)
    }
}
