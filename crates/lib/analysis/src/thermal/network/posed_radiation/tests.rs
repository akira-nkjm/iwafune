//! 節点間の放射が関節の姿勢に従うことのテスト。
//!
//! 共通の幾何: 一辺 1 m の容器 `FRAME` の中に、同じ大きさの板 `P1`（中央）と `P2`（P1 の真上 0.2 m）、間に両方を覆う `PLATE`。
//! 関節 `J` は P1 の中心を通る Y 軸まわりで、`PLATE` か `P2` を回す。

use super::*;
use crate::joint::{SolarJointLaw, SolarJointRange, ThermalJoint};
use crate::power::testkit::{leo_timeline, nadir_pointing_z};
use crate::spec::Analysis;
use crate::structure::interference::InterferenceBox;
use crate::thermal::environment::ThermalEnvironment;
use crate::thermal::network::ThermalViewFactors;
use crate::thermal::orbit_heat::{ThermalExposure, exposure_heat};
use crate::thermal::range::ThermalMarginPolicy;
use crate::thermal::transient::{ThermalInitial, ThermalTransient, ThermalTransientInput};
use sat_astro::ephem::CentralBody;
use sat_astro::math::{Quat, Vec3};
use sat_units::typed::Qty;
use std::collections::BTreeMap;

fn b(id: &str, center: [f64; 3], size: [f64; 3]) -> InterferenceBox {
    InterferenceBox {
        id: id.to_owned(),
        count: 1,
        position: Vec3::new(center[0], center[1], center[2]),
        orientation: Quat::IDENTITY,
        size: Vec3::new(size[0], size[1], size[2]),
        mount_ancestors: Vec::new(),
    }
}

fn boxes() -> Vec<InterferenceBox> {
    vec![
        b("FRAME", [0.0; 3], [1.0; 3]),
        b("P1", [0.0; 3], [0.09, 0.096, 0.01]),
        b("P2", [0.0, 0.0, 0.2], [0.09, 0.096, 0.01]),
        b("PLATE", [0.0, 0.0, 0.1], [0.15, 0.15, 0.01]),
        // 容器の外の展開物
        b("WING", [1.0, 0.0, 0.0], [0.5, 0.5, 0.01]),
    ]
}

/// 部品 `moved` を、P1 の中心を通る Y 軸まわりに回す関節。
fn joint(moved: &str, law: SolarJointLaw, range: Option<SolarJointRange>) -> ThermalJoint {
    ThermalJoint {
        id: "J".to_owned(),
        parent: None,
        pivot: Vec3::ZERO,
        axis: Vec3::Y,
        law,
        range,
        max_rate: None,
        parts: vec![moved.to_owned()],
    }
}

fn fixed(deg: f64) -> SolarJointLaw {
    SolarJointLaw::Fixed {
        angle: Qty::from_raw(deg.to_radians()),
    }
}

fn network(boxes: Vec<InterferenceBox>, joints: Vec<ThermalJoint>) -> ThermalNetwork {
    let ids = ["FRAME", "P1", "P2", "PLATE", "WING"];
    let mut n = super::super::couplings::tests::net(&ids);
    n.view_factors = Some(ThermalViewFactors {
        emissivity: 0.8,
        boxes,
    });
    n.joints = joints;
    n
}

fn posed(moved: &str, deg: f64) -> Compiled {
    Compiled::new(&network(boxes(), vec![joint(moved, fixed(deg), None)])).unwrap()
}

/// 箱 `id` を、P1 の中心を通る Y 軸まわりに `deg` 回して書いた並び。
fn written_at(id: &str, deg: f64) -> Vec<InterferenceBox> {
    let turn = Quat::from_axis_angle(Vec3::Y, deg.to_radians());
    let mut all = boxes();
    let moved = all.iter_mut().find(|x| x.id == id).unwrap();
    moved.position = turn.rotate(moved.position);
    moved.orientation = turn;
    all
}

fn links(c: &Compiled) -> Option<Rc<RadiativeLinks>> {
    c.links_at(&c.motion.at(0.0, Vec3::X, &[]))
}

fn between(c: &Compiled, links: &RadiativeLinks, a: &str, b: &str) -> f64 {
    let ends = (c.index(a).unwrap(), c.index(b).unwrap());
    let hit = links
        .iter()
        .filter(|&&(i, j, _)| (i, j) == ends || (j, i) == ends);
    hit.map(|&(_, _, sr)| sr).sum()
}

/// 間の板が立って退くと、遮られて 0 だった P1–P2 の放射が現れる。値は、板を退けた姿勢で書いた設計と同じ。
#[test]
fn a_moved_part_changes_what_the_others_see() {
    let c = posed("PLATE", 90.0);
    assert_eq!(between(&c, &c.rad, "P1", "P2"), 0.0);
    let at_90 = links(&c).expect("the plate moves inside the cavity");
    assert!(between(&c, &at_90, "P1", "P2") > 0.0);

    let written = Compiled::new(&network(written_at("PLATE", 90.0), Vec::new())).unwrap();
    assert_eq!(at_90.len(), written.rad.len());
    for (a, b) in at_90.iter().zip(&written.rad) {
        assert_eq!((a.0, a.1), (b.0, b.1));
        assert!((a.2 - b.2).abs() <= 1e-9 * b.2.abs(), "{a:?} {b:?}");
    }
}

/// 容器も中の部品も動かない姿勢、角度 0、形態係数や関節の無い網では、書かれた姿勢の係数のまま。
#[test]
fn poses_that_leave_the_cavity_alone_keep_the_written_links() {
    assert!(links(&posed("WING", 40.0)).is_none());
    assert!(links(&posed("PLATE", 0.0)).is_none());
    let mut off = network(boxes(), vec![joint("PLATE", fixed(90.0), None)]);
    off.view_factors = None;
    assert!(links(&Compiled::new(&off).unwrap()).is_none());
    let still = Compiled::new(&network(boxes(), Vec::new())).unwrap();
    assert!(links(&still).is_none());
}

/// 外の部品が容器の中へ入る姿勢では、面も遮蔽も増えるので求め直す。
#[test]
fn a_part_that_enters_the_cavity_counts() {
    let mut all = boxes();
    all[4] = b("WING", [0.8, 0.0, 0.0], [0.1, 0.1, 0.01]);
    let mut turn = joint("WING", fixed(180.0), None);
    turn.pivot = Vec3::new(0.55, 0.0, 0.0);
    let c = Compiled::new(&network(all, vec![turn])).unwrap();
    assert_eq!(between(&c, &c.rad, "FRAME", "WING"), 0.0);
    let inside = links(&c).expect("the wing folds into the frame");
    assert!(between(&c, &inside, "FRAME", "WING") > 0.0);
}

/// 定常: 固定の向きの条件では、その姿勢の係数の網で解く。
#[test]
fn the_steady_network_uses_the_pose() {
    let c = posed("PLATE", 90.0);
    let exposure = ThermalExposure::Fixed {
        sun_dir_body: None,
        nadir_body: None,
        altitude: Qty::from_raw(500.0e3),
        central: CentralBody::Earth,
    };
    let heat = exposure_heat(&c, &ThermalEnvironment::default(), &exposure).unwrap();
    let solved = heat.network(&c);
    assert_eq!(solved.rad, *links(&c).unwrap());
    assert_eq!(solved.space, c.space);
}

/// 周回平均: 係数の平均は、姿勢ごとの係数を、その姿勢にある時間の割合で重み付けした和（ここでは 1/4 と 3/4 の手計算）。
/// 同じ対の係数だけを足し、書かれた姿勢のサンプルは書かれた係数で数える。
#[test]
fn the_mean_weights_each_pose_by_its_time() {
    let c = posed("PLATE", 90.0);
    let raised = links(&c);
    let samples = [None, raised.clone(), raised.clone(), raised.clone()];
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let averaged = c.mean_links(&samples, mean).unwrap();
    let raised = raised.unwrap();
    for (a, b) in [("P1", "P2"), ("P1", "PLATE"), ("FRAME", "PLATE")] {
        let expected = 0.25 * between(&c, &c.rad, a, b) + 0.75 * between(&c, &raised, a, b);
        let got = between(&c, &averaged, a, b);
        assert!((got - expected).abs() <= 1e-12 * expected, "{a}-{b}");
    }
    assert!(c.mean_links(&[None, None], mean).is_none());
}

fn transient(network: ThermalNetwork) -> Vec<Vec<f64>> {
    let input = ThermalTransientInput {
        network,
        timeline: leo_timeline(nadir_pointing_z(), 0.2, 60.0),
        environment: ThermalEnvironment::default(),
        phases: vec![],
        heaters: vec![],
        initial: ThermalInitial::PerNode {
            temperatures: BTreeMap::from([("P1".to_owned(), Qty::from_raw(360.0))]),
            default: Qty::from_raw(280.0),
        },
        max_step: None,
        rel_tol: Some(1e-10),
        abs_tol: Some(Qty::from_raw(1e-10)),
        margin: ThermalMarginPolicy::default(),
    };
    let out = ThermalTransient::run(&input).unwrap();
    let nodes = ["P1", "P2"];
    out.series
        .channels
        .iter()
        .filter(|c| nodes.contains(&c.subject.as_deref().unwrap_or_default()))
        .map(|c| c.values.clone())
        .collect()
}

/// 非定常: 関節で立てた板の温度の履歴は、立てた姿勢で書いた設計と同じで、寝かせたままの設計とは違う。
#[test]
fn the_transient_uses_the_pose() {
    let raised = transient(network(boxes(), vec![joint("PLATE", fixed(90.0), None)]));
    let written = transient(network(written_at("PLATE", 90.0), Vec::new()));
    let flat = transient(network(boxes(), Vec::new()));
    assert!(raised.len() >= 2, "one series per node");
    let gap = |a: &[Vec<f64>], b: &[Vec<f64>]| -> f64 {
        let pairs = a.iter().flatten().zip(b.iter().flatten());
        pairs.fold(0.0, |m, (x, y)| m.max((x - y).abs()))
    };
    assert!(gap(&raised, &written) < 1e-6, "{}", gap(&raised, &written));
    assert!(gap(&raised, &flat) > 1e-3, "{}", gap(&raised, &flat));
}
