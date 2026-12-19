//! JSON（API・serde の中間形）の中で、量やベクトルの形を見分ける（**ここだけ**。service と GUI 向けの変換もこれを使う）。

use super::{Curve, Quantity, Quaternion, SettingValue, Vector3};
use serde_json::Value as Json;

/// 量の形か（欄が `value`・`unit`・`from` だけで、`value` が数値）。**量の形の判定はここだけ**。
/// `allow_null_value` なら `value` が `null` でもよい（JSON は非有限の数 `nan`・`inf` を `null` にする。
/// 出典の参照を集める側は、数の妥当性が別の検査の仕事なので、`null` の量も量として扱う）。
pub fn is_quantity_shape(map: &serde_json::Map<String, Json>, allow_null_value: bool) -> bool {
    map.keys()
        .all(|k| matches!(k.as_str(), "value" | "unit" | "from"))
        && map
            .get("value")
            .is_some_and(|v| v.is_number() || (allow_null_value && v.is_null()))
}

/// `{ value, unit, from? }`（`value` が数値）なら量として読む。
pub fn quantity_from_json(v: &Json) -> Option<Quantity> {
    let map = v.as_object()?;
    if !is_quantity_shape(map, false) {
        return None;
    }
    serde_json::from_value(v.clone()).ok()
}

/// `{ x, y, z, unit?, frame? }` ならベクトルとして読む。
pub fn vector_from_json(v: &Json) -> Option<Vector3> {
    let map = v.as_object()?;
    let only = map
        .keys()
        .all(|k| matches!(k.as_str(), "x" | "y" | "z" | "unit" | "frame"));
    let has_xyz = ["x", "y", "z"].iter().all(|k| map.contains_key(*k));
    if !(only && has_xyz) {
        return None;
    }
    serde_json::from_value(v.clone()).ok()
}

/// `{ w, x, y, z }` ならクォータニオンとして読む。
pub fn quaternion_from_json(v: &Json) -> Option<Quaternion> {
    let map = v.as_object()?;
    if map.len() != 4 || !["w", "x", "y", "z"].iter().all(|k| map.contains_key(*k)) {
        return None;
    }
    serde_json::from_value(v.clone()).ok()
}

/// `{ at, values, at_unit?, unit? }` なら曲線（表）として読む。
pub fn curve_from_json(v: &Json) -> Option<Curve> {
    let map = v.as_object()?;
    let only = map
        .keys()
        .all(|k| matches!(k.as_str(), "at" | "at_unit" | "values" | "unit"));
    if !(only && map.contains_key("at") && map.contains_key("values")) {
        return None;
    }
    // JSON は NaN・無限大を `null` にするので、数の列の `null` は NaN として読む（曲線の検査まで届かせる）
    let numbers = |key: &str| -> Option<Vec<f64>> {
        map.get(key)?
            .as_array()?
            .iter()
            .map(|n| match n {
                Json::Null => Some(f64::NAN),
                n => n.as_f64(),
            })
            .collect()
    };
    let text = |key: &str| match map.get(key) {
        None => Some(String::new()),
        Some(Json::String(s)) => Some(s.clone()),
        _ => None,
    };
    Some(Curve {
        at: numbers("at")?,
        at_unit: text("at_unit")?,
        values: numbers("values")?,
        unit: text("unit")?,
    })
}

/// 設定の値 → JSON（型付きの構造体を直列化したときと同じ形。`settings_view` の葉の読み取りの逆）。
/// フェーズの軌道・姿勢則の `--field` の葉を、型付きの構造体へ読み戻すのに使う。
pub fn setting_to_json(v: &SettingValue) -> Json {
    let json = |r: Result<Json, serde_json::Error>| r.unwrap_or(Json::Null);
    match v {
        SettingValue::Number(x) => json(serde_json::to_value(x)),
        SettingValue::Integer(i) => Json::from(*i),
        SettingValue::Bool(b) => Json::Bool(*b),
        SettingValue::Text(s) => Json::String(s.clone()),
        SettingValue::Quantity(q) => json(serde_json::to_value(q)),
        SettingValue::Vector(x) => json(serde_json::to_value(x)),
        SettingValue::Quaternion(q) => json(serde_json::to_value(q)),
        SettingValue::List(items) => json(serde_json::to_value(items)),
        SettingValue::Curve(c) => json(serde_json::to_value(c)),
    }
}

/// 量の形か（`quantity_from_json` が読めるか）。
pub fn is_quantity_json(v: &Json) -> bool {
    quantity_from_json(v).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 量の形の判定（`from_json` と出典の収集が同じものを使う）。`null` の値を許すかだけが違う。
    #[test]
    fn the_quantity_shape_is_shared_between_loading_and_source_collection() {
        let q = json!({ "value": null, "unit": "km", "from": { "source": "s" } });
        let map = q.as_object().unwrap();
        assert!(is_quantity_shape(map, true));
        assert!(!is_quantity_shape(map, false));
        assert!(quantity_from_json(&q).is_none());
        let extra = json!({ "value": 1.0, "min": 0.5 });
        assert!(!is_quantity_shape(extra.as_object().unwrap(), true));
    }

    #[test]
    fn shapes_are_recognised() {
        let q = quantity_from_json(&json!({ "value": 550.0, "unit": "km" }));
        assert_eq!(q.map(|q| q.unit), Some("km".to_string()));
        assert!(quantity_from_json(&json!({ "value": "x" })).is_none());
        assert!(quantity_from_json(&json!({ "value": 1.0, "min": 0.5 })).is_none());
        assert!(vector_from_json(&json!({ "x": 1.0, "y": 0.0, "z": 0.0 })).is_some());
        assert!(quaternion_from_json(&json!({ "w": 1.0, "x": 0.0, "y": 0.0, "z": 0.0 })).is_some());
        assert!(vector_from_json(&json!({ "w": 1.0, "x": 0.0, "y": 0.0, "z": 0.0 })).is_none());
    }

    #[test]
    fn setting_values_go_to_json_and_come_back() {
        let values = [
            SettingValue::Number(0.5),
            SettingValue::Integer(3),
            SettingValue::Bool(true),
            SettingValue::Text("a".into()),
            SettingValue::Quantity(Quantity::new(550.0, "km")),
            SettingValue::List(vec!["A".into(), "B".into()]),
        ];
        for v in values {
            let json = setting_to_json(&v);
            let back = match &v {
                SettingValue::Quantity(_) => quantity_from_json(&json).map(SettingValue::Quantity),
                SettingValue::Number(_) => json.as_f64().map(SettingValue::Number),
                SettingValue::Integer(_) => json.as_i64().map(SettingValue::Integer),
                SettingValue::Bool(_) => json.as_bool().map(SettingValue::Bool),
                SettingValue::Text(_) => json.as_str().map(|s| SettingValue::Text(s.into())),
                _ => Some(v.clone()),
            };
            assert_eq!(back, Some(v));
        }
        let vector = Vector3 {
            x: 0.0,
            y: 0.0,
            z: 1.0,
            unit: None,
            frame: None,
        };
        assert!(vector_from_json(&setting_to_json(&SettingValue::Vector(vector))).is_some());
    }
}
