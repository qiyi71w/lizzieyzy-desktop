//! Java `BundledKataGoProfile`, `applyEngineProfile`, and experimental command overrides.
use super::{invalid, ManagedProfile, ResourceResult};
use crate::engine::{
    command_line::{local_katago_files, replace_file, CommandFile, ReplaceError},
    profile::{new_profile_id, EngineProfile},
    tuning::ThreadPolicy,
};
use crate::storage::folder::RUNTIME;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The resource store owns the profile's command (`BundledKataGoProfile.isManaged`): never for
/// a remote engine, whose command runs on its SSH host.
pub fn is_managed(profile: &EngineProfile) -> bool {
    !profile.is_remote()
        && profile
            .managed
            .as_ref()
            .is_some_and(|marker| !marker.command.is_empty() && marker.command == profile.command)
}
/// How a setup may update an existing profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub enum SetupTargetKind {
    /// A profile a setup created (its ownership marker names the package asset) that is still a
    /// KataGo on this computer, whatever its files became since.
    Managed,
    /// A KataGo the user wrote that runs on this computer and names one `-model`.
    LocalKataGo,
}
/// Whether a setup may update `profile`: a local KataGo, managed by its ownership or else naming
/// its weights; never a remote engine or another program, ownership marker or not.
pub fn setup_target(profile: &EngineProfile) -> Option<SetupTargetKind> {
    if !crate::engine::tuning::local_go_profile(profile) {
        return None;
    }
    let files = local_katago_files(profile)?;
    if profile.managed.as_ref().is_some_and(|m| !m.asset_id.is_empty()) {
        Some(SetupTargetKind::Managed)
    } else {
        files.model.map(|_| SetupTargetKind::LocalKataGo)
    }
}
/// What a setup changes in an existing profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub enum SetupScope {
    /// 使用此权重: only the weights (`-model`'s value) of an existing profile; the rest of the
    /// command stays. It never adds a profile.
    Weight,
    /// 使用此配置…: the engine itself. A managed profile gets the package's whole command; a local
    /// KataGo gets the program, `-model` and `-config` values, its other arguments unchanged.
    Engine,
}
/// Why a setup could not be planned; nothing was changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupRefusal {
    /// Files that cannot be written into a generated command.
    Invalid,
    /// The chosen profile is gone or no longer one a setup may update.
    NotATarget,
    /// The command does not name exactly one of the values to replace.
    CommandFileMissing,
    /// A path holds both kinds of quote, which a command cannot hold.
    Unquotable,
    /// Transformer weights for an engine older than KataGo 1.17.
    NeedsKataGo117,
    /// Transformer weights for an engine whose version is not known yet.
    VersionUnknown,
    /// The setup would run the chosen engine (使用此配置…), which has not passed its start-up
    /// check.
    EngineUnchecked,
}
impl SetupRefusal {
    pub fn message_key(self) -> &'static str {
        match self {
            Self::Invalid => "AutoSetup.setupInvalid",
            Self::NotATarget => "AutoSetup.setupTargetGone",
            Self::CommandFileMissing => "AutoSetup.setupCommandFileMissing",
            Self::Unquotable => "AutoSetup.setupCommandUnquotable",
            Self::NeedsKataGo117 => "AutoSetup.transformerRequires117",
            Self::VersionUnknown => "AutoSetup.setupVersionUnknown",
            Self::EngineUnchecked => "AutoSetup.setupEngineUnchecked",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "kebab-case")]
pub enum ExperimentalBackend {
    DirectMl,
    OpenVinoGpu,
    OpenVinoNpu,
    RocmGfx103x,
    RocmGfx110x,
    RocmGfx1151,
    RocmGfx120x,
}
impl ExperimentalBackend {
    pub fn asset_id(self) -> &'static str {
        match self {
            Self::DirectMl => "windows-directml",
            Self::OpenVinoGpu | Self::OpenVinoNpu => "windows-openvino",
            Self::RocmGfx103x => "windows-rocm-gfx103x",
            Self::RocmGfx110x => "windows-rocm-gfx110x",
            Self::RocmGfx1151 => "windows-rocm-gfx1151",
            Self::RocmGfx120x => "windows-rocm-gfx120x",
        }
    }
    pub fn install_dir(self) -> &'static str {
        match self {
            Self::DirectMl => "windows-x64-directml",
            Self::OpenVinoGpu => "windows-x64-openvino-gpu",
            Self::OpenVinoNpu => "windows-x64-openvino-npu",
            Self::RocmGfx103x => "windows-x64-rocm-gfx103x",
            Self::RocmGfx110x => "windows-x64-rocm-gfx110x",
            Self::RocmGfx1151 => "windows-x64-rocm-gfx1151",
            Self::RocmGfx120x => "windows-x64-rocm-gfx120x",
        }
    }
}
/// Java's command parser has quoting but no escape syntax. Reject quotes/newlines rather than
/// silently building a different command for paths containing them.
fn quoted(value: &str) -> ResourceResult<String> {
    if value.contains(['"', '\r', '\n', '\0']) {
        return Err(invalid("Path cannot be represented in an engine command"));
    }
    Ok(format!("\"{value}\""))
}
pub fn build_gtp_command(
    executable: &Path,
    weight: &Path,
    config: &Path,
    backend: Option<ExperimentalBackend>,
    resources_dir: &Path,
) -> ResourceResult<String> {
    let exe = quoted(&executable.to_string_lossy())?;
    let weight = quoted(&weight.to_string_lossy())?;
    let config = quoted(&config.to_string_lossy())?;
    let mut command = format!("{exe} gtp -model {weight} -config {config}");
    let overrides = match backend {
        Some(ExperimentalBackend::DirectMl) => Some("onnxProvider=directml".to_string()),
        Some(ExperimentalBackend::OpenVinoGpu | ExperimentalBackend::OpenVinoNpu) => {
            let cache = resources_dir.join(RUNTIME).join("katago-openvino-cache");
            let mut value = format!("onnxProvider=openvino,onnxOpenVINOCacheDir={}", cache.to_string_lossy());
            if backend == Some(ExperimentalBackend::OpenVinoNpu) {
                value.push_str(",onnxOpenVINODeviceType=NPU");
            }
            Some(value)
        }
        _ => None,
    };
    if let Some(value) = overrides {
        command.push_str(" -override-config ");
        command.push_str(&quoted(&value)?);
    }
    Ok(command)
}
#[derive(Clone, Debug)]
pub struct SetupChoice {
    pub asset_id: String,
    pub executable: PathBuf,
    pub weight: PathBuf,
    pub config: PathBuf,
    pub model_display_name: String,
    /// Header identity from read_weight_model_name (not a guessed identity from a renamed file).
    pub model_name: Option<String>,
    /// The version of the engine the setup runs: the chosen executable's from its check (or the
    /// running engine's identification); for 使用此权重 on a profile, that profile's own program's.
    pub engine_version: Option<String>,
    pub experimental_backend: Option<ExperimentalBackend>,
    /// None adds a profile (使用此配置… only); Some(id) names a profile [`setup_target`] accepts.
    pub update_profile_id: Option<String>,
    /// What an update changes; an addition is always the whole generated command.
    pub scope: SetupScope,
    pub set_as_default: bool,
    pub switch_now: bool,
}
#[derive(Clone, Debug)]
pub struct SetupPlan {
    pub profile: EngineProfile,
    pub replaces_profile_id: Option<String>,
    /// The updated profile's command before the change.
    pub previous_command: Option<String>,
    pub set_as_default: bool,
    pub switch_now: bool,
}
/// The name of a profile a setup adds when the user leaves it blank.
pub fn default_profile_name(model_display_name: &str) -> String {
    format!("KataGo ({model_display_name})")
}
/// The command a setup generates for `choice` and the ownership marker that names it.
fn generated(choice: &SetupChoice, resources_dir: &Path) -> Result<(String, ManagedProfile), SetupRefusal> {
    let command = build_gtp_command(
        &choice.executable,
        &choice.weight,
        &choice.config,
        choice.experimental_backend,
        resources_dir,
    )
    .map_err(|_| SetupRefusal::Invalid)?;
    let marker = ManagedProfile {
        command: command.clone(),
        asset_id: choice.asset_id.clone(),
        weight_path: choice.weight.to_string_lossy().into_owned(),
        config_path: choice.config.to_string_lossy().into_owned(),
    };
    Ok((command, marker))
}
/// The profile a setup adds for `choice`, as 确认引擎配置 commits it (its generated command, the
/// marker that makes it managed, the initial thread policy, the default name), without an identity:
/// the engine list's 从已下载资源新建 holds it as an unsaved entry, whose save gives it one. Nothing
/// is checked or committed here.
pub fn new_profile(choice: &SetupChoice, resources_dir: &Path) -> Result<EngineProfile, SetupRefusal> {
    if crate::engine::tuning::is_katagomo_program(&choice.executable.to_string_lossy()) {
        return Err(SetupRefusal::NotATarget);
    }
    let (command, marker) = generated(choice, resources_dir)?;
    Ok(EngineProfile {
        name: default_profile_name(&choice.model_display_name),
        command,
        managed: Some(marker),
        thread_policy: Some(ThreadPolicy::initial_setup()),
        ..Default::default()
    })
}
/// Returns one complete profile for the workbench's single writer to commit after confirmation.
/// An update keeps the profile's name and every other field; only its command (and a managed
/// profile's marker) changes, as [`SetupScope`] says. A value that cannot be replaced refuses the
/// whole plan.
pub fn plan_setup(profiles: &[EngineProfile], choice: &SetupChoice, resources_dir: &Path) -> Result<SetupPlan, SetupRefusal> {
    // 使用此权重 only replaces an existing profile's weights; new profiles come from 使用此配置….
    if choice.scope == SetupScope::Weight && choice.update_profile_id.is_none() {
        return Err(SetupRefusal::NotATarget);
    }
    if choice.scope == SetupScope::Engine && crate::engine::tuning::is_katagomo_program(&choice.executable.to_string_lossy()) {
        return Err(SetupRefusal::NotATarget);
    }
    // 使用此权重 keeps that profile's program; 使用此配置… runs the chosen one.
    if choice.scope == SetupScope::Engine && choice.engine_version.is_none() {
        return Err(SetupRefusal::EngineUnchecked);
    }
    if let Some(name) = &choice.model_name {
        if !super::weight_compatibility(name, choice.engine_version.as_deref()).compatible {
            return Err(if choice.engine_version.is_some() {
                SetupRefusal::NeedsKataGo117
            } else {
                SetupRefusal::VersionUnknown
            });
        }
    }
    let (mut profile, previous_command) = if let Some(id) = &choice.update_profile_id {
        let current = profiles.iter().find(|p| &p.id == id).ok_or(SetupRefusal::NotATarget)?;
        let kind = setup_target(current).ok_or(SetupRefusal::NotATarget)?;
        let mut profile = current.clone();
        let weight = choice.weight.to_string_lossy();
        match (choice.scope, kind) {
            (SetupScope::Engine, SetupTargetKind::Managed) => {
                let (command, marker) = generated(choice, resources_dir)?;
                (profile.command, profile.managed) = (command, Some(marker));
            }
            (SetupScope::Engine, SetupTargetKind::LocalKataGo) => {
                profile.command = replaced(
                    &current.command,
                    &[
                        (CommandFile::Program, &choice.executable.to_string_lossy()),
                        (CommandFile::Model, &weight),
                        (CommandFile::Config, &choice.config.to_string_lossy()),
                    ],
                )?
            }
            (SetupScope::Weight, kind) => {
                profile.command = replaced(&current.command, &[(CommandFile::Model, &weight)])?;
                if let Some(marker) = profile.managed.as_mut().filter(|_| kind == SetupTargetKind::Managed) {
                    // Ownership stays with a command the store generated; an edited one does not regain it.
                    if marker.command == current.command {
                        marker.command = profile.command.clone();
                    }
                    marker.weight_path = weight.into_owned();
                }
            }
        }
        (profile, Some(current.command.clone()))
    } else {
        let profile = EngineProfile {
            id: new_profile_id(profiles),
            ..new_profile(choice, resources_dir)?
        };
        (profile, None)
    };
    if choice.set_as_default {
        profile.is_default = true;
    }
    Ok(SetupPlan {
        profile,
        replaces_profile_id: choice.update_profile_id.clone(),
        previous_command,
        set_as_default: choice.set_as_default,
        switch_now: choice.switch_now,
    })
}
/// `command` with each value replaced in turn (the shared command-line syntax); any value that
/// cannot be replaced refuses the whole change.
fn replaced(command: &str, files: &[(CommandFile, &str)]) -> Result<String, SetupRefusal> {
    files.iter().try_fold(command.to_owned(), |line, (file, path)| {
        replace_file(&line, *file, path).map_err(|e| match e {
            ReplaceError::NotFound => SetupRefusal::CommandFileMissing,
            ReplaceError::Unrepresentable => SetupRefusal::Unquotable,
        })
    })
}
