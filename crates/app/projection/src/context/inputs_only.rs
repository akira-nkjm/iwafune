//! 入力の誤りだけを調べる文脈（[`Context::inputs_only`]）と、その中で使い回す巡航の軌道。

use super::Context;
use sat_astro::orbit::Trajectory;
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

/// 組み立てた巡航の軌道（作れなければ理由の英語の 1 文）。
type Cruise = Result<Trajectory, String>;

/// 1 回の要求の中で組み立てた巡航の軌道（マヌーバの ID ごと）。同じ設計の射影をいくつも通すとき、同じ巡航の Lambert の計算と
/// 影響圏の境の探索を 1 回で済ませる。巡航は設計とマヌーバだけで決まるので、ケース・フェーズによらない。**別の設計には使い回さない。**
#[derive(Debug, Default)]
pub struct Cruises(Mutex<BTreeMap<String, Cruise>>);

impl Cruises {
    /// マヌーバ `id` の巡航。まだ無ければ `build` で組み立てて残す（作れなかった理由も残す）。
    fn get_or_build(&self, id: &str, build: impl FnOnce() -> Cruise) -> Cruise {
        let mut cruises = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        cruises.entry(id.to_owned()).or_insert_with(build).clone()
    }
}

impl<'a> Context<'a> {
    /// 入力の誤りだけを調べる文脈にする。射影は不足入力を記録するが、時間のかかる計算（軌道の数値伝播・関節の可動範囲の走査）を省き、
    /// 遷移の巡航の軌道は `cruises` に残して使い回す。
    /// 巡航の組み立ては省かない（1〜2 ms で終わり、組み立てられない遷移とケースの `epoch` の誤りはその結果でしか分からない）。
    /// **この文脈で作れた入力は、解析に渡さない**（ケースの `epoch` から始まらない軌道と、走査していない質量特性を持つ）。
    pub fn inputs_only(mut self, cruises: &'a Cruises) -> Self {
        self.inputs_only = Some(cruises);
        self
    }

    /// 入力の誤りだけを調べる文脈か。
    pub(crate) fn is_inputs_only(&self) -> bool {
        self.inputs_only.is_some()
    }

    /// マヌーバ `id` の巡航の軌道（入力の誤りだけを調べる文脈では使い回し、ほかの文脈では毎回 `build` で組み立てる）。
    pub(super) fn cruise(&self, id: &str, build: impl FnOnce() -> Cruise) -> Cruise {
        match self.inputs_only {
            Some(cruises) => cruises.get_or_build(id, build),
            None => build(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 同じマヌーバの巡航は 1 回だけ組み立て、作れなかった理由も使い回す。別のマヌーバは別に組み立てる。
    #[test]
    fn a_cruise_is_built_once_per_maneuver() {
        let cruises = Cruises::default();
        let mut built = Vec::new();
        for id in ["A", "A", "B", "A"] {
            let cruise = cruises.get_or_build(id, || {
                built.push(id);
                Err(format!("no cruise for {id}"))
            });
            assert_eq!(cruise.unwrap_err(), format!("no cruise for {id}"));
        }
        assert_eq!(built, ["A", "B"]);
    }
}
