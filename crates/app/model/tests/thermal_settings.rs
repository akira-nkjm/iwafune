//! `analysis/thermal.toml` の検査: 表面材と面積割合・発熱の場所・解析マージンの温度差の単位。

use fune_model::design::{
    Part, ThermalCoatingSettings, ThermalEnclosureSettings, ThermalMarginSettings, ThermalSettings,
    ThermalSubdivideSettings, ThermalViewFactorSettings,
};
use fune_model::value::Quantity;
use fune_model::{Design, Severity};

fn design(t: ThermalSettings) -> Design {
    let mut d = Design::default();
    let part = Part::new("PANEL");
    d.parts.insert(part.id.clone(), part);
    d.analysis.thermal = Some(t);
    d
}

fn codes(d: &Design) -> Vec<(Severity, String)> {
    fune_model::check(d)
        .into_iter()
        .filter(|x| x.code.starts_with("thermal.") || x.code.starts_with("ref."))
        .map(|x| (x.severity, x.code))
        .collect()
}

fn coating(a: f64, e: f64) -> ThermalCoatingSettings {
    ThermalCoatingSettings {
        label: None,
        absorptivity: Some(a),
        emissivity: Some(e),
    }
}

/// 面積割合の合計が 1 なら問題なし。合計が 1 でなければ警告（1 つずつ書いている途中でも書き込める）、
/// 無い表面材・無い部品は誤り。
#[test]
fn surface_coatings_are_checked() {
    let mut t = ThermalSettings::default();
    t.coating.insert("white".into(), coating(0.2, 0.85));
    t.coating.insert("black".into(), coating(0.92, 0.86));
    t.surface.insert(
        "PANEL".into(),
        [("white".to_owned(), 0.7), ("black".to_owned(), 0.3)].into(),
    );
    assert!(codes(&design(t.clone())).is_empty());
    t.surface
        .get_mut("PANEL")
        .unwrap()
        .insert("black".into(), 0.2);
    assert_eq!(
        codes(&design(t.clone())),
        [(Severity::Warning, "thermal.coating_share".to_owned())]
    );
    t.surface
        .insert("NOPE".into(), [("gold".to_owned(), 1.0)].into());
    let found = codes(&design(t));
    assert!(found.contains(&(Severity::Error, "ref.part".to_owned())));
    assert!(found.contains(&(Severity::Error, "ref.coating".to_owned())));
}

/// 発熱の場所は存在する部品と節点を指す。
#[test]
fn heat_node_refers_to_a_node() {
    let mut t = ThermalSettings::default();
    t.nodes.insert("N".into(), vec!["PANEL".into()]);
    t.heat_node.insert("PANEL".into(), "N".into());
    assert!(codes(&design(t.clone())).is_empty());
    t.heat_node.insert("PANEL".into(), "MISSING".into());
    assert_eq!(
        codes(&design(t)),
        [(Severity::Error, "ref.thermal_node".to_owned())]
    );
}

/// 解析マージンは温度差なので K で書く（degC は 273.15 K のずれになるので誤り）。
#[test]
fn margin_is_a_temperature_difference_in_kelvin() {
    let margin = |unit: &str| ThermalSettings {
        margin: Some(ThermalMarginSettings {
            uncertainty: Some(Quantity::new(5.0, unit)),
            warning_band: None,
        }),
        ..ThermalSettings::default()
    };
    assert!(codes(&design(margin("K"))).is_empty());
    assert_eq!(
        codes(&design(margin("degC"))),
        [(Severity::Error, "thermal.difference_unit".to_owned())]
    );
}

fn coupled(nodes: &[&str]) -> ThermalSettings {
    let mut t = ThermalSettings::default();
    for n in nodes {
        t.nodes.insert((*n).into(), Vec::new());
    }
    t
}

/// 明示の結合: 節点が無い・同じ節点どうし・同じ対を逆向きに 2 度・負の値は誤り。正しい書き方は何も出ない。
#[test]
fn explicit_couplings_are_checked() {
    let mut t = coupled(&["A", "B"]);
    t.conductive
        .entry("A".into())
        .or_default()
        .insert("B".into(), Quantity::new(0.8, "W/K"));
    t.radiative
        .entry("B".into())
        .or_default()
        .insert("A".into(), Quantity::new(0.01, "m^2"));
    assert!(codes(&design(t.clone())).is_empty());

    let mut bad = t.clone();
    bad.conductive
        .entry("B".into())
        .or_default()
        .insert("A".into(), Quantity::new(0.1, "W/K"));
    assert_eq!(
        codes(&design(bad)),
        [(Severity::Error, "thermal.coupling_duplicate".to_owned())]
    );

    let mut bad = t.clone();
    bad.conductive
        .entry("A".into())
        .or_default()
        .insert("Z".into(), Quantity::new(0.1, "W/K"));
    assert_eq!(
        codes(&design(bad)),
        [(Severity::Error, "ref.thermal_node".to_owned())]
    );

    let mut bad = t.clone();
    bad.radiative
        .entry("A".into())
        .or_default()
        .insert("A".into(), Quantity::new(0.1, "m^2"));
    assert_eq!(
        codes(&design(bad)),
        [(Severity::Error, "thermal.coupling_self".to_owned())]
    );

    let mut bad = t;
    bad.conductive
        .get_mut("A")
        .unwrap()
        .insert("B".into(), Quantity::new(-1.0, "W/K"));
    let found = fune_model::check(&design(bad));
    assert!(found.iter().any(|d| d.code == "setting.range"));
}

/// 外殻の放射率は 0 を超え 1 以下。無ければ警告（外殻は使われない）。
#[test]
fn enclosure_emissivity_is_checked() {
    let enclosure = |e: Option<f64>| ThermalSettings {
        enclosure: Some(ThermalEnclosureSettings { emissivity: e }),
        ..ThermalSettings::default()
    };
    assert!(codes(&design(enclosure(Some(0.85)))).is_empty());
    for bad in [0.0, 1.2, -0.1] {
        let found = fune_model::check(&design(enclosure(Some(bad))));
        assert!(found.iter().any(|d| d.code == "setting.range"), "{bad}");
    }
    assert_eq!(
        codes(&design(enclosure(None))),
        [(Severity::Warning, "thermal.enclosure_emissivity".to_owned())]
    );
}

/// 形態係数の放射率も同じ: 0 を超え 1 以下。無ければ警告（形態係数は使われない）。
#[test]
fn view_factor_emissivity_is_checked() {
    let view = |e: Option<f64>| ThermalSettings {
        view_factors: Some(ThermalViewFactorSettings { emissivity: e }),
        ..ThermalSettings::default()
    };
    assert!(codes(&design(view(Some(0.8)))).is_empty());
    for bad in [0.0, 1.2, -0.1] {
        let found = fune_model::check(&design(view(Some(bad))));
        assert!(found.iter().any(|d| d.code == "setting.range"), "{bad}");
    }
    assert_eq!(
        codes(&design(view(None))),
        [(
            Severity::Warning,
            "thermal.view_factors_emissivity".to_owned()
        )]
    );
}

/// 既定は 1 部品 1 節点: `[nodes]` に載せない部品は自分の ID の節点で、結合の両端と発熱の場所に使える。
/// 部品の ID でも `[nodes]` のキーでもない名前は誤り。
#[test]
fn an_unlisted_part_is_a_node_named_after_it() {
    let mut d = design(ThermalSettings::default());
    let other = Part::new("BOX");
    d.parts.insert(other.id.clone(), other);
    let t = d.analysis.thermal.as_mut().unwrap();
    t.conductive
        .entry("PANEL".into())
        .or_default()
        .insert("BOX".into(), Quantity::new(0.8, "W/K"));
    t.heat_node.insert("PANEL".into(), "BOX".into());
    assert!(codes(&d).is_empty(), "{:?}", codes(&d));
    let t = d.analysis.thermal.as_mut().unwrap();
    t.heat_node.insert("PANEL".into(), "NOPE".into());
    assert_eq!(
        codes(&d),
        [(Severity::Error, "ref.thermal_node".to_owned())]
    );
}

/// `[nodes]` のキーが、`[nodes]` に載っていない部品の ID と同じなら名前がぶつかる（誤り）。
/// その部品を自分の節点の一覧に入れれば、ぶつからない。別の節点に入れていれば誤りではないが、名前が部品を隠すので警告。
#[test]
fn a_node_named_like_an_unlisted_part_is_a_clash() {
    let clash = |nodes: &[(&str, &[&str])]| {
        let mut d = design(ThermalSettings::default());
        let other = Part::new("BOX");
        d.parts.insert(other.id.clone(), other);
        let t = d.analysis.thermal.as_mut().unwrap();
        for (n, parts) in nodes {
            t.nodes
                .insert((*n).into(), parts.iter().map(|p| (*p).into()).collect());
        }
        codes(&d)
    };
    // 節点 BOX は PANEL だけをまとめ、部品 BOX はどの節点にも載っていない
    assert_eq!(
        clash(&[("BOX", &["PANEL"])]),
        [(Severity::Error, "thermal.node_name_clash".to_owned())]
    );
    assert!(clash(&[("BOX", &["PANEL", "BOX"])]).is_empty());
    assert_eq!(
        clash(&[("BOX", &["PANEL"]), ("LUMP", &["BOX"])]),
        [(Severity::Warning, "thermal.node_shadows_part".to_owned())]
    );
}

/// 節点の名前が、別の節点にまとめた部品の ID と同じときの警告は、節点・部品・部品が入った節点を名指しする。
/// 部品ごとに自動で作られる同名の節点には出ず、部品が無い・2 つの節点に書いた、のときは元の誤りだけを出す。
#[test]
fn a_node_that_hides_a_part_of_another_node_is_a_warning() {
    let found = |nodes: &[(&str, &[&str])]| {
        let mut d = design(ThermalSettings::default());
        let other = Part::new("BOX");
        d.parts.insert(other.id.clone(), other);
        let t = d.analysis.thermal.as_mut().unwrap();
        for (n, parts) in nodes {
            t.nodes
                .insert((*n).into(), parts.iter().map(|p| (*p).into()).collect());
        }
        // 結合の端点は節点 BOX を指す（読み方は変えないので、参照の誤りにはならない）
        t.conductive
            .entry("BOX".into())
            .or_default()
            .insert("PANEL".into(), Quantity::new(0.8, "W/K"));
        fune_model::check(&d)
            .into_iter()
            .filter(|x| x.code == "thermal.node_shadows_part")
            .collect::<Vec<_>>()
    };
    let hidden = found(&[("BOX", &["PANEL"]), ("LUMP", &["BOX"])]);
    assert_eq!(hidden.len(), 1, "{hidden:?}");
    assert_eq!(hidden[0].severity, Severity::Warning);
    for text in ["Node `BOX`", "part `BOX`", "into node `LUMP`"] {
        assert!(hidden[0].message.contains(text), "{}", hidden[0].message);
    }
    assert_eq!(
        hidden[0].target.as_ref().unwrap().to_string(),
        "analysis.thermal.nodes.BOX"
    );
    assert!(found(&[]).is_empty(), "per-part nodes");
    assert!(found(&[("LUMP", &["BOX", "PANEL"])]).is_empty());
    assert!(found(&[("NOPE", &["PANEL"]), ("LUMP", &["NOPE"])]).is_empty());
    assert!(found(&[("BOX", &["BOX"]), ("LUMP", &["BOX"])]).is_empty());
}

/// 板の分け方: 1〜8 の升の数は通る。部品が無い・`[nodes]` でまとめた部品・上限（8）を超える・0・片方だけ書いた途中は、
/// それぞれ誤り・誤り・誤り・誤り・警告。
#[test]
fn subdivide_is_checked() {
    let cells = |u: Option<u32>, v: Option<u32>| ThermalSubdivideSettings { u, v };
    let with = |part: &str, c: ThermalSubdivideSettings, lump: bool| {
        let mut d = design(ThermalSettings::default());
        let other = Part::new("BOX");
        d.parts.insert(other.id.clone(), other);
        let t = d.analysis.thermal.as_mut().unwrap();
        t.subdivide.insert(part.into(), c);
        if lump {
            t.nodes
                .insert("LUMP".into(), vec!["PANEL".into(), "BOX".into()]);
        }
        codes(&d)
    };
    let ok = cells(Some(3), Some(8));
    assert!(with("PANEL", ok, false).is_empty());
    assert_eq!(
        with("NOPE", ok, false),
        [(Severity::Error, "ref.part".to_owned())]
    );
    assert_eq!(
        with("PANEL", ok, true),
        [(Severity::Error, "thermal.subdivide_lumped".to_owned())]
    );
    let cells_error = (Severity::Error, "thermal.subdivide_cells".to_owned());
    assert_eq!(
        with("PANEL", cells(Some(9), Some(2)), false),
        std::slice::from_ref(&cells_error)
    );
    assert_eq!(with("PANEL", cells(Some(0), Some(2)), false), [cells_error]);
    assert_eq!(
        with("PANEL", cells(Some(2), None), false),
        [(Severity::Warning, "thermal.subdivide_incomplete".to_owned())]
    );
}
