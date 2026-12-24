//! ノズルの文字列を読む（書くのは [`super::write`]）。

use super::parts::{parse_vector, quantity_from_text};
use crate::value::ValueError;
use crate::value::nozzle::{EXHAUST, HALF_ANGLE, Nozzle, POSITION, name_problem};
use std::collections::BTreeMap;

/// `"straight: exhaust 0 0 -1, position 20 0 -50 mm, half_angle 20 deg; tilted: exhaust 0 0.6 -0.8"` → ノズル。
/// ノズルは `;` で区切り、欄は名前の語で始まる（順は問わない。`exhaust` は必須。間のカンマは無くてもよい）。
pub fn nozzles_from_text(text: &str) -> Result<BTreeMap<String, Nozzle>, ValueError> {
    let mut out = BTreeMap::new();
    for one in text.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let syntax = |why: &str| ValueError::Syntax(format!("{one} ({why})"));
        let (name, body) = one.split_once(':').ok_or_else(|| {
            syntax("write a nozzle as `name: exhaust x y z, position x y z mm, half_angle 20 deg`")
        })?;
        let name = name.trim();
        if let Some(problem) = name_problem(name) {
            return Err(syntax(&problem));
        }
        let nozzle = nozzle_from_text(body).map_err(|e| match e {
            ValueError::Syntax(why) => syntax(&why),
            other => other,
        })?;
        if out.insert(name.to_owned(), nozzle).is_some() {
            return Err(syntax("the name is used twice"));
        }
    }
    if out.is_empty() {
        return Err(ValueError::Syntax(text.to_owned()));
    }
    Ok(out)
}

/// ノズル 1 本の欄（名前の後ろ）。
fn nozzle_from_text(body: &str) -> Result<Nozzle, ValueError> {
    let separator = |c: char| c.is_whitespace() || c == ',';
    let mut fields: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut current = None;
    for word in body.split(separator).filter(|w| !w.is_empty()) {
        if [EXHAUST, POSITION, HALF_ANGLE].contains(&word) {
            if fields.insert(word, Vec::new()).is_some() {
                return Err(ValueError::Syntax(format!("`{word}` is given twice")));
            }
            current = Some(word);
        } else {
            current
                .and_then(|k| fields.get_mut(k))
                .ok_or_else(|| {
                    ValueError::Syntax(format!(
                        "`{word}` is not one of {EXHAUST}, {POSITION}, {HALF_ANGLE}"
                    ))
                })?
                .push(word);
        }
    }
    let field = |k: &str| fields.get(k).map(|words| words.join(" "));
    Ok(Nozzle {
        exhaust: parse_vector(
            &field(EXHAUST).ok_or_else(|| ValueError::Syntax(format!("`{EXHAUST}` is missing")))?,
        )?,
        position: field(POSITION).map(|t| parse_vector(&t)).transpose()?,
        half_angle: field(HALF_ANGLE)
            .map(|t| quantity_from_text(&t))
            .transpose()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::nozzle::si_nozzles;
    use crate::value::text::write::nozzles_to_text;

    const TEXT: &str = "straight: exhaust 0 0 -1, position 20 0 -50 mm, half_angle 20 deg; tilted: exhaust 0 0.6 -0.8";

    #[test]
    fn text_round_trips_and_field_order_and_commas_are_free() {
        let n = nozzles_from_text(TEXT).unwrap();
        assert_eq!(nozzles_to_text(&n), TEXT);
        let loose = nozzles_from_text(
            "tilted: exhaust 0, 0.6, -0.8; straight: half_angle 20 deg position 20 0 -50 mm exhaust 0 0 -1;",
        );
        assert_eq!(loose.unwrap(), n);
    }

    #[test]
    fn unreadable_text_is_refused() {
        for bad in [
            "",
            "0 0 -1",
            "a: 0 0 -1",
            "a: position 0 0 0 mm",
            "a: exhaust 0 0",
            "a: exhaust 0 0 1 exhaust 0 0 1",
            "a: exhaust 0 0 1; a: exhaust 0 0 1",
            "from: exhaust 0 0 1",
            "1a: exhaust 0 0 1",
            "a: exhaust 0 0 1, half_angle wide",
        ] {
            assert!(nozzles_from_text(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn si_values_check_the_dimensions() {
        let si = si_nozzles(&nozzles_from_text(TEXT).unwrap()).unwrap();
        let s = &si["straight"];
        let p = s.position.unwrap();
        assert!((p[0] - 0.02).abs() < 1e-12 && (p[2] + 0.05).abs() < 1e-12);
        assert!((s.half_angle.unwrap() - 20f64.to_radians()).abs() < 1e-12);
        assert_eq!(
            (si["tilted"].position, si["tilted"].half_angle),
            (None, None)
        );
        for bad in [
            "a: exhaust 0 0 1 mm",
            "a: exhaust 0 0 1, position 1 2 3",
            "a: exhaust 0 0 1, position 1 2 3 kg",
            "a: exhaust 0 0 1, half_angle 3 mm",
        ] {
            assert!(
                si_nozzles(&nozzles_from_text(bad).unwrap()).is_err(),
                "{bad}"
            );
        }
    }
}
