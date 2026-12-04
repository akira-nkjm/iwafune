//! 軌道ビューアの回転座標系（2 天体が共に回る座標系）: どの 2 天体の組を見せるかの規則と、慣性系で取ったサンプルの写し方。
//! 写す変換は `sat_astro::orbit::cr3bp::inertial_to_rotating_m`（ラグランジュ点の軌道と同じ脈動座標系の基底）で、
//! ここに座標変換の実装は無い（**どの時刻の副天体の状態で写すか**だけを決める）。伝播は呼び直さない（取り済みのサンプルを写す）。
//!
//! # 回転座標系の定義
//! 組 `(primary, secondary)`（`secondary` の親が `primary`）に対し、x 軸は主天体から副天体へ、z 軸は副天体の主天体まわりの
//! 公転の角運動量、y 軸は z × x。**原点は軌道の中心天体**（`secondary` か `primary` のどちらか）で、位置は m のまま
//! （正規化しない）。軸の向きは時刻ごとの副天体の暦の状態で決まる。
//!
//! # 見せる組の規則（[`rotating_pairs`]）
//! - 中心天体に親がある（地球 → 太陽、月 → 地球、惑星 → 太陽）区間: `(親, 中心天体)`。原点は中心天体（副天体）。
//! - 中心天体が地球で、軌道が地心距離 [`EARTH_MOON_REACH_FRACTION`] × 月の軌道の半径より遠くへ届く区間: さらに `(地球, 月)`。原点は地球（主天体）。
//! - 中心天体が太陽（日心の巡航）の区間: 出さない（出発・到着の天体の組は区間ごとに変わり、1 つの回転座標系にならないため）。

use super::body_path;
use crate::spec::AnalysisError;
use sat_astro::constants::A_MOON;
use sat_astro::ephem::CentralBody;
use sat_astro::math::Vec3;
use sat_astro::orbit::cr3bp::inertial_to_rotating_m;
use sat_astro::time::Epoch;

/// 地球と月の回転座標系を出す、地心距離の下限（月の軌道の半径に対する比）。静止軌道（約 0.11）より遠く、月の近くを通る軌道に届く値。
pub const EARTH_MOON_REACH_FRACTION: f64 = 0.5;

/// 回転座標系を決める 2 天体（`secondary` の親が `primary`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RotatingPair {
    pub primary: CentralBody,
    pub secondary: CentralBody,
}

/// 中心天体 `central` のまわりの軌道（地心距離などの最大が `max_radius_m`）に見せる回転座標系の組（規則はモジュールの説明）。
pub fn rotating_pairs(central: CentralBody, max_radius_m: f64) -> Vec<RotatingPair> {
    let mut out = Vec::new();
    if let Some(parent) = central.parent() {
        out.push(RotatingPair {
            primary: parent,
            secondary: central,
        });
    }
    if central == CentralBody::Earth && max_radius_m >= EARTH_MOON_REACH_FRACTION * A_MOON {
        out.push(RotatingPair {
            primary: CentralBody::Earth,
            secondary: CentralBody::Moon,
        });
    }
    out
}

/// 慣性系（ECI の向き）の位置の列 `r_m`（原点にする天体からの位置 [m]、時刻は `origin` からの秒 `t_s`）を回転座標系に写す。
/// 各時刻の軸は、その時刻の副天体の主天体まわりの暦の状態から決める。
pub fn to_rotating(
    pair: RotatingPair,
    origin: Epoch,
    t_s: &[f64],
    r_m: &[Vec3],
) -> Result<Vec<Vec3>, AnalysisError> {
    t_s.iter()
        .zip(r_m)
        .map(|(&t, &r)| {
            let state = pair
                .secondary
                .state_about_parent(origin.plus_seconds(t))
                .ok_or_else(|| undefined(pair))?;
            inertial_to_rotating_m(&state, r).ok_or_else(|| undefined(pair))
        })
        .collect()
}

fn undefined(pair: RotatingPair) -> AnalysisError {
    AnalysisError::InvalidInput(format!(
        "The rotating frame of {:?} and {:?} is undefined (the two bodies coincide or move in a straight line)",
        pair.primary, pair.secondary
    ))
}

/// 天体 `body` の、中心天体 `central`（回転座標系の原点）から見た位置の列を回転座標系で（[`body_path`] を写したもの）。
pub fn rotating_body_path(
    pair: RotatingPair,
    central: CentralBody,
    body: CentralBody,
    origin: Epoch,
    span: (f64, f64),
    points: usize,
) -> Result<(Vec<f64>, Vec<Vec3>), AnalysisError> {
    let (t_s, r_m) = body_path(central, body, origin, span, points)?;
    let r = to_rotating(pair, origin, &t_s, &r_m)?;
    Ok((t_s, r))
}

#[cfg(test)]
mod tests;
