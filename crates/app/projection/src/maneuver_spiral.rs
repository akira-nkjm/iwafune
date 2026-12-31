//! 日付なしの天体間の低推力（渦巻きの見積もり）の診断: 両端の天体が、同じ親を回る別々の天体（惑星どうし）でなければ誤り
//! （地球 ⇄ 月のような親子は渦巻きの式の対象外）。出発の天体は前のマヌーバが替えた中心天体で、暦（親子の関係）を持つ
//! sat-astro の側でないと決まらないので、model の検査（`maneuver.body_method`）でなくここで見る。
//! 日付つきの低推力は model の `maneuver.transfer_method`。

use crate::orbit_central::{central_body, design_orbit_central};
use fune_model::design::{EntityKey, Maneuver, ManeuverMethod};
use fune_model::{Design, Diagnostic, Target};
use sat_astro::ephem::CentralBody;
use sat_astro::transfer::sibling_parent;

/// 日付なしで目標の天体を書いた低推力のマヌーバごとの診断。出発の天体は、解析と同じ実行の順
/// （`Design::ordered_maneuvers`）を 1 回たどって、目標の天体を書いたマヌーバごとに替える。
/// 出発の天体が分からないマヌーバ（設計の軌道の表が無い）は検査しない。
pub fn check(design: &Design) -> Vec<Diagnostic> {
    let mut central = design_orbit_central(design);
    let mut out = Vec::new();
    for m in design.ordered_maneuvers() {
        if m.method == ManeuverMethod::LowThrust
            && m.transfer.is_none()
            && let Some(from) = central
            && let Some(d) = problem(design, m, from)
        {
            out.push(d);
        }
        if let Some(b) = m.target.body {
            central = Some(central_body(b));
        }
    }
    out
}

fn problem(design: &Design, m: &Maneuver, from: CentralBody) -> Option<Diagnostic> {
    let to = central_body(m.target.body?);
    // 目標が今の中心天体と同じなら天体間の遷移でない（解析は同じ天体のまわりの遷移として扱う）
    if from == to || sibling_parent(from, to).is_some() {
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

    /// 地球から出発する低推力: 火星（兄弟）は通り、月（子）・太陽は誤り。今と同じ天体（地球）は天体間の遷移でないので見ない。
    /// ほかの方式も見ない。
    #[test]
    fn low_thrust_needs_sibling_bodies() {
        assert!(codes(&design(CentralBodyKind::Mars, ManeuverMethod::LowThrust)).is_empty());
        assert!(codes(&design(CentralBodyKind::Earth, ManeuverMethod::LowThrust)).is_empty());
        for body in [CentralBodyKind::Moon, CentralBodyKind::Sun] {
            assert_eq!(
                codes(&design(body, ManeuverMethod::LowThrust)),
                ["maneuver.body_method"],
                "{body:?}"
            );
        }
        assert!(codes(&design(CentralBodyKind::Moon, ManeuverMethod::Impulsive)).is_empty());
    }

    /// 出発の天体は解析と同じ実行の順で決める: `after` でつながらない月への遷移が先に実行されれば、
    /// そのあとの火星への低推力は月 → 火星（親子でも兄弟でもない）で誤り。順が逆（火星が先）なら通る。
    #[test]
    fn departure_body_follows_the_execution_order() {
        let mut d = design(CentralBodyKind::Moon, ManeuverMethod::Impulsive);
        let mut mars = d.maneuvers["M"].clone();
        mars.id = "N".into();
        mars.method = ManeuverMethod::LowThrust;
        mars.target.body = Some(CentralBodyKind::Mars);
        d.maneuvers.insert("N".into(), mars);
        // ID の順（M の次に N）: 月のあとの火星
        assert_eq!(codes(&d), ["maneuver.body_method"]);
        // 火星の低推力を先の ID にすれば、地球からの火星で通る
        let (m, n) = (
            d.maneuvers.remove("M").unwrap(),
            d.maneuvers.remove("N").unwrap(),
        );
        for (id, mut x) in [("B", m), ("A", n)] {
            x.id = id.into();
            d.maneuvers.insert(id.into(), x);
        }
        assert!(codes(&d).is_empty());
    }
}
