//! 形態とモードで有効な、部品の関節の則の決め方（`Design::joint_in`）。

use super::joint::Joint;
use super::part::Part;
use crate::Design;
use std::borrow::Cow;

/// 有効な則がどこに書かれているか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointSource<'a> {
    Part,
    Mode(&'a str),
    Configuration(&'a str),
}

impl Design {
    /// 形態 `configuration` とモード `mode` で有効な、部品の関節と、その則の書かれた場所。優先順位は形態、モード、部品の順
    /// （形態は収納や展開などの機械的な状態なので、モードの則より強い）。無い ID と、その部品を書いていない形態・モードは飛ばす。
    /// 関節の無い部品は上書きがあっても `None`。**どの則が有効かを決めるのはここだけ**（xtask の `single_home` が確かめる）。
    pub fn joint_in<'a>(
        &'a self,
        part: &'a Part,
        configuration: Option<&str>,
        mode: Option<&str>,
    ) -> Option<(Cow<'a, Joint>, JointSource<'a>)> {
        let joint = part.joint.as_ref()?;
        let id = part.id.as_str();
        let by_configuration = configuration
            .and_then(|c| self.configurations.get(c))
            .and_then(|c| Some((c.joint.get(id)?, JointSource::Configuration(c.id.as_str()))));
        let by_mode = || {
            let m = self.modes.get(mode?)?;
            Some((m.joint.get(id)?, JointSource::Mode(m.id.as_str())))
        };
        Some(match by_configuration.or_else(by_mode) {
            Some((over, source)) => (Cow::Owned(joint.with_override(over)), source),
            None => (Cow::Borrowed(joint), JointSource::Part),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{Configuration, JointLaw, JointOverride, Mode};
    use crate::id::Id;
    use crate::value::{Quantity, RangeValue, Vector3};

    fn over(deg: f64) -> JointOverride {
        JointOverride {
            law: JointLaw::Fixed,
            track: None,
            angle: Some(Quantity::new(deg, "deg")),
        }
    }

    /// 優先順位は形態、モード、部品。置き換わるのは則だけで、軸と範囲は部品のまま。
    #[test]
    fn a_configuration_wins_over_a_mode_and_a_mode_over_the_part() {
        let mut d = Design::default();
        let mut part = Part::new("P");
        let mut joint = Joint::new(Vector3::unitless(0.0, 1.0, 0.0), JointLaw::SunTracking);
        joint.track = Some(Vector3::unitless(1.0, 0.0, 0.0));
        joint.range = Some(RangeValue {
            min: -90.0,
            max: 90.0,
            unit: "deg".into(),
        });
        part.joint = Some(joint.clone());
        let mut c = Configuration {
            id: Id::new("STOWED"),
            ..Configuration::default()
        };
        c.joint.insert(Id::new("P"), over(0.0));
        d.configurations.insert(Id::new("STOWED"), c);
        let mut m = Mode {
            id: Id::new("SAFE"),
            ..Mode::default()
        };
        m.joint.insert(Id::new("P"), over(30.0));
        d.modes.insert(Id::new("SAFE"), m);
        d.modes.insert(Id::new("NOMINAL"), Mode::default());

        let at = |c, m| {
            let (j, source) = d.joint_in(&part, c, m).unwrap();
            assert_eq!((&j.axis, &j.range), (&joint.axis, &joint.range));
            (j.angle.as_ref().map(|a| a.value), j.track.is_some(), source)
        };
        assert_eq!(at(None, None), (None, true, JointSource::Part));
        assert_eq!(at(None, Some("NOMINAL")), (None, true, JointSource::Part));
        assert_eq!(
            at(Some("NOPE"), Some("NOPE")),
            (None, true, JointSource::Part)
        );
        assert_eq!(
            at(None, Some("SAFE")),
            (Some(30.0), false, JointSource::Mode("SAFE"))
        );
        let stowed = (Some(0.0), false, JointSource::Configuration("STOWED"));
        assert_eq!(at(Some("STOWED"), None), stowed);
        assert_eq!(at(Some("STOWED"), Some("SAFE")), stowed);
        // 関節の無い部品は、上書きがあっても関節を持たない
        assert!(d.joint_in(&Part::new("P"), Some("STOWED"), None).is_none());
    }
}
