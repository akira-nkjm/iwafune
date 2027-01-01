//! レビュー指摘（#730）の回帰試験。

use fune_model::design::*;
use fune_model::value::{Authored, Provenance, Scalar, Value};
use fune_model::{Design, check};

fn load<T: serde::de::DeserializeOwned>(body: &str) -> T {
    toml::from_str(body).unwrap()
}

/// 値が非有限（`nan`・`inf`）の量でも、`from.source` が未定義なら出典参照の診断を出す。
#[test]
fn a_non_finite_quantity_still_reports_an_undefined_source() {
    for value in ["nan", "inf", "1.0"] {
        let mut d = Design::default();
        let net: Net = load(&format!(
            "id = 'CAN'\nkind = 'data'\n[bitrate]\nvalue = {value}\nunit = 'Mbit/s'\nfrom = {{source = 'nosuch'}}"
        ));
        d.nets.insert("CAN".into(), net);
        let hits = check(&d)
            .into_iter()
            .filter(|x| x.code == "ref.source")
            .count();
        assert_eq!(hits, 1, "value = {value}");
    }
}

/// 省略された次元は `declared_dimension` の規則（許可単位の先頭、無ければ表示単位）で導く。
/// 値の検査も、表示単位だけを持つ定義の次元不一致を誤りにする。
#[test]
fn the_value_check_derives_an_omitted_dimension_like_declared_dimension() {
    let def: AttributeDef = load("id = 'x'\nlabel = 'x'\ntype = 'scalar'\ndisplay_unit = 'kg'");
    assert_eq!(def.declared_dimension().as_deref(), Some("Mass"));
    let value = fune_model::value::Value::Scalar(fune_model::value::Scalar::new(1.0, "m"));
    let found = fune_model::check::check_value_against(&def, &value, &[]);
    assert!(found.iter().any(|f| f.1 == "unit.dimension"), "{found:?}");
}

fn flyby_maneuver(flybys: &[(&str, &str, bool)]) -> Maneuver {
    let mut body = String::from(
        "id = 'M'\ncategory = 'insertion'\nmethod = 'impulsive'\n[transfer]\ndeparture = '2028-01-01T00:00:00Z'\n",
    );
    for (b, date, sourced) in flybys {
        let from = if *sourced {
            ", from = {source = 'S1'}"
        } else {
            ""
        };
        body += &format!(
            "[[transfer.flybys]]\nbody = '{b}'\ndate = '{date}'\nmin_altitude = {{value = 300, unit = 'km'{from}}}\n"
        );
    }
    load(&body)
}

/// 全置換の出典の引き継ぎは、通過（天体と日付）が同じものだけ。先頭の通過を消しても、
/// 残った通過に消えた通過の出典が移らない。
#[test]
fn a_removed_flyby_does_not_pass_its_source_to_the_next_one() {
    let old = flyby_maneuver(&[
        ("venus", "2028-06-01T00:00:00Z", true),
        ("venus", "2029-01-01T00:00:00Z", false),
    ]);
    let new = flyby_maneuver(&[("venus", "2029-01-01T00:00:00Z", false)]);
    let kept = fune_model::design::provenance::keep_provenance(&old, &new);
    let flyby = &kept.transfer.as_ref().unwrap().flybys[0];
    assert_eq!(flyby.min_altitude.as_ref().unwrap().from, None);
    // 同じ通過が位置を変えても、自分の出典は付いてくる
    let old = flyby_maneuver(&[
        ("venus", "2028-06-01T00:00:00Z", true),
        ("venus", "2029-01-01T00:00:00Z", false),
    ]);
    let mut new = flyby_maneuver(&[
        ("venus", "2029-01-01T00:00:00Z", false),
        ("venus", "2028-06-01T00:00:00Z", false),
    ]);
    new = fune_model::design::provenance::keep_provenance(&old, &new);
    let flybys = &new.transfer.as_ref().unwrap().flybys;
    assert_eq!(flybys[0].min_altitude.as_ref().unwrap().from, None);
    assert!(flybys[1].min_altitude.as_ref().unwrap().from.is_some());
}

fn at_only(at: &str) -> Option<Provenance> {
    Some(Provenance {
        source: None,
        at: Some(at.into()),
        note: None,
    })
}

fn by_state(cells: &[(&str, f64)], from: Option<Provenance>) -> Authored<Value> {
    let m = cells
        .iter()
        .map(|(s, w)| {
            let cell = Authored {
                value: Scalar::new(*w, "W"),
                from: from.clone(),
            };
            ((*s).to_owned(), cell)
        })
        .collect();
    Authored {
        value: Value::ByState(m),
        from: None,
    }
}

/// カタログの値の出典が位置（`at`）だけでも、継承したセルは品の `source` を補い、位置は残す。
#[test]
fn inherited_cells_with_only_a_location_get_the_item_source() {
    use fune_model::resolve::resolve;
    for scalar_base in [false, true] {
        let mut d = Design::default();
        d.sources
            .insert("DS".into(), load("id = 'DS'\nkind = 'datasheet'"));
        d.attributes.insert(
            "draw".into(),
            load("id = 'draw'\nlabel = 'x'\ntype = 'scalar'\nby_state = true\ndimension = 'Power'"),
        );
        let base = if scalar_base {
            Authored {
                value: Value::Scalar(Scalar::new(2.0, "W")),
                from: at_only("p.3"),
            }
        } else {
            by_state(&[("on", 2.0), ("off", 1.0)], at_only("p.3"))
        };
        let item = CatalogItem {
            id: "local/c".into(),
            kind: "k".into(),
            label: None,
            label_en: None,
            manufacturer: None,
            part_number: None,
            maturity: None,
            tags: vec![],
            datasheet: None,
            source: Some("DS".into()),
            attr: [("draw".into(), base)].into(),
            ports: Default::default(),
        };
        d.kinds.insert(
            "k".into(),
            load("id = 'k'\nlabel = 'k'\nstates = ['on', 'off']"),
        );
        d.catalog.insert(item.id.clone(), item);
        let mut p = Part::new("P");
        p.catalog = Some("local/c".into());
        p.attr.insert("draw".into(), by_state(&[("on", 3.0)], None));
        d.parts.insert("P".into(), p);
        let resolved = resolve(&d);
        let Some(Value::ByState(cells)) = &resolved.parts["P"].attr["draw"].authored else {
            panic!("by state");
        };
        let from = cells["off"].from.as_ref().expect("from");
        assert_eq!(
            from.source.as_deref(),
            Some("DS"),
            "scalar_base={scalar_base}"
        );
        assert_eq!(from.at.as_deref(), Some("p.3"));
    }
}
