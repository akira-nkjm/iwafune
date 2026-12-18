//! 地上局から、地球以外の天体を回る衛星までの距離の範囲（見える間だけ）。
//! 見える条件は [`super::find_passes`] と同じ水準（仰角が最低仰角以上で、局から衛星への線分が中心天体の球に当たらない。`Track::level`）。
//! 地心までの距離（[`super::earth_range`]）と違い、局の位置（自転する地球上）から測る。

use super::Track;
use crate::AstroError;
use crate::earth::eci_to_ecef;
use crate::orbit::Trajectory;
use crate::time::Epoch;

/// 局から見える間の、局から衛星までの距離の最小・最大と、その時刻（サンプルの刻みで見つけた値）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StationRange {
    /// 最小の距離 [m]
    pub min_m: f64,
    /// 最小の距離になった時刻
    pub min_epoch: Epoch,
    /// 最大の距離 [m]
    pub max_m: f64,
    /// 最大の距離になった時刻
    pub max_epoch: Epoch,
    /// 見えていたサンプルの数
    pub visible_samples: usize,
}

/// `start` から `span_s` 秒の間 `step_s` 秒刻みで、局から見える（水準 `Track::level` が最低仰角以上の）サンプルの
/// 局から衛星までの距離の最小・最大を求める。期間中に一度も見えなければ `None`。
/// 刻みの間の極値は拾わないので、刻みは中心天体を回る軌道の周期より十分細かくする（地心の距離と同じ扱い）。
/// 同値は最初のサンプル。
pub fn station_range(
    station: &super::GroundStation,
    orbit: &Trajectory,
    start: Epoch,
    span_s: f64,
    step_s: f64,
) -> Result<Option<StationRange>, AstroError> {
    let track = Track::new(station, orbit, start, span_s, step_s)?;
    let mut found: Option<StationRange> = None;
    // 集計は指定した刻みの標本だけ（補間のために足した弧の連鎖の境の標本は数えない）
    for &t in &track.grid {
        if track.level(t) < track.min_el {
            continue;
        }
        let epoch = start.plus_seconds(t);
        let d = track
            .topo
            .look(eci_to_ecef(track.position(t), epoch))
            .range_m;
        found = Some(match found {
            None => StationRange {
                min_m: d,
                min_epoch: epoch,
                max_m: d,
                max_epoch: epoch,
                visible_samples: 1,
            },
            Some(mut r) => {
                if d < r.min_m {
                    (r.min_m, r.min_epoch) = (d, epoch);
                }
                if d > r.max_m {
                    (r.max_m, r.max_epoch) = (d, epoch);
                }
                r.visible_samples += 1;
                r
            }
        });
    }
    Ok(found)
}
