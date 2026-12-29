//! 軌道ビューアの回転座標系: 取り済みのサンプル（区間の位置・印・天体の位置）を、2 天体が共に回る座標系に写して返す。
//! 写す変換は `sat_astro::orbit::cr3bp::inertial_to_rotating_m`、どの組を見せるかの規則と時刻ごとの写し方は
//! `sat_analysis::orbit::view`（`rotating_pairs`・`to_rotating`・`rotating_body_path`）が持つ。ここは DTO にするだけ
//! （区間の位置は伝播し直さず、サンプルの時刻のまま写す）。

use super::bodies::Span;
use super::{Built, Sampled, body_name, metres};
use crate::dto::{
    OrbitViewBodyPath, OrbitViewCompanionPath, OrbitViewEvent, OrbitViewName,
    OrbitViewRotatingBody, OrbitViewRotatingFrame, OrbitViewRotatingMark, OrbitViewRotatingPhase,
    OrbitViewRotatingRole,
};
use crate::units::quantity_auto;
use fune_model::design::CentralBodyKind;
use fune_projection::context::central_body;
use sat_analysis::orbit::view::{
    RotatingPair, body_path_points, body_position_points, rotating_body_path, rotating_pairs,
    to_rotating,
};
use sat_astro::ephem::CentralBody;
use sat_astro::math::Vec3;
use sat_astro::time::Epoch;
use sat_units::typed::{Length, NamedKind};

/// 同じ組・同じ原点で見せる区間のまとまり。
struct Group {
    pair: RotatingPair,
    origin: CentralBody,
    legs: Vec<usize>,
}

/// 見せる意味のある回転座標系（最初に現れた順）。ミッションの時計の原点が無い（軌道を作れた区間が無い）ときは空。
pub(super) fn rotating_frames(
    built: &[Built],
    epoch: Option<Epoch>,
    events: &[OrbitViewEvent],
) -> Vec<OrbitViewRotatingFrame> {
    let Some(origin) = epoch else {
        return Vec::new();
    };
    groups(built)
        .iter()
        .filter_map(|g| frame(built, g, origin, events))
        .collect()
}

/// 軌道を作れた区間を、規則（`rotating_pairs`）が出す組ごとにまとめる。
fn groups(built: &[Built]) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    for (i, s) in built
        .iter()
        .enumerate()
        .filter_map(|(i, b)| Some((i, b.sampled.as_ref()?)))
    {
        let central = s.orbit.central();
        let reach = s.view.path.r_m.iter().fold(0.0_f64, |m, p| m.max(p.norm()));
        for pair in rotating_pairs(central, reach) {
            match out
                .iter_mut()
                .find(|g| g.pair == pair && g.origin == central)
            {
                Some(g) => g.legs.push(i),
                None => out.push(Group {
                    pair,
                    origin: central,
                    legs: vec![i],
                }),
            }
        }
    }
    out
}

/// 回転座標系 1 つ。軸が決まらない時刻があれば（暦の 2 天体が重なる・直線運動）出さない。
fn frame(
    built: &[Built],
    g: &Group,
    origin: Epoch,
    events: &[OrbitViewEvent],
) -> Option<OrbitViewRotatingFrame> {
    let phases = g
        .legs
        .iter()
        .map(|&i| {
            let s = built[i].sampled.as_ref()?;
            let p = &s.view.path;
            let r = to_rotating(g.pair, s.start, &p.t_s, &p.r_m).ok()?;
            Some(OrbitViewRotatingPhase {
                phase: i as u32,
                position_m: r.into_iter().map(metres).collect(),
                one_period_only: p.repeats,
                companions: companion_paths(g, s)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let span = Span::of(built, &g.legs, origin);
    Some(OrbitViewRotatingFrame {
        primary: g.pair.primary,
        secondary: g.pair.secondary,
        origin: g.origin,
        name: frame_name(g.pair),
        phases,
        marks: marks(g, origin, events)?,
        bodies: bodies(g, &span)?,
    })
}

/// 表示名「主天体–副天体 回転座標系」（天体名と「回転座標系」の語は語彙から）。
fn frame_name(pair: RotatingPair) -> OrbitViewName {
    let (p, s) = (body_name(pair.primary), body_name(pair.secondary));
    let word = fune_model::builtin::rotating_frame_label();
    OrbitViewName {
        label: format!("{}–{} {}", p.label, s.label, word.label),
        label_en: Some(format!(
            "{}–{} {}",
            p.label_en.unwrap_or(p.label),
            s.label_en.unwrap_or(s.label),
            word.label_en.unwrap_or(word.label)
        )),
    }
}

/// この座標系の区間にある印の位置（印の位置は区間の中心天体からの ECI の向き。印の日の副天体の状態で写す）。
fn marks(
    g: &Group,
    origin: Epoch,
    events: &[OrbitViewEvent],
) -> Option<Vec<OrbitViewRotatingMark>> {
    events
        .iter()
        .enumerate()
        .filter(|(_, e)| e.phase.is_some_and(|p| g.legs.contains(&(p as usize))))
        .filter_map(|(i, e)| Some((i, e, e.position_m?)))
        .map(|(i, e, [x, y, z])| {
            let r = to_rotating(g.pair, origin, &[e.t_s], &[Vec3::new(x, y, z)]).ok()?;
            Some(OrbitViewRotatingMark {
                event: i as u32,
                position_m: metres(*r.first()?),
            })
        })
        .collect()
}

/// 組のうち原点でないほうの天体。
fn partner(g: &Group) -> CentralBody {
    if g.origin == g.pair.secondary {
        g.pair.primary
    } else {
        g.pair.secondary
    }
}

/// 原点のまわりを回る天体（組のもう一方を除く）。
fn companions(g: &Group) -> impl Iterator<Item = CentralBody> {
    let (origin, partner) = (g.origin, partner(g));
    CentralBodyKind::ALL
        .iter()
        .map(|k| central_body(*k))
        .filter(move |b| b.parent() == Some(origin) && *b != partner)
}

/// 区間のサンプルした期間での、原点のまわりを回る天体の位置（時刻は区間の始めから）。
fn companion_paths(g: &Group, s: &Sampled) -> Option<Vec<OrbitViewCompanionPath>> {
    let span_s = s.view.path.span_s;
    companions(g)
        .map(|body| {
            let points = body_position_points(span_s, body.orbital_period_s());
            let (t_s, r_m) =
                rotating_body_path(g.pair, g.origin, body, s.start, (0.0, span_s), points).ok()?;
            Some(OrbitViewCompanionPath {
                body,
                t_s,
                position_m: r_m.into_iter().map(metres).collect(),
            })
        })
        .collect()
}

/// 描く天体: 原点、組のもう一方、原点のまわりを回る天体（組のもう一方を除く）。位置の列は区間の期間の全体。
fn bodies(g: &Group, span: &Span) -> Option<Vec<OrbitViewRotatingBody>> {
    let partner = partner(g);
    let mut wanted = vec![
        (g.origin, OrbitViewRotatingRole::Origin),
        (partner, OrbitViewRotatingRole::Partner),
    ];
    wanted.extend(companions(g).map(|b| (b, OrbitViewRotatingRole::Companion)));
    wanted
        .into_iter()
        .map(|(body, role)| {
            let path = match role {
                OrbitViewRotatingRole::Origin => None,
                OrbitViewRotatingRole::Companion => Some(ring_positions(g, body, span)?),
                OrbitViewRotatingRole::Partner => Some(body_positions(g, body, span)?),
            };
            Some(OrbitViewRotatingBody {
                body,
                name: body_name(body),
                role,
                radius: quantity_auto(body.radius_m(), Length::name()),
                path,
            })
        })
        .collect()
}

/// 天体の原点からの位置の列（ミッションの時計、回転座標系の軸）。点の数は公転 1 周あたりの点（周期が分かるとき。
/// 原点のまわりを回る天体はその公転周期）で、下限・上限は `body_path_points`。期間は `from_s` から `span_s`。
fn positions_over(
    g: &Group,
    body: CentralBody,
    span: &Span,
    (from_s, span_s): (f64, f64),
) -> Option<OrbitViewBodyPath> {
    let points = body_path_points(span_s, body.orbital_period_s());
    let (t_s, r_m) = rotating_body_path(
        g.pair,
        g.origin,
        body,
        span.origin,
        (from_s, span_s),
        points,
    )
    .ok()?;
    Some(OrbitViewBodyPath {
        t_s,
        position_m: r_m.into_iter().map(metres).collect(),
        ecliptic_m: None,
    })
}

/// 組のもう一方の天体の位置の列（区間の期間の全体。時刻のスライダーで今の位置を引く）。
fn body_positions(g: &Group, body: CentralBody, span: &Span) -> Option<OrbitViewBodyPath> {
    positions_over(g, body, span, (span.from_s, span.span_s))
}

/// 原点のまわりを回る天体の輪: 見せる期間の始めから**公転 1 周**だけ（期間の全体を取ると何周も重なって太い帯になる）。
/// 回転座標系では 1 周で閉じきらない（座標系が回る）が、輪の形は 1 周で読める。周期が分からなければ期間の全体。
fn ring_positions(g: &Group, body: CentralBody, span: &Span) -> Option<OrbitViewBodyPath> {
    let length = body.orbital_period_s().unwrap_or(span.span_s);
    positions_over(g, body, span, (span.from_s, length))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::OrbitViewEventKind;

    fn event(phase: Option<u32>, t_s: f64, position_m: Option<[f64; 3]>) -> OrbitViewEvent {
        OrbitViewEvent {
            id: "M".into(),
            name: "M".into(),
            kind: OrbitViewEventKind::Flyby,
            epoch: String::new(),
            t_s,
            phase,
            body: CentralBody::Moon,
            body_name: body_name(CentralBody::Moon),
            central: Some(CentralBody::Earth),
            position_m,
            ecliptic_m: None,
        }
    }

    /// 印は座標系の区間のものだけ（位置が無い印・別の区間の印は出ない）。太陽の向きに 5e8 m の位置にある印は、
    /// 印の日が違っても回転座標系で (−5e8, 0, 0)（太陽が −x）。添字は `events` のもの。
    #[test]
    fn marks_follow_the_group_phases_and_sit_on_the_sun_axis() {
        let origin = Epoch::parse("2027-04-01T00:00:00Z").expect("epoch");
        let toward_sun = |t: f64| {
            let e = origin.plus_seconds(t);
            let d = CentralBody::Sun.position_eci_m(e) - CentralBody::Earth.position_eci_m(e);
            let p = d.normalized().expect("dir") * 5.0e8;
            [p.x, p.y, p.z]
        };
        let events = vec![
            event(Some(1), 3.0e6, Some(toward_sun(3.0e6))),
            event(Some(0), 1.0e6, Some(toward_sun(1.0e6))),
            event(None, 2.0e6, Some(toward_sun(2.0e6))),
            event(Some(1), 4.0e6, None),
            event(Some(1), 9.0e6, Some(toward_sun(9.0e6))),
        ];
        let g = Group {
            pair: RotatingPair {
                primary: CentralBody::Sun,
                secondary: CentralBody::Earth,
            },
            origin: CentralBody::Earth,
            legs: vec![1],
        };
        let marks = marks(&g, origin, &events).expect("marks");
        assert_eq!(marks.iter().map(|m| m.event).collect::<Vec<_>>(), [0, 4]);
        for m in &marks {
            let p = m.position_m;
            assert!(
                (p[0] + 5.0e8).abs() < 3.0 && p[1].abs() < 3.0 && p[2].abs() < 3.0,
                "{p:?}"
            );
        }
    }
}
