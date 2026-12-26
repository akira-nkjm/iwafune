//! 書かれているのに形が誤っていて、読み込みが除いた値（`value.syntax`）を、書かれていない値として扱わない（#827）。
//! 読んだ解析は、既定値・カタログの値・部品を除いた合計で計算を続けず、部品の欄を名指しする不足入力を返す。

use fune_model::Design;
use fune_model::resolve::Origin;
use fune_projection::{Context, ProjectionError, project_json};
use fune_store::FileSet;
use fune_store::read::design_of;
use std::path::Path;

const BAT: &str = "parts/power/BAT.toml";
const EPT: &str = "parts/propulsion/EPT.toml";
const OBC: &str = "parts/cdh/OBC.toml";
const PANEL: &str = "parts/power/SP_PX.toml";
const HEATER: &str = "parts/thermal/HTR_BAT.toml";
const OBC_ITEM: &str = "catalog/obc_m7.toml";

fn demo_files() -> FileSet {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    fune_store::load(&root).expect("the demo should load").files
}

/// デモの `file` の属性 `attr` を消し、代わりに `value`（`[attr.<attr>]` の中身。空なら書かない）を書いた設計。
fn demo_with(file: &str, attr: &str, value: &str) -> Design {
    let mut files = demo_files();
    let mut doc: toml::Table = toml::from_str(files.get(file).expect(file)).unwrap();
    let attrs = doc
        .entry("attr")
        .or_insert_with(|| toml::Table::new().into())
        .as_table_mut()
        .unwrap();
    attrs.remove(attr);
    if !value.is_empty() {
        attrs.insert(
            attr.to_owned(),
            toml::from_str::<toml::Table>(value).unwrap().into(),
        );
    }
    files.insert(file, toml::to_string(&doc).unwrap());
    design_of(&files)
}

fn missing_paths(design: &Design, id: &str) -> Vec<String> {
    let resolved = fune_model::resolve(design);
    let ctx = Context::new(design, &resolved, Some("hot_imaging")).unwrap();
    match project_json(id, &ctx) {
        Ok(_) => Vec::new(),
        Err(ProjectionError::Missing(m)) => m.into_vec().into_iter().map(|x| x.path).collect(),
        Err(e) => panic!("{id}: {e}"),
    }
}

/// どの読み方の属性でも（必須・任意・状態ごと・範囲・ベクトル、読めなくても不足にしない円錐の軸も）、形が誤っていれば
/// 部品の欄だけを 1 件名指しする。
#[test]
fn a_malformed_value_is_a_missing_input_of_every_analysis_that_reads_it() {
    let no_value = "unit = \"kg\"";
    let extra_key = "value = 0.5\nbogus = 1";
    for (file, attr, value, id, path) in [
        (
            EPT,
            "mass",
            no_value,
            "structure.mass_properties",
            "EPT.mass",
        ),
        (
            EPT,
            "direction",
            "x = 1.0",
            "structure.cone_clearance",
            "EPT.direction",
        ),
        (
            EPT,
            "plume_half_angle",
            no_value,
            "structure.cone_clearance",
            "EPT.plume_half_angle",
        ),
        (
            EPT,
            "nozzles",
            "main = { position = { x = 0.0, y = 0.0, z = 0.0, unit = \"mm\" } }",
            "structure.cone_clearance",
            "EPT.nozzles",
        ),
        (EPT, "size", "x = 1.0", "structure.interference", "EPT.size"),
        (
            EPT,
            "rated_firings",
            extra_key,
            "propulsion.thruster_usage",
            "EPT.rated_firings",
        ),
        (
            BAT,
            "charge_efficiency",
            extra_key,
            "power.energy_balance",
            "BAT.charge_efficiency",
        ),
        (
            PANEL,
            "packing_factor",
            no_value,
            "power.orbit_generation",
            "SP_PX.packing_factor",
        ),
        (
            OBC,
            "power",
            "on = { unit = \"W\" }",
            "power.mode_load",
            "OBC.power",
        ),
        (
            HEATER,
            "setpoint",
            "min = 20.0\nmax = 25.0\nbogus = 1.0",
            "thermal.steady",
            "HTR_BAT.setpoint",
        ),
        (
            OBC_ITEM,
            "storage_capacity",
            no_value,
            "cdh.data_budget",
            "OBC.storage_capacity",
        ),
    ] {
        let d = demo_with(file, attr, value);
        assert!(
            d.load_diagnostics.iter().any(|x| x.code == "value.syntax"),
            "{path}: {:?}",
            d.load_diagnostics
        );
        assert_eq!(missing_paths(&d, id), [path], "{id}");
    }
}

/// 形の誤った値を読まない解析は止めない。書かれていないだけの値は、これまでどおり既定値を使う。
#[test]
fn other_analyses_and_unwritten_values_are_not_affected() {
    let d = demo_with(EPT, "rated_firings", "unit = \"\"");
    assert!(missing_paths(&d, "power.energy_balance").is_empty());
    let d = demo_with(EPT, "plume_half_angle", "");
    assert!(d.load_diagnostics.is_empty());
    assert!(missing_paths(&d, "structure.cone_clearance").is_empty());
}

/// 部品の上書きの形が誤っていれば、カタログの値へ黙って戻さない。カタログの値の形が誤っていても、上書きだけで値が決まれば使える。
#[test]
fn a_malformed_override_does_not_fall_back_to_the_catalog_value() {
    let d = demo_with(OBC, "storage_capacity", "unit = \"GB\"");
    let r = fune_model::resolve(&d);
    let v = &r.parts["OBC"].attr["storage_capacity"];
    assert!(v.value.get().is_none() && v.malformed);
    assert_eq!(v.origin, Origin::Override);

    let mut d = demo_with(OBC_ITEM, "power", "on = { unit = \"W\" }");
    let malformed = |d: &Design| fune_model::resolve(d).parts["OBC"].attr["power"].malformed;
    assert!(malformed(&d));
    let write = |d: &mut Design, value: &str| {
        let from = demo_with(OBC, "power", value);
        let over = from.parts["OBC"].attr["power"].clone();
        d.parts
            .get_mut("OBC")
            .unwrap()
            .attr
            .insert("power".into(), over);
    };
    // 書いていない状態の値はカタログから来るので、読めないまま
    write(&mut d, "on = { value = 1.0, unit = \"W\" }");
    assert!(malformed(&d));
    write(&mut d, "value = 1.0\nunit = \"W\"");
    assert!(!malformed(&d));
}
