//! 熱の節点の対応（部品 → 節点）。**節点がどの部品からできるかを決めるのはここだけ。**
//!
//! 既定は「1 部品 = 1 節点」（節点の名前は部品の ID）。`analysis/thermal.toml` の `[nodes]`（節点 → 部品の一覧）は、
//! 複数の部品を 1 節点にまとめたいときだけ書く上書きで、そこに書いた部品はその節点に入り、自分の節点を持たない。
//! 節点の名前は部品の ID と同じ名前空間にあるので、`[nodes]` のキーが、`[nodes]` に載っていない部品の ID と同じになれば
//! 名前がぶつかる（`clashes`。`check` が `thermal.node_name_clash` の誤りにする）。ぶつかった部品は節点を持たない。
//!
//! 節点に熱容量があるか（質量・比熱・員数）はここでは見ない（部品の値は解決後の設計にあり、足りなければ射影が不足入力にする。
//! 熱容量が 0 の節点は解析が入力の誤りにする）。部品の集合は呼び出し側が渡す（設計の部品、または解決後の部品）。

use super::thermal_settings::ThermalSettings;
use std::collections::BTreeMap;

/// 節点 1 つ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThermalNodeDef {
    /// 節点に入る部品（`[nodes]` に書いた順。部品ごとの節点では自分 1 つ）
    pub parts: Vec<String>,
    /// `[nodes]` に書いた節点（部品をまとめる上書き）。偽なら既定の 1 部品 1 節点
    pub lumped: bool,
}

/// 熱の節点と、部品 → 節点の対応（[`ThermalSettings::node_map`]）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThermalNodes {
    nodes: BTreeMap<String, ThermalNodeDef>,
    node_of: BTreeMap<String, String>,
    clashes: Vec<String>,
    /// 熱容量の無い部品を取付先の節点にまとめた記録（部品, まとめた先の節点。[`ThermalNodes::lump_into`] の呼び出しの順）
    lumps: Vec<(String, String)>,
}

impl ThermalNodes {
    /// 節点の名前順の一覧。
    pub fn iter(&self) -> impl Iterator<Item = (&str, &ThermalNodeDef)> {
        self.nodes.iter().map(|(n, d)| (n.as_str(), d))
    }

    /// 節点 `name` があるか。
    pub fn contains(&self, name: &str) -> bool {
        self.nodes.contains_key(name)
    }

    /// 部品 `part` の属する節点（節点を持たない部品は `None`）。
    pub fn node_of(&self, part: &str) -> Option<&str> {
        self.node_of.get(part).map(String::as_str)
    }

    /// 名前 `name` が指す節点。その名前の節点があればそれ（節点の名前は部品の ID と同じ名前空間にあり、名前を優先する）、
    /// 無ければ `name` を部品とみなしてその部品が属する節点（熱容量の無い部品をまとめた先）、どちらでもなければ `name` のまま。
    /// 明示の熱リンクの端点と、熱を入れる先（`heat_node`）の解決で共有する。
    pub fn resolve<'a>(&'a self, name: &'a str) -> &'a str {
        if self.contains(name) {
            name
        } else {
            self.node_of(name).unwrap_or(name)
        }
    }

    /// `[nodes]` のキーと名前がぶつかって節点を持てなかった部品（名前順）。
    pub fn clashes(&self) -> &[String] {
        &self.clashes
    }

    /// 節点の名前と同じ ID の部品が、別の節点に入っている組（その名前, 部品が入った節点。名前順）。
    /// この名前を設定に書くと [`ThermalNodes::resolve`] は節点を指すので、部品のつもりで書いた人の意図と食い違いうる。
    /// 部品ごとの節点は自分の部品を持つので、ここには出ない。部品が設計にあるかは見ない（`node_map` は `[nodes]` に書かれた部品を確かめない）。
    pub fn shadowed_parts(&self) -> impl Iterator<Item = (&str, &str)> {
        self.nodes
            .keys()
            .filter_map(|name| Some((name.as_str(), self.node_of(name)?)))
            .filter(|(name, node)| name != node)
    }

    /// 熱容量の無い部品をまとめた記録（部品, まとめた先の節点）。
    pub fn lumps(&self) -> &[(String, String)] {
        &self.lumps
    }

    /// 既定の 1 部品 1 節点の部品 `part` を、節点 `node` にまとめる（`part` の節点はなくなり、`node` は複数の部品の節点になる）。
    /// 熱容量を持たない部品を取付先の節点に寄せるのに使う（どの節点へ寄せるかは呼び出し側が決める）。
    /// `part` が既定の節点でない、`node` が無い、または同じ節点のときは何もせず `false`。
    pub fn lump_into(&mut self, part: &str, node: &str) -> bool {
        if part == node || !self.is_per_part(part) || !self.contains(node) {
            return false;
        }
        self.nodes.remove(part);
        if let Some(def) = self.nodes.get_mut(node) {
            def.parts.push(part.to_owned());
            def.lumped = true;
        }
        self.node_of.insert(part.to_owned(), node.to_owned());
        self.lumps.push((part.to_owned(), node.to_owned()));
        true
    }

    /// 部品 `part` が既定の 1 部品 1 節点の節点（自分の名前の節点）か。
    pub fn is_per_part(&self, part: &str) -> bool {
        self.nodes.get(part).is_some_and(|d| !d.lumped)
    }
}

impl ThermalSettings {
    /// 部品の集合 `parts` に対する熱の節点。`[nodes]` に書いた節点はそのまま、書かれていない部品は自分の ID の節点になる。
    /// 部品が 2 つの節点に書かれていれば、名前が後（辞書順）の節点を部品の節点にする（`check` が `thermal.node_overlap` にする）。
    pub fn node_map<'a>(&self, parts: impl IntoIterator<Item = &'a str>) -> ThermalNodes {
        let mut out = ThermalNodes::default();
        for (node, members) in &self.nodes {
            let def = ThermalNodeDef {
                parts: members.clone(),
                lumped: true,
            };
            out.nodes.insert(node.clone(), def);
            for part in members {
                out.node_of.insert(part.clone(), node.clone());
            }
        }
        for part in parts {
            if out.node_of.contains_key(part) {
                continue;
            }
            if out.nodes.contains_key(part) {
                out.clashes.push(part.to_owned());
                continue;
            }
            let def = ThermalNodeDef {
                parts: vec![part.to_owned()],
                lumped: false,
            };
            out.nodes.insert(part.to_owned(), def);
            out.node_of.insert(part.to_owned(), part.to_owned());
        }
        out.clashes.sort();
        out
    }
}

impl ThermalSettings {
    /// 節点の名前 `name` を設定に書いているか（明示の結合の両端と、発熱の場所の値）。部品の名前の変更が書き換える先の判定。
    pub fn names_node(&self, name: &str) -> bool {
        let in_pairs = |table: &BTreeMap<String, BTreeMap<String, crate::value::Quantity>>| {
            table
                .iter()
                .any(|(a, row)| a == name || row.contains_key(name))
        };
        in_pairs(&self.conductive)
            || in_pairs(&self.radiative)
            || self.heat_node.values().any(|n| n == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(nodes: &[(&str, &[&str])]) -> ThermalSettings {
        let mut s = ThermalSettings::default();
        for (n, parts) in nodes {
            s.nodes
                .insert((*n).into(), parts.iter().map(|p| (*p).into()).collect());
        }
        s
    }

    #[test]
    fn unlisted_parts_are_their_own_nodes() {
        let m = settings(&[("N", &["A", "B"])]).node_map(["A", "B", "C"]);
        let names: Vec<_> = m.iter().map(|(n, d)| (n, d.lumped)).collect();
        assert_eq!(names, [("C", false), ("N", true)]);
        assert_eq!(m.node_of("A"), Some("N"));
        assert_eq!(m.node_of("C"), Some("C"));
        assert!(m.is_per_part("C") && !m.is_per_part("A"));
        assert!(m.clashes().is_empty());
    }

    /// 既定の節点の部品を別の節点にまとめると、その部品の節点はなくなり、まとめた先は複数の部品の節点になる。
    #[test]
    fn a_per_part_node_can_be_lumped_into_another_node() {
        let mut m = settings(&[("N", &["A", "B"])]).node_map(["A", "B", "C", "D"]);
        assert!(m.lump_into("C", "D"));
        assert_eq!(m.node_of("C"), Some("D"));
        assert!(!m.contains("C") && !m.is_per_part("D"));
        let d = m.iter().find(|(n, _)| *n == "D").unwrap().1;
        assert_eq!(d.parts, ["D", "C"]);
        assert_eq!(m.lumps(), [("C".to_owned(), "D".to_owned())]);
        // まとめた節点の部品・自分自身・無い節点は動かさない
        assert!(!m.lump_into("A", "D") && !m.lump_into("D", "D") && !m.lump_into("D", "X"));
        assert_eq!(m.lumps().len(), 1);
    }

    #[test]
    fn explicit_node_named_like_an_unlisted_part_clashes() {
        // 節点 `C` は A だけをまとめる。部品 C は `[nodes]` に載っていないので、節点 `C` と名前がぶつかる
        let m = settings(&[("C", &["A"])]).node_map(["A", "C"]);
        assert_eq!(m.clashes(), ["C"]);
        assert_eq!(m.node_of("C"), None);
        assert_eq!(m.node_of("A"), Some("C"));
        // 部品 C を自分の節点に書いてあればぶつからない
        let m = settings(&[("C", &["C", "A"])]).node_map(["A", "C"]);
        assert!(m.clashes().is_empty());
        // 部品 C が別の節点に書かれていれば、節点 `C` の名前は空いている
        let m = settings(&[("C", &["A"]), ("D", &["C"])]).node_map(["A", "C"]);
        assert!(m.clashes().is_empty());
        assert_eq!(m.node_of("C"), Some("D"));
        assert_eq!(m.shadowed_parts().collect::<Vec<_>>(), [("C", "D")]);
    }

    /// 部品ごとの節点・自分の部品を持つ節点・まとめた質量 0 の部品は、名前が部品を隠す組にならない。
    #[test]
    fn a_node_that_holds_its_namesake_part_shadows_nothing() {
        let mut m = settings(&[("N", &["N", "A"])]).node_map(["N", "A", "B", "C"]);
        assert!(m.lump_into("B", "C"));
        assert_eq!(m.shadowed_parts().count(), 0);
    }

    /// 名前の解決: 節点の名前を優先し、無ければ部品の属する節点、どちらでもなければそのまま。
    #[test]
    fn a_name_resolves_to_a_node_before_a_part() {
        let mut m = settings(&[("C", &["A"]), ("D", &["C"])]).node_map(["A", "C", "E", "F"]);
        assert!(m.lump_into("F", "E"));
        assert_eq!(m.resolve("C"), "C", "the node named C wins over part C");
        assert_eq!(m.resolve("A"), "C");
        assert_eq!(m.resolve("F"), "E", "a lumped part goes to its node");
        assert_eq!(m.resolve("X"), "X");
    }
}
