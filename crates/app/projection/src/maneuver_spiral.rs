//! 日付なしの天体間の低推力（渦巻きの見積もり）の診断: 両端の天体が、同じ親を回る別々の天体（惑星どうし）でなければ誤り
//! （地球 ⇄ 月のような親子は渦巻きの式の対象外）。出発の天体は前のマヌーバが替えた中心天体で、暦（親子の関係）を持つ
//! sat-astro の側でないと決まらないので、model の検査（`maneuver.body_method`）でなくここで見る。
//! 日付つきの低推力は model の `maneuver.transfer_method`。

use crate::maneuver_dates::central_before;
use crate::orbit_central::central_body;
use fune_model::design::{EntityKey, Maneuver, ManeuverMethod};
use fune_model::{Design, Diagnostic, Target};

/// 日付なしで目標の天体を書いた低推力のマヌーバごとの診断。
pub fn check(design: &Design) -> Vec<Diagnostic> {
    design
        .maneuvers
        .values()
        .filter(|m| m.method == ManeuverMethod::LowThrust && m.transfer.is_none())
        .filter_map(|m| problem(design, m))
        .collect()
}

fn problem(design: &Design, m: &Maneuver) -> Option<Diagnostic> {
    let to = central_body(m.target.body?);
    let from = central_before(design, m);
    let siblings = from != to && from.parent().is_some() && from.parent() == to.parent();
    if siblings {
        return None;
    }
    let id = m.id.as_str();
    let entity = EntityKey::Maneuver(id.to_owned());
    Some(
        Diagnostic::error(
            "maneuver.body_method",
            format!(
                "A low-thrust transfer between bodies needs two different bodies orbiting the same parent (planet to planet); {from:?} to {to:?} is not supported (use impulsive or finite_burn)"
            ),
        )
        .with_target(Target::maneuver(id, Some("method")))
        .at(design.source_map.locate(&entity, &["method"])),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use fune_model::design::{
        CentralBodyKind, ManeuverCategory, ManeuverConstraints, ManeuverTarget,
    };

    fn design(body: CentralBodyKind, method: ManeuverMethod) -> Design {
        let mut d = Design::default();
        d.maneuvers.insert(
            "M".into(),
            Maneuver {
                id: "M".into(),
                label: None,
                category: ManeuverCategory::Insertion,
                method,
                thruster: None,
                after: None,
                via_altitude: None,
                delta_v: None,
                target: ManeuverTarget {
                    body: Some(body),
                    ..ManeuverTarget::default()
                },
                constraints: ManeuverConstraints::default(),
                transfer: None,
            },
        );
        d
    }

    fn codes(d: &Design) -> Vec<String> {
        check(d).into_iter().map(|x| x.code).collect()
    }

    /// 地球から出発する低推力: 火星（兄弟）は通り、月（子）・地球（同じ天体）・太陽は誤り。ほかの方式は見ない。
    #[test]
    fn low_thrust_needs_sibling_bodies() {
        assert!(codes(&design(CentralBodyKind::Mars, ManeuverMethod::LowThrust)).is_empty());
        for body in [
            CentralBodyKind::Moon,
            CentralBodyKind::Earth,
            CentralBodyKind::Sun,
        ] {
            assert_eq!(
                codes(&design(body, ManeuverMethod::LowThrust)),
                ["maneuver.body_method"],
                "{body:?}"
            );
        }
        assert!(codes(&design(CentralBodyKind::Moon, ManeuverMethod::Impulsive)).is_empty());
    }
}
