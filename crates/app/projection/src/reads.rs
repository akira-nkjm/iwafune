//! 射影が読んだものの記録（部品の属性・設定・条件・モード・解析ケース）。**記録するのは `Context` の読み出しの入口だけ**
//! （`Context::attr`・`Context::note` など。context.rs）。service が解析ごとの「読んだ値」を集め、値 → 解析のつながりを作る。
//! 記録は入力の組み立てを変えない（読んだ対象を足すだけ）。`malformed` は、射影が読んだ属性のうち、形が誤っていて読み込みが
//! 除いた値を、この記録から見つけて不足入力にする。

use fune_model::Target;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

/// 読んだ対象の集まり（重複なし・順序付き）。`Context::with_reads` で文脈に渡すと、その文脈の読み出しを記録する。
/// 値は、読めなければ計算を止める読み出しが 1 つでもあったか（偽は `malformed::optional` の中だけで読んだもの）。
#[derive(Debug, Default)]
pub struct ReadLog(Mutex<BTreeMap<Target, bool>>);

impl ReadLog {
    /// 空の記録。
    pub fn new() -> Self {
        Self::default()
    }

    /// 1 件記録する。`required` は、読めなければ計算を止める読み出しか。
    pub(crate) fn push(&self, target: Target, required: bool) {
        let mut log = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *log.entry(target).or_default() |= required;
    }

    /// 記録した対象（順序付き）。
    pub fn into_targets(self) -> BTreeSet<Target> {
        self.into_reads().into_keys().collect()
    }

    /// 記録した対象と、読めなければ計算を止める読み出しがあったか。
    pub(crate) fn into_reads(self) -> BTreeMap<Target, bool> {
        self.0.into_inner().unwrap_or_else(PoisonError::into_inner)
    }
}
