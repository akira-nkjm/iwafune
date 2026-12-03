//! 軌道条件の解析。物理モデルは sat-astro、季節のサンプルと要約・高度低下の積分はここが持つ。
pub mod decay;
pub mod eclipse_season;
pub mod geometry;
pub mod sun_distance;
pub mod total_dose;
pub mod trapped_dose;
pub mod trapped_flux;
pub mod view;
pub use decay::{OrbitDecay, OrbitDecayInput, OrbitDecayOutput, UnplannedPropulsion};
pub use eclipse_season::{
    EclipseSeason, EclipseSeasonInput, EclipseSeasonOutput, EclipseSeasonPoint, ParentEclipse,
    ParentShadowSearch, SeasonCandidate, SeasonCandidateKind,
};
pub use geometry::{
    Dated, DatedRange, Geometry, GeometryInput, GeometryLeg, GeometryLegInput, GeometryOutput,
    GeometrySpanBasis,
};
pub use sun_distance::{
    SunDistanceExtremes, SunDistanceInput, SunDistancePoint, sun_distance_extremes,
    sun_distance_extremes_over,
};
pub use total_dose::{
    DEFAULT_DESIGN_MARGIN, DesignMarginSource, DoseDepthPoint, DoseInterpolation, DoseLeg,
    DoseLegInput, DoseLegStatus, DoseNotEvaluated, DosePart, DosePartInput, DosePhase, DoseWorst,
    EnvironmentSource, ShieldingSource, TotalDose, TotalDoseInput, TotalDoseOutput,
};
pub use trapped_dose::{
    DEFAULT_THICKNESSES_MM, DoseGeometry, DoseSettingSource, NuclearAttenuation, TrappedDose,
    TrappedDoseCase, TrappedDoseInput, TrappedDoseOutput, TrappedDosePoint,
    TrappedDoseSpectrumUsed, TrappedDoseUsed, compute as trapped_dose_with,
};
pub use trapped_flux::{
    TrappedFlux, TrappedFluxCase, TrappedFluxInput, TrappedFluxOutput, TrappedFluxPoint,
    TrappedFluxUsed, compute_with as trapped_flux_with, electron_energies_mev, proton_energies_mev,
};
