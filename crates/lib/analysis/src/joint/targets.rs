//! 関節が向く相手（太陽と地上局）の、ある時刻の方向。

use super::SolarJointLaw;
use sat_astro::ephem::CentralBody;
use sat_astro::ground::station_in_view;
use sat_astro::math::{Quat, Vec3};
use sat_astro::time::Epoch;
use sat_astro::timeline::TimelineSample;

/// ある時刻に関節が向けられる相手。太陽方向だけを与えたもの（[`From<Vec3>`]）では、地上局は見えない。
#[derive(Debug, Clone, Copy)]
pub struct JointTargets {
    /// 太陽方向（機体座標）
    sun: Vec3,
    orbit: Option<OrbitPoint>,
}

/// 地上局の方向を求めるための、軌道の上の位置と機体の向き。
#[derive(Debug, Clone, Copy)]
struct OrbitPoint {
    central: CentralBody,
    epoch: Epoch,
    r_eci: Vec3,
    q_body_to_eci: Quat,
}

/// 則が向く相手の方向（機体座標）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Aim {
    pub(crate) direction: Vec3,
    /// 地上局なら、則の局の並びの番号
    pub(crate) station: Option<usize>,
}

impl From<Vec3> for JointTargets {
    fn from(sun: Vec3) -> Self {
        Self { sun, orbit: None }
    }
}

impl From<&TimelineSample> for JointTargets {
    fn from(s: &TimelineSample) -> Self {
        Self {
            sun: s.sun_dir_body(),
            orbit: Some(OrbitPoint {
                central: s.central,
                epoch: s.epoch,
                r_eci: s.r_eci,
                q_body_to_eci: s.q_body_to_eci,
            }),
        }
    }
}

impl JointTargets {
    /// 則 `law` が向く相手。一定の角度の則と、どの地上局も見えないときは `None`。**則ごとに相手を選ぶのはここだけ。**
    pub(crate) fn aim(&self, law: &SolarJointLaw) -> Option<Aim> {
        match law {
            SolarJointLaw::Fixed { .. } => None,
            SolarJointLaw::SunTracking { .. } => Some(Aim {
                direction: self.sun,
                station: None,
            }),
            SolarJointLaw::StationTracking { stations, .. } => {
                let at = self.orbit?;
                let seen = station_in_view(stations, at.central, at.epoch, at.r_eci)?;
                Some(Aim {
                    direction: at.q_body_to_eci.rotate_inverse(seen.direction_eci),
                    station: Some(seen.station),
                })
            }
        }
    }
}
