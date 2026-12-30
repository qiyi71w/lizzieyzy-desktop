//! Whether a running engine is known not to fit a record. No mismatch does not
//! imply readiness: an engine may still report its category, or a model may be unknown.

use super::Workbench;
use crate::api::MismatchReason;
use crate::cloud::WeightScope;
use crate::engine::cloud::CloudProvider;
use crate::engine::dialect::EngineCategory;
use crate::engine::profile::EngineProfile;
use crate::engine::runtime::{InstanceId, Phase};
use crate::record::GameRecord;

pub(super) enum AnalysisMismatch<'a> {
    Category { record: EngineCategory, engine: EngineCategory },
    Weight { category: Option<EngineCategory>, name: &'a str },
}

impl AnalysisMismatch<'_> {
    pub(super) fn reason(self) -> MismatchReason {
        match self {
            Self::Category { .. } => MismatchReason::Category,
            Self::Weight { .. } => MismatchReason::Weight,
        }
    }
}

impl Workbench {
    /// An entry without a category can still report one until ready. Engines that
    /// report no rules are Go engines.
    fn profile_category(&self, id: InstanceId, profile: &EngineProfile) -> Option<EngineCategory> {
        profile
            .category
            .map(|c| c.category)
            .or_else(|| (self.engines.phase(id) == Some(Phase::Ready)).then_some(EngineCategory::Go))
    }

    pub(in crate::workbench) fn known_category(&self, id: InstanceId) -> Option<EngineCategory> {
        self.profile_category(id, self.engines.profile_of(id)?)
    }

    /// The selected 智子 model and its scope, only when the model is known.
    pub(super) fn profile_weight(profile: &EngineProfile) -> Option<(&str, WeightScope)> {
        let launch = profile.cloud.as_ref().filter(|c| c.provider == CloudProvider::Zhizi)?;
        let weight = crate::cloud::kata_weight(&launch.args);
        Some((weight, crate::cloud::weight_scope(weight)?))
    }

    /// A known category conflict takes precedence even if the model is also unsuitable.
    pub(super) fn analysis_mismatch(&self, id: InstanceId, record: &GameRecord) -> Option<AnalysisMismatch<'_>> {
        let profile = self.engines.profile_of(id)?;
        let category = self.profile_category(id, profile);
        if let Some(engine) = category {
            let required = EngineCategory::of_record(record);
            if engine != required {
                return Some(AnalysisMismatch::Category { record: required, engine });
            }
        }
        let (name, scope) = Self::profile_weight(profile)?;
        (!scope.fits(record)).then_some(AnalysisMismatch::Weight { category, name })
    }

    pub(in crate::workbench) fn has_analysis_mismatch(&self, id: Option<InstanceId>) -> bool {
        id.is_some_and(|id| self.analysis_mismatch(id, &self.doc.record).is_some())
    }

    pub(in crate::workbench) fn foreground_mismatch_key(&self, record: &GameRecord) -> Option<&'static str> {
        Some(match self.analysis_mismatch(self.engines.foreground()?, record)?.reason() {
            MismatchReason::Category => "product.categoryMismatchPaused",
            MismatchReason::Weight => "product.zhiziWeightMismatchPaused",
        })
    }
}
