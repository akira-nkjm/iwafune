//! 天体間の低推力（`transfer` なし）の渦巻き 3 区間: 脱出・親のまわり・捕獲（式は `sat_astro::transfer::interplanetary_spiral`）。
//!
//! 出発の軌道から脱出し、同じ親（太陽）を回る到着の天体の軌道まで渦巻き、目標の円軌道へ捕獲される。
//! 推力は一定で太陽からの距離で変えない。軌跡・日付は持たないので、遷移のあいだの軌道は決まらない
//! （マヌーバのあとの軌道は到着の天体のまわりの目標の軌道。パッチドコニックと同じ。軌道の組み立ては `plan`）。
//! このモジュールは `plan` を使わない（`plan` が使う）。

use sat_astro::AstroError;
use sat_astro::ephem::CentralBody;
use sat_astro::transfer::interplanetary_spiral;

/// 渦巻きの 1 区間（連続噴射）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct SpiralLeg {
    /// 区間の中心天体
    pub central: CentralBody,
    /// 区間の代表の半径 [m]（`central` の中心から。出発・到着の軌道の長半径、親のまわりは出発の天体の軌道の半径）
    pub radius_m: f64,
    /// 区間の ΔV [m/s]
    pub delta_v_m_s: f64,
}

/// 天体 `from` の長半径 `a_from_m` の軌道から天体 `to` の長半径 `a_to_m` の軌道への渦巻きの 3 区間（脱出・親のまわり・捕獲の順）。
pub(super) fn legs(
    from: CentralBody,
    a_from_m: f64,
    to: CentralBody,
    a_to_m: f64,
) -> Result<Vec<SpiralLeg>, AstroError> {
    let s = interplanetary_spiral(from, a_from_m, to, a_to_m)?;
    let parent = from.parent().unwrap_or(CentralBody::Sun);
    Ok(vec![
        SpiralLeg {
            central: from,
            radius_m: a_from_m,
            delta_v_m_s: s.escape_m_s,
        },
        SpiralLeg {
            central: parent,
            radius_m: from.orbit_radius_m().unwrap_or(a_from_m),
            delta_v_m_s: s.cruise_m_s,
        },
        SpiralLeg {
            central: to,
            radius_m: a_to_m,
            delta_v_m_s: s.capture_m_s,
        },
    ])
}
