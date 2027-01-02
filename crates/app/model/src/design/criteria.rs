//! 判定の基準（限度・しきい値）の置き場所。**基準の値は要求（`requirements/<ID>.toml` の `constraint`）だけが持ち**、
//! バジェットと解析は、確かめる先（`verify`）がそれを指す要求から基準を引く。
//!
//! - バジェット: `verify.budget = <種類>` の要求の `at_most` が、その種類の上限になる（[`Design::budget_limit`]）。
//! - 解析の判定: `verify.analysis = <解析 ID>` と `verify.check = <判定のキー>` が、解析が実行のたびに作る判定のキーに当たる要求が、
//!   その判定の基準になる（[`Design::criterion`]）。どの判定が基準を要求から取るか・向き・次元は宣言の表 [`CRITERIA`] が持つ。
//!   解析の判定のキーは解析が作る文字列で、族の名前と書式は `sat_checkkey` が持つ（表の `check` はその族の名前の定数）。
//! - ミッション期間は基準ではなく解析の入力なので、別の欄 `input = "mission_duration"` の要求が与える（[`Design::mission_duration`]）。
//! - 同じ基準を持つ要求が複数あれば、最も厳しいもの（`at_most` は最小、`at_least` は最大）が効く。
//!   向きか次元が表と合わない要求は基準にならない（`fune check` が `requirement.criterion_*` で知らせる）。
//! - 基準を持つ要求が無ければ `None`。そのときの振る舞い（判定を作らない・解析の既定を使う・入力不足にする）は、
//!   基準を読む射影（`fune_projection`）と解析が、設定が無かったときと同じに決める。

use super::{BudgetKind, ConstraintKind, Design, Requirement, RequirementInput};
use crate::value::Quantity;
use crate::value::units::parse_dimension_name;
use sat_checkkey::family;

/// 基準を要求から取る判定 1 つの宣言。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CriterionDecl {
    /// 解析の ID
    pub analysis: &'static str,
    /// 判定のキー、または判定のキーの族（`margin` は `margin:<回線>@<局>` のすべて。[`key_covers`]）
    pub check: &'static str,
    /// 基準を書く制約の向き（`at_most` か `at_least`）
    pub kind: ConstraintKind,
    /// 基準の次元名（要求の `quantity`）
    pub quantity: &'static str,
    /// 基準が入る解析の入力（説明用。`fune_projection` が入れる欄）
    pub feeds: &'static str,
}

/// 基準を要求から取る判定の宣言の表。**ここが基準の置き場所の宣言のただ 1 つの表**。
pub const CRITERIA: &[CriterionDecl] = &[
    CriterionDecl {
        analysis: "power.energy_balance",
        check: "dod",
        kind: ConstraintKind::AtMost,
        quantity: "Dimensionless",
        feeds: "EnergyBalanceBattery.dod_limit (power.energy_balance and power.sizing). Required: without it the analyses report a missing input",
    },
    CriterionDecl {
        analysis: "power.orbit_generation",
        check: family::JOINT_ANGLE_MIN,
        kind: ConstraintKind::AtLeast,
        quantity: "Angle",
        feeds: "OrbitGenerationJointLimit.min_angle per joint that moves a solar panel or a shadow box. Without it no check is made",
    },
    CriterionDecl {
        analysis: "power.orbit_generation",
        check: family::JOINT_ANGLE_MAX,
        kind: ConstraintKind::AtMost,
        quantity: "Angle",
        feeds: "OrbitGenerationJointLimit.max_angle per joint that moves a solar panel or a shadow box. Without it no check is made",
    },
    CriterionDecl {
        analysis: "power.orbit_generation",
        check: family::JOINT_RATE_MAX,
        kind: ConstraintKind::AtMost,
        quantity: "AngularVelocity",
        feeds: "OrbitGenerationJointLimit.max_rate per joint that moves a solar panel or a shadow box. Without it no check is made",
    },
    CriterionDecl {
        analysis: "comm.link_budget",
        check: family::MARGIN,
        kind: ConstraintKind::AtLeast,
        quantity: "Dimensionless",
        feeds: "LinkBudgetLink.required_margin_db per link and station; comm.data_throughput takes the tightest of its downlink's stations. Without it the analysis default applies",
    },
    CriterionDecl {
        analysis: "comm.link_budget",
        check: family::PFD,
        kind: ConstraintKind::AtMost,
        quantity: "Dimensionless",
        feeds: "LinkBudgetLink.pfd_limit_db (downlinks only). Without it no PFD check is made",
    },
    CriterionDecl {
        analysis: "aocs.sensor_fov",
        check: family::INTRUSION,
        kind: ConstraintKind::AtMost,
        quantity: "Dimensionless",
        feeds: "SensorFovSensor.max_intrusion_fraction per sensor (key intrusion:<sensor>, all bodies together) and max_intrusion_by_target per body (key intrusion:<sensor>:<body>). Without a limit positive intrusion warns",
    },
    CriterionDecl {
        analysis: "aocs.slew_time",
        check: "slew_time",
        kind: ConstraintKind::AtMost,
        quantity: "Time",
        feeds: "SlewTimeInput.required_time. Without it no check is made",
    },
    CriterionDecl {
        analysis: "orbit.decay",
        check: "max_lifetime",
        kind: ConstraintKind::AtMost,
        quantity: "Time",
        feeds: "OrbitDecayInput.max_lifetime. Without it no check is made",
    },
    CriterionDecl {
        analysis: "thermal.steady",
        check: family::RANGE_LOW,
        kind: ConstraintKind::AtLeast,
        quantity: "Temperature",
        feeds: "ThermalNode.required (lower limit per node and range kind). It only tightens the part range: a looser requirement has no effect",
    },
    CriterionDecl {
        analysis: "thermal.steady",
        check: family::RANGE_HIGH,
        kind: ConstraintKind::AtMost,
        quantity: "Temperature",
        feeds: "ThermalNode.required (upper limit per node and range kind). It only tightens the part range: a looser requirement has no effect",
    },
    CriterionDecl {
        analysis: "thermal.transient",
        check: family::RANGE_LOW,
        kind: ConstraintKind::AtLeast,
        quantity: "Temperature",
        feeds: "ThermalNode.required (lower limit per node and range kind). It only tightens the part range: a looser requirement has no effect",
    },
    CriterionDecl {
        analysis: "thermal.transient",
        check: family::RANGE_HIGH,
        kind: ConstraintKind::AtMost,
        quantity: "Temperature",
        feeds: "ThermalNode.required (upper limit per node and range kind). It only tightens the part range: a looser requirement has no effect",
    },
    CriterionDecl {
        analysis: "structure.modal_estimate",
        check: family::LATERAL,
        kind: ConstraintKind::AtLeast,
        quantity: "Frequency",
        feeds: "ModalEstimateRequirements.lateral and the limit candidates of structure.launch_fit. It only tightens the minimum of the selected launcher and dispenser. Without any of them no check is made",
    },
    CriterionDecl {
        analysis: "structure.modal_estimate",
        check: family::AXIAL,
        kind: ConstraintKind::AtLeast,
        quantity: "Frequency",
        feeds: "ModalEstimateRequirements.axial and the limit candidates of structure.launch_fit. It only tightens the minimum of the selected launcher and dispenser. Without any of them no check is made",
    },
    CriterionDecl {
        analysis: "structure.launch_fit",
        check: "frequency:lateral",
        kind: ConstraintKind::AtLeast,
        quantity: "Frequency",
        feeds: "the limit candidates of structure.launch_fit (and of structure.modal_estimate, which takes its minimums from the same candidates). It only tightens the minimum of the selected launcher and dispenser",
    },
    CriterionDecl {
        analysis: "structure.launch_fit",
        check: "frequency:axial",
        kind: ConstraintKind::AtLeast,
        quantity: "Frequency",
        feeds: "the limit candidates of structure.launch_fit (and of structure.modal_estimate, which takes its minimums from the same candidates). It only tightens the minimum of the selected launcher and dispenser",
    },
];

/// 要求の判定のキー `requirement_key` が、解析が作った判定のキー `produced` に当たるか。
/// 一致するか、`requirement_key` の次の文字が区切り（`:` か `@`）の接頭辞。`margin` は `margin:s_down@TOKYO_GS` に、
/// `margin:s_down` は `margin:s_down@TOKYO_GS` に当たり、`margin:s` は `margin:s_down@…` に当たらない。
pub fn key_covers(requirement_key: &str, produced: &str) -> bool {
    produced == requirement_key
        || produced
            .strip_prefix(requirement_key)
            .is_some_and(|rest| rest.starts_with([':', '@']))
}

/// 軸なしの `frequency` 族が、すべての軸のキーを含むことを表す正規化後のキー。
const ALL_AXES: &str = "*";

/// 正規化後のキー同士が、同じ基準に効くほど重なるか（`ALL_AXES` はどの軸とも重なる）。
fn keys_overlap(a: &str, b: &str) -> bool {
    a == ALL_AXES || b == ALL_AXES || key_covers(a, b) || key_covers(b, a)
}

/// 要求の確かめる先 `(解析, 判定のキー)` を、基準が同じ物になるよう正規化したもの。
/// `structure.launch_fit` の `frequency:<軸>` は `structure.modal_estimate` の `<軸>` と同じ下限候補に入る（兄弟の判定はこの形で比べる）。
fn verify_key(r: &Requirement) -> Option<(String, String)> {
    let (a, c) = (r.verify.analysis.as_deref()?, r.verify.check.as_deref()?);
    match (a, c.strip_prefix("frequency:")) {
        ("structure.launch_fit", Some(axis)) => {
            Some(("structure.modal_estimate".to_owned(), axis.to_owned()))
        }
        // 軸なしの `frequency` 族は両方の軸を含む（`ALL_AXES` は実在のキーと衝突しない印）
        ("structure.launch_fit", None) if c == "frequency" => {
            Some(("structure.modal_estimate".to_owned(), ALL_AXES.to_owned()))
        }
        _ => Some((a.to_owned(), c.to_owned())),
    }
}

/// 解析 `analysis` の判定 `key` が基準を要求から取るなら、その宣言。
pub fn declared(analysis: &str, key: &str) -> Option<&'static CriterionDecl> {
    CRITERIA
        .iter()
        .find(|d| d.analysis == analysis && key_covers(d.check, key))
}

/// 要求の `verify.check` が当たる宣言（要求の側から引く。キーの族でも個別のキーでもよい）。
/// 軸なしの `frequency` のような族は、族に含まれる具体的な宣言（`frequency:lateral`・`frequency:axial`）をすべて返す。
pub fn declared_for_requirement(r: &Requirement) -> Vec<&'static CriterionDecl> {
    let (Some(analysis), Some(key)) = (r.verify.analysis.as_deref(), r.verify.check.as_deref())
    else {
        return Vec::new();
    };
    CRITERIA
        .iter()
        .filter(|d| {
            d.analysis == analysis && (key_covers(d.check, key) || key_covers(key, d.check))
        })
        .collect()
}

/// 引き当てた基準 1 つ。
#[derive(Debug, Clone, PartialEq)]
pub struct Criterion {
    /// 基準を決めた要求の ID
    pub requirement: String,
    /// 要求に書かれた値（単位のまま）
    pub value: Quantity,
    /// 制約の向き
    pub kind: ConstraintKind,
    /// 次元の基準の SI 値（厳しさの比較に使った値）
    pub si: f64,
}

impl Criterion {
    fn of(r: &Requirement, kind: ConstraintKind, quantity: &str) -> Option<Self> {
        if r.constraint.kind != kind {
            return None;
        }
        // 要求が宣言した次元（`quantity`）も、基準の次元と合うこと（単位省略の無次元の値が別の次元の基準に入らない）
        let (have, want) = (
            parse_dimension_name(&r.quantity).ok()?,
            parse_dimension_name(quantity).ok()?,
        );
        if !have.is_compatible_with(want) {
            return None;
        }
        let value = r.constraint.value.clone()?;
        let si = value.si_as(quantity).ok().filter(|v| v.is_finite())?;
        Some(Self {
            requirement: r.id.to_string(),
            value,
            kind,
            si,
        })
    }
}

/// 最も厳しい基準（`at_most` は最小、`at_least` は最大）。
fn tightest(
    candidates: impl Iterator<Item = Criterion>,
    kind: ConstraintKind,
) -> Option<Criterion> {
    let order = |a: &Criterion, b: &Criterion| a.si.total_cmp(&b.si);
    match kind {
        ConstraintKind::AtLeast => candidates.max_by(order),
        _ => candidates.min_by(order),
    }
}

impl Design {
    /// バジェットの上限（`verify.budget = <種類>` の `at_most` の要求のうち最も小さいもの）。
    pub fn budget_limit(&self, kind: BudgetKind) -> Option<Criterion> {
        let candidates = self
            .requirements
            .values()
            .filter(|r| r.verify.budget == Some(kind))
            .filter_map(|r| Criterion::of(r, ConstraintKind::AtMost, kind.dimension()));
        tightest(candidates, ConstraintKind::AtMost)
    }

    /// 解析 `analysis` の判定 `key` の基準（宣言が無い判定、基準を持つ要求が無い判定は `None`）。
    pub fn criterion(&self, analysis: &str, key: &str) -> Option<Criterion> {
        let decl = declared(analysis, key)?;
        let candidates = self
            .requirements
            .values()
            .filter(|r| r.verify.analysis.as_deref() == Some(analysis))
            .filter(|r| {
                r.verify
                    .check
                    .as_deref()
                    .is_some_and(|c| key_covers(c, key))
            })
            .filter_map(|r| Criterion::of(r, decl.kind, decl.quantity));
        tightest(candidates, decl.kind)
    }

    /// 解析の入力として与えられた値（`input` がそれの要求の制約の値。要求が複数あれば ID 順の先頭。複数は `fune check` が誤りにする）。
    /// 向きか次元が合わない要求は入力にならない。
    pub fn requirement_input(&self, input: RequirementInput) -> Option<Criterion> {
        self.requirements
            .values()
            .filter(|r| r.input == Some(input))
            .find_map(|r| Criterion::of(r, input.kind(), input.quantity()))
    }

    /// ミッション期間（`input = "mission_duration"` の要求の `at_least` の値）。
    pub fn mission_duration(&self) -> Option<Criterion> {
        self.requirement_input(RequirementInput::MissionDuration)
    }

    /// 要求 `r` と同じ基準に効く、ほかの要求の ID（同じバジェットの種類、または同じ解析で判定のキーが重なるもの）。
    /// 要求適合表が、要求ごとに「その要求の制約だけ」で判定し直すときに外す対象。
    pub fn criterion_siblings(&self, r: &Requirement) -> Vec<String> {
        let same = |o: &&Requirement| {
            if let Some(kind) = r.verify.budget {
                return o.verify.budget == Some(kind);
            }
            match (verify_key(r), verify_key(o)) {
                (Some((a, c)), Some((oa, oc))) => a == oa && keys_overlap(&c, &oc),
                _ => false,
            }
        };
        self.requirements
            .values()
            .filter(|o| o.id != r.id)
            .filter(same)
            .map(|o| o.id.to_string())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{Constraint, Verification};
    use crate::id::Id;

    fn req(
        id: &str,
        kind: ConstraintKind,
        v: f64,
        unit: &str,
        verify: Verification,
    ) -> Requirement {
        Requirement {
            id: Id::new(id),
            label: None,
            statement: "s".into(),
            statement_en: None,
            quantity: "Mass".into(),
            source: None,
            derives_from: Vec::new(),
            input: None,
            constraint: Constraint {
                kind,
                value: Some(Quantity::new(v, unit)),
                tolerance: None,
                min: None,
                max: None,
            },
            quantify: Default::default(),
            verify,
        }
    }

    fn budget_req(id: &str, v: f64, unit: &str) -> Requirement {
        let verify = Verification {
            budget: Some(BudgetKind::Mass),
            ..Default::default()
        };
        req(id, ConstraintKind::AtMost, v, unit, verify)
    }

    #[test]
    fn key_covers_matches_at_separators_only() {
        assert!(key_covers("margin", "margin:s_down@TOKYO_GS"));
        assert!(key_covers("margin:s_down", "margin:s_down@TOKYO_GS"));
        assert!(key_covers(
            "margin:s_down@TOKYO_GS",
            "margin:s_down@TOKYO_GS"
        ));
        assert!(!key_covers("margin:s", "margin:s_down@TOKYO_GS"));
        assert!(!key_covers("margin", "marginal"));
        assert!(!key_covers("margin:s_down@TOKYO", "margin:s_down@TOKYO_GS"));
    }

    /// 同じ種類のバジェットに要求が複数あれば最も小さい上限が効き、単位が違っても SI で比べる。
    #[test]
    fn the_tightest_budget_limit_wins() {
        let mut d = Design::default();
        for r in [budget_req("A", 12.0, "kg"), budget_req("B", 11_000.0, "g")] {
            d.requirements.insert(r.id.clone(), r);
        }
        let limit = d.budget_limit(BudgetKind::Mass).expect("limit");
        assert_eq!(limit.requirement, "B");
        assert!((limit.si - 11.0).abs() < 1e-9);
        assert_eq!(d.budget_limit(BudgetKind::Power), None);
        let a = d.requirements.get("A").expect("A");
        assert_eq!(d.criterion_siblings(a), vec!["B".to_owned()]);
    }

    /// `structure.launch_fit` の `frequency` 族は、軸別の `frequency:lateral` と同じ下限候補に入る兄弟である。
    #[test]
    fn the_frequency_family_is_a_sibling_of_each_axis() {
        let mut d = Design::default();
        let mk = |id: &str, check: &str, hz: f64| {
            let verify = Verification {
                analysis: Some("structure.launch_fit".into()),
                check: Some(check.into()),
                ..Default::default()
            };
            let mut r = req(id, ConstraintKind::AtLeast, hz, "Hz", verify);
            r.quantity = "Frequency".into();
            r
        };
        for r in [
            mk("F", "frequency", 50.0),
            mk("L", "frequency:lateral", 100.0),
            mk("A", "frequency:axial", 80.0),
        ] {
            d.requirements.insert(r.id.clone(), r);
        }
        let f = d.requirements.get("F").expect("F");
        assert_eq!(
            d.criterion_siblings(f),
            vec!["A".to_owned(), "L".to_owned()]
        );
        let l = d.requirements.get("L").expect("L");
        assert_eq!(d.criterion_siblings(l), vec!["F".to_owned()]);
    }

    /// 向きが `at_most` でない要求は上限にならない。
    #[test]
    fn a_requirement_of_the_wrong_direction_is_not_a_limit() {
        let mut d = Design::default();
        let verify = Verification {
            budget: Some(BudgetKind::Mass),
            ..Default::default()
        };
        let r = req("A", ConstraintKind::AtLeast, 1.0, "kg", verify);
        d.requirements.insert(r.id.clone(), r);
        assert_eq!(d.budget_limit(BudgetKind::Mass), None);
    }
}
