//! `thermal.transient` の長さ（周回数）は、ケースの `orbits`、なければ `analysis.thermal.orbits`、どちらも無ければ解析の既定。
//! 優先順位は電源の解析と同じ関数（`timeline::series_orbits`）が決める。長さ = 周回数 × 軌道周期（手計算）。

use fune_model::Design;
use fune_projection::{Context, thermal};
use fune_store::FileSet;
use fune_store::read::design_of;
use sat_analysis::spec::DEFAULT_ORBITS;

const ORBIT: &str = include_str!("../../../../fixtures/demo-6u/conditions/orbit.toml");
const AOCS: &str = "[law.NOM]\nlaw = \"sun_pointing\"\naxis = { x = 1.0, y = 0.0, z = 0.0 }\nsecondary = { x = 0.0, y = 0.0, z = 1.0 }\n";

/// 部品 1 つの設計。`thermal_orbits` は `analysis.thermal.orbits` の行、`case_orbits` はケースの `orbits` の行。
fn design(thermal_orbits: &str, case_orbits: &str) -> Design {
    let mut set = FileSet::new();
    set.insert("fune.toml", "[project]\nname = \"t\"\n");
    set.insert("conditions/orbit.toml", ORBIT);
    set.insert("analysis/aocs.toml", AOCS);
    set.insert(
        "analysis/thermal.toml",
        format!("contact_conductance = {{ value = 0.5, unit = \"W/K\" }}\n{thermal_orbits}\n[case.x]\npreset = \"hot\"\n"),
    );
    set.insert(
        "cases/C.toml",
        format!("thermal_case = \"x\"\n{case_orbits}\n"),
    );
    set.insert(
        "parts/A.toml",
        "kind = \"structure\"\n\n[attr]\nmass = { value = 1.0, unit = \"kg\" }\n",
    );
    design_of(&set)
}

/// 時系列の長さが軌道周期の何周分か。
fn orbits_of(d: &Design, case: Option<&str>) -> f64 {
    let r = fune_model::resolve(d);
    let ctx = Context::new(d, &r, case).unwrap();
    let t = thermal::transient(&ctx).unwrap().timeline;
    t.sampling.span.value() / t.orbit().cycle().period_s().unwrap()
}

/// ケースの `orbits` が `analysis.thermal.orbits` より先。ケースが書かなければ設定、どちらも無ければ解析の既定（`DEFAULT_ORBITS`）。
#[test]
fn the_case_orbits_come_before_the_thermal_setting_and_the_default() {
    let both = design("orbits = 5", "orbits = 15");
    assert!((orbits_of(&both, Some("C")) - 15.0).abs() < 1e-9);
    // ケースを選ばなければ設定
    assert!((orbits_of(&both, None) - 5.0).abs() < 1e-9);
    // ケースが周回数を書かなければ設定
    let setting_only = design("orbits = 5", "");
    assert!((orbits_of(&setting_only, Some("C")) - 5.0).abs() < 1e-9);
    // ケースだけ
    let case_only = design("", "orbits = 7");
    assert!((orbits_of(&case_only, Some("C")) - 7.0).abs() < 1e-9);
    // どちらも無ければ既定
    let neither = design("", "");
    assert!((orbits_of(&neither, Some("C")) - f64::from(DEFAULT_ORBITS)).abs() < 1e-9);
}
