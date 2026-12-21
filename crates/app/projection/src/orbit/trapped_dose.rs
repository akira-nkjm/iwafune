//! `orbit.trapped_dose` の射影と、`orbit.total_dose` が環境の表を持たない区間に使う計算した環境。
//! 軌道の 1 日分のサンプルの取り方（`orbit.trapped_flux` と同じ。ケースの β があれば当てる）だけを組み立てる。厚さ・幾何・核相互作用は
//! 解析の既定に任せる（物理の計算も既定値も持たない）。放射線帯のマップと SHIELDOSE-2 の表（配布データ）が読み込まれていなければ不足入力にして、
//! そろえる手順を示す。`orbit.total_dose` は**別の解析の出力を入力に使う**ので、先例（`comm.data_throughput` がデータ量の解析を走らせる）と同じく、
//! ここで解析を走らせて表だけを取り出す。

use super::trapped_flux::INSTALL_HINT;
use crate::{Context, MissingInputs};
use fune_model::Target;
use sat_analysis::orbit::{DoseDepthPoint, TrappedDose, TrappedDoseInput};
use sat_analysis::spec::Analysis;
use sat_astro::radiation::RadiationTables;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// 同じキーの計算を 1 回にまとめる覚え。同じ入力の同時の要求は同じ枠を待ち、計算（数秒）を重複させない
/// （計算の間は枠だけが待ち、覚え全体のロックは持たない）。上限を超えたら捨てて作り直す。
struct Memo<V> {
    slots: Mutex<HashMap<String, Arc<OnceLock<V>>>>,
    limit: usize,
}

impl<V: Clone> Memo<V> {
    fn new(limit: usize) -> Self {
        Self {
            slots: Mutex::new(HashMap::new()),
            limit,
        }
    }

    /// `key` の結果。無ければ `compute` で 1 回だけ作る（ロックが壊れていれば `None`）。
    fn get_or_compute(&self, key: String, compute: impl FnOnce() -> V) -> Option<V> {
        let slot = {
            let mut map = self.slots.lock().ok()?;
            if map.len() >= self.limit && !map.contains_key(&key) {
                map.clear();
            }
            Arc::clone(map.entry(key).or_default())
        };
        Some(slot.get_or_init(compute).clone())
    }
}

/// 計算した環境の覚え（入力の JSON → 表）。同じ軌道の区間が何度も出る（フェーズ・GUI の問い合わせの繰り返し）ので、
/// 1 回の計算（数秒）を使い回す。データの読み込みはプロセスで一度きりなので、入力が同じなら結果も同じ。
static MEMO: OnceLock<Memo<Option<Vec<DoseDepthPoint>>>> = OnceLock::new();

/// 覚えておく数の上限（超えたら捨てて作り直す）。
const MEMO_LIMIT: usize = 64;

/// SHIELDOSE-2 の表の名前（足りないものの表示。`fune_service::data` の行の ID と一致する）。
const SHIELDING_ID: &str = "shieldose2";

/// そろっていない配布データの名前（マップ・場と SHIELDOSE-2 の表。そろっていれば空）。
pub fn dose_data_missing() -> Vec<String> {
    let mut missing = RadiationTables::installed().missing();
    if sat_astro::radiation::registry::shielding().is_none() {
        missing.push(SHIELDING_ID.to_owned());
    }
    missing
}

fn input_of(sampling: sat_astro::timeline::OrbitSampling) -> TrappedDoseInput {
    TrappedDoseInput {
        sampling,
        thicknesses: None,
        geometry: None,
        nuclear: None,
    }
}

/// `orbit.trapped_dose` の入力。
pub fn trapped_dose(ctx: &Context<'_>) -> Result<TrappedDoseInput, MissingInputs> {
    let mut m = MissingInputs::new();
    let sampling = crate::timeline::day_sampling(ctx, &mut m);
    let missing = dose_data_missing();
    if !missing.is_empty() {
        m.push(
            Target::Analysis {
                id: TrappedDose::ID.to_owned(),
            },
            format!(
                "The trapped-radiation data is not installed (missing: {}). Install it with: {INSTALL_HINT}",
                missing.join(", ")
            ),
        );
    }
    m.finish(|| sampling.map(input_of))
}

/// 区間の軌道の捕捉粒子による環境の表（遮蔽の厚さ → 線量率。太陽活動の極小・極大の悪い方）。
/// データがそろっていない・軌道が地球の周りでない・計算できないときは `None`（呼び出し側が「環境の表なし」の区間にする）。
/// サンプルは取れたが、書かれた入力（ケースの β の次元違いなど）が読めなかったときは、β なしの表を作らず、その不足入力を `m` に返して `None`。
pub fn computed_environment(
    ctx: &Context<'_>,
    m: &mut MissingInputs,
) -> Option<Vec<DoseDepthPoint>> {
    if !dose_data_missing().is_empty() {
        return None;
    }
    let mut unreadable = MissingInputs::new();
    let sampling = crate::timeline::day_sampling(ctx, &mut unreadable);
    // 書かれているのに読めない欄（ケースの `epoch`・β。書かれていなければ記録されない）は、原因を失わずに返す。
    // 軌道の欄が書かれていない区間（元期などの不足）は、これまでどおり黙って「環境の表なし」の区間にする
    // （区間の軌道が不足していても、ほかの区間の計算は続ける）
    let written = written_but_unreadable(unreadable);
    if !written.is_empty() {
        m.extend(written);
        return None;
    }
    let sampling = sampling?;
    let input = input_of(sampling);
    let key = serde_json::to_string(&input).ok()?;
    MEMO.get_or_init(|| Memo::new(MEMO_LIMIT))
        .get_or_compute(key, || {
            TrappedDose::run(&input)
                .ok()
                .map(|out| out.worst_case_table())
                .filter(|t| !t.is_empty())
        })
        .flatten()
}

/// サンプルの取り方の不足のうち、ケースに書かれているのに読めない欄（ケースの対象。未記入なら記録されない）だけ。
fn written_but_unreadable(all: MissingInputs) -> MissingInputs {
    let mut out = MissingInputs::new();
    for u in all.into_vec() {
        if let Some(target @ Target::Case { .. }) = u.target {
            out.push(target, u.reason);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::Memo;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// 同じキーの同時の要求は、計算を 1 回にまとめる（待たされた要求も同じ結果を受け取る）。
    #[test]
    fn concurrent_requests_for_one_key_compute_once() {
        let memo = Memo::new(8);
        let runs = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    let got = memo.get_or_compute("k".to_owned(), || {
                        runs.fetch_add(1, Ordering::SeqCst);
                        std::thread::sleep(std::time::Duration::from_millis(50));
                        7
                    });
                    assert_eq!(got, Some(7));
                });
            }
        });
        assert_eq!(runs.load(Ordering::SeqCst), 1);
    }

    /// 上限を超えたら捨てて作り直す。
    #[test]
    fn the_memo_is_cleared_at_its_limit() {
        let memo = Memo::new(2);
        for key in ["a", "b", "c"] {
            memo.get_or_compute(key.to_owned(), || 1);
        }
        let runs = AtomicUsize::new(0);
        memo.get_or_compute("a".to_owned(), || {
            runs.fetch_add(1, Ordering::SeqCst);
            1
        });
        assert_eq!(runs.load(Ordering::SeqCst), 1);
    }
}
