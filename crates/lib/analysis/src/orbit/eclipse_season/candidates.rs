//! 季節の候補日。電源の逆算のように「最悪の日」を 1 つに決められない解析が、評価する日を季節の解析の結果から選ぶ入口
//! （**候補日の選び方の正本はここだけ**）。
//!
//! 候補は次の種類で、同じ日が複数の種類に当たれば 1 つにまとめて種類を並べる（並びは下の順）。
//! - `LongestEclipse`: 中心天体の蝕（本影 + 半影）が最長の日。蝕の最大のエネルギーを使う日。
//! - `BetaMax` / `BetaMin`: β が最大・最小の日（符号つき。固定パネルの面の法線は軌道面の北側・南側で太陽との角度が違うので、
//!   符号を分けて両端を見る）。
//! - `BetaAbsMin`: |β| が最小の日（太陽が軌道面の近くを通る日で、蝕が長く、軌道面の法線方向の面の発電が小さい）。
//!   |β| の最大は符号つきの両端のどちらかなので、別の種類にしない。
//! - `ParentEclipse`: 中心天体のほかの天体（月周回なら地球、地球周回なら月）の影を含む最長の蝕の日。区間は [`ParentEclipse`] で持ち、
//!   季節のサンプル日とは別に探した連続した区間なので、その日の β は最も近いサンプル日のもの。

use super::parent::ParentEclipse;
use super::{EclipseSeasonOutput, EclipseSeasonPoint, eclipse};
use sat_astro::time::Epoch;
use sat_units::typed::{Angle, Qty, Time};
use serde::{Deserialize, Serialize};

/// 候補日の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SeasonCandidateKind {
    /// 中心天体の蝕が最長の日
    LongestEclipse,
    /// β が最大の日
    BetaMax,
    /// β が最小の日
    BetaMin,
    /// |β| が最小の日
    BetaAbsMin,
    /// 中心天体のほかの天体の影を含む蝕が最長の日
    ParentEclipse,
}

impl SeasonCandidateKind {
    /// 判定の文に書く名前（英語）。
    pub fn text(self) -> &'static str {
        match self {
            Self::LongestEclipse => "longest eclipse",
            Self::BetaMax => "largest β",
            Self::BetaMin => "smallest β",
            Self::BetaAbsMin => "smallest |β|",
            Self::ParentEclipse => "longest eclipse involving a second body",
        }
    }
}

/// 季節の候補日 1 つ。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SeasonCandidate {
    /// この日が当たった種類（同じ日が複数に当たれば全部。空にならない）
    pub kinds: Vec<SeasonCandidateKind>,
    /// 日付（季節のサンプル日。`ParentEclipse` だけの候補は蝕の始め）
    pub epoch: Epoch,
    /// その日の β
    pub beta: Qty<Angle>,
    /// その日の 1 周の蝕（本影 + 半影）。`ParentEclipse` だけの候補は連続した蝕の長さ
    pub eclipse: Qty<Time>,
    /// 親の天体の影を含む蝕の区間（`ParentEclipse` を含む候補だけ）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<ParentEclipse>,
}

impl SeasonCandidate {
    /// 種類に `kind` を含むか。
    pub fn is(&self, kind: SeasonCandidateKind) -> bool {
        self.kinds.contains(&kind)
    }

    fn at(kind: SeasonCandidateKind, p: &EclipseSeasonPoint) -> Self {
        Self {
            kinds: vec![kind],
            epoch: p.epoch,
            beta: p.beta,
            eclipse: Qty::from_raw(eclipse(p)),
            parent: None,
        }
    }
}

impl EclipseSeasonOutput {
    /// 季節の候補日（最長の蝕の日が先頭。つづいて β 最大・β 最小・|β| 最小の日、親の天体の影を含む蝕の日）。
    /// 同じ日のものは 1 つにまとめる。サンプル日が 1 つもなければ空。
    pub fn candidates(&self) -> Vec<SeasonCandidate> {
        let mut out: Vec<SeasonCandidate> = Vec::new();
        let abs_min = self
            .points
            .iter()
            .fold(None::<&EclipseSeasonPoint>, |best, p| match best {
                Some(b) if b.beta.value().abs() <= p.beta.value().abs() => Some(b),
                _ => Some(p),
            });
        let points = [
            (SeasonCandidateKind::LongestEclipse, Some(&self.longest)),
            (SeasonCandidateKind::BetaMax, Some(&self.beta_max)),
            (SeasonCandidateKind::BetaMin, Some(&self.beta_min)),
            (SeasonCandidateKind::BetaAbsMin, abs_min),
        ];
        for (kind, point) in points {
            let Some(p) = point else { continue };
            match out
                .iter_mut()
                .find(|c| c.parent.is_none() && c.epoch == p.epoch)
            {
                Some(c) => c.kinds.push(kind),
                None => out.push(SeasonCandidate::at(kind, p)),
            }
        }
        if let Some(event) = self.parent_shadow.as_ref().and_then(|s| s.longest.as_ref()) {
            out.push(SeasonCandidate {
                kinds: vec![SeasonCandidateKind::ParentEclipse],
                epoch: event.start,
                beta: self.nearest_beta(event.start),
                eclipse: event.duration,
                parent: Some(event.clone()),
            });
        }
        out
    }

    /// 日付 `at` に最も近いサンプル日の β。
    fn nearest_beta(&self, at: Epoch) -> Qty<Angle> {
        self.points
            .iter()
            .min_by(|a, b| {
                let (da, db) = (
                    at.seconds_since(a.epoch).abs(),
                    at.seconds_since(b.epoch).abs(),
                );
                da.total_cmp(&db)
            })
            .map_or(self.longest.beta, |p| p.beta)
    }
}
