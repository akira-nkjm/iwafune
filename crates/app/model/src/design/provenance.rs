//! レコードを丸ごと書き直すときの、量の出典（`from`）の引き継ぎ（マヌーバと部品の関節が共有する）。

use serde::Serialize;
use serde::de::DeserializeOwned;

/// 書き直したレコード `new` の量のうち、`old` の同じ場所に値と単位が同じ量があり、その量が出典（`from`）を持つのに `new` の量が
/// 出典を持たないものへ、`old` の出典を引き継ぐ（`maneuver set`・`part joint` と GUI は全欄を文字列から作り直し、文字列は出典を持てないので、
/// 値を変えていない量の出典が消えないようにする）。値か単位を変えた量は出典を引き継がない。
pub fn keep_provenance<T: Serialize + DeserializeOwned + Clone>(old: &T, new: &T) -> T {
    let (Ok(old_json), Ok(mut new_json)) = (serde_json::to_value(old), serde_json::to_value(new))
    else {
        return new.clone();
    };
    carry_from(&old_json, &mut new_json);
    serde_json::from_value(new_json).unwrap_or_else(|_| new.clone())
}

/// `keep_provenance` の本体（JSON の木を同じ場所どうしで見る。表は同じキー、配列は同じ要素）。
fn carry_from(old: &serde_json::Value, new: &mut serde_json::Value) {
    use serde_json::Value::{Array, Object};
    match (old, new) {
        (Object(o), Object(n)) => {
            let is_quantity = n.contains_key("value") && n.contains_key("unit");
            if is_quantity
                && !n.contains_key("from")
                && o.get("value") == n.get("value")
                && o.get("unit") == n.get("unit")
                && let Some(from) = o.get("from")
            {
                n.insert("from".into(), from.clone());
            }
            for (key, child) in n.iter_mut() {
                if let Some(old_child) = o.get(key) {
                    carry_from(old_child, child);
                }
            }
        }
        (Array(o), Array(n)) => {
            // 配列は位置ではなく、同じ要素（天体や日付など、量でない欄がすべて同じもの）どうしで見る
            // （先頭を消すと後ろの要素が先頭の位置に来るので、位置で見ると消した要素の出典が移る）
            let mut used = vec![false; o.len()];
            for child in n.iter_mut() {
                let found = o
                    .iter()
                    .enumerate()
                    .find(|(i, old_child)| !used[*i] && same_element(old_child, child));
                if let Some((i, old_child)) = found {
                    used[i] = true;
                    carry_from(old_child, child);
                }
            }
        }
        _ => {}
    }
}

/// 配列の要素が同じものか（表なら、量でない欄 = 文字列・数・真偽の欄がすべて同じ。表でなければ等しいこと）。
/// 量の `from` は見ない（出典の有無で別の要素にしない）。
fn same_element(old: &serde_json::Value, new: &serde_json::Value) -> bool {
    use serde_json::Value::Object;
    let (Object(o), Object(n)) = (old, new) else {
        return old == new;
    };
    let plain = |m: &serde_json::Map<String, serde_json::Value>| {
        m.iter()
            .filter(|(_, v)| !v.is_object() && !v.is_array())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    plain(o) == plain(n)
}
