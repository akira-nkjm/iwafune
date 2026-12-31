//! 追加の解析の設定ファイル（`tools/<ID>/tool.toml`）の読み込みと検査: 書いた宣言の誤りが、ファイルと行で示されること。
//! fixtures/demo-6u に設定ファイルを足した設計で確かめる。

use fune_model::design::{ComputedValue, ToolInput};
use fune_model::{Design, Diagnostic, check};
use fune_store::read::{design_of, scan};
use fune_store::{FileSet, load};
use std::path::PathBuf;

const GOOD: &str = r#"label       = "Drag"
description = "Drag force on the bus"
script      = "drag.py"
timeout     = { value = 2.0, unit = "min" }

[inputs]
altitude = "conditions.orbit.altitude"
b_drag   = "conditions.orbit.raan"
mass     = "CAM.mass"
size     = "CAM.size"
power    = "CAM.power.on"
name     = "CAM.label"
station  = "conditions.ground.TOKYO_GS.latitude"
loss     = "analysis.comm.link.s_down.pointing_loss"
total    = { analysis = "structure.mass_properties", value = "total_mass" }

[outputs]
force = { dimension = "Force", label = "Drag force" }
ratio = { dimension = "Dimensionless" }
"#;

fn demo_files() -> FileSet {
    load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"))
        .unwrap()
        .files
}

fn design(files: &[(&str, &str)]) -> Design {
    let mut set = demo_files();
    for (path, text) in files {
        set.insert(*path, *text);
    }
    design_of(&set)
}

/// `tools/` のファイルについての診断（読み込みと検査の両方）。
fn found(d: &Design) -> Vec<Diagnostic> {
    let mut all = d.load_diagnostics.clone();
    all.extend(check(d));
    all.retain(|x| x.file.as_deref().is_some_and(|f| f.starts_with("tools")));
    all
}

#[test]
fn a_settings_file_is_read_as_written() {
    let d = design(&[
        ("tools/drag/tool.toml", GOOD),
        ("tools/drag/pyproject.toml", "[project]\nname = 'x'\n"),
    ]);
    assert_eq!(found(&d), vec![]);
    let tool = &d.tools["drag"];
    assert_eq!(tool.id.as_str(), "drag");
    assert_eq!(tool.script.as_deref(), Some("drag.py"));
    assert_eq!(tool.inputs["mass"], ToolInput::Path("CAM.mass".into()));
    assert_eq!(
        tool.inputs["total"],
        ToolInput::Computed(ComputedValue {
            analysis: "structure.mass_properties".into(),
            value: "total_mass".into()
        })
    );
    assert_eq!(tool.outputs["force"].dimension, "Force");
}

/// ディスクからは `tool.toml` だけを読む。隣のファイルと下のディレクトリは、文字として読めないものがあっても読み込みを止めない。
#[test]
fn only_the_settings_file_is_read_from_disk() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let write = |path: &str, bytes: &[u8]| {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    };
    write("fune.toml", b"[project]\nname = \"t\"\nschema = 2\n");
    write("tools/drag/tool.toml", b"script = \"drag.py\"\n");
    write("tools/drag/pyproject.toml", b"not = [toml");
    write("tools/drag/data/table.csv", &[0xff, 0xfe, 0x00]);
    let files = scan(root).unwrap();
    let mut paths: Vec<&str> = files.paths().collect();
    paths.sort_unstable();
    assert_eq!(paths, ["fune.toml", "tools/drag/tool.toml"]);
}

/// 1 行を差し替えた設定ファイルの診断が 1 つだけで、その行を指す。
#[test]
fn each_mistake_is_reported_at_its_line() {
    let cases = [
        (
            "script      =",
            "script = '../drag.py'",
            "tool.program",
            "inside the folder",
        ),
        (
            "script      =",
            "script = '/opt/drag.py'",
            "tool.program",
            "inside the folder",
        ),
        (
            "script      =",
            "script = 'C:/drag.py'",
            "tool.program",
            "inside the folder",
        ),
        (
            "script      =",
            "script = 'drag'",
            "tool.program",
            "use `bin`",
        ),
        (
            "timeout     =",
            "timeout = { value = 2, unit = 'kg' }",
            "tool.timeout",
            "kg",
        ),
        (
            "timeout     =",
            "timeout = { value = 0, unit = 's' }",
            "tool.timeout",
            "positive",
        ),
        (
            "mass     =",
            "lambda = 'CAM.mass'",
            "tool.name",
            "reserved word",
        ),
        ("mass     =", "mass = 'CAMERA.mass'", "ref.part", "`CAMERA`"),
        (
            "mass     =",
            "mass = 'CAM.masss'",
            "ref.attribute",
            "`masss`",
        ),
        (
            "mass     =",
            "mass = 'CAM.mass.on'",
            "tool.input",
            "write `CAM.mass`",
        ),
        ("mass     =", "mass = 'CAM'", "tool.input", ""),
        (
            "mass     =",
            "mass = 'CAM.nozzles'",
            "tool.input",
            "list of nozzles",
        ),
        (
            "power    =",
            "power = 'CAM.power'",
            "tool.input",
            "`CAM.power.on`",
        ),
        (
            "power    =",
            "power = 'CAM.power.fire'",
            "tool.input",
            "no state `fire`",
        ),
        (
            "altitude =",
            "altitude = 'conditions.orbit.altitud'",
            "ref.setting",
            "altitud",
        ),
        (
            "station  =",
            "station = 'conditions.ground.GS.latitude'",
            "ref.setting",
            "GS",
        ),
        (
            "total    =",
            "total = { analysis = 'structure.mass_properties', value = 'mass' }",
            "tool.input",
            "available: `total_mass`, `center_of_mass`, `inertia`, `principal_moments`",
        ),
        (
            "total    =",
            "total = { analysis = 'power.sizing', value = 'mass' }",
            "tool.input",
            "available: `structure.mass_properties`",
        ),
        (
            "ratio =",
            "ratio = { dimension = 'Bogus' }",
            "tool.dimension",
            "Bogus",
        ),
    ];
    for (start, line, code, message) in cases {
        let number = GOOD.lines().position(|l| l.starts_with(start)).unwrap();
        let text: Vec<&str> = GOOD
            .lines()
            .enumerate()
            .map(|(i, l)| if i == number { line } else { l })
            .collect();
        let d = design(&[("tools/drag/tool.toml", &(text.join("\n") + "\n"))]);
        let found: Vec<_> = found(&d).into_iter().filter(|x| x.is_error()).collect();
        assert_eq!(found.len(), 1, "{line}: {found:?}");
        assert_eq!(
            (found[0].code.as_str(), found[0].line),
            (code, Some(u32::try_from(number + 1).unwrap())),
            "{line}: {found:?}"
        );
        assert!(found[0].message.contains(message), "{}", found[0].message);
    }
}

/// 単位の綴りだけではどの量か分からない属性（`K` は温度か温度差か）は、`dimension` を書くまで入力にできない。
#[test]
fn an_ambiguous_attribute_needs_its_dimension() {
    let tool = "script = \"a.py\"\n\n[inputs]\nx = \"CAM.my_value\"\n";
    let codes = |units: &str, dimension: &str| -> Vec<String> {
        let def = format!("label = \"V\"\ntype = \"scalar\"\n{dimension}units = [{units}]\n");
        let d = design(&[
            ("defs/attribute/my_value.toml", &def),
            ("tools/a/tool.toml", tool),
        ]);
        found(&d).into_iter().map(|x| x.code).collect()
    };
    assert_eq!(codes("\"K\"", ""), ["tool.dimension"]);
    assert_eq!(
        codes("\"K\"", "dimension = \"TemperatureDifference\"\n"),
        [""; 0]
    );
    assert_eq!(codes("\"N*m\"", ""), [""; 0]);
    assert_eq!(codes("\"degC\", \"K\"", ""), [""; 0]);
    assert_eq!(codes("\"kg/m\"", ""), [""; 0]);
}

/// 組み込みの属性は、どれも量が決まる。
#[test]
fn every_builtin_attribute_has_a_definite_quantity() {
    let d = design(&[]);
    for def in d.attributes.values() {
        assert!(def.quantity_name().is_ok(), "{}", def.id);
    }
}

/// 動かすものはちょうど 1 つ。フォルダの名前は ID の規則に従い、大文字小文字だけの違いは認めない。
#[test]
fn a_tool_has_one_program_and_a_unique_id() {
    let codes = |files: &[(&str, &str)]| -> Vec<String> {
        found(&design(files)).into_iter().map(|d| d.code).collect()
    };
    assert_eq!(
        codes(&[("tools/a/tool.toml", "bin = \"bin/run\"\n")]),
        [""; 0]
    );
    assert_eq!(
        codes(&[("tools/a/tool.toml", "label = \"A\"\n")]),
        ["tool.program"]
    );
    assert_eq!(
        codes(&[("tools/a/tool.toml", "bin = \"a\"\nscript = \"a.py\"\n")])[0],
        "tool.program"
    );
    let ok = "script = \"a.py\"\n";
    assert_eq!(codes(&[("tools/a b/tool.toml", ok)]), ["id.invalid"]);
    assert_eq!(
        codes(&[("tools/drag/tool.toml", ok), ("tools/Drag/tool.toml", ok)]),
        ["id.duplicate"]
    );
}

/// 知らないキーと、入力の書き方の誤りは、読み込みの誤りになり、書ける形を示す。
#[test]
fn an_unreadable_settings_file_says_what_an_input_can_be() {
    let d = design(&[(
        "tools/a/tool.toml",
        "script = \"a.py\"\n\n[inputs]\nx = 3.0\n",
    )]);
    let found = found(&d);
    assert_eq!(found[0].code, "toml.schema", "{found:?}");
    assert!(found[0].message.contains("CAM.mass"), "{found:?}");
    assert!(d.tools.is_empty());
}
