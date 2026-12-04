//! 惑星間の低推力の渦巻きの見積もり（円軌道どうしの渦巻きを 3 区間つなぐ。軌跡・日付は持たない）。
//!
//! 1. 出発の天体のまわりの脱出の渦巻き: 現在の円軌道から無限遠まで。ΔV は Edelbaum の式の `a₁ → ∞` の極限
//!    `√(v₀² + 0 − 0) = v₀ = √(μ/a)`（[`escape_spiral_m_s`]。極限の式は [`super::edelbaum`] の `v₁ = 0`、面の変更なし）。
//! 2. 共通の親（太陽）のまわりの渦巻き: 出発の天体の軌道の半径から到着の天体の軌道の半径まで、軌道面の角を面の変更として
//!    Edelbaum の式（[`super::edelbaum`]）。
//! 3. 到着の天体のまわりの捕獲の渦巻き: 無限遠から目標の円軌道まで。ΔV は 1 と同じ極限の式。
//!
//! 出発・到着は影響圏の大きさを無視して無限遠とみなすので、実際の（有限の影響圏までの）渦巻きよりわずかに大きめに出る。

use super::{Apsides, check_mu, combined_burn_m_s, edelbaum};
use crate::AstroError;
use crate::ephem::CentralBody;

/// 円軌道（長半径 `a_m`）から無限遠まで、または無限遠からその円軌道まで渦巻く連続噴射の ΔV [m/s]。
/// Edelbaum の式（[`edelbaum`]）の `a₁ → ∞`（`v₁ → 0`）の極限で、円軌道の速さ `√(μ/a)` に等しい。
pub fn escape_spiral_m_s(mu: f64, a_m: f64) -> Result<f64, AstroError> {
    check_mu(mu)?;
    Apsides::circular(a_m).check()?;
    // Edelbaum の式で `v₁ = 0`（面の変更なし）
    Ok(combined_burn_m_s((mu / a_m).sqrt(), 0.0, 0.0))
}

/// 惑星間の低推力の遷移（3 区間の渦巻き）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpiralTransfer {
    /// 出発の天体の脱出の ΔV [m/s]
    pub escape_m_s: f64,
    /// 親のまわりの渦巻きの ΔV [m/s]
    pub cruise_m_s: f64,
    /// 到着の天体の捕獲の ΔV [m/s]
    pub capture_m_s: f64,
    /// 親のまわりの渦巻きで変える軌道面の角 [rad]（2 つの天体の軌道面のあいだの角。[`CentralBody::orbit_plane_angle_rad`]）
    pub plane_change_rad: f64,
}

impl SpiralTransfer {
    /// ΔV の合計 [m/s]。
    pub fn total_m_s(&self) -> f64 {
        self.escape_m_s + self.cruise_m_s + self.capture_m_s
    }
}

/// 天体 `from` のまわりの円軌道（長半径 `departure_a_m`）から、同じ親を回る別の天体 `to` のまわりの円軌道（長半径 `arrival_a_m`）への
/// 低推力の遷移（3 区間の渦巻き）。`from` と `to` が同じ親を回る別々の天体でなければ `InvalidInput`（親子の組は扱わない）。
pub fn interplanetary_spiral(
    from: CentralBody,
    departure_a_m: f64,
    to: CentralBody,
    arrival_a_m: f64,
) -> Result<SpiralTransfer, AstroError> {
    let parent = match (from.parent(), to.parent()) {
        (Some(p), Some(q)) if p == q && from != to => p,
        _ => {
            return Err(AstroError::InvalidInput(format!(
                "A low-thrust transfer between bodies needs two different bodies orbiting the same parent (planet to planet); {from:?} to {to:?} is not supported"
            )));
        }
    };
    let radius = |b: CentralBody| {
        b.orbit_radius_m()
            .ok_or_else(|| AstroError::InvalidInput(format!("{b:?} does not orbit another body")))
    };
    let plane_change_rad = from.orbit_plane_angle_rad(to).ok_or_else(|| {
        AstroError::InvalidInput(format!("No orbital plane is known for {from:?} or {to:?}"))
    })?;
    Ok(SpiralTransfer {
        escape_m_s: escape_spiral_m_s(from.gm(), departure_a_m)?,
        cruise_m_s: edelbaum(parent.gm(), radius(from)?, radius(to)?, plane_change_rad)?,
        capture_m_s: escape_spiral_m_s(to.gm(), arrival_a_m)?,
        plane_change_rad,
    })
}
