//! 値の文字列を読む部品（数と単位・数の列・ベクトル・量）。ほかの読み方（[`super`]・[`super::nozzle`]）が共有する。

use crate::value::units::unit_info;
use crate::value::{Quantity, ValueError, Vector3};

/// `"620 g"`・`"0.3"`・`"-20degC"` → (数値, 単位)。単位が無ければ無次元（空文字列）。
pub fn parse_number_unit(text: &str) -> Result<(f64, String), ValueError> {
    let text = text.trim();
    let split = number_prefix_len(text);
    if split == 0 {
        return Err(ValueError::Syntax(text.to_string()));
    }
    let number: f64 = text[..split]
        .parse()
        .map_err(|_| ValueError::Syntax(text.to_string()))?;
    if !number.is_finite() {
        return Err(ValueError::Syntax(text.to_string()));
    }
    Ok((number, text[split..].trim().to_string()))
}

/// 先頭の数値（符号・小数点・指数を含む）の長さ。
fn number_prefix_len(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut i = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        i += 1;
    }
    let digits_start = i;
    while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
        i += 1;
    }
    if i == digits_start {
        return 0;
    }
    // 指数部（`1e-3`）。`e` の後に数字が続くときだけ数値の一部とみなす。
    if i < bytes.len() && matches!(bytes[i], b'e' | b'E') {
        let mut j = i + 1;
        if j < bytes.len() && matches!(bytes[j], b'+' | b'-') {
            j += 1;
        }
        if j < bytes.len() && bytes[j].is_ascii_digit() {
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            i = j;
        }
    }
    i
}

/// 空白またはカンマ区切りの数値列と、そのあとの単位（最初の数値でない語から終わりまで。`m / s` のように空白を含んでよい）。
pub(super) fn split_numbers(text: &str) -> Result<(Vec<f64>, String), ValueError> {
    let mut numbers = Vec::new();
    let mut rest = text.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
    while !rest.is_empty() {
        let end = rest
            .find(|c: char| c.is_whitespace() || c == ',')
            .unwrap_or(rest.len());
        match rest[..end].parse::<f64>() {
            // `inf`・`nan` も f64 としては読めるが、値としては受けない（JSON では `null` になり、読み戻せない）
            Ok(n) if !n.is_finite() => return Err(ValueError::Syntax(rest[..end].to_string())),
            Ok(n) => numbers.push(n),
            Err(_) => return Ok((numbers, rest.trim().to_string())),
        }
        rest = rest[end..].trim_start_matches(|c: char| c.is_whitespace() || c == ',');
    }
    Ok((numbers, String::new()))
}

pub(super) fn parse_vector(text: &str) -> Result<Vector3, ValueError> {
    match split_numbers(text)? {
        (n, unit) if n.len() == 3 => Ok(Vector3 {
            x: n[0],
            y: n[1],
            z: n[2],
            unit: (!unit.is_empty()).then_some(unit),
            frame: None,
        }),
        _ => Err(ValueError::Syntax(text.to_string())),
    }
}

/// 量（`"12 V"`・`"-5 deg"`）。単位が読めなければ [`ValueError::Unit`]（次元は見ない）。
pub fn quantity_from_text(text: &str) -> Result<Quantity, ValueError> {
    let (value, unit) = parse_number_unit(text)?;
    unit_info(&unit)?;
    Ok(Quantity::new(value, unit))
}
