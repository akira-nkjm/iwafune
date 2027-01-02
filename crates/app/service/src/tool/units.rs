//! 単位の表。値を受け取る側が、設計の単位の読み方を自分で持たずに済むよう、`sat-units` の記号をすべて渡す。

use serde::Serialize;
use std::collections::BTreeMap;

/// 記号 1 つの換算。線形の単位は `SI = 値 × scale + offset`、対数の単位は `SI = scale × 10^(値 / log)`。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UnitEntry {
    pub scale: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub offset: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log: Option<f64>,
    /// 次元の指数（長さ・質量・時間・電流・温度・物質量・光度・角度・情報量の順）
    pub dim: Vec<i8>,
    /// 接頭辞を除いた記号（接頭辞が無ければ書かない）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<&'static str>,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde の `skip_serializing_if` は参照を渡す
fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

/// 記号（接頭辞を付けたものを含む）→ 換算。
pub fn unit_table() -> BTreeMap<String, UnitEntry> {
    sat_units::unit_symbols()
        .map(|s| {
            let entry = UnitEntry {
                scale: s.unit.scale(),
                offset: s.unit.offset(),
                log: s.unit.log_factor(),
                // 記号の次元の指数はどれも整数（テストで確かめる）
                dim: s
                    .unit
                    .dimension()
                    .exponents()
                    .map(|e| e.numerator())
                    .to_vec(),
                base: (!s.prefix.is_empty()).then_some(s.base),
            };
            (format!("{}{}", s.prefix, s.base), entry)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_exponents_of_a_symbol_are_integers() {
        for s in sat_units::unit_symbols() {
            let whole = s
                .unit
                .dimension()
                .exponents()
                .iter()
                .all(|e| e.denominator() == 1);
            assert!(whole, "{}{}", s.prefix, s.base);
        }
    }
}
