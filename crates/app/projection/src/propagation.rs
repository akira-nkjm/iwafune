//! 要素で書いた軌道が `propagator = "numerical"` のとき、解析がどう伝播したか（数値伝播・J2 への戻し・解析的なまま）の記録。
//! **数値伝播にするかの判断は `OrbitSpec::with_numerical_mean`（sat-astro）だけが持ち**、ここはその結果を `Context` の入口
//! （`Context::case_trajectory` が数値、`Context::record_analytic_orbit` が解析的）から記録して service に渡す。
//! 戻す軌道の `fune check` の警告は `propagation_check`。記録は入力の組み立てを変えない。
//! 何も記録されない（`propagator = "numerical"` でない・軌道を伝播しない解析）ときは結果に何も足さない。

use sat_astro::ephem::CentralBody;
use sat_astro::force::{ForceConfig, LeftOutForce};
use std::sync::{Mutex, PoisonError};

/// 解析が `propagator = "numerical"` の軌道をどう扱ったか。強さの順（数値 > 戻し > 解析的）に 1 つだけ残すが、
/// 区間ごとに扱いが違うとき（一部だけ J2 に戻したとき）は、数値伝播の記録に戻した理由を残す（`fell_back`）。
#[derive(Debug, Clone, PartialEq)]
pub enum PropagationReport {
    /// 軌道を要素から読む解析（長い期間・季節・高度低下など）。書かれた平均要素を解析的に伝播する。
    Analytic,
    /// 数値伝播にしたかったが、換算できない軌道なので J2 のまま（理由は sat-astro の誤り。区間ごとに理由が違えば、異なる理由をすべて残す）。
    FellBack { reasons: Vec<String> },
    /// 時系列の軌道を数値伝播した（力は `forces`。機体の値が足りず外した力は `left_out`）。
    Numerical {
        central: CentralBody,
        forces: ForceConfig,
        left_out: Vec<LeftOutForce>,
        /// ほかの区間で J2 に戻した理由（無ければ空。区間のすべてが数値伝播なら空）
        fell_back: Vec<String>,
    },
}

impl PropagationReport {
    fn rank(&self) -> u8 {
        match self {
            Self::Analytic => 0,
            Self::FellBack { .. } => 1,
            Self::Numerical { .. } => 2,
        }
    }

    /// すでにある記録 `old` に `new` を重ねた記録。強いものを残し、数値伝播と戻しが混じれば戻した理由を数値伝播に載せる。
    /// 戻しどうしは、異なる理由をすべて残す（数値伝播の区間が先でも後でも、区間の順序で表示が変わらない）。
    fn merged(old: Option<Self>, new: Self) -> Self {
        use PropagationReport::{FellBack, Numerical};
        let Some(old) = old else {
            return new;
        };
        let (mut kept, other) = if old.rank() < new.rank() {
            (new, old)
        } else {
            (old, new)
        };
        let more = match other {
            FellBack { reasons } => reasons,
            Numerical { fell_back, .. } => fell_back,
            Self::Analytic => Vec::new(),
        };
        let reasons = match &mut kept {
            Numerical { fell_back, .. } => fell_back,
            FellBack { reasons } => reasons,
            Self::Analytic => return kept,
        };
        for reason in more {
            if !reasons.contains(&reason) {
                reasons.push(reason);
            }
        }
        kept
    }
}

/// 1 回の射影が記録した [`PropagationReport`]（強いものを 1 つ残す）。`Context::with_propagation` で文脈に渡す。
#[derive(Debug, Default)]
pub struct PropagationLog(Mutex<Option<PropagationReport>>);

impl PropagationLog {
    /// 空の記録。
    pub fn new() -> Self {
        Self::default()
    }

    /// 1 件記録する（今あるものより強いときだけ置き換える。数値伝播と戻しが混じれば、戻した理由を数値伝播の記録に残す）。
    pub(crate) fn record(&self, report: PropagationReport) {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *slot = Some(PropagationReport::merged(slot.take(), report));
    }

    /// 記録したもの（無ければ `None`）。
    pub fn report(&self) -> Option<PropagationReport> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numerical() -> PropagationReport {
        PropagationReport::Numerical {
            central: CentralBody::Earth,
            forces: ForceConfig::element_orbit_defaults(CentralBody::Earth, 2).expect("forces"),
            left_out: Vec::new(),
            fell_back: Vec::new(),
        }
    }

    fn fell(reason: &str) -> PropagationReport {
        PropagationReport::FellBack {
            reasons: vec![reason.to_owned()],
        }
    }

    fn fell_back_of(r: Option<PropagationReport>) -> Vec<String> {
        match r {
            Some(PropagationReport::Numerical { fell_back, .. }) => fell_back,
            other => panic!("{other:?}"),
        }
    }

    /// 一部の区間が J2 に戻っても、数値伝播の記録に戻した理由が残る（どちらの順でも。同じ理由は 1 つ）。
    #[test]
    fn a_fall_back_in_one_leg_is_kept_beside_the_numerical_report() {
        for order in [0, 1] {
            let log = PropagationLog::new();
            let (a, b) = if order == 0 {
                (numerical(), fell("no conversion"))
            } else {
                (fell("no conversion"), numerical())
            };
            log.record(a);
            log.record(b);
            log.record(fell("no conversion"));
            assert_eq!(fell_back_of(log.report()), ["no conversion"]);
        }
    }

    /// すべての区間が数値伝播なら戻した理由は空。戻しだけなら戻しのまま。
    #[test]
    fn only_numerical_legs_have_no_fall_back_and_only_fall_backs_stay_fall_backs() {
        let log = PropagationLog::new();
        log.record(numerical());
        log.record(numerical());
        assert!(fell_back_of(log.report()).is_empty());
        let log = PropagationLog::new();
        log.record(PropagationReport::Analytic);
        log.record(fell("a"));
        log.record(fell("a"));
        assert_eq!(log.report(), Some(fell("a")));
    }

    /// 理由の違う戻しが先に続き、数値伝播の区間が後に来ても、戻した理由はすべて残る（数値伝播が先の順序と同じ表示）。
    #[test]
    fn different_fall_back_reasons_survive_whatever_the_leg_order() {
        let orders: [&[usize]; 3] = [&[0, 1, 2], &[2, 0, 1], &[0, 2, 1]];
        for order in orders {
            let log = PropagationLog::new();
            let legs = [fell("equatorial"), fell("eccentric"), numerical()];
            for &i in order {
                log.record(legs[i].clone());
            }
            let mut got = fell_back_of(log.report());
            got.sort();
            assert_eq!(got, ["eccentric", "equatorial"], "{order:?}");
        }
        // 戻しだけなら、異なる理由はどちらも残る
        let log = PropagationLog::new();
        log.record(fell("a"));
        log.record(fell("b"));
        assert_eq!(
            log.report(),
            Some(PropagationReport::FellBack {
                reasons: vec!["a".into(), "b".into()]
            })
        );
    }
}
