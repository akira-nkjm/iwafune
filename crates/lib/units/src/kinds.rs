//! 次元が同じで意味の違う量（トルクとエネルギー・温度差と温度・吸収線量と比エネルギー）の区別。**その規則はここだけ。**
//!
//! 次元の指数だけでは区別できないので、量の名前ごとに、その量の単位には現れない記号を決めておく（[`excluded_symbols`]）。
//! 判定は綴りで行うので、どちらの量にも使える書き方（`kg*m^2/s^2`・`J/kg`）はどちらとしても通る。すべての取り違えを見つけるものではない。

use crate::parse::{base_symbol, dimension_name_eq};
#[cfg(feature = "alloc")]
use crate::{Dimension, NAMED_UNIT_SYMBOLS};
use crate::{Unit, UnitError, named_dimensions, named_unit, parse_dimension, parse_unit};

/// 量の名前と、その量の単位には現れない記号（接頭辞を除いた記号）。
const EXCLUDED: &[(&str, &[&str])] = &[
    ("TemperatureDifference", &["degC", "degF"]),
    ("Torque", &["J", "Wh", "eV", "W"]),
    ("Energy", &["N"]),
    ("AbsorbedDose", &["m", "au", "AU"]),
    ("SpecificEnergy", &["Gy", "Sv"]),
];

/// 量 `dimension`（次元名）の単位には使えない記号。同じ次元の別の量が無ければ空。
#[must_use]
pub fn excluded_symbols(dimension: &str) -> &'static [&'static str] {
    EXCLUDED
        .iter()
        .find(|(name, _)| dimension_name_eq(name, dimension))
        .map_or(&[], |(_, symbols)| symbols)
}

/// 単位式を、量 `dimension`（次元名）の単位として読む。次元が違えば [`UnitError::DimensionMismatch`]、
/// 次元は同じでも別の量の記号を含めば [`UnitError::OtherQuantity`]。
pub fn parse_unit_of(input: &str, dimension: &str) -> Result<Unit, UnitError> {
    let unit = parse_unit(input)?;
    if !unit
        .dimension()
        .is_compatible_with(parse_dimension(dimension)?)
    {
        return Err(UnitError::DimensionMismatch);
    }
    let excluded = excluded_symbols(dimension);
    if symbols_in(input).any(|s| excluded.contains(&s)) {
        return Err(UnitError::OtherQuantity);
    }
    Ok(unit)
}

/// 単位式に現れる記号（接頭辞を除く。冪の数字は含まない）。
fn symbols_in(input: &str) -> impl Iterator<Item = &str> {
    let input = input.trim();
    // `dB/K` は `/` を含む 1 個の記号
    let whole = named_unit(input).is_some();
    input
        .split(move |c| !whole && matches!(c, '*' | '/' | '^' | '(' | ')'))
        .filter_map(|token| base_symbol(token.trim()))
}

/// `units` のどれを単位にしてもよい量の名前（[`named_dimensions`] の順）。次元が同じ別の量と区別できないときは 2 つ以上になる。
pub fn quantities_with_units<'a, I>(units: I) -> impl Iterator<Item = &'static str>
where
    I: IntoIterator<Item = &'a str> + Clone,
{
    named_dimensions()
        .iter()
        .map(|(name, _)| *name)
        .filter(move |name| {
            units
                .clone()
                .into_iter()
                .all(|u| parse_unit_of(u, name).is_ok())
        })
}

/// 量 `dimension`（次元名か単位式）の SI の単位の書き方。`N*m`・`W` のような慣用の単位があればそれ、無ければ基本単位の式。
/// 換算はどちらも同じ（倍率 1）で、[`parse_unit_of`] で同じ量として読める。
#[cfg(feature = "alloc")]
pub fn si_unit_of(dimension: &str) -> Result<alloc::string::String, UnitError> {
    let dim = parse_dimension(dimension)
        .or_else(|_| parse_unit(dimension).map(|unit| unit.dimension()))?;
    let coherent = |u: &&'static str| {
        parse_unit_of(u, dimension).is_ok_and(|unit| unit.is_linear() && unit.scale() == 1.0)
    };
    let usual = crate::format::display_units(dimension)
        .into_iter()
        .flatten()
        .chain(NAMED_UNIT_SYMBOLS.iter().copied())
        .find(coherent);
    Ok(match usual {
        Some(unit) if dim != Dimension::DIMENSIONLESS => unit.into(),
        _ => crate::format::si_unit_expression(dim),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::vec::Vec;

    fn names(units: &[&str]) -> Vec<&'static str> {
        quantities_with_units(units.iter().copied()).collect()
    }

    #[test]
    fn a_unit_of_the_other_quantity_is_refused() {
        for (unit, right, wrong) in [
            ("mN*m", "Torque", "Energy"),
            ("kJ", "Energy", "Torque"),
            ("W*h", "Energy", "Torque"),
            ("mWh", "Energy", "Torque"),
            ("degC", "Temperature", "temperature_difference"),
            ("krad", "", ""),
            ("km^2/s^2", "SpecificEnergy", "AbsorbedDose"),
            ("mGy", "AbsorbedDose", "SpecificEnergy"),
        ] {
            if right.is_empty() {
                assert_eq!(
                    parse_unit_of(unit, "Angle"),
                    Err(UnitError::AmbiguousRadian)
                );
                continue;
            }
            assert_eq!(parse_unit_of(unit, right), parse_unit(unit), "{unit}");
            assert_eq!(
                parse_unit_of(unit, wrong),
                Err(UnitError::OtherQuantity),
                "{unit}"
            );
        }
        // どちらにも使える書き方は通す。接頭辞や冪を別の記号と取り違えない
        for (unit, name) in [
            ("kg*m^2/s^2", "Torque"),
            ("kg*m^2/s^2", "Energy"),
            ("J/kg", "AbsorbedDose"),
            ("nJ", "Energy"),
            ("mK", "TemperatureDifference"),
        ] {
            assert!(parse_unit_of(unit, name).is_ok(), "{unit} as {name}");
        }
        assert_eq!(
            parse_unit_of("kg", "Torque"),
            Err(UnitError::DimensionMismatch)
        );
    }

    #[test]
    fn units_tell_the_quantity_when_their_spelling_does() {
        assert_eq!(names(&["N*m", "mN*m"]), ["Torque"]);
        assert_eq!(names(&["Wh", "J"]), ["Energy"]);
        assert_eq!(names(&["degC", "K"]), ["Temperature"]);
        assert_eq!(names(&["kg"]), ["Mass"]);
        assert_eq!(names(&["K"]), ["Temperature", "TemperatureDifference"]);
        assert_eq!(names(&["J/kg"]), ["SpecificEnergy", "AbsorbedDose"]);
        assert!(names(&["kg/m"]).is_empty());
    }

    /// どの量の SI の単位も、その量の単位として読めて、換算しない。
    #[test]
    fn the_si_unit_of_a_quantity_reads_back_as_that_quantity() {
        for (name, _) in named_dimensions() {
            let unit = si_unit_of(name).unwrap();
            let parsed = parse_unit_of(&unit, name);
            assert!(
                parsed.is_ok_and(|u| u.is_linear() && u.scale() == 1.0),
                "{name}: {unit}"
            );
        }
        for (name, unit) in [
            ("Torque", "N*m"),
            ("Energy", "J"),
            ("Dimensionless", ""),
            ("AbsorbedDose", "Gy"),
            ("kg/m", "kg/m"),
        ] {
            assert_eq!(si_unit_of(name).as_deref(), Ok(unit));
        }
        assert!(si_unit_of("Bogus").is_err());
    }

    /// 次元が同じ名前の組は、どれも少なくとも片方に使えない記号がある（組が増えたのに表を直し忘れるのを防ぐ）。
    #[test]
    fn every_pair_of_names_with_one_dimension_can_be_told_apart() {
        let all = named_dimensions();
        for (i, (a, dim)) in all.iter().enumerate() {
            for (b, other) in &all[i + 1..] {
                if dim == other {
                    assert!(
                        !excluded_symbols(a).is_empty() || !excluded_symbols(b).is_empty(),
                        "{a} and {b}"
                    );
                }
            }
        }
        for (name, symbols) in EXCLUDED {
            assert!(all.iter().any(|(n, _)| n == name), "{name}");
            assert!(symbols.iter().all(|s| named_unit(s).is_some()), "{name}");
        }
    }
}
