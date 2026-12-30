//! マヌーバ（`maneuvers/<ID>.toml`）。推進系の解析が共有する入力（モードの表と同じ位置づけ）。
//!
//! 実行の順は `after`（前のマヌーバ。フェーズは #9 で足す）でつなぎ、[`Design::ordered_maneuvers`] だけが決める。
//! 目標の軌道（`[target]`）は変えたい要素だけを書く。`[constraints]` は細かい段階（数値伝播）でだけ効き、
//! 粗い段階の解析は無視したことを結果に書く。

use super::conditions::CentralBodyKind;
use super::maneuver_flyby::ManeuverFlyby;
use super::mode::Mode;
use super::part::Part;
use crate::Design;
use crate::enum_text::enum_text;
use crate::id::Id;
use crate::value::Quantity;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::TS;

enum_text! {
    /// ΔV の区分（ΔV バジェットの行）。
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
    pub enum ManeuverCategory: "maneuver category" {
        Insertion = "insertion",
        StationKeeping = "station_keeping",
        Unloading = "unloading",
        Deorbit = "deorbit",
        Other = "other",
    }
}

enum_text! {
    /// マヌーバの計算の段階（`propagated` は推力を入れた数値伝播で、`[constraints]` が効く）。
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
    pub enum ManeuverMethod: "maneuver calculation method" {
        Impulsive = "impulsive",
        FiniteBurn = "finite_burn",
        LowThrust = "low_thrust",
        Propagated = "propagated",
    }
}

enum_text! {
    /// 推力の向きの決まり（`propagated` だけで効く）。
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
    pub enum ManeuverSteering: "thrust steering" {
        Tangential = "tangential",
        Inertial = "inertial",
    }
}

enum_text! {
    /// 日付つきの惑星間遷移の出発の噴射を誰が行うか（`[transfer]` の `departure_by`）。
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
    pub enum DepartureBy: "departure burn provider" {
        /// 衛星が駐車軌道から出発する（書かなければこちら）
        Spacecraft = "spacecraft",
        /// 打ち上げ機が出発の軌道（C3）まで送る。衛星の推進系は出発の噴射を数えない
        Launcher = "launcher",
    }
}

/// 目標の軌道（変えたい要素だけ）。`altitude` は円軌道（近地点と遠地点の両方）で、`perigee_altitude`・`apogee_altitude` と一緒には書かない。
/// `body` を書くとその天体を回る軌道への遷移（パッチドコニック）で、高度はその天体の半径から数える。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(rename = "ManeuverTargetOrbit")]
pub struct ManeuverTarget {
    /// 目標の中心天体（前の軌道と違えば天体間の遷移）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<CentralBodyKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub altitude: Option<Quantity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perigee_altitude: Option<Quantity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub apogee_altitude: Option<Quantity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inclination: Option<Quantity>,
}

impl ManeuverTarget {
    /// 何も書かれていないか（ファイルに `[target]` を書かない）。
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    /// 書かれた要素のキーと値（宣言の順）。
    pub fn entries(&self) -> [(&'static str, Option<&Quantity>); 4] {
        [
            ("altitude", self.altitude.as_ref()),
            ("perigee_altitude", self.perigee_altitude.as_ref()),
            ("apogee_altitude", self.apogee_altitude.as_ref()),
            ("inclination", self.inclination.as_ref()),
        ]
    }

    /// 要素のキー → 次元名。
    pub fn dimension(key: &str) -> &'static str {
        if key == "inclination" {
            "Angle"
        } else {
            "Length"
        }
    }
}

/// 日付つきの惑星間遷移（`[transfer]`）。`target.body` を書いたマヌーバに足すと、天体間の ΔV を
/// 出発の日・到着の日の天体の位置から求める（Lambert。書かなければホーマンのパッチドコニック）。
/// 日付は `conditions.orbit.epoch` と同じ ISO 8601 の文字列（UTC。UTC/TT/TDB は区別しない）。
/// 読み方（暦の範囲・順序・兄弟の天体か）の検査は暦を持つ fune-projection の側（`maneuver_dates`）、
/// ここでは両方が書かれているかだけを見る。将来の旗はこの表にオプションの欄として足す（今ある書き方は変わらない）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(rename = "ManeuverTransfer")]
pub struct ManeuverTransfer {
    /// 出発の日（ISO 8601、UTC。例: `"2028-12-10T00:00:00Z"`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub departure: Option<String>,
    /// 到着の日（出発より後）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrival: Option<String>,
    /// 出発の噴射を行うもの（書かなければ衛星。`launcher` なら ΔV・推薬に出発の噴射を数えず、打ち上げ適合が C3 の曲線で質量の上限を引く）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub departure_by: Option<DepartureBy>,
    /// 途中の惑星のスイングバイ（日付の順。`[[transfer.flybys]]`。書かなければ出発から到着まで 1 本の弧）。
    /// 前後の天体の組ごとの Lambert の弧をつなぎ、通過で入りと出の超過速度の差を近点の噴射にする（パッチドコニック。`sat_astro::transfer::flyby`）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flybys: Vec<ManeuverFlyby>,
}

impl ManeuverTransfer {
    /// 出発の噴射を打ち上げ機が行うか。
    pub fn departs_by_launcher(&self) -> bool {
        self.departure_by == Some(DepartureBy::Launcher)
    }
}

impl ManeuverTransfer {
    /// 書かれた日付のキーと値（宣言の順）。
    pub fn entries(&self) -> [(&'static str, Option<&str>); 2] {
        [
            ("departure", self.departure.as_deref()),
            ("arrival", self.arrival.as_deref()),
        ]
    }
}

/// 細かい段階（数値伝播）でだけ効く制約。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ManeuverConstraints {
    /// 日照中だけ噴射する
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sunlit_only: Option<bool>,
    /// 噴射するモード
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<Id<Mode>>,
    /// デューティ（噴いてよい時間のうち噴く割合、0 より大きく 1 以下。省略で 1）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duty: Option<f64>,
    /// 推力の向き（省略で接線方向）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steering: Option<ManeuverSteering>,
}

impl ManeuverConstraints {
    /// 何も書かれていないか（ファイルに `[constraints]` を書かない）。
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    /// 書かれている制約のキー（宣言の順）。
    pub fn keys(&self) -> Vec<&'static str> {
        [
            ("sunlit_only", self.sunlit_only.is_some()),
            ("mode", self.mode.is_some()),
            ("duty", self.duty.is_some()),
            ("steering", self.steering.is_some()),
        ]
        .into_iter()
        .filter_map(|(k, set)| set.then_some(k))
        .collect()
    }
}

/// 書き直したマヌーバ `new` の量のうち、`old` の同じ場所に値と単位が同じ量があり、その量が出典（`from`）を持つのに `new` の量が
/// 出典を持たないものへ、`old` の出典を引き継ぐ（`maneuver set` と GUI は全欄を文字列から作り直し、文字列は出典を持てないので、
/// 値を変えていない量の出典が消えないようにする）。値か単位を変えた量は出典を引き継がない。
pub fn keep_provenance(old: &Maneuver, new: &Maneuver) -> Maneuver {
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

/// マヌーバ（`maneuvers/<ID>.toml`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct Maneuver {
    #[serde(default)]
    pub id: Id<Maneuver>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub category: ManeuverCategory,
    pub method: ManeuverMethod,
    /// 使うスラスタ（部品 ID。推力・比推力・消費電力は部品から）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thruster: Option<Id<Part>>,
    /// 前のマヌーバ（無ければ最初。フェーズの ID は #9 で足す）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// バイエリプティック遷移の中間の遠地点の高度（impulsive・finite_burn だけ）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via_altitude: Option<Quantity>,
    /// 直接書いた ΔV（速度。軌道の変更ではなく余裕として見込む軌道修正・軌道維持・マージン。軌道は変わらない。
    /// `[target]`・`via_altitude`・`[transfer]` とは一緒に書かず、`method` は impulsive か low_thrust）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta_v: Option<Quantity>,
    #[serde(default, skip_serializing_if = "ManeuverTarget::is_empty")]
    pub target: ManeuverTarget,
    #[serde(default, skip_serializing_if = "ManeuverConstraints::is_empty")]
    pub constraints: ManeuverConstraints,
    /// 日付つきの惑星間遷移（`target.body` があるときだけ。無ければホーマンのパッチドコニック）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer: Option<ManeuverTransfer>,
}

impl Design {
    /// マヌーバを実行の順に並べる: `after` の無いもの（と、`after` がマヌーバでないもの）を ID 順に始点にし、
    /// それぞれの後ろに `after` でつながるものを深さ優先（同じ前を持つものは ID 順）で続ける。
    /// 循環していてたどれないものは最後に ID 順で並べる（`check` が誤りにする）。**実行の順はここだけで決める。**
    pub fn ordered_maneuvers(&self) -> Vec<&Maneuver> {
        let is_root = |m: &Maneuver| {
            m.after
                .as_deref()
                .is_none_or(|a| !self.maneuvers.contains_key(a))
        };
        // 前のマヌーバ → その後ろにつながるもの（ID 順）。1 つたどるたびに全マヌーバを探し直さない
        let mut followers: BTreeMap<&str, Vec<&Maneuver>> = BTreeMap::new();
        for m in self.maneuvers.values() {
            if let Some(after) = m.after.as_deref() {
                followers.entry(after).or_default().push(m);
            }
        }
        let mut seen = BTreeSet::new();
        let mut out = Vec::with_capacity(self.maneuvers.len());
        let mut stack: Vec<&Maneuver> = self
            .maneuvers
            .values()
            .filter(|m| is_root(m))
            .rev()
            .collect();
        while let Some(m) = stack.pop() {
            if !seen.insert(m.id.as_str()) {
                continue;
            }
            out.push(m);
            if let Some(next) = followers.get(m.id.as_str()) {
                stack.extend(next.iter().rev());
            }
        }
        let rest = self
            .maneuvers
            .values()
            .filter(|m| !seen.contains(m.id.as_str()));
        out.extend(rest);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn maneuver(id: &str, after: Option<&str>) -> Maneuver {
        Maneuver {
            id: Id::new(id),
            label: None,
            category: ManeuverCategory::Other,
            method: ManeuverMethod::Impulsive,
            thruster: None,
            after: after.map(str::to_owned),
            via_altitude: None,
            delta_v: None,
            target: ManeuverTarget::default(),
            constraints: ManeuverConstraints::default(),
            transfer: None,
        }
    }

    fn order(list: &[(&str, Option<&str>)]) -> Vec<String> {
        let mut d = Design::default();
        for (id, after) in list {
            d.maneuvers.insert(Id::new(*id), maneuver(id, *after));
        }
        d.ordered_maneuvers()
            .iter()
            .map(|m| m.id.to_string())
            .collect()
    }

    #[test]
    fn maneuvers_follow_their_predecessor() {
        // ID 順なら DEORBIT が先だが、DEORBIT は RAISE のあと
        assert_eq!(
            order(&[("DEORBIT", Some("RAISE")), ("RAISE", None)]),
            ["RAISE", "DEORBIT"]
        );
        // 鎖は途切れずに続け、別の始点はそのあと。マヌーバでない `after`（フェーズ）は始点
        assert_eq!(
            order(&[
                ("A", None),
                ("B", Some("LEOP")),
                ("C", Some("A")),
                ("D", Some("C"))
            ]),
            ["A", "C", "D", "B"]
        );
        // 同じ前を持つものは ID 順で、それぞれの後ろを先にたどる
        assert_eq!(
            order(&[
                ("A", Some("ROOT")),
                ("B", Some("ROOT")),
                ("C", Some("A")),
                ("ROOT", None)
            ]),
            ["ROOT", "A", "C", "B"]
        );
        // 循環はたどれないので最後に ID 順
        assert_eq!(
            order(&[("X", Some("Y")), ("Y", Some("X")), ("Z", None)]),
            ["Z", "X", "Y"]
        );
    }

    #[test]
    fn empty_tables_are_not_written() {
        let m = maneuver("M", None);
        let json = serde_json::to_value(&m).unwrap();
        assert!(json.get("target").is_none() && json.get("constraints").is_none());
        let mut c = ManeuverConstraints::default();
        assert!(c.keys().is_empty());
        c.sunlit_only = Some(true);
        assert_eq!(c.keys(), ["sunlit_only"]);
    }
}
