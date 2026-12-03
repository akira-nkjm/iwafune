//! 手で引いた線のキー（`view/<図>.toml` の `[edge]` の表の名前）の組み立てと読み取り。**書式の正本はここだけ**。
//!
//! 書式は `ネット:始点>終点`。ネットは ID 順に並べて `+` でつなぎ（まとめた線）、端は `部品.ポート` か、
//! 中心のないネットの分岐点 `(ネット)`。例: `P12V:PCDU.OUT3>RW_X.PWR`、`P12V+P5V:(P5V)>CAM.PWR`。
//! ID とポートの名前は英数字・`_`・`-` だけで（`id.rs`）、`: > + . ( )` を含まないので、区切りで割って読める。
//! ID の規則に合わない名前を含むキー（手で書いた別の名前など）は読まず、書き換えにも削除にも触らない。
//! 索引（`refs`）・store の書き換え（名前の変更と削除）・service が、どれもこの型を通す。
//! Web の `waypointKey`（`web/src/features/diagram/layout/routes.ts`）は同じ書式を組み立てる（言語をまたぐので、
//! 同じ文字列を両方のテストが固定する）。

use crate::id::{validate_entity_id, validate_local_name};
use std::fmt;

/// 線の端。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EdgeEnd {
    /// 部品のポート（`部品.ポート`）
    Port { part: String, port: String },
    /// 中心のないネットの分岐点（`(ネット)`）
    Junction { net: String },
}

/// 線のキー 1 つを分けたもの。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewEdgeKey {
    /// 通るネット（ID 順。2 つ以上ならまとめた線）
    pub nets: Vec<String>,
    pub from: EdgeEnd,
    pub to: EdgeEnd,
}

impl EdgeEnd {
    fn parse(text: &str) -> Option<Self> {
        if let Some(net) = text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
            return validate_entity_id(net).is_ok().then(|| Self::Junction {
                net: net.to_owned(),
            });
        }
        let (part, port) = text.split_once('.')?;
        (validate_entity_id(part).is_ok() && validate_local_name(port).is_ok()).then(|| {
            Self::Port {
                part: part.to_owned(),
                port: port.to_owned(),
            }
        })
    }

    fn rename_part(&mut self, from: &str, to: &str) {
        if let Self::Port { part, .. } = self
            && part == from
        {
            to.clone_into(part);
        }
    }

    fn rename_net(&mut self, from: &str, to: &str) {
        if let Self::Junction { net } = self
            && net == from
        {
            to.clone_into(net);
        }
    }
}

impl fmt::Display for EdgeEnd {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Port { part, port } => write!(f, "{part}.{port}"),
            Self::Junction { net } => write!(f, "({net})"),
        }
    }
}

impl ViewEdgeKey {
    /// キーを分ける。書式に合わないキー（手で書いた別の名前など）は `None`（触らない）。
    pub fn parse(key: &str) -> Option<Self> {
        let (nets, ends) = key.split_once(':')?;
        let (from, to) = ends.split_once('>')?;
        let nets: Vec<String> = nets.split('+').map(str::to_owned).collect();
        if nets.iter().any(|n| validate_entity_id(n).is_err()) {
            return None;
        }
        Some(Self {
            nets,
            from: EdgeEnd::parse(from)?,
            to: EdgeEnd::parse(to)?,
        })
    }

    /// この部品のポートを端に持つか。
    pub fn mentions_part(&self, part: &str) -> bool {
        [&self.from, &self.to]
            .into_iter()
            .any(|e| matches!(e, EdgeEnd::Port { part: p, .. } if p == part))
    }

    /// このネットを通すか（まとめた線の 1 本も、分岐点の端も含む）。
    pub fn mentions_net(&self, net: &str) -> bool {
        self.nets.iter().any(|n| n == net)
            || [&self.from, &self.to]
                .into_iter()
                .any(|e| matches!(e, EdgeEnd::Junction { net: n } if n == net))
    }

    /// 部品の名前を変えたあとのキー。
    pub fn with_part_renamed(mut self, from: &str, to: &str) -> Self {
        self.from.rename_part(from, to);
        self.to.rename_part(from, to);
        self
    }

    /// ネットの名前を変えたあとのキー（ネットは ID 順に並べ直す）。
    pub fn with_net_renamed(mut self, from: &str, to: &str) -> Self {
        for n in &mut self.nets {
            if n == from {
                to.clone_into(n);
            }
        }
        self.nets.sort();
        self.from.rename_net(from, to);
        self.to.rename_net(from, to);
        self
    }
}

impl fmt::Display for ViewEdgeKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}>{}", self.nets.join("+"), self.from, self.to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_composes_the_documented_forms() {
        for key in [
            "P12V:PCDU.OUT3>RW_X.PWR",
            "P12V+P5V:(P5V)>CAM.PWR",
            "BUS:(BUS)>OBC.CAN_A",
        ] {
            assert_eq!(ViewEdgeKey::parse(key).unwrap().to_string(), key);
        }
        let k = ViewEdgeKey::parse("P12V:PCDU.OUT3>RW_X.PWR").unwrap();
        assert!(k.mentions_part("PCDU") && k.mentions_part("RW_X") && !k.mentions_part("P12V"));
        assert!(k.mentions_net("P12V") && !k.mentions_net("PCDU"));
    }

    #[test]
    fn keys_of_another_shape_are_not_read() {
        for key in [
            "",
            "free",
            "P12V:PCDU>RW",
            "P12V:PCDU.OUT3",
            ":A.B>C.D",
            "N:()>A.B",
            "N:(a b)>A.B",
        ] {
            assert!(ViewEdgeKey::parse(key).is_none(), "{key}");
        }
    }

    #[test]
    fn renaming_rewrites_ends_and_sorts_nets() {
        let k = ViewEdgeKey::parse("A_NET+B_NET:(A_NET)>PCDU.OUT").unwrap();
        assert_eq!(
            k.clone().with_net_renamed("A_NET", "Z_NET").to_string(),
            "B_NET+Z_NET:(Z_NET)>PCDU.OUT"
        );
        assert_eq!(
            k.with_part_renamed("PCDU", "EPS_UNIT").to_string(),
            "A_NET+B_NET:(A_NET)>EPS_UNIT.OUT"
        );
    }
}
