//! 1 点での天体の方向（機体座標系）と、視線とのなす角（`aocs.sensor_fov` の幾何）。

use super::SensorFovTarget;
use crate::joint::JointTargets;
use crate::spec::is_sunlit;
use sat_astro::ephem::CentralBody;
use sat_astro::math::Vec3;
use sat_astro::shadow::occulted_by;
use sat_astro::timeline::TimelineSample;

/// 中心天体のほかの明るい天体 1 つの、1 点での見え方。
#[derive(Debug, Clone, Copy)]
pub(super) struct Bright {
    pub target: SensorFovTarget,
    /// 衛星から天体の中心への方向（機体座標系）
    pub dir_body: Vec3,
    /// 見込み半角 [rad]。点として扱う天体（天然衛星）は 0
    pub radius_rad: f64,
    /// 中心天体の陰に入っていないか（陰なら侵入を数えない）
    pub visible: bool,
}

/// 1 点での天体の方向（機体座標系）。
pub(super) struct Geometry {
    pub sun_body: Vec3,
    /// 関節が向く相手
    pub targets: JointTargets,
    pub sun_visible: bool,
    pub nadir_body: Vec3,
    /// 中心天体の見込み半角 [rad]
    pub central_radius_rad: f64,
    /// 中心天体の親と天然衛星（[`SensorFovTarget::for_orbit`] の太陽・縁以外）
    pub bright: Vec<Bright>,
}

impl Geometry {
    /// `central` は軌道の中心天体。位置はどれも中心天体から（`TimelineSample.r_eci` と同じ）。
    pub fn at(central: CentralBody, s: &TimelineSample) -> Self {
        let radius = central.radius_m();
        let central_radius_rad = (radius / s.r_eci.norm().max(radius)).asin();
        let parent = central.parent().filter(|p| *p != CentralBody::Sun);
        let discs = parent.into_iter().map(|b| (b, true));
        let points = central.natural_satellites().into_iter().map(|b| (b, false));
        let bright = discs
            .chain(points)
            .filter_map(|(body, disc)| {
                let target = SensorFovTarget::of_body(body)?;
                let r_body = body.position_eci_m(s.epoch) - central.position_eci_m(s.epoch);
                let to_body_eci = r_body - s.r_eci;
                let radius_rad = if disc {
                    let r = body.radius_m();
                    (r / to_body_eci.norm().max(r)).asin()
                } else {
                    0.0
                };
                Some(Bright {
                    target,
                    dir_body: s.to_body(to_body_eci),
                    radius_rad,
                    // 中心天体の陰にある天体は侵入としない（`sat_astro::shadow::occulted_by`）
                    visible: !occulted_by(Vec3::ZERO, radius, s.r_eci, r_body),
                })
            })
            .collect();
        Self {
            sun_body: s.sun_dir_body(),
            targets: s.into(),
            sun_visible: is_sunlit(s),
            nadir_body: s.nadir_body(),
            central_radius_rad,
            bright,
        }
    }

    /// 視線 `b` と天体のなす角 [rad]（円盤の天体は縁まで）と、侵入を数えてよいか。
    /// この点に無い天体は、角が無限大で数えない。
    pub fn angle(&self, target: SensorFovTarget, b: Vec3) -> (f64, bool) {
        match target {
            SensorFovTarget::Sun => (b.angle_to(self.sun_body), self.sun_visible),
            SensorFovTarget::EarthLimb => {
                (b.angle_to(self.nadir_body) - self.central_radius_rad, true)
            }
            other => self
                .bright
                .iter()
                .find(|x| x.target == other)
                .map_or((f64::INFINITY, false), |x| {
                    (b.angle_to(x.dir_body) - x.radius_rad, x.visible)
                }),
        }
    }
}
