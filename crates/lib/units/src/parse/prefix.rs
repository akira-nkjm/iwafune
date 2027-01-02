//! SI 接頭辞の表と、接頭辞を付けてよい単位の規則。**接頭辞の読み方はここだけ。**
//!
//! 規則（[`split_prefix`]）:
//! - 完全一致する記号（`m`・`min`・`h`・`T`・`G` など）は [`crate::named_unit`] が先に引くので、接頭辞としては読まない。
//!   したがって `h` は時間、`T` はテスラ、`m` はメートルのまま。接頭辞は完全一致が無かった綴りにだけ使う。
//! - 接頭辞は 1 文字で、先頭の文字はどれも異なる（最長一致の曖昧さは無い）。`da`・`P`・`E` などは持たない
//!   （`Pa` はパスカルの完全一致で、`P`（ペタ）と読む余地を作らない）。
//! - 接頭辞を付けてよいのは [`accepts_prefix`] の単位だけ。すでに接頭辞を含む記号（`kg`・`mAh`・`mL`・`nT`・`uT`・`kbps`）、
//!   倍率の無い記号（`one`・`1`・`%`・`ppm`）、時間の慣用単位（`min`・`h`・`d`・`day`）、`rpm`・`atm`・`arcmin` には付けない
//!   （`kkg`・`mmAh`・`k1`・`kh` は拒否）。
//! - 倍率 100 の `h`（ヘクト）は `hPa`・`hL` に限る。`hm`・`hs` のような綴りは時間の `h` との取り違えになりやすいため。

use crate::{NAMED_UNIT_SYMBOLS, Unit, UnitError, named_unit};

/// 接頭辞の記号と倍率。大きい順（先頭の文字はすべて異なる）。
const PREFIXES: [(&str, f64); 12] = [
    ("T", 1e12),
    ("G", 1e9),
    ("M", 1e6),
    ("k", 1e3),
    ("h", 1e2),
    ("c", 1e-2),
    ("m", 1e-3),
    ("µ", 1e-6),
    ("u", 1e-6),
    ("n", 1e-9),
    ("p", 1e-12),
    ("f", 1e-15),
];

/// 接頭辞を付けてはいけない記号。表の記号（[`crate::NAMED_UNIT_SYMBOLS`]）のうち、これ以外には付けてよい。
///
/// affine 単位（`degC`・`degF`）と対数単位（`dB` など）はここに含めない。これらは接頭辞を付けると
/// 専用のエラー（[`crate::UnitError::AffineInArithmetic`]・[`crate::UnitError::LogarithmicInArithmetic`]）にする。
pub(super) const NO_PREFIX: &[&str] = &[
    // 倍率の無い記号・比
    "one", "1", "%", "ppm", //
    // すでに接頭辞を含む記号
    "kg", "mAh", "mL", "nT", "uT", "kbps", //
    // 時間の慣用単位・回転数・気圧・分角
    "min", "h", "d", "day", "rpm", "atm", "arcmin",
];

/// ヘクトを付けてよい単位。
const HECTO_UNITS: &[&str] = &["Pa", "L"];

/// 記号 `rest` に接頭辞 `prefix` を付けてよいか（`rest` は表にある記号）。
pub(super) fn accepts_prefix(prefix: &str, rest: &str) -> bool {
    if NO_PREFIX.contains(&rest) {
        return false;
    }
    prefix != "h" || HECTO_UNITS.contains(&rest)
}

/// 記号の先頭の接頭辞を取り出す。`(接頭辞, 倍率, 残り)`。接頭辞が無ければ `None`。
pub(super) fn split_prefix(symbol: &str) -> Option<(&'static str, f64, &str)> {
    PREFIXES.iter().find_map(|&(prefix, factor)| {
        symbol
            .strip_prefix(prefix)
            .map(|rest| (prefix, factor, rest))
    })
}

/// 接頭辞まで含めた記号 1 個（[`unit_symbols`]）。綴りは `prefix` と `base` をつないだもの。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitSymbol {
    /// 接頭辞（無ければ空）
    pub prefix: &'static str,
    /// 接頭辞を除いた記号
    pub base: &'static str,
    /// 単位
    pub unit: Unit,
}

/// 読める記号のすべて（表の記号と、それに接頭辞を付けたもの）。式を自分で読む外部のプログラムへ、表として渡すためのもの。
pub fn unit_symbols() -> impl Iterator<Item = UnitSymbol> {
    let plain = NAMED_UNIT_SYMBOLS.iter().filter_map(|&base| {
        named_unit(base).map(|unit| UnitSymbol {
            prefix: "",
            base,
            unit,
        })
    });
    let prefixed = PREFIXES.iter().flat_map(|&(prefix, factor)| {
        NAMED_UNIT_SYMBOLS.iter().filter_map(move |&base| {
            let unit = prefixed_unit(prefix, factor, base).ok()?;
            (!is_named(prefix, base)).then_some(UnitSymbol { prefix, base, unit })
        })
    });
    plain.chain(prefixed)
}

/// `prefix` と `base` をつないだ綴りが、表の記号そのものか（`m` + `in` ではなく `min` のように、表の記号を先に読む）。
fn is_named(prefix: &str, base: &str) -> bool {
    NAMED_UNIT_SYMBOLS
        .iter()
        .any(|s| s.strip_prefix(prefix) == Some(base))
}

/// 綴り 1 個の、接頭辞を除いた記号。読めない綴りなら `None`。
pub(crate) fn base_symbol(symbol: &str) -> Option<&str> {
    if named_unit(symbol).is_some() {
        return Some(symbol);
    }
    let (prefix, factor, rest) = split_prefix(symbol)?;
    prefixed_unit(prefix, factor, rest).ok().map(|_| rest)
}

/// 表の記号 `rest` に接頭辞を付けた単位。
pub(super) fn prefixed_unit(prefix: &str, factor: f64, rest: &str) -> Result<Unit, UnitError> {
    let unit = named_unit(rest).ok_or(UnitError::UnknownUnit)?;
    // `krad` は放射線分野では 1000 rad（= 10 Gy、旧吸収線量単位）。角度の
    // キロラジアンとして黙って通すと TID 耐性が角度になるので、倍率 > 1 は拒否する。
    if rest == "rad" && factor > 1.0 {
        return Err(UnitError::AmbiguousRadian);
    }
    // affine 単位(温度の degC/degF 等)への接頭辞付与は物理的に無意味
    // ("mdegC" など)。算術と同じく拒否し、offset を黙って保持しない。
    if unit.is_affine() {
        return Err(UnitError::AffineInArithmetic);
    }
    // 対数単位への接頭辞("kdB" 等)も同じく無意味。with_scale は基準値を
    // 変えてしまい、別の単位を黙って作るので拒否する。
    if unit.is_logarithmic() {
        return Err(UnitError::LogarithmicInArithmetic);
    }
    // `kkg`・`mmAh`・`kh` のような、接頭辞を付けない単位への接頭辞。
    if !accepts_prefix(prefix, rest) {
        return Err(UnitError::UnknownUnit);
    }
    Ok(unit.with_scale(factor))
}

#[cfg(test)]
mod tests;
