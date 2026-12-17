//! 書き換えで消えたキーを見つける（置き換える Op が、書かれていたキーを黙って落とさないための知らせの元）。
//! 2 つの本文（書き換え前と後）を TOML として読み、前にあって後に無いキーを `target.altitude` のようなドット区切りのパスで返す
//! （表の中は表の外と同じく掘り下げ、表ごと無くなれば表のキーだけを返す。配列は 1 つの値）。読めない本文は空を返す。

use toml_edit::{DocumentMut, TableLike};

/// `before` にあって `after` に無いキー（ファイルの順）。入れ子は `target.altitude` のようにドットでつなぐ。
pub fn removed_keys(before: &str, after: &str) -> Vec<String> {
    removed_paths(before, after)
        .iter()
        .map(|p| dotted(p))
        .collect()
}

/// `before` にあって `after` に無いキーを、階層ごとに分けたパスで返す（キー自身にドットがあっても 1 つの要素のまま）。
pub fn removed_paths(before: &str, after: &str) -> Vec<Vec<String>> {
    let (Ok(b), Ok(a)) = (before.parse::<DocumentMut>(), after.parse::<DocumentMut>()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    walk(b.as_table(), Some(a.as_table()), &[], &mut out);
    out
}

/// キーのパスの表示用の文字列（階層をドットでつなぐだけ。キー自身のドットは区別しない。突き合わせにはパスのまま使う）。
pub fn dotted(path: &[String]) -> String {
    path.join(".")
}

/// `text` にキーのパスがあるか（階層ごとに分けたパス）。
pub fn has_path(text: &str, path: &[String]) -> bool {
    let Ok(doc) = text.parse::<DocumentMut>() else {
        return false;
    };
    let mut table: &dyn TableLike = doc.as_table();
    let mut parts = path.iter().peekable();
    while let Some(key) = parts.next() {
        let Some(item) = table.get(key) else {
            return false;
        };
        if parts.peek().is_none() {
            return true;
        }
        match item.as_table_like() {
            Some(t) => table = t,
            None => return false,
        }
    }
    false
}

fn walk(
    before: &dyn TableLike,
    after: Option<&dyn TableLike>,
    prefix: &[String],
    out: &mut Vec<Vec<String>>,
) {
    for (key, item) in before.iter() {
        let mut path = prefix.to_vec();
        path.push(key.to_owned());
        match (after.and_then(|a| a.get(key)), item.as_table_like()) {
            (None, _) => out.push(path),
            (Some(kept), Some(b)) => walk(b, kept.as_table_like(), &path, out),
            (Some(_), None) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_keys_that_were_written_and_are_gone() {
        let before = "label = \"x\"\nbeta = { value = 1.0, unit = \"deg\" }\norbits = 3\n\n[target]\naltitude = { value = 600.0, unit = \"km\" }\nbody = \"earth\"\n\n[transfer]\narrival = \"2029\"\n";
        let after = "label = \"x\"\n\n[target]\nbody = \"earth\"\n";
        assert_eq!(
            removed_keys(before, after),
            ["beta", "orbits", "target.altitude", "transfer"]
        );
        assert!(removed_keys(after, before).is_empty());
        assert!(removed_keys(before, before).is_empty());
        assert!(removed_keys("= = =", before).is_empty());
        let path = |keys: &[&str]| keys.iter().map(|k| (*k).to_owned()).collect::<Vec<_>>();
        assert!(has_path(before, &path(&["target", "altitude"])));
        assert!(has_path(before, &path(&["beta"])));
        assert!(!has_path(after, &path(&["target", "altitude"])));
        assert!(!has_path(after, &path(&["orbits"])));
    }

    /// キー自身にドットがあっても、階層の区切りとは別の 1 つのキーとして見つけて、あるかどうかを引ける。
    #[test]
    fn a_key_with_a_dot_is_one_key() {
        let before = "[edges]\n\"A.x>B.y\" = 1\nplain = 2\n";
        let after = "[edges]\nplain = 2\n";
        assert_eq!(removed_keys(before, after), ["edges.A.x>B.y"]);
        let paths = removed_paths(before, after);
        assert_eq!(paths, [["edges", "A.x>B.y"]]);
        assert!(has_path(before, &paths[0]));
        assert!(!has_path(after, &paths[0]));
    }

    /// 値が書き換わっただけ（型が変わっても）のキーは、消えたとは言わない。
    #[test]
    fn a_changed_value_is_not_a_removed_key() {
        assert!(removed_keys("a = 1\n", "a = \"x\"\n").is_empty());
        assert!(removed_keys("[t]\na = 1\n", "t = { a = 2 }\n").is_empty());
    }
}
