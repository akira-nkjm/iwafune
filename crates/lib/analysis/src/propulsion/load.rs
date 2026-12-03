//! 推薬の搭載量が「書いた量」か「必要な量」か（どの量が効くかの唯一の置き場）。
//!
//! - タンクに書いた搭載量（`PropellantTank::loaded`）が 1 つでもあれば **書いた量**: マヌーバの列は乾燥質量 + 書いた搭載量の合計から始まり
//!   （`sequence::iterate`）、各マヌーバがそこから推薬を引く。書いていないタンクは空（0）として数える。
//!   書いたタンクと書かないタンクが混ざるときは、`propulsion.propellant` が、必要な推薬があるのに書いていないタンクを違反にする。
//! - どのタンクにも書いてなければ **必要な量**: 列の初期質量は、最後に乾燥質量 + 残る推薬が残る質量（これまでと同じ）。

use super::input::PropulsionInput;
use serde::{Deserialize, Serialize};

/// 搭載量の決め方。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum LoadBasis {
    /// タンクに書いた搭載量
    Written,
    /// マヌーバの列が必要とする量（書いてない）
    Required,
}

/// 書いた搭載量の合計 [kg]（書いたタンクが 1 つも無ければ `None`。書いてないタンクは 0 として数える）。
pub(super) fn written_total_kg(input: &PropulsionInput) -> Option<f64> {
    written_total(input.tanks.iter().filter_map(|t| t.loaded)).map(sat_units::typed::Qty::value)
}

/// 書いた搭載量の合計。値のないタンクは含めない。
pub fn written_total(
    loads: impl Iterator<Item = sat_units::typed::Qty<sat_units::typed::Mass>>,
) -> Option<sat_units::typed::Qty<sat_units::typed::Mass>> {
    let mut loads = loads.peekable();
    loads.peek()?;
    Some(sat_units::typed::Qty::from_raw(
        loads.map(sat_units::typed::Qty::value).sum(),
    ))
}

/// 搭載量の決め方。
pub(super) fn basis(input: &PropulsionInput) -> LoadBasis {
    if written_total_kg(input).is_some() {
        LoadBasis::Written
    } else {
        LoadBasis::Required
    }
}
