//! Java HumanSL model discovery: dedicated model paths only, never analysis weights.
use super::{humansl::FollowSource, resources::HUMAN_SL_MODEL, Workbench};
use crate::api::{HandicapBonusView, HumanSlEngineOption, HumanSlModelStatus, HumanSlModelView, HumanSlSettingsView};
use crate::engine::command_line::{named_file, CommandFile};
use crate::engine::rules::{KataRules, Recognition};
use crate::engine::{profile::EngineProfile, ssh::is_external_ssh};
use crate::humansl::handicap;
use crate::resources::{self as r, Model};
use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

pub(super) struct VerifiedModel {
    size: u64,
    modified: Option<SystemTime>,
    sha256: String,
    valid: bool,
}

impl Workbench {
    pub(crate) fn human_sl_model_path(&self) -> Option<PathBuf> {
        let model = self.resources.catalog().models.get(HUMAN_SL_MODEL)?;
        self.config
            .human_sl
            .model_path
            .as_ref()
            .map(PathBuf::from)
            .into_iter()
            .chain(std::iter::once(
                self.resources.store().human_sl_models_dir().join(&model.file_name),
            ))
            .find(|path| self.human_sl_model_valid(path, model))
    }

    /// Read-only checksum evidence for consumers that require the official model even when
    /// training accepts a custom filename. Never hashes or changes T22's admission rules.
    pub(super) fn human_sl_official_verification(&self, path: &Path) -> Option<bool> {
        let meta = std::fs::metadata(path).ok()?;
        let modified = meta.modified().ok();
        self.resources.human_sl_verified.lock().unwrap().get(path)
            .filter(|entry| entry.size == meta.len() && entry.modified == modified
                && entry.sha256.eq_ignore_ascii_case(crate::strength::HUMAN_SHA))
            .map(|entry| entry.valid)
    }

    fn human_sl_model_valid(&self, path: &Path, model: &Model) -> bool {
        let Ok(meta) = std::fs::metadata(path) else {
            return false;
        };
        if !meta.is_file() {
            return false;
        }
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        if !name.eq_ignore_ascii_case(&model.file_name) {
            return (name.ends_with(".bin.gz") || name.ends_with(".txt.gz")) && meta.len() > 1024 * 1024;
        }
        if meta.len() != model.size_bytes {
            return false;
        }
        let modified = meta.modified().ok();
        let mut cache = self.resources.human_sl_verified.lock().unwrap();
        if let Some(entry) = cache
            .get(path)
            .filter(|entry| entry.size == meta.len() && entry.modified == modified && entry.sha256 == model.sha256)
        {
            return entry.valid;
        }
        let valid = r::sha256_file(path).is_ok_and(|digest| digest.eq_ignore_ascii_case(&model.sha256));
        cache.insert(
            path.to_path_buf(),
            VerifiedModel {
                size: meta.len(),
                modified,
                sha256: model.sha256.clone(),
                valid,
            },
        );
        valid
    }

    /// The settings part of the view; `rules` are [`Workbench::foreground_rules`] and
    /// `new_game_komi` the foreground engine's 新局贴目 ([`Workbench::foreground_new_game_komi`]).
    pub(super) fn human_sl_settings_view(&self, rules: Option<Recognition>, new_game_komi: f64) -> HumanSlSettingsView {
        let path = self.human_sl_model_path();
        HumanSlSettingsView {
            model: HumanSlModelView {
                status: if path.is_some() {
                    HumanSlModelStatus::Installed
                } else {
                    HumanSlModelStatus::Missing
                },
                path: path.map(|p| p.to_string_lossy().into_owned()),
            },
            training: self.config.human_sl.training.clone().normalized(),
            advanced_visible: self.config.human_sl.advanced_visible,
            even_komi: self.human_sl_even_komi(rules, new_game_komi),
            handicap_komi: crate::humansl::HANDICAP_KOMI,
            max_handicap: handicap::max_handicap(self.doc.record.size),
            handicap_bonus: self.human_sl_handicap_bonus(),
            engine: self
                .config
                .human_sl
                .engine
                .clone()
                .filter(|id| self.config.engine.engines.iter().any(|p| &p.id == id)),
            engines: self
                .config
                .engine
                .engines
                .iter()
                .filter(|p| !p.id.is_empty())
                .map(|p| {
                    let remote = p.is_remote_managed();
                    HumanSlEngineOption {
                        id: p.id.clone(),
                        name: p.name.clone(),
                        remote,
                        weight: if remote { None } else { weight_name(&p.command) },
                    }
                })
                .collect(),
            follow: self.human_sl_follow(),
        }
    }

    /// 跟随分析引擎: what [`Self::human_sl_follow_source`] runs; with 精析设置's 远程引擎, or a
    /// command that starts `ssh`, it would run on another host.
    fn human_sl_follow(&self) -> HumanSlEngineOption {
        let (FollowSource::Command(command) | FollowSource::Engine(EngineProfile { command, .. })) =
            self.human_sl_follow_source();
        let remote = self.analysis_ssh().is_some() || is_external_ssh(command);
        HumanSlEngineOption {
            id: String::new(),
            name: String::new(),
            remote,
            weight: if remote { None } else { weight_name(command) },
        }
    }

    /// How the rules AI 陪练's companion is asked under ([`Self::quick_known_rules`]) give White
    /// points for the handicap stones: KataGo's `whiteHandicapBonus` gives a point per stone
    /// (`N`), per stone but the first (`N-1`), or none; 不让子 and 让先 place no stone.
    fn human_sl_handicap_bonus(&self) -> Option<HandicapBonusView> {
        let rules = KataRules::parse(&self.quick_known_rules()?.to_string())?;
        let unpaid = match rules.field("whiteHandicapBonus").and_then(|v| v.as_str()) {
            Some("N") => Some(0),
            Some("N-1") => Some(1),
            _ => None,
        };
        let rules_key = Recognition::of(&rules, self.komi).caption_key();
        Some(HandicapBonusView {
            rules_key: (rules_key != "LizzieFrame.currentRules.others").then_some(rules_key),
            points: (0..=handicap::MAX_HANDICAP)
                .map(|stones| match unpaid {
                    Some(unpaid) if stones >= 2 => stones - unpaid,
                    _ => 0,
                })
                .collect(),
        })
    }
}

/// The file name of the weights `command` names.
fn weight_name(command: &str) -> Option<String> {
    let file = named_file(command, CommandFile::Model)?;
    let name = file.path.rsplit(['/', '\\']).next().unwrap_or(&file.path);
    (!name.is_empty()).then(|| name.to_string())
}
