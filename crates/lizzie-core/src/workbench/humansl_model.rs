//! Java HumanSL model discovery: dedicated model paths only, never analysis weights.
use super::{resources::HUMAN_SL_MODEL, Workbench};
use crate::api::{
    HumanSlEngineOption, HumanSlModelStatus, HumanSlModelView, HumanSlRulesSource, HumanSlRulesView, HumanSlSettingsView,
};
use crate::engine::command_line::{named_file, CommandFile};
use crate::engine::profile::EngineProfile;
use crate::engine::rules::{KataRules, RuleSet};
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

    /// The settings part of the view; `new_game_komi` is the foreground engine's 新局贴目
    /// ([`Workbench::foreground_new_game_komi`]).
    pub(super) fn human_sl_settings_view(&self, new_game_komi: f64) -> HumanSlSettingsView {
        let path = self.human_sl_model_path();
        let record = self.coach_record();
        let coach = self.human_sl_new_board_rules(record.komi);
        let record_stones = record.handicap_stones();
        let rules_view = |rules: &KataRules, set: Option<&RuleSet>, source| HumanSlRulesView {
            caption_key: set.map_or_else(|| rules.summary_key(), RuleSet::caption_key),
            source,
            bonus: (0..=handicap::MAX_HANDICAP)
                .map(|stones| rules.white_handicap_bonus(stones.into()) as u8)
                .collect(),
            record_bonus: Some(record_stones)
                .filter(|&stones| stones >= 2)
                .map(|stones| rules.white_handicap_bonus(stones)),
        };
        let current_rules = match self.tsumego_origin_rules() {
            Some(rules) => rules_view(rules, RuleSet::of(rules, record.komi), HumanSlRulesSource::Origin),
            None => {
                let current = self.human_sl_rules(record.komi);
                rules_view(&current.rules, current.set, current.source)
            }
        };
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
            even_komi: record.even_komi(coach.set, new_game_komi),
            handicap_komi: crate::humansl::HANDICAP_KOMI,
            max_handicap: record.max_handicap(),
            continuation_komi: record.continuation_komi(),
            rules: rules_view(&coach.rules, coach.set, coach.source),
            current_rules,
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
                .map(engine_option)
                .collect(),
            follow: self.analysis_source(None).ok().map(engine_option),
        }
    }
}

/// `profile` as the setup lists it: a remote engine is unavailable and names no weights.
fn engine_option(profile: &EngineProfile) -> HumanSlEngineOption {
    let remote = profile.is_remote_managed();
    HumanSlEngineOption {
        id: profile.id.clone(),
        name: profile.name.clone(),
        remote,
        weight: if remote { None } else { weight_name(&profile.command) },
    }
}

/// The file name of the weights `command` names.
fn weight_name(command: &str) -> Option<String> {
    let file = named_file(command, CommandFile::Model)?;
    let name = file.path.rsplit(['/', '\\']).next().unwrap_or(&file.path);
    (!name.is_empty()).then(|| name.to_string())
}
