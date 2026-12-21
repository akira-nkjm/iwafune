//! 質量 0 の部品は熱容量 0 の節点になって熱の解析を止めるので、取付先の熱容量のある節点にまとめる。
//! まとめた部品の発熱は取付先の節点に入るので、同じ発熱を親に書いた設計と熱の出入りが同じになる（手計算と比べる）。

use fune_model::Design;
use fune_projection::{Context, MissingInputs, thermal};
use fune_store::FileSet;
use fune_store::read::design_of;
use sat_analysis::spec::Analysis;
use sat_analysis::thermal::transient::ThermalInitial;
use sat_analysis::thermal::{ThermalTransient, ThermalTransientInput};
use sat_units::typed::Qty;

const ORBIT: &str = include_str!("../../../../fixtures/demo-6u/conditions/orbit.toml");
const AOCS: &str = "[law.NOM]\nlaw = \"sun_pointing\"\naxis = { x = 1.0, y = 0.0, z = 0.0 }\nsecondary = { x = 0.0, y = 0.0, z = 1.0 }\n";
const THERMAL: &str = "contact_conductance = { value = 0.5, unit = \"W/K\" }\n\
    orbits = 1\ntime_step = { value = 60.0, unit = \"s\" }\n\n[case.x]\npreset = \"hot\"\nmode = \"NOM\"\n";
const MODE: &str = "[states]\nA = { state = \"on\" }\nZ = { state = \"on\" }\n";

/// 部品（質量 `mass` kg、比熱 900、オンの電力 `power` W。取付先 `on`）。
fn part(mass: f64, power: f64, on: Option<&str>) -> String {
    let mount = on.map_or(String::new(), |m| format!("[mount]\non = \"{m}\"\n\n"));
    format!(
        "kind = \"obc\"\n\n{mount}[attr]\nmass = {{ value = {mass}, unit = \"kg\" }}\n\
         specific_heat = {{ value = 900.0, unit = \"J/(kg*K)\" }}\n\n\
         [attr.power]\non = {{ value = {power}, unit = \"W\" }}\noff = {{ value = 0.0, unit = \"W\" }}\n"
    )
}

fn design(parts: &[(&str, String)], thermal_extra: &str) -> Design {
    let mut set = FileSet::new();
    set.insert("fune.toml", "[project]\nname = \"t\"\n");
    set.insert("conditions/orbit.toml", ORBIT);
    set.insert("analysis/aocs.toml", AOCS);
    set.insert(
        "analysis/thermal.toml",
        format!("{THERMAL}\n{thermal_extra}"),
    );
    set.insert("modes/NOM.toml", MODE);
    for (id, text) in parts {
        set.insert(format!("parts/{id}.toml"), text.as_str());
    }
    design_of(&set)
}

fn transient(d: &Design) -> Result<ThermalTransientInput, MissingInputs> {
    let r = fune_model::resolve(d);
    thermal::transient(&Context::new(d, &r, None).unwrap())
}

/// 質量 0 の Z（10 W を出す）を A（1 kg）に取り付けると、Z は A の節点にまとめられる。節点は A だけで、熱容量は A のまま（900 J/K）、
/// Z の発熱の節点は A。外部との熱の出入りが無い閉じた系なので、A の温度は T = T0 + P t / C（P = 10 W、C = 900 J/K）で上がり、
/// 同じ 10 W を A 自身に書いた設計（Z なし）と一致する。
#[test]
fn a_massless_part_is_lumped_into_its_mount_parent_and_conserves_energy() {
    let massless = design(
        &[
            ("A", part(1.0, 0.0, None)),
            ("Z", part(0.0, 10.0, Some("A"))),
        ],
        "",
    );
    let parent = design(&[("A", part(1.0, 10.0, None))], "");
    let run = |d: &Design| {
        let mut input = transient(d).unwrap();
        assert_eq!(input.network.nodes.len(), 1);
        assert_eq!(input.network.nodes[0].heat_capacity(), 900.0);
        input.initial = ThermalInitial::Uniform {
            temperature: Qty::from_raw(300.0),
        };
        let out = ThermalTransient::run(&input).unwrap();
        let ch = out.series.channels.iter().find(|c| c.key == "A").unwrap();
        (
            *out.series.t.last().unwrap(),
            *ch.values.last().unwrap(),
            input,
        )
    };
    let (t_end, with_z, input) = run(&massless);
    let (_, on_parent, _) = run(&parent);
    // 発熱は節点 A に入る
    let loads = input.phases[0].mode_loads.as_ref().unwrap();
    let z = loads.parts.iter().find(|p| p.id == "Z").unwrap();
    assert_eq!(z.node, "A");
    // 閉じた系: 300 + 10 t / 900
    let want = 300.0 + 10.0 * t_end / 900.0;
    assert!((with_z - want).abs() < 1e-6, "{with_z} vs {want}");
    assert!((with_z - on_parent).abs() < 1e-9, "{with_z} vs {on_parent}");
    // まとめた記録は検査の通知に出る
    let r = fune_model::resolve(&massless);
    let notes = thermal::check(&massless, &r);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].code, "thermal.massless_lumped");
    assert!(notes[0].message.contains("`Z`") && notes[0].message.contains("`A`"));
}

/// 取付の連鎖をたどる: Z（質量 0）は Y（質量 0）に付き、Y は A（1 kg）に付く。Z も Y も A の節点にまとまる。
#[test]
fn the_mount_chain_is_followed_to_the_first_node_with_capacity() {
    let d = design(
        &[
            ("A", part(1.0, 0.0, None)),
            ("Y", part(0.0, 0.0, Some("A"))),
            ("Z", part(0.0, 10.0, Some("Y"))),
        ],
        "",
    );
    let input = transient(&d).unwrap();
    assert_eq!(input.network.nodes.len(), 1);
    assert_eq!(input.network.nodes[0].heat_capacity(), 900.0);
}

/// 熱容量のある取付先が無い質量 0 の部品（取付なし、または取付先も質量 0）はまとめられず、不足入力 `Z.mass`（理由つき）になる。
/// 質量が無い部品は、これまでどおり不足入力 `Z.mass`。
#[test]
fn a_massless_part_with_no_parent_that_has_capacity_stays_a_missing_input() {
    for parts in [
        vec![("Z", part(0.0, 0.0, None))],
        vec![
            ("Y", part(0.0, 0.0, None)),
            ("Z", part(0.0, 0.0, Some("Y"))),
        ],
    ] {
        let d = design(&parts, "");
        let missing = transient(&d).unwrap_err().into_vec();
        let z = missing.iter().find(|m| m.path == "Z.mass").unwrap();
        assert!(z.reason.contains("heat capacity"), "{}", z.reason);
    }
}

/// `[nodes]` に書いた部品は動かさない（書いた節点の中に質量のある部品があれば熱容量はある）。
#[test]
fn a_part_listed_in_nodes_is_left_where_it_was_put() {
    let d = design(
        &[
            ("A", part(1.0, 0.0, None)),
            ("B", part(2.0, 0.0, None)),
            ("Z", part(0.0, 0.0, Some("A"))),
        ],
        "[nodes]\nN = [\"B\", \"Z\"]\n",
    );
    let input = transient(&d).unwrap();
    let ids: Vec<_> = input.network.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["A", "N"]);
}

/// 集約で端点が重なると、自分自身への結合や同じ節点対の重複になる（設定の検査は書いた名前で通る）。解析に渡して入力全体を拒ませず、
/// 書いたリンクを名指しした不足入力にする。
#[test]
fn links_that_collide_after_lumping_name_the_written_link() {
    let d = design(
        &[
            ("A", part(1.0, 0.0, None)),
            ("Z", part(0.0, 10.0, Some("A"))),
            ("C", part(1.0, 0.0, None)),
        ],
        "[conductive.A]\nC = { value = 0.2, unit = \"W/K\" }\n\n\
         [conductive.Z]\nC = { value = 0.1, unit = \"W/K\" }\nA = { value = 0.1, unit = \"W/K\" }\n",
    );
    let paths: Vec<String> = transient(&d)
        .expect_err("the lumped links collide")
        .into_vec()
        .into_iter()
        .map(|m| m.path)
        .collect();
    assert!(
        paths.iter().any(|p| p.ends_with("conductive.Z.A")),
        "{paths:?}"
    );
    assert!(
        paths.iter().any(|p| p.ends_with("conductive.Z.C")),
        "{paths:?}"
    );
}

/// 集約された質量 0 の部品 Z を端点にした明示のリンクは、Z が入った節点 A に読み替えられる（そのまま渡すと解析が
/// 「節点 Z が無い」で止まる）。
#[test]
fn an_explicit_link_to_a_lumped_part_is_read_as_its_node() {
    let d = design(
        &[
            ("A", part(1.0, 0.0, None)),
            ("Z", part(0.0, 10.0, Some("A"))),
            ("C", part(1.0, 0.0, None)),
        ],
        "[conductive.Z]\nC = { value = 0.1, unit = \"W/K\" }\n\n[radiative.C]\nZ = { value = 0.001, unit = \"m^2\" }\n",
    );
    let input = transient(&d).unwrap();
    let links: Vec<_> = input
        .network
        .conductive
        .iter()
        .map(|l| (l.a.as_str(), l.b.as_str()))
        .collect();
    assert_eq!(links, [("A", "C")]);
    let radiative: Vec<_> = input
        .network
        .radiative
        .iter()
        .map(|l| (l.a.as_str(), l.b.as_str()))
        .collect();
    assert_eq!(radiative, [("C", "A")]);
    // 解析は「節点 Z が無い」とは断らない（外へ熱が出る道が無い閉じた系なので、別の入力エラーにはなりうる）
    if let Err(e) = ThermalTransient::run(&input) {
        assert!(!e.to_string().contains("does not exist"), "{e}");
    }
}
