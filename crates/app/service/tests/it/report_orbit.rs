//! 書き出しの軌道の図と地上軌跡の図。中心天体ごとに 1 枚ずつ出て、値が軌道ビューアの表示（`query::orbit_view`）と一致すること、
//! 軌道が無い設計・描けないフェーズは注記になって全体は失敗しないことを確かめる。

use crate::common_report::{data, demo, demo_copy, export, file};
use crate::orbit_view::cruise_ops;
use fune_model::design::{CentralBodyKind, OrbitSettings, Phase};
use fune_model::value::Quantity;
use fune_service::dto::{ApplyRequest, Op, ReportExport, ReportItem, ReportLang, ReportRequest};
use fune_service::{Workspace, edit, query};
use serde_json::Value;

const AU_M: f64 = 149_597_870_700.0;

fn req(items: &[ReportItem], lang: ReportLang) -> ReportRequest {
    ReportRequest {
        items: items.to_vec(),
        cases: Vec::new(),
        lang,
    }
}

fn both(ws: &Workspace) -> ReportExport {
    export(
        ws,
        &req(
            &[ReportItem::Orbit, ReportItem::GroundTrack],
            ReportLang::En,
        ),
    )
}

/// 編集を当てたデモの一時コピー。
fn demo_with(ops: Vec<Op>) -> (tempfile::TempDir, Workspace) {
    let (tmp, ws) = demo_copy();
    let req = ApplyRequest {
        ops,
        base_revision: None,
        dry_run: false,
    };
    edit::apply(&ws, &req).unwrap();
    (tmp, ws)
}

fn figure<'a>(d: &'a Value, item: &str, body: &str) -> &'a Value {
    d["figures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["item"] == item && f["subject"] == body)
        .unwrap_or_else(|| panic!("no {item} figure for {body}"))
}

fn notes(f: &Value) -> String {
    let notes = f["notes"].as_array().unwrap().iter();
    notes
        .map(|n| n.as_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n")
}

fn lunar_phase() -> Op {
    Op::CreatePhase {
        phase: Phase {
            id: "LUNAR".into(),
            order: 10,
            orbit: Some(OrbitSettings {
                central: Some(CentralBodyKind::Moon),
                epoch: Some("2027-04-01T00:00:00Z".into()),
                altitude: Some(Quantity::new(100.0, "km")),
                inclination: Some(Quantity::new(90.0, "deg")),
                raan: Some(Quantity::new(0.0, "deg")),
                ..OrbitSettings::default()
            }),
            ..Phase::default()
        },
    }
}

/// デモ（地球のまわりの 3 フェーズ）: 軌道の図と地上軌跡の図が 1 枚ずつ。系列はフェーズの順で、範囲はビューアの表示と同じ。
#[test]
fn the_demo_has_one_orbit_figure_and_one_ground_track_figure() {
    let ws = demo();
    let r = both(&ws);
    assert!(r.unavailable.is_empty(), "{:?}", r.unavailable);
    let d = data(&r);
    assert_eq!(d["figures"].as_array().unwrap().len(), 2);
    let view = query::orbit_view(&ws).unwrap();

    let orbit = figure(&d, "orbit", "earth");
    assert_eq!(orbit["caption"], "Orbits (central body: Earth)");
    assert_eq!(orbit["file"], "figs/orbit-earth.svg");
    assert_eq!(orbit["shaded"], view.eclipses.len());
    let track = figure(&d, "ground-track", "earth");
    let series = |f: &Value| f["panels"][0]["series"].as_array().unwrap().clone();
    assert_eq!(series(orbit).len(), view.phases.len());
    for ((p, o), g) in view.phases.iter().zip(series(orbit)).zip(series(track)) {
        let name = p.name.as_deref().unwrap();
        assert_eq!(
            (o["label"].as_str(), g["label"].as_str()),
            (Some(name), Some(name))
        );
        // 中心からの距離 [km] は、赤道半径 + 高度
        let altitude = p.altitude.as_ref().unwrap();
        let radius = view.bodies[0].bodies[0].radius.si;
        let km = |v: &Value| v.as_f64().unwrap() * 1e3;
        assert!((km(&o["min"]) - radius - altitude.min.si).abs() < 1.0);
        assert!((km(&o["max"]) - radius - altitude.max.si).abs() < 1.0);
        // 緯度の範囲は、地上軌跡の点の範囲そのもの
        let lat = p.ground_track.as_ref().unwrap().segments.iter().flatten();
        let max = lat.map(|q| q[1]).fold(f64::NEG_INFINITY, f64::max);
        assert_eq!(g["max"].as_f64().unwrap(), max);
    }
    assert!(notes(orbit).contains("One revolution is drawn"));
    assert!(notes(track).contains("Natural Earth"));

    let svg = file(&r, "figs/orbit-earth.svg");
    // 同じ軌道の 2 フェーズは 1 本の線にまとめ、凡例に名前を並べる
    assert_eq!(view.phases[0].path, view.phases[1].path);
    assert!(svg.contains(">Launch and early operations, Nominal operations</text>"));
    // 天体に隠れる部分の点線・蝕の帯・長さの目印
    assert!(svg.contains("stroke-opacity") && svg.contains(">Eclipse</text>"));
    assert!(svg.contains(&format!(">{}</text>", orbit["x_label"].as_str().unwrap())));
    let map = file(&r, "figs/ground-track-earth.svg");
    for s in &view.stations {
        assert!(map.contains(&s.name), "{}", s.name);
    }
    assert!(map.contains(">-180</text>") && map.contains(">90</text>"));
}

/// 日心の巡航と月のまわりの軌道を足すと、それぞれの中心天体の図が増える。黄道面の図は AU で、惑星の軌道と印を持つ。
/// 地上軌跡は地球と月だけで、月の地図に海岸線は無い。
#[test]
fn each_central_body_has_its_own_figures() {
    let mut ops = cruise_ops(Vec::new(), "2028-12-01", "2029-09-15");
    ops.push(lunar_phase());
    let (_tmp, ws) = demo_with(ops);
    let r = both(&ws);
    assert!(r.unavailable.is_empty(), "{:?}", r.unavailable);
    let d = data(&r);
    let mut files: Vec<&str> = d["figures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["file"].as_str().unwrap())
        .collect();
    files.sort_unstable();
    assert_eq!(
        files,
        [
            "figs/ground-track-earth.svg",
            "figs/ground-track-moon.svg",
            "figs/orbit-earth.svg",
            "figs/orbit-moon.svg",
            "figs/orbit-sun.svg",
        ]
    );
    let sun = figure(&d, "orbit", "sun");
    let panel = &sun["panels"][0];
    assert_eq!(panel["y_label"], "Distance from the centre [AU]");
    // 地球（約 1 AU）から火星（1.38〜1.67 AU）まで
    let (min, max) = (
        panel["series"][0]["min"].as_f64().unwrap(),
        panel["series"][0]["max"].as_f64().unwrap(),
    );
    assert!(
        (0.95..1.05).contains(&min) && (1.38..1.70).contains(&max),
        "{min} {max}"
    );
    let view = query::orbit_view(&ws).unwrap();
    let cruise = view
        .phases
        .iter()
        .find(|p| p.id.as_deref() == Some("CRUISE"))
        .unwrap();
    assert!((max * AU_M - cruise.sun_distance.as_ref().unwrap().max.si).abs() < 1e3);
    assert!(notes(sun).contains("ecliptic") && !notes(sun).contains("One revolution"));
    let svg = file(&r, "figs/orbit-sun.svg");
    assert!(svg.contains("Mars transfer: departure (Earth)"));
    assert!(svg.contains("Mars transfer: arrival (Mars)"));
    // 惑星の軌道は破線の輪
    assert!(svg.contains("stroke-dasharray=\"4 3\""));
    assert!(!notes(figure(&d, "ground-track", "moon")).contains("Natural Earth"));
    // 軌道の設定が別のフェーズに影響しない: 地球の図の系列は元の 3 フェーズのまま
    assert_eq!(
        figure(&d, "orbit", "earth")["panels"][0]["series"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
}

/// 描けないフェーズは、図の注記に名前が載る（図は残りのフェーズで作る）。
#[test]
fn a_phase_without_an_orbit_is_named_in_the_note() {
    // 高度の無い火星のまわりの軌道は作れない
    let broken = Phase {
        id: "BROKEN".into(),
        order: 10,
        orbit: Some(OrbitSettings {
            central: Some(CentralBodyKind::Mars),
            ..OrbitSettings::default()
        }),
        ..Phase::default()
    };
    let (_tmp, ws) = demo_with(vec![Op::CreatePhase { phase: broken }]);
    let r = both(&ws);
    assert!(r.unavailable.is_empty(), "{:?}", r.unavailable);
    let d = data(&r);
    let orbit = figure(&d, "orbit", "earth");
    assert!(
        notes(orbit).contains("cannot be built: BROKEN"),
        "{}",
        notes(orbit)
    );
}

/// どのフェーズの軌道も作れないとき（どの軌道にも高度が無い設計）も、図の代わりの項目の注記にフェーズの名前が載る。
#[test]
fn phases_are_named_even_when_no_orbit_can_be_built() {
    let (tmp, _) = demo_copy();
    let root = tmp.path().join("demo-6u");
    for name in ["conditions/orbit.toml", "phases/DISPOSAL.toml"] {
        let path = root.join(name);
        let text = std::fs::read_to_string(&path).unwrap();
        let kept: Vec<&str> = text
            .lines()
            .filter(|l| !l.starts_with("altitude"))
            .collect();
        assert_eq!(kept.len() + 1, text.lines().count(), "{name}");
        std::fs::write(&path, kept.join("\n")).unwrap();
    }
    let ws = Workspace::open(&root).unwrap();
    let view = query::orbit_view(&ws).unwrap();
    assert!(view.phases.iter().all(|p| p.path.is_none()));
    let r = both(&ws);
    assert_eq!(r.unavailable.len(), 2, "{:?}", r.unavailable);
    let d = data(&r);
    for item in ["orbit", "ground-track"] {
        let mut all = d["figures"].as_array().unwrap().iter();
        let f = all.find(|f| f["item"] == item).unwrap();
        assert!(f["file"].is_null());
        for p in &view.phases {
            let name = p.name.as_deref().unwrap();
            assert!(notes(f).contains(name), "{name}: {}", notes(f));
        }
    }
}

/// 元期だけが違う 2 つのフェーズは、軌道の図では 1 本の線にまとまり（凡例に名前を並べ、蝕は両方を残す）、地上軌跡は別の線のまま。
#[test]
fn phases_that_differ_only_in_epoch_share_the_orbit_line_but_not_the_track() {
    let at = |id: &str, epoch: &str, order| {
        let Op::CreatePhase { mut phase } = lunar_phase() else {
            unreachable!()
        };
        phase.id = id.into();
        phase.order = order;
        phase.orbit.as_mut().unwrap().epoch = Some(epoch.into());
        Op::CreatePhase { phase }
    };
    let (_tmp, ws) = demo_with(vec![
        at("SPRING", "2027-04-01T00:00:00Z", 10),
        at("SUMMER", "2027-04-20T00:00:00Z", 11),
    ]);
    let view = query::orbit_view(&ws).unwrap();
    let of = |id: &str| {
        let i = view.phases.iter().position(|p| p.id.as_deref() == Some(id));
        let i = i.unwrap();
        let spans = view.eclipses.iter().filter(move |e| e.phase as usize == i);
        (
            &view.phases[i],
            spans.map(|e| e.start_s).collect::<Vec<_>>(),
        )
    };
    let ((a, dark_a), (b, dark_b)) = (of("SPRING"), of("SUMMER"));
    assert_ne!(a.ground_track, b.ground_track);
    assert_ne!(dark_a, dark_b);
    let r = both(&ws);
    let orbit = file(&r, "figs/orbit-moon.svg");
    assert!(orbit.contains(">SPRING, SUMMER<"), "{orbit}");
    let track = file(&r, "figs/ground-track-moon.svg");
    assert!(track.contains(">SPRING<") && track.contains(">SUMMER<"));
    let d = data(&r);
    let shaded = figure(&d, "orbit", "moon")["shaded"].as_u64().unwrap();
    assert_eq!(shaded as usize, dark_a.len() + dark_b.len());
}

#[test]
fn the_japanese_figures_use_japanese_text() {
    let r = export(
        &demo(),
        &req(
            &[ReportItem::Orbit, ReportItem::GroundTrack],
            ReportLang::Ja,
        ),
    );
    let d = data(&r);
    assert_eq!(
        figure(&d, "orbit", "earth")["caption"],
        "軌道（中心天体: 地球）"
    );
    assert_eq!(
        figure(&d, "ground-track", "earth")["caption"],
        "地上軌跡（地球）"
    );
    let map = file(&r, "figs/ground-track-earth.svg");
    assert!(map.contains(">経度 [°]</text>") && map.contains(">緯度 [°]</text>"));
}
