//! 力モデルの説明文（解析の結果が「どの力で伝播したか」を伝える一文。**力の組を文にするのはここだけ**）。

use super::{ForceConfig, GravityModel};

/// 抗力・太陽輻射圧の英語名（使っている力の句と、外した力の句 [`super::LeftOutForce::describe`] が同じ名前を使う）。
pub(super) const DRAG_NAME: &str = "atmospheric drag";
pub(super) const SRP_NAME: &str = "solar radiation pressure";

impl ForceConfig {
    /// 使っている力を並べた英語の句（例: `J2 gravity, third bodies Sun and Moon`）。使わない項（抗力・太陽輻射圧・潮汐・相対論）は
    /// 入っているときだけ足す。
    pub fn describe(&self) -> String {
        let mut parts = vec![match self.gravity {
            GravityModel::PointMass => "point-mass gravity".to_owned(),
            GravityModel::J2 => "J2 gravity".to_owned(),
            GravityModel::Harmonics { degree, order } => {
                format!("spherical-harmonic gravity (degree {degree}, order {order})")
            }
        }];
        if !self.third_bodies.is_empty() {
            let names: Vec<String> = self.third_bodies.iter().map(|b| format!("{b:?}")).collect();
            parts.push(format!("third bodies {}", names.join(" and ")));
        }
        for (on, name) in [
            (self.drag.is_some(), DRAG_NAME),
            (self.srp.is_some(), SRP_NAME),
            (self.solid_tide, "solid Earth tides"),
            (self.relativity, "relativity"),
        ] {
            if on {
                parts.push(name.to_owned());
            }
        }
        parts.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ephem::CentralBody;

    /// 要素の軌道の既定の力は J2 の重力と太陽・月（抗力・太陽輻射圧は入らない）。
    #[test]
    fn the_element_orbit_defaults_read_as_j2_with_the_sun_and_the_moon() {
        let f = ForceConfig::element_orbit_defaults(CentralBody::Earth, 2).expect("forces");
        assert_eq!(f.describe(), "J2 gravity, third bodies Sun and Moon");
    }
}
