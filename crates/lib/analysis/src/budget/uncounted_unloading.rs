//! 質量に数えられなかった、RCS でのアンロードの推薬。
//!
//! RCS のスラスタがタンクを名指しているのに、アンロードの推薬を求められない（0 ではなく分からない）ことを表す。求める側（`propulsion.propellant`）と、
//! その質量を使う側（質量のバジェット・打ち上げ適合・準静的荷重・固有振動数・軌道維持）が同じ型と文を使う。
//! **質量が増えると悪くなる判定は、適合（`ok`）にせず警告にする**（[`UncountedUnloading::hold`]・[`UncountedUnloading::hold_check`]。違反は違反のまま）。

use crate::spec::{Check, Verdict};
use serde::{Deserialize, Serialize};

/// アンロードの推薬が数えられていないことの注意の判定のキー。
pub const UNLOADING_PROPELLANT_KEY: &str = "unloading_propellant";

/// アンロードの推薬を求められない理由。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum UncountedReason {
    /// `aocs.rw_unloading` の入力が足りない
    InputsMissing,
    /// 区間の長さが無い（どのフェーズにも期間が無く、ミッション期間も無い）
    NoDuration,
    /// 捨てる向きのトルクを出せるスラスタが無い区間がある
    NotUnloadable,
}

/// 数えられなかったアンロードの推薬。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct UncountedUnloading {
    /// タンクを名指す RCS のスラスタの部品の ID
    pub thrusters: Vec<String>,
    /// そのスラスタが推薬を取るタンクの部品の ID（重複なし、ID の順）
    pub tanks: Vec<String>,
    pub reason: UncountedReason,
    /// 求められなかった区間のフェーズの ID（`not_unloadable` のとき。フェーズに期間の無い設計では空）
    #[serde(default)]
    pub uncounted_phases: Vec<String>,
}

impl UncountedUnloading {
    /// 計算できない理由とスラスタ。
    fn cause(&self) -> String {
        let reason = match self.reason {
            UncountedReason::InputsMissing => {
                "aocs.rw_unloading does not have all the inputs it needs".to_owned()
            }
            UncountedReason::NoDuration => {
                "neither the phases nor the mission have a duration".to_owned()
            }
            UncountedReason::NotUnloadable if self.uncounted_phases.is_empty() => {
                "no thruster can produce the torque to dump the momentum".to_owned()
            }
            UncountedReason::NotUnloadable => format!(
                "no thruster can produce the torque to dump the momentum in phase {}",
                self.uncounted_phases.join(", ")
            ),
        };
        format!("{reason}; thrusters {}", self.thrusters.join(", "))
    }

    /// 積む推薬に足りないとき（搭載量を書いていない）の、理由と直し方の文（英語。文の終わりの句点は付けない）。
    pub fn message(&self) -> String {
        format!(
            "The RCS unloading propellant is not counted in tank {} ({}), so the real propellant mass may be higher. Fix this, or write the tank load (`propellant_mass`)",
            self.tanks.join(", "),
            self.cause()
        )
    }

    /// 搭載量を書いてあるときの文。質量は書いた量で決まり、確かめられないのは必要な量との余裕と、使ったあとの残り。
    fn written_message(&self) -> String {
        format!(
            "The RCS unloading propellant drawn from tank {} cannot be computed ({}). The written load gives the loaded mass, but its margin and the propellant left at the end of life are not confirmed",
            self.tanks.join(", "),
            self.cause()
        )
    }

    /// 積む推薬に足りない解析に添える注意。
    pub fn check(&self) -> Check {
        Self::warning(self.message())
    }

    /// 注意の文。`self` のうち積む推薬に足りない分が `load`（搭載量を書いていないタンクの分）で、残りは搭載量を書いたタンクの分。
    pub fn messages(&self, load: Option<&Self>) -> Vec<String> {
        let written = self.without(load).map(|w| w.written_message());
        load.map(Self::message).into_iter().chain(written).collect()
    }

    /// [`Self::messages`] を判定にしたもの（搭載量と使ったあとの残りの両方を使う解析に添える）。
    pub fn checks(&self, load: Option<&Self>) -> Vec<Check> {
        self.messages(load).into_iter().map(Self::warning).collect()
    }

    /// `other` のスラスタとタンクを除いた残り（スラスタが名指すタンクは 1 つなので、両方を同じように除ける）。
    fn without(&self, other: Option<&Self>) -> Option<Self> {
        let mut rest = self.clone();
        if let Some(o) = other {
            rest.thrusters.retain(|t| !o.thrusters.contains(t));
            rest.tanks.retain(|t| !o.tanks.contains(t));
        }
        (!rest.tanks.is_empty()).then_some(rest)
    }

    fn warning(message: String) -> Check {
        Check::new(
            UNLOADING_PROPELLANT_KEY,
            "RCS unloading propellant",
            Verdict::Warning,
            message,
        )
    }

    /// 質量が増えると悪くなる判定。適合は確かめられないので警告にする。
    pub fn hold(verdict: Verdict) -> Verdict {
        match verdict {
            Verdict::Ok => Verdict::Warning,
            v => v,
        }
    }

    /// [`Self::hold`] を判定 1 つに当て、警告にしたときは理由を文に足す。
    pub fn hold_check(mut check: Check) -> Check {
        if check.verdict == Verdict::Ok {
            check.verdict = Self::hold(check.verdict);
            check
                .message
                .push_str(". Not confirmed: the RCS unloading propellant is not counted");
        }
        check
    }
}
