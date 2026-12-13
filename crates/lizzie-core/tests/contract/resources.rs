//! Contract types of engine resources (see `../contract.rs`).

use lizzie_core::api::*;
use lizzie_core::resources::{
    AppleFacts, Asset, AssetOrigin, CapabilityStatus, Catalog, ComputeCapability, CudaCompatibility, CudaProbeResult,
    DownloadSite, DownloadSourceInfo, DownloadSourceKind, DownloadSwitchNotice, DownloadSwitchReason, EngineValidation,
    ExperimentalBackend, InstalledPackage, InstalledWeight, MachineFacts, ManagedProfile,
    MissingDependency, Model, ModelCard, NvidiaGpu, NvidiaQueryStatus, PackageOption, Recommendation,
    RecommendationReason, RemoteWeight, ResourceInventory, ResourceReceipt, ResourceSource, RuntimePackage,
    RuntimeRequirement, SetupScope, SetupTargetKind, SpeedTestEntry, SpeedTestEntryStatus, SpeedTestFailure,
    SpeedTestTarget, SpeedTestView, SupportTier, UncheckedRequirement, ValidationStatus, WeightCompatibility,
};
use lizzie_core::settings::{DownloadSettings, DownloadSource, NetworkSettings, ProxyMode};
use ts_rs::Config;

pub fn decls(cfg: &Config) -> Vec<String> {
    crate::decls![cfg; ManagedProfile, SupportTier, RuntimeRequirement, AssetOrigin, CapabilityStatus, Asset, Model, Catalog,
        CudaCompatibility, NvidiaQueryStatus, ComputeCapability, NvidiaGpu, AppleFacts, MachineFacts,
        RecommendationReason, MissingDependency, UncheckedRequirement, PackageOption, ModelCard, Recommendation,
        RuntimePackage, ExperimentalBackend, ResourceSource, ResourceReceipt, InstalledPackage,
        InstalledWeight, ResourceInventory, WeightCompatibility, RemoteWeight,
        ValidationStatus, EngineValidation, CudaProbeResult,
        NetworkSettings, ProxyMode, DownloadSource, DownloadSettings, DownloadSite,
        DownloadSourceKind, DownloadSourceInfo, DownloadSwitchReason, DownloadSwitchNotice,
        SpeedTestTarget, SpeedTestEntryStatus, SpeedTestFailure, SpeedTestEntry, SpeedTestView,
        ResourceItem, LocalEngineChoice, ResourceEngineChoice, SetupScope, ResourcePlanView, ResourceTaskView,
        ResourceOperation, ResourceOutcome, ResourceSetupView, EngineStatusView, SetupTargetKind, SetupTargetView, ResourceAccelerationView, ResourceRepairView,
        WeightPresence, OfficialWeightView,
        ResourceCommand, ResourceResult, ResourcesView]
}
