//! 軌道の一般化: 「時刻の関数としての状態」と「繰り返しの長さ」だけを共通の入口にする。
//!
//! 解析の多くはケプラー要素そのものを読まず、時刻での状態・中心天体・元期・周期（繰り返しの長さ）しか使わない。
//! その入口が [`Trajectory`]（どこから来る軌道か）と [`Cycle`]（周期か、1 回限りの期間か）。
//! [`Trajectory::Elements`]（[`OrbitSpec`]）の関数は [`OrbitSpec`] の関数にそのまま渡す（数値は変わらない）。
//! どの軌道にも、1 回限りの期間を持たせられる（[`Trajectory::with_span`]。[`Trajectory::Spanned`]）。期間を持つと
//! [`Cycle`] は [`Cycle::OneOff`] になり、中身の軌道の伝播は変えない（日付つきの遷移の巡航のように、周期的でない弧を
//! 二体の軌道で表すときに使う）。状態ベクトルの軌道（[`Trajectory::State`]）は期間が必須で、同じ [`Cycle::OneOff`]・
//! [`Trajectory::with_span`]・`span_s` の書き方を使う（期間は [`StateSpec`] の欄で、`Spanned` で包まない）。
//! 回転座標系の軌跡（[`Trajectory::Synodic`]。ラグランジュ点・ハロー軌道。円制限三体問題の軌道を暦の 2 天体の位置に載せたもの）は周期的で、
//! 中心天体は 2 天体のうちの副天体。時刻ごとの状態の表（[`Trajectory::Table`]。外で設計した軌道や外部の暦）は 1 回限りで、
//! 期間は [`TableSpec`] の欄（`Spanned` で包まない）、表の範囲の外はエラー。ほかの source は、この列挙型に変種を足し、
//! 下の各メソッドに分岐を足すだけで増やせる（呼び出し側は変えない）。
//! ケプラー要素が本当に要る処理は [`Trajectory::elements`] を通して取り、無ければ対象外として扱う
//! （期間を持つ軌道は、要素で書かれていても周期的でないので `None`。状態ベクトルと表の軌道も `None`）。
//!
//! 時間の順に並んだ弧の連鎖（[`Trajectory::Arcs`]。[`chain::ArcChain`]）は、期間を持つ軌道を隣り合う弧が接するように並べたもの
//! （スイングバイのある巡航: 通過の日に位置は連続で速度が跳ぶ）。**弧が 1 本ならこの変種を作らず、その弧（[`Trajectory::Spanned`] や
//! [`Trajectory::State`]）そのもの**（[`Trajectory::chain`]）。各メソッドは時刻の弧に渡すだけで、弧ごとの評価を重ねて書かない。

mod chain;
mod rebase;
mod repr;

pub use chain::ArcChain;
#[cfg(feature = "ts")]
use repr::TrajectoryRepr;

use super::track::TABLE_STEPS_PER_ORBIT;
use super::{OrbitSpec, OrbitState, OrbitTrack, StateSpec, SynodicSpec, TableSpec};
use crate::AstroError;
use crate::ephem::CentralBody;
use crate::ode::{step_count, step_offsets};
use crate::time::Epoch;

/// 状態ベクトル軌道の表に許す最大点数（時刻 8 B と状態 48 B で約 56 MB）。
const MAX_STATE_TRACK_SAMPLES: usize = 1_000_000;

/// JSON の `source` の値: 回転座標系の軌跡（[`Trajectory::Synodic`]）。**この綴りを書くのはここだけ**（読み書きと、解析の入力からこの軌道を見つける側が使う）。
pub const LIBRATION_SOURCE: &str = "libration";

/// 地球からの距離を、高度から決まる斜距離でなく、地球までの距離の時系列（[`crate::ground::earth_range`]）で測る軌道か。
/// 中心天体が地球でない軌道、または中心天体が地球でも高度（長半径）を持たない軌道（回転座標系の軌跡・状態ベクトルの軌道・表の軌道。
/// 太陽–地球 L2 のように中心天体は地球でも、地球から百万 km 以上離れる）。**この判定はここだけ**（通信の回線の距離と回線が閉じる条件が使う）。
pub fn measures_range_from_earth(central: CentralBody, altitude_m: Option<f64>) -> bool {
    central != CentralBody::Earth || altitude_m.is_none()
}

/// 軌道の繰り返しの長さ。周期の置き換え。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cycle {
    /// 周期的な軌道（1 周回の長さ [s]）。
    Periodic { period_s: f64 },
    /// 繰り返さない軌道（飛行時間や指定した期間 [s]）。
    OneOff { span_s: f64 },
}

impl Cycle {
    /// 繰り返しの 1 単位の長さ [s]（周期、または 1 回限りの期間）。
    pub fn length_s(&self) -> f64 {
        match *self {
            Self::Periodic { period_s } => period_s,
            Self::OneOff { span_s } => span_s,
        }
    }

    /// 周期的なら周期 [s]。1 回限りなら `None`。
    pub fn period_s(&self) -> Option<f64> {
        match *self {
            Self::Periodic { period_s } => Some(period_s),
            Self::OneOff { .. } => None,
        }
    }
}

/// 解析に渡す軌道。時刻の関数としての状態と中心天体・元期・[`Cycle`] を共通の入口として持つ。
///
/// JSON では、`source` が無ければ [`Trajectory::Elements`] と読み、`Elements` は [`OrbitSpec`] と同じ形（タグ無し）で
/// 書く。このため、軌道を [`OrbitSpec`] で書いていた既存の入力はそのまま読め、書き出しも変わらない。
/// 要素以外の source は `source` のタグ（`"state"`）で区別する（[`TrajectoryRepr`]）。
#[derive(Debug, Clone)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
// JSON の形は TrajectoryRepr（要素は OrbitSpec に期間があれば `span_s` を足したもの、状態ベクトルは `source = "state"` を足したもの）。
#[cfg_attr(feature = "ts", ts(as = "TrajectoryRepr"))]
pub enum Trajectory {
    /// ケプラー要素（今の軌道）。
    Elements(OrbitSpec),
    /// 状態ベクトル（元期・原点の天体・位置・速度・力の設定・期間）を既存の数値伝播で伝播する軌道。繰り返しは常に 1 回限り。
    State(StateSpec),
    /// 2 天体の回転座標系での軌跡（ラグランジュ点そのもの、またはハロー軌道。円制限三体問題の軌道を暦の 2 天体の位置に載せたもの）。
    /// 繰り返しは周期的（ハローの周期、固定点は 2 天体の公転周期）。
    Synodic(SynodicSpec),
    /// 時刻ごとの状態の表（行の間は補間、表の範囲の外はエラー）。繰り返しは常に 1 回限り。
    Table(TableSpec),
    /// 1 回限りの期間 `span_s` [s] を持つ軌道（[`Cycle::OneOff`]）。伝播・中心天体・元期は `orbit` のまま。
    Spanned { orbit: Box<Trajectory>, span_s: f64 },
    /// 時間の順に並べた 2 本以上の弧（それぞれ期間を持つ軌道）。隣り合う弧の境（折れ目）で位置は連続、速度は跳ぶ。
    /// 繰り返しは全体で 1 回限り。作るのは [`Trajectory::chain`]（弧が 1 本ならその弧を返す）。
    Arcs(ArcChain),
}

impl From<OrbitSpec> for Trajectory {
    fn from(spec: OrbitSpec) -> Self {
        Self::Elements(spec)
    }
}

impl OrbitSpec {
    /// 繰り返しの長さ。要素で書かれた軌道は周期的（Kepler 周期）。**周期から [`Cycle`] を作るのはここだけ**
    /// （[`Trajectory::cycle`] もこれを使う）。
    pub fn cycle(&self) -> Cycle {
        Cycle::Periodic {
            period_s: self.period_s(),
        }
    }
}

impl Trajectory {
    /// 1 回限りの期間 `span_s` [s] を持たせる（すでにあれば置き換える）。期間は正の有限の値（検査は呼ぶ側）。
    /// 状態ベクトルと表の軌道は期間が自分の欄なので、その欄を置き換える（表の範囲を超える期間は、状態を求めるときにエラーになる）。
    /// 弧の連鎖は全体の期間を置き換える（期間の外の弧は落とし、最後の弧を `span_s` の終わりまで縮める・延ばす）。
    pub fn with_span(self, span_s: f64) -> Self {
        match self {
            Self::Arcs(chain) => chain.with_span(span_s),
            Self::Spanned { orbit, .. } => Self::Spanned { orbit, span_s },
            Self::State(spec) => Self::State(StateSpec { span_s, ..spec }),
            Self::Table(spec) => Self::Table(TableSpec { span_s, ..spec }),
            orbit => Self::Spanned {
                orbit: Box::new(orbit),
                span_s,
            },
        }
    }

    /// 1 回限りの期間 [s]（周期的な軌道は `None`）。
    pub fn span_s(&self) -> Option<f64> {
        match self {
            Self::Elements(_) | Self::Synodic(_) => None,
            Self::State(s) => Some(s.span_s),
            Self::Table(s) => Some(s.span_s),
            Self::Spanned { span_s, .. } => Some(*span_s),
            Self::Arcs(c) => Some(c.span_s()),
        }
    }

    /// 弧の連鎖を作る（時間の順の弧。それぞれ期間を持つ軌道で、隣り合う弧は前の弧の終わりで接する。検査は [`ArcChain::new`]）。
    /// **弧が 1 本なら変種を足さず、その弧そのもの**を返す（1 本の弧は今までの [`Trajectory::Spanned`]・[`Trajectory::State`]）。
    pub fn chain(mut arcs: Vec<Trajectory>) -> Result<Self, AstroError> {
        if arcs.len() == 1 {
            return chain::check_arc(&arcs[0], 0).map(|()| arcs.remove(0));
        }
        ArcChain::new(arcs).map(Self::Arcs)
    }

    /// 弧の境（折れ目）の時刻（元期からの経過 [s]、昇順）。弧が 1 本・周期的な軌道は空。位置は境で連続だが速度は跳ぶので、
    /// 境をまたぐ補間・極値の詰めは境で分ける。**境の時刻を答えるのはここだけ**（解析の側で弧の構造を調べない）。
    pub fn breakpoints_s(&self) -> Vec<f64> {
        match self {
            Self::Arcs(c) => c.breakpoints_s(),
            _ => Vec::new(),
        }
    }

    /// 状態の表の行の時刻（元期からの経過 [s]、昇順。元期より前と期間の後の行は除く）。表を持たない軌道は空。
    /// 行の間隔は速さから決まる刻み（[`Self::table_step_s`]）より細かいことがあるので、行の値を落とさない走査に足す。
    pub fn row_times_s(&self) -> Vec<f64> {
        match self {
            Self::Table(s) => s.row_times_s(),
            Self::Spanned { orbit, span_s } => {
                let mut rows = orbit.row_times_s();
                rows.retain(|t| t <= span_s);
                rows
            }
            Self::Arcs(c) => c.row_times_s(),
            Self::Elements(_) | Self::State(_) | Self::Synodic(_) => Vec::new(),
        }
    }

    /// 元期（時刻 0 の時刻）。
    pub fn epoch(&self) -> Epoch {
        match self {
            Self::Elements(o) => o.epoch,
            Self::State(s) => s.epoch,
            Self::Table(s) => s.epoch,
            Self::Synodic(s) => s.epoch,
            Self::Spanned { orbit, .. } => orbit.epoch(),
            Self::Arcs(c) => c.epoch(),
        }
    }

    /// 中心天体（位置・速度の原点、直下点・日陰・遮りの基準）。
    pub fn central(&self) -> CentralBody {
        match self {
            Self::Elements(o) => o.central,
            Self::State(s) => s.central,
            Self::Table(s) => s.central,
            Self::Synodic(s) => s.central(),
            Self::Spanned { orbit, .. } => orbit.central(),
            Self::Arcs(c) => c.central(),
        }
    }

    /// 中心天体のほかに日陰を作る天体。**中心天体以外の日陰の天体を決めるのはここだけ**（時系列の日照率と季節解析が使う）。
    /// ケプラー要素・状態ベクトル・表の軌道は、月の周回なら地球、地球の周回なら月。惑星の周回は無し
    /// （親の太陽は影を作らず、惑星の衛星の影は数えない）。回転座標系の軌跡は、主天体が太陽でなければ主天体
    /// （地球–月系の月の向こうの点に、地球が影を落とす）。
    pub fn extra_shadow_caster(&self) -> Option<CentralBody> {
        match self {
            Self::Synodic(s) => s.extra_shadow_caster(),
            Self::Spanned { orbit, .. } => orbit.extra_shadow_caster(),
            Self::Arcs(c) => c.first().extra_shadow_caster(),
            Self::Elements(_) | Self::State(_) | Self::Table(_) => match self.central() {
                CentralBody::Earth => Some(CentralBody::Moon),
                central => central.parent().filter(|p| *p != CentralBody::Sun),
            },
        }
    }

    /// 元期から `t_s` 秒後の状態。多数の時刻が要るときは [`Trajectory::states_at`]。
    pub fn state_at(&self, t_s: f64) -> Result<OrbitState, AstroError> {
        match self {
            Self::Elements(o) => o.state_at(t_s),
            Self::State(_) | Self::Synodic(_) | Self::Table(_) => {
                self.states_at(&[t_s])?.pop().ok_or_else(|| {
                    AstroError::InvalidInput("The orbit returned no state for the time".into())
                })
            }
            Self::Spanned { orbit, .. } => orbit.state_at(t_s),
            Self::Arcs(c) => c.state_at(t_s),
        }
    }

    /// 昇順の時刻列 `times_s`（元期からの秒）での状態をまとめて求める。
    pub fn states_at(&self, times_s: &[f64]) -> Result<Vec<OrbitState>, AstroError> {
        match self {
            Self::Elements(o) => o.states_at(times_s),
            Self::State(s) => s.states_at(times_s),
            Self::Table(s) => s.states_at(times_s),
            Self::Synodic(s) => s.states_at(times_s),
            Self::Spanned { orbit, .. } => orbit.states_at(times_s),
            Self::Arcs(c) => c.states_at(times_s),
        }
    }

    /// 元期から `span_s` 秒までの任意の時刻の状態を求める道具（[`OrbitSpec::track`]）。
    /// 状態ベクトルの軌道は、1 回の積分で格子（刻み `max_grid_s` と [`StateSpec::table_step_s`] の小さい方）の表を作り、
    /// 格子の間をエルミート補間する（数値伝播の要素の軌道と同じ表）。表の軌道は、与えられた行をそのまま格子に使う（`max_grid_s` は使わない）。
    pub fn track(&self, span_s: f64, max_grid_s: f64) -> Result<OrbitTrack, AstroError> {
        match self {
            Self::Elements(o) => o.track(span_s, max_grid_s),
            Self::State(s) => {
                let grid = max_grid_s.min(s.table_step_s());
                if !(grid.is_finite() && grid > 0.0) {
                    return Err(AstroError::InvalidInput(
                        "The state orbit track needs a positive, finite sample step".into(),
                    ));
                }
                let count = step_count(span_s, grid);
                if count > MAX_STATE_TRACK_SAMPLES {
                    return Err(AstroError::InvalidInput(format!(
                        "The state orbit track requires too many samples ({count}; limit {MAX_STATE_TRACK_SAMPLES}). Shorten the span or check the initial state"
                    )));
                }
                let t = step_offsets(span_s, grid);
                let states = s.states_at(&t)?;
                Ok(OrbitTrack::from_table(t, states))
            }
            Self::Synodic(s) => {
                let t = step_offsets(span_s, max_grid_s.min(self.table_step_s()));
                Ok(OrbitTrack::from_table(t.clone(), s.states_at(&t)?))
            }
            Self::Table(s) => s.track(span_s),
            Self::Spanned { orbit, .. } => orbit.track(span_s, max_grid_s),
            Self::Arcs(c) => c.track(span_s, max_grid_s),
        }
    }

    /// 任意の時刻の表（[`Trajectory::track`]）の格子の刻み [s] の目安。繰り返しの 1 単位（周期、または期間）の
    /// [`TABLE_STEPS_PER_ORBIT`] 分の 1。状態ベクトルの軌道は近点での 1 周の時間から（[`StateSpec::table_step_s`]）、
    /// 表の軌道は行ごとの 1 周の時間から（[`TableSpec::table_step_s`]）。
    /// 弧の連鎖は弧ごとの刻みの最小（表は弧ごとに作る）。
    pub fn table_step_s(&self) -> f64 {
        match self {
            Self::State(s) => s.table_step_s(),
            Self::Table(s) => s.table_step_s(),
            Self::Arcs(c) => c.table_step_s(),
            _ => self.cycle().length_s() / TABLE_STEPS_PER_ORBIT,
        }
    }

    /// 繰り返しの長さ。ケプラー要素は周期的（Kepler 周期）、期間を持つ軌道・状態ベクトルの軌道・表の軌道は 1 回限り。
    pub fn cycle(&self) -> Cycle {
        match self {
            Self::Elements(o) => o.cycle(),
            Self::State(s) => Cycle::OneOff { span_s: s.span_s },
            Self::Table(s) => Cycle::OneOff { span_s: s.span_s },
            Self::Synodic(s) => Cycle::Periodic {
                period_s: s.period_s(),
            },
            Self::Spanned { span_s, .. } => Cycle::OneOff { span_s: *span_s },
            Self::Arcs(c) => Cycle::OneOff { span_s: c.span_s() },
        }
    }

    /// 地球からの距離を地球までの距離の時系列で測る軌道か（[`measures_range_from_earth`]）。
    pub fn ranges_from_earth(&self) -> bool {
        measures_range_from_earth(self.central(), self.altitude_m())
    }

    /// 高度 [m] = 長半径 − 中心天体の赤道半径（[`OrbitSpec::altitude_m`]。楕円では平均の高さ）。
    /// 期間を持つ軌道は中身の二体の軌道の値。長半径を持たない軌道（状態ベクトルと表の軌道）と、弧ごとに軌道が違う連鎖は `None`。
    pub fn altitude_m(&self) -> Option<f64> {
        match self {
            Self::Elements(o) => Some(o.altitude_m()),
            Self::State(_) | Self::Synodic(_) | Self::Table(_) | Self::Arcs(_) => None,
            Self::Spanned { orbit, .. } => orbit.altitude_m(),
        }
    }

    /// ケプラー要素そのもの。周期的な、要素で書かれた軌道だけが `Some`（β の当て込み・高度・減衰など、要素が要る処理の入口）。
    pub fn elements(&self) -> Option<&OrbitSpec> {
        match self {
            Self::Elements(o) => Some(o),
            Self::State(_)
            | Self::Synodic(_)
            | Self::Table(_)
            | Self::Spanned { .. }
            | Self::Arcs(_) => None,
        }
    }

    /// [`Trajectory::elements`] の可変版（元期や要素を差し替える、要素の軌道だけの処理用）。
    pub fn elements_mut(&mut self) -> Option<&mut OrbitSpec> {
        match self {
            Self::Elements(o) => Some(o),
            Self::State(_)
            | Self::Synodic(_)
            | Self::Table(_)
            | Self::Spanned { .. }
            | Self::Arcs(_) => None,
        }
    }
}

#[cfg(test)]
mod tests;
