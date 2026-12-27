//! 解決済みの値・書かれた量 → 表示用の型。表示文字列はすべて `crate::units`（中身は `sat_units::format`）で作る。

use crate::dto::{NozzleView, QuantityView, StateBounds, ValueData, ValueView};
use crate::units::{
    is_named_dimension, number_text, quantity_auto, quantity_from_authored, quantity_from_si,
};
use fune_model::resolve::{ResolvedValue, SiScalar, SiValue};
use fune_model::value::{Nozzle, Quantity, Value, quantity_to_text, value_to_text, vector_to_text};
use std::collections::BTreeMap;

/// 書かれた量 `{ value, unit }` を表示用に（表示は書かれた単位のまま）。単位が読めなければ数値と単位をそのまま出す。
pub(crate) fn authored_quantity(q: &Quantity, dimension: Option<&str>) -> QuantityView {
    quantity_from_authored(q.value, &q.unit, dimension).unwrap_or_else(|_| QuantityView {
        value: q.value,
        unit: q.unit.clone(),
        si: q.value,
        dimension: dimension.unwrap_or_default().to_owned(),
        display: format!("{} {}", number_text(q.value), q.unit),
    })
}

/// SI 値を、次元名があれば自動の単位で、無ければ（名前の無い組立次元なら）表示単位で整形する。
/// 表示単位も無ければ SI の組立単位の式を付ける。単位なしの数値にはしない。
fn si_view(si: f64, rv: &ResolvedValue) -> QuantityView {
    match rv.dimension.as_deref() {
        Some(d) if is_named_dimension(d) => quantity_auto(si, d),
        d => quantity_from_si(si, Some(rv.display_unit.as_str()), d),
    }
}

/// 解決済みの値 1 つを表示用に。
pub(crate) fn value_view(attr: &str, rv: &ResolvedValue) -> ValueView {
    let value = match rv.value.get() {
        // 単位の誤りなどで読めないノズルも、書かれたままの行を見せて直せるようにする
        None => match &rv.authored {
            Some(Value::Nozzles(n)) => nozzles_data(n),
            _ => ValueData::Unset,
        },
        Some(v) => value_data(v, rv),
    };
    let display = display_of(&value);
    ValueView {
        attr: attr.to_owned(),
        value,
        display,
        input_text: match &rv.authored {
            Some(v @ (Value::Vec3(_) | Value::Nozzles(_))) => value_to_text(v),
            _ => None,
        },
        origin: rv.origin,
        evidence: rv.evidence,
        source: rv.from.as_ref().and_then(|f| f.source.clone()),
        note: rv.from.as_ref().and_then(|f| f.note.clone()),
        file: rv.loc.as_ref().map(|l| l.file.clone()),
        line: rv.loc.as_ref().and_then(|l| l.line),
    }
}

fn scalar_data(s: &SiScalar, rv: &ResolvedValue) -> ValueData {
    ValueData::Scalar {
        nominal: si_view(s.value, rv),
        min: s.min.map(|v| si_view(v, rv)),
        max: s.max.map(|v| si_view(v, rv)),
    }
}

/// 状態ごとの値（状態ごとに書かれた下限・上限は `bounds` に残す）。
fn by_state_data(m: &BTreeMap<String, SiScalar>, rv: &ResolvedValue) -> ValueData {
    let states = m
        .iter()
        .map(|(state, s)| (state.clone(), si_view(s.value, rv)))
        .collect();
    let bounds: BTreeMap<String, StateBounds> = m
        .iter()
        .filter(|(_, s)| s.min.is_some() || s.max.is_some())
        .map(|(state, s)| {
            let bounds = StateBounds {
                min: s.min.map(|v| si_view(v, rv)),
                max: s.max.map(|v| si_view(v, rv)),
            };
            (state.clone(), bounds)
        })
        .collect();
    let representative = representative_state(&states);
    ValueData::ByState {
        states,
        bounds: (!bounds.is_empty()).then_some(bounds),
        representative,
    }
}

/// 一覧の表に出す代表の状態（`on` があれば `on`、無ければ SI 値が最大の状態）。
fn representative_state(states: &BTreeMap<String, QuantityView>) -> Option<String> {
    if states.contains_key("on") {
        return Some("on".to_owned());
    }
    states
        .iter()
        .max_by(|a, b| a.1.si.total_cmp(&b.1.si))
        .map(|(s, _)| s.clone())
}

fn nozzles_data(nozzles: &BTreeMap<String, Nozzle>) -> ValueData {
    ValueData::Nozzles {
        nozzles: nozzles.iter().map(nozzle_view).collect(),
    }
}

fn nozzle_view((name, n): (&String, &Nozzle)) -> NozzleView {
    NozzleView {
        name: name.clone(),
        exhaust: vector_to_text(&n.exhaust),
        position: n.position.as_ref().map(vector_to_text),
        half_angle: n.half_angle.as_ref().map(quantity_to_text),
    }
}

fn value_data(v: &SiValue, rv: &ResolvedValue) -> ValueData {
    match v {
        SiValue::Scalar(s) => scalar_data(s, rv),
        SiValue::ByState(m) => by_state_data(m, rv),
        SiValue::Vec3(si) => {
            let (x, y, z, unit, frame) = match &rv.authored {
                Some(Value::Vec3(a)) => (
                    a.x,
                    a.y,
                    a.z,
                    a.unit.clone().unwrap_or_default(),
                    a.frame.clone(),
                ),
                _ => (si[0], si[1], si[2], String::new(), None),
            };
            ValueData::Vector {
                x,
                y,
                z,
                unit,
                si: *si,
                frame,
            }
        }
        SiValue::Quat([w, x, y, z]) => ValueData::Quat {
            w: *w,
            x: *x,
            y: *y,
            z: *z,
        },
        SiValue::Tensor3(m) => ValueData::Tensor {
            m: *m,
            unit: rv.display_unit.clone(),
        },
        SiValue::Range { min, max } => ValueData::Range {
            min: si_view(*min, rv),
            max: si_view(*max, rv),
        },
        SiValue::Curve { at, values } => {
            let (at_unit, unit, shown_at, shown_values) = match &rv.authored {
                Some(Value::Curve(c)) => (
                    c.at_unit.clone(),
                    c.unit.clone(),
                    c.at.clone(),
                    c.values.clone(),
                ),
                _ => (String::new(), String::new(), at.clone(), values.clone()),
            };
            ValueData::Curve {
                at: shown_at,
                at_unit,
                values: shown_values,
                unit,
                si_at: at.clone(),
                si_values: values.clone(),
            }
        }
        SiValue::Nozzles(_) => match &rv.authored {
            Some(Value::Nozzles(n)) => nozzles_data(n),
            _ => ValueData::Unset,
        },
        SiValue::Enum(s) => ValueData::Enum { value: s.clone() },
        SiValue::Bool(b) => ValueData::Bool { value: *b },
        SiValue::Text(s) => ValueData::Text { value: s.clone() },
        SiValue::Table(s) => ValueData::Table { id: s.clone() },
    }
}

/// 公称値の表示に、書かれた下限・上限（`(下限 … 上限)`。片方だけなら書かれていない側は `—`）を添える。
fn with_bounds(nominal: &str, min: &Option<QuantityView>, max: &Option<QuantityView>) -> String {
    match (min, max) {
        (None, None) => nominal.to_owned(),
        (lo, hi) => format!(
            "{nominal} ({} … {})",
            lo.as_ref().map_or("—", |q| q.display.as_str()),
            hi.as_ref().map_or("—", |q| q.display.as_str())
        ),
    }
}

/// 値の表示文字列。未設定なら None（「未設定」の文言は CLI と Web が作る。`ValueData::Unset` が構造）。
pub(crate) fn display_of(v: &ValueData) -> Option<String> {
    Some(match v {
        ValueData::Unset => return None,
        ValueData::Scalar { nominal, min, max } => with_bounds(&nominal.display, min, max),
        ValueData::ByState { states, bounds, .. } => states
            .iter()
            .map(|(s, q)| match bounds.as_ref().and_then(|b| b.get(s)) {
                Some(b) => format!("{s} {}", with_bounds(&q.display, &b.min, &b.max)),
                None => format!("{s} {}", q.display),
            })
            .collect::<Vec<_>>()
            .join(" / "),
        ValueData::Vector { x, y, z, unit, .. } => {
            let n = |v: &f64| number_text(*v);
            let body = format!("({}, {}, {})", n(x), n(y), n(z));
            if unit.is_empty() {
                body
            } else {
                format!("{body} {unit}")
            }
        }
        ValueData::Quat { w, x, y, z } => format!(
            "[{}, {}, {}, {}]",
            number_text(*w),
            number_text(*x),
            number_text(*y),
            number_text(*z)
        ),
        ValueData::Tensor { .. } => "3×3".to_owned(),
        ValueData::Nozzles { nozzles } => nozzles
            .iter()
            .map(|n| {
                let rest = [&n.position, &n.half_angle].into_iter().flatten();
                let fields: Vec<&str> = std::iter::once(&n.exhaust)
                    .chain(rest)
                    .map(String::as_str)
                    .collect();
                format!("{}: {}", n.name, fields.join(", "))
            })
            .collect::<Vec<_>>()
            .join(" / "),
        ValueData::Range { min, max } => format!("{} … {}", min.display, max.display),
        ValueData::Curve {
            at,
            at_unit,
            values,
            unit,
            ..
        } => {
            let points = at
                .iter()
                .zip(values)
                .map(|(a, v)| format!("{}: {}", number_text(*a), number_text(*v)))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{points} ({at_unit} → {unit})")
        }
        ValueData::Enum { value } | ValueData::Text { value } => value.clone(),
        ValueData::Bool { value } => value.to_string(),
        ValueData::Table { id } => format!("table:{id}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fune_model::resolve::{ResolvedValue, SiScalar, SiValue};

    /// 単位の違うノズルも、書かれた行を返す（直せるように）。座標系を書いた値は、欄に入れる文字列を返さない。
    #[test]
    fn authored_nozzles_are_shown_and_frames_block_typing() {
        use fune_model::value::{ValueType, value_from_text};
        let view = |v: Value| {
            let rv = ResolvedValue {
                value: fune_model::resolve::Cell::Unset,
                origin: fune_model::resolve::Origin::Override,
                evidence: fune_model::resolve::Evidence::Unsourced,
                dimension: None,
                display_unit: String::new(),
                authored: Some(v),
                malformed: false,
                from: None,
                loc: None,
            };
            value_view("nozzles", &rv)
        };
        let text = "a: exhaust 0 0 -1, position 1 2 3 kg";
        let v = value_from_text(text, ValueType::Nozzles).unwrap();
        let shown = view(v.clone());
        assert_eq!(shown.input_text.as_deref(), Some(text));
        let ValueData::Nozzles { nozzles } = shown.value else {
            panic!("nozzles")
        };
        assert_eq!(nozzles[0].position.as_deref(), Some("1 2 3 kg"));
        let Value::Nozzles(mut n) = v else { panic!() };
        n.get_mut("a").unwrap().exhaust.frame = Some("part".into());
        assert_eq!(view(Value::Nozzles(n)).input_text, None);
    }

    /// 状態ごとの値に書いた下限・上限は、状態ごとに API の値に残り、表示文字列にも出る（書いていない状態は出ない）。
    #[test]
    fn by_state_bounds_reach_the_view() {
        let rv = ResolvedValue {
            value: fune_model::resolve::Cell::Unset,
            origin: fune_model::resolve::Origin::Unset,
            evidence: fune_model::resolve::Evidence::Unsourced,
            dimension: Some("Power".into()),
            display_unit: "W".into(),
            authored: None,
            from: None,
            loc: None,
            malformed: false,
        };
        let scalar = |value, min, max| SiScalar { value, min, max };
        let m = BTreeMap::from([
            ("idle".to_owned(), scalar(1.0, None, None)),
            ("on".to_owned(), scalar(2.0, Some(1.5), Some(2.5))),
        ]);
        let plain = BTreeMap::from([("on".to_owned(), scalar(2.0, None, None))]);
        let ValueData::ByState { bounds, .. } = value_data(&SiValue::ByState(plain), &rv) else {
            panic!()
        };
        assert!(bounds.is_none());
        let ValueData::ByState {
            states,
            bounds,
            representative,
        } = value_data(&SiValue::ByState(m), &rv)
        else {
            panic!()
        };
        assert_eq!(states.len(), 2);
        assert_eq!(representative.as_deref(), Some("on"));
        let bounds = bounds.unwrap();
        assert_eq!(bounds.len(), 1);
        let on = &bounds["on"];
        assert_eq!(on.min.as_ref().map(|q| q.si), Some(1.5));
        assert_eq!(on.max.as_ref().map(|q| q.si), Some(2.5));
        let shown = display_of(&ValueData::ByState {
            states,
            bounds: Some(bounds),
            representative,
        })
        .unwrap();
        assert!(
            shown.starts_with("idle 1.00 W / on 2.00 W (1.50 W … 2.50 W)"),
            "{shown}"
        );
    }

    #[test]
    fn representative_state_is_on_else_the_largest() {
        let q = |si: f64| quantity_auto(si, "Power");
        let no_on = BTreeMap::from([("idle".to_owned(), q(1.0)), ("peak".to_owned(), q(5.0))]);
        assert_eq!(representative_state(&no_on).as_deref(), Some("peak"));
        let with_on = BTreeMap::from([("on".to_owned(), q(1.0)), ("peak".to_owned(), q(5.0))]);
        assert_eq!(representative_state(&with_on).as_deref(), Some("on"));
        assert_eq!(representative_state(&BTreeMap::new()), None);
    }

    /// 名前の無い組立次元（mV/K）でも、表示単位で単位付きに出る。表示単位が無ければ SI の組立単位を付ける。
    #[test]
    fn unnamed_dimension_keeps_its_unit() {
        let rv = |display_unit: &str| ResolvedValue {
            value: fune_model::resolve::Cell::Unset,
            origin: fune_model::resolve::Origin::Unset,
            evidence: fune_model::resolve::Evidence::Unsourced,
            dimension: Some("m^2*kg/(s^3*A*K)".into()),
            display_unit: display_unit.into(),
            authored: None,
            from: None,
            loc: None,
            malformed: false,
        };
        assert_eq!(si_view(-0.00666, &rv("mV/K")).display, "-6.66 mV/K");
        assert_eq!(si_view(2e-6, &rv("µA/K")).display, "2.00 µA/K");
        let bare = si_view(-0.00666, &rv("")).display;
        assert!(bare.contains('K'), "{bare}");
        let named = ResolvedValue {
            dimension: Some("Power".into()),
            ..rv("W")
        };
        assert_eq!(si_view(2.0, &named).display, "2.00 W");
    }
}
