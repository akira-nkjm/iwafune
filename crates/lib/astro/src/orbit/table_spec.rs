//! 表の軌道: 時刻ごとの位置と速度の表（外で設計した低推力の弧、外部の暦）を、そのまま軌道として使う
//! （[`super::Trajectory::Table`]）。伝播も力の式も無く、表の行の間を位置と速度からの 3 次のエルミート補間
//! （[`super::track::hermite`]。数値伝播の表と同じ補間）で求める。
//!
//! # 座標系
//! 位置・速度は原点の天体の中心からの相対で、向きは ECI（J2000 平均赤道の慣性系。[`OrbitState`] と同じ）。
//! ほかの向きや単位で書かれた表は、[`StateTable`] を作る側が換算する。
//!
//! # 範囲
//! 表は繰り返さない（[`Cycle::OneOff`](super::Cycle)）。**表の範囲の外の時刻はエラー**にし、端の外へ延長しない
//! （許すのは時刻の丸めの分 [`TABLE_TIME_TOL_S`] だけで、その時刻は端の行とみなす）。
//!
//! # 補間の誤差
//! 円軌道に近い区間の位置の相対誤差は `(2π Δt / P)⁴ / 384`（`Δt` は行の間隔、`P` はその距離での 1 周の時間）。
//! 1 周 100 行で 4e-8、1 周 20 行で 3e-5。行の間で速度が跳ぶ表（瞬時の噴射）は、その区間の中でなだらかになる。

use super::track::{OrbitTrack, TABLE_STEPS_PER_ORBIT, hermite_within};
use crate::AstroError;
use crate::ephem::CentralBody;
use crate::math::Vec3;
use crate::state::OrbitState;
use crate::time::Epoch;
use core::f64::consts::TAU;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// 表の端の外の時刻を端とみなす許容 [s]（元期の差の丸めの分。弧の境の許容 `BREAK_TIME_TOL_S` と同じ 1 ms）。
pub const TABLE_TIME_TOL_S: f64 = 1.0e-3;

/// 時刻（昇順）と状態の表。作るのは [`StateTable::new`]（値を検査する）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(try_from = "StateRows", into = "StateRows")]
#[cfg_attr(feature = "ts", ts(as = "StateRows"))]
pub struct StateTable {
    // 複製しても行は共有する（軌道は解析の入力ごとに複製される）
    times_s: Arc<[f64]>,
    states: Arc<[OrbitState]>,
}

/// [`StateTable`] の JSON の形。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct StateRows {
    /// 行の時刻（昇順 [s]）
    pub times_s: Vec<f64>,
    /// 行の位置 [m]（x, y, z）
    pub positions_m: Vec<[f64; 3]>,
    /// 行の速度 [m/s]（x, y, z）
    pub velocities_m_s: Vec<[f64; 3]>,
}

impl From<StateTable> for StateRows {
    fn from(t: StateTable) -> Self {
        let row = |v: Vec3| [v.x, v.y, v.z];
        Self {
            positions_m: t.states.iter().map(|s| row(s.r_eci)).collect(),
            velocities_m_s: t.states.iter().map(|s| row(s.v_eci)).collect(),
            times_s: t.times_s.to_vec(),
        }
    }
}

impl TryFrom<StateRows> for StateTable {
    type Error = AstroError;

    fn try_from(rows: StateRows) -> Result<Self, AstroError> {
        let n = rows.times_s.len();
        if rows.positions_m.len() != n || rows.velocities_m_s.len() != n {
            return Err(AstroError::InvalidInput(format!(
                "The state table has {n} times, {} positions and {} velocities; the numbers must be equal",
                rows.positions_m.len(),
                rows.velocities_m_s.len()
            )));
        }
        let states = rows
            .positions_m
            .iter()
            .zip(&rows.velocities_m_s)
            .map(|(r, v)| OrbitState {
                r_eci: Vec3::new(r[0], r[1], r[2]),
                v_eci: Vec3::new(v[0], v[1], v[2]),
            })
            .collect();
        Ok(Self::new(rows.times_s, states)?)
    }
}

/// 表にできない行の誤り。呼ぶ側が元のファイルの行を示せるよう、行の添字を持つ。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct StateTableError {
    /// 誤りのある行の添字（0 から）。表全体の誤りなら `None`
    pub row: Option<usize>,
    pub message: String,
}

impl From<StateTableError> for AstroError {
    fn from(e: StateTableError) -> Self {
        Self::InvalidInput(e.message)
    }
}

impl StateTable {
    /// 行の時刻 [s] と状態から作る。2 行以上、時刻は有限で厳密に昇順、位置・速度は有限で位置は 0 でないこと。
    /// 誤りの文の行の番号は 1 から数える。
    pub fn new(times_s: Vec<f64>, states: Vec<OrbitState>) -> Result<Self, StateTableError> {
        let error = |row, message| Err(StateTableError { row, message });
        if times_s.len() != states.len() || times_s.len() < 2 {
            return error(
                None,
                format!(
                    "A state table needs at least two rows, each with a time and a state ({} times, {} states)",
                    times_s.len(),
                    states.len()
                ),
            );
        }
        for (i, (t, s)) in times_s.iter().zip(&states).enumerate() {
            let (r, v) = (s.r_eci, s.v_eci);
            let finite = [*t, r.x, r.y, r.z, v.x, v.y, v.z]
                .iter()
                .all(|c| c.is_finite());
            if !finite || r.norm() == 0.0 {
                return error(
                    Some(i),
                    format!(
                        "Row {} of the state table must have finite values and a position that is not zero",
                        i + 1
                    ),
                );
            }
            if i > 0 && *t <= times_s[i - 1] {
                return error(
                    Some(i),
                    format!(
                        "The times of the state table must increase (row {} is not after row {i})",
                        i + 1
                    ),
                );
            }
        }
        Ok(Self {
            times_s: times_s.into(),
            states: states.into(),
        })
    }

    /// 行の時刻 [s]（昇順）。
    pub fn times_s(&self) -> &[f64] {
        &self.times_s
    }

    /// 行の状態。
    pub fn states(&self) -> &[OrbitState] {
        &self.states
    }

    /// 位置の変化が速度と合わない度合いの最大: 隣り合う行 `i − 1`・`i` の、位置の差と `Δt (v₀ + v₁) / 2` の差の、
    /// 移動の長さに対する割合。返すのは (後の行の添字 `i`, 割合)。円軌道では `(2π Δt / P)² / 12` ほどで、速度の単位か列を
    /// 誤った表と、行の間隔が粗すぎる表で大きくなる。
    pub fn velocity_mismatch(&self) -> (usize, f64) {
        let mut worst = (1, 0.0); // 表は 2 行以上なので、最初の区間の後の行
        for i in 1..self.times_s.len() {
            let dt = self.times_s[i] - self.times_s[i - 1];
            let (a, b) = (&self.states[i - 1], &self.states[i]);
            let moved = b.r_eci - a.r_eci;
            let expected = (a.v_eci + b.v_eci) * (0.5 * dt);
            let length = moved.norm().max(expected.norm());
            let ratio = (moved - expected).norm() / length;
            if length > 0.0 && ratio > worst.1 {
                worst = (i, ratio);
            }
        }
        worst
    }

    fn first_s(&self) -> f64 {
        self.times_s[0]
    }

    fn last_s(&self) -> f64 {
        self.times_s[self.times_s.len() - 1]
    }
}

/// 表で書かれた軌道（[`super::Trajectory::Table`]）。元期から期間 `span_s` までが解析の評価する範囲で、表の範囲の中にある。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TableSpec {
    /// 元期（時刻 0）
    pub epoch: Epoch,
    /// 原点の天体（位置・速度の基準。直下点・日陰・遮りの基準でもある）
    #[serde(default)]
    pub central: CentralBody,
    /// 元期の、表の時刻での値 [s]（始めを付け替えると進む。表そのものは変えない）
    #[serde(default)]
    pub start_s: f64,
    /// 1 回限りの期間 [s]（[`Cycle::OneOff`](super::Cycle) の長さ）
    pub span_s: f64,
    /// 表
    pub table: StateTable,
}

impl TableSpec {
    /// 表の全体を使う軌道。`time_zero` は表の時刻 0 の時刻で、元期は最初の行、期間は最後の行まで。
    pub fn new(time_zero: Epoch, central: CentralBody, table: StateTable) -> Self {
        Self {
            epoch: time_zero.plus_seconds(table.first_s()),
            central,
            start_s: table.first_s(),
            span_s: table.last_s() - table.first_s(),
            table,
        }
    }

    /// 期間が正の有限の値で、元期から期間の終わりまでが表の範囲の中にあるかを確かめる。
    pub fn validate(&self) -> Result<(), AstroError> {
        if !(self.span_s.is_finite() && self.span_s > 0.0) {
            return Err(AstroError::InvalidInput(format!(
                "The span of a table orbit must be positive ({} s)",
                self.span_s
            )));
        }
        self.check_inside(0.0)?;
        self.check_inside(self.span_s)
    }

    /// 元期から `t_s` 秒後が表の範囲の中か（許容 [`TABLE_TIME_TOL_S`]）。
    fn check_inside(&self, t_s: f64) -> Result<(), AstroError> {
        let (first, last) = (self.table.first_s(), self.table.last_s());
        let at = self.start_s + t_s;
        if (first - TABLE_TIME_TOL_S..=last + TABLE_TIME_TOL_S).contains(&at) {
            return Ok(());
        }
        let iso = |table_s: f64| self.epoch.plus_seconds(table_s - self.start_s).to_iso();
        Err(AstroError::InvalidInput(format!(
            "The time {} is outside the orbit table ({} to {}); a table orbit is not extended beyond its rows",
            iso(at),
            iso(first),
            iso(last)
        )))
    }

    /// 元期からの秒 `times_s` での状態（行の時刻ちょうどは行の値、間は補間）。表の範囲の外があればエラー。
    pub fn states_at(&self, times_s: &[f64]) -> Result<Vec<OrbitState>, AstroError> {
        times_s
            .iter()
            .map(|t| {
                self.check_inside(*t)?;
                Ok(hermite_within(
                    &self.table.times_s,
                    &self.table.states,
                    self.start_s + t,
                ))
            })
            .collect()
    }

    /// 元期から `span_s` 秒までの任意の時刻の状態を求める道具。表の行をそのまま格子に使う（間引きも補い直しもしない）。
    pub(super) fn track(&self, span_s: f64) -> Result<OrbitTrack, AstroError> {
        self.check_inside(0.0)?;
        self.check_inside(span_s)?;
        let t = self
            .table
            .times_s
            .iter()
            .map(|t| t - self.start_s)
            .collect();
        Ok(OrbitTrack::from_rows(t, self.table.states.to_vec()))
    }

    /// 期間の中の行の時刻（元期からの経過 [s]、昇順）。
    pub(super) fn row_times_s(&self) -> Vec<f64> {
        self.table
            .times_s
            .iter()
            .map(|t| t - self.start_s)
            .filter(|t| (0.0..=self.span_s).contains(t))
            .collect()
    }

    /// `start`（元期から `dt_s` 秒後）を元期にした同じ軌道。期間は残りの長さ（範囲の検査は呼ぶ側）。
    pub(super) fn starting_at(&self, start: Epoch, dt_s: f64) -> Self {
        Self {
            epoch: start,
            start_s: self.start_s + dt_s,
            span_s: self.span_s - dt_s,
            ..self.clone()
        }
    }

    /// 軌道の動きを逃さずに走査する刻み [s]: 行ごとの、その距離をその速さで 1 周する時間 `2π r / v` の最小の
    /// [`TABLE_STEPS_PER_ORBIT`] 分の 1（円軌道では周期の同じ割合）。行の間隔には依らない（影の走査が使う）。
    pub fn table_step_s(&self) -> f64 {
        let turn = self
            .table
            .states
            .iter()
            .map(|s| TAU * s.r_eci.norm() / s.v_eci.norm())
            .fold(f64::INFINITY, f64::min);
        turn.min(self.span_s) / TABLE_STEPS_PER_ORBIT
    }
}

#[cfg(test)]
mod tests;
