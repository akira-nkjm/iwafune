//! 電源の解析が「どの条件で」計算したか（日付と β）を結果に載せる。時系列の元期の日付と、その日の β。
//! ケースを選ばない実行は軌道の元期の日付と軌道の β、ケースが β を指定していればその β
//! （どちらも時系列の仕様 [`TimelineSpec`] から読む。**条件の読み取りはここだけ**）。

use crate::spec::{Check, Verdict, quantity_text};
use sat_astro::orbit::beta_angle_rad;
use sat_astro::time::Epoch;
use sat_astro::timeline::TimelineSpec;
use sat_units::typed::{Angle, Qty};
use serde::{Deserialize, Serialize};

/// 時系列の解析を回した条件。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RunCondition {
    /// 時系列の始めの日付（軌道の元期）
    pub epoch: Epoch,
    /// その日の β（ケプラー要素の軌道だけ。それ以外の軌道で β の指定も無ければ None）
    pub beta: Option<Qty<Angle>>,
    /// β をケースなどの指定で置き換えたか（false なら軌道そのままの β）
    pub beta_imposed: bool,
}

impl RunCondition {
    /// 時系列の仕様から読む。
    pub fn of(timeline: &TimelineSpec) -> Self {
        let sampling = &timeline.sampling;
        let epoch = sampling.orbit.epoch();
        let beta = sampling.beta.or_else(|| {
            let spec = sampling.orbit.elements()?;
            beta_angle_rad(spec, epoch).ok().map(Qty::from_raw)
        });
        Self {
            epoch,
            beta,
            beta_imposed: sampling.beta.is_some(),
        }
    }

    /// 結果の `checks` に載せる情報（`key = "condition"`）。
    pub fn check(&self) -> Check {
        let beta = self.beta.map_or_else(String::new, |b| {
            let origin = if self.beta_imposed {
                "set by the case"
            } else {
                "of the orbit on that date"
            };
            format!(", β = {} ({origin})", quantity_text::<Angle>(b.value()))
        });
        Check::new(
            "condition",
            "Condition",
            Verdict::Ok,
            format!(
                "Computed for the orbit epoch {}{beta}. The season (other dates, other β) is not scanned by this analysis",
                self.epoch.to_iso()
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::orbit_generation::{OrbitGeneration, OrbitGenerationInput};
    use crate::power::testkit::{leo, leo_timeline, sun_pointing_z};
    use crate::spec::Analysis;
    use sat_units::typed::Fraction;

    /// ケースの β が無ければ、軌道の元期の日付と軌道の β（`beta_angle_rad`）。ケースの β があればその β。
    #[test]
    fn condition_is_the_epoch_and_the_orbit_beta_unless_the_case_sets_one() {
        let mut t = leo_timeline(sun_pointing_z(), 1.0, 30.0);
        let c = RunCondition::of(&t);
        assert_eq!(c.epoch, leo().epoch);
        assert!(!c.beta_imposed);
        let hand = beta_angle_rad(&leo(), leo().epoch).unwrap();
        assert_eq!(c.beta.unwrap().value(), hand);
        // testkit のコメントどおり β ≈ −11°
        assert!(
            (hand.to_degrees() + 11.0).abs() < 1.0,
            "{}",
            hand.to_degrees()
        );
        assert!(c.check().message.contains("2027-04-01"));
        assert!(c.check().message.contains("of the orbit on that date"));

        t.sampling.beta = Some(Qty::from_raw(0.3));
        let imposed = RunCondition::of(&t);
        assert!(imposed.beta_imposed);
        assert_eq!(imposed.beta.unwrap().value(), 0.3);
        assert!(imposed.check().message.contains("set by the case"));
    }

    /// 解析の出力に条件が載り、注意 `condition` が付く（ケースの β があればその β）。
    #[test]
    fn the_condition_is_in_the_output_and_the_checks() {
        use crate::power::solar::{SolarArray, SolarPanel};
        use sat_astro::math::Vec3;
        let array = SolarArray {
            albedo: None,
            panels: vec![SolarPanel {
                id: "SAP".into(),
                area: Qty::from_raw(1.0),
                cell_efficiency: Fraction::new(0.3),
                packing_factor: None,
                eol_factor: None,
                normal: Vec3::Z,
            }],
            solar_flux: None,
            conversion_efficiency: None,
            shadowing: None,
            joints: Vec::new(),
        };
        let mut timeline = leo_timeline(sun_pointing_z(), 1.0, 30.0);
        timeline.sampling.beta = Some(Qty::from_raw(0.3));
        let out = OrbitGeneration::run(&OrbitGenerationInput {
            joint_limits: Vec::new(),
            timeline,
            array,
            life: None,
        })
        .unwrap();
        assert_eq!(out.condition.epoch, leo().epoch);
        assert_eq!(out.condition.beta.unwrap().value(), 0.3);
        let note = out.checks.iter().find(|c| c.key == "condition").unwrap();
        assert!(note.message.contains("set by the case"));
    }
}
