//! 書かれているのに形が誤っていて、読み込みが除いたものを不足入力にする: 部品の属性の値（`ResolvedValue::malformed`。`value.syntax`）と、
//! ファイルごと飛ばした設定（`Design::unread_setting`。`toml.syntax`・`toml.schema`）。設定は欄ごとではなく、ファイルを 1 件で名指しする。
//! **どの属性でも、読んだ計算は既定値や「無い」のまま進めない**: 属性ごとの読み方によらず、読み出しの記録（[`ReadLog`]）から
//! 見つける。解析は `dispatch` が、`dispatch` を通さずに射影を呼ぶ表示（service のバジェットとモード表示）は呼ぶ側が、ここを通す。

use crate::context::Context;
use crate::missing::MissingInputs;
use crate::reads::ReadLog;
use fune_model::Target;
use fune_model::path::{ParamPath, SettingPath};
use fune_model::resolve::ResolvedPart;
use std::collections::BTreeSet;

/// 不足入力の理由。
const REASON: &str = "The written value cannot be read (see `value.syntax` in `fune check`)";

/// 射影 `f` を実行し、読んだ値のうち形が誤っているものを不足入力に加える。
pub fn checked<T>(
    ctx: &Context<'_>,
    f: impl FnOnce(&Context<'_>) -> Result<T, MissingInputs>,
) -> Result<T, MissingInputs> {
    let mut missing = MissingInputs::new();
    let result = checked_into(ctx, &mut missing, |ctx, m| f(ctx).map_err(|e| m.extend(e)));
    match result {
        Ok(v) if missing.is_empty() => Ok(v),
        _ => Err(missing),
    }
}

/// [`checked`] の、不足があっても途中までの値を返す射影の版（不足は `missing` に足す）。
pub fn checked_into<T>(
    ctx: &Context<'_>,
    missing: &mut MissingInputs,
    f: impl FnOnce(&Context<'_>, &mut MissingInputs) -> T,
) -> T {
    let log = ReadLog::new();
    let mut found = MissingInputs::new();
    let value = f(&ctx.reading_into(&log), &mut found);
    found.set_reason(REASON, |t| is_malformed(ctx, t));
    // 読めなかったファイルの欄の不足は、直すところが同じなので、ファイルの 1 件にまとめる
    let mut unread: BTreeSet<SettingPath> = BTreeSet::new();
    found.retain(|t| match unread_file(ctx, t) {
        Some(file) => {
            unread.insert(file);
            false
        }
        None => true,
    });
    for (target, required) in log.into_reads() {
        if required && let Some(file) = unread_file(ctx, &target) {
            unread.insert(file);
        }
        if required && is_malformed(ctx, &target) && !found.contains(&target) {
            found.push(target.clone(), REASON);
        }
        ctx.note_read(target, required);
    }
    for file in unread {
        let reason = unread_reason(ctx, &file);
        found.push(file, reason);
    }
    missing.extend(found);
    value
}

/// 読めなくても計算を続ける任意の入力の読み出し `f`。ここだけで読んだ値の形が誤っていても、外側の [`checked`] は不足入力にしない
/// （読めなかったことの扱いは呼ぶ側が決める。`f` の中で [`checked`] を使えば、誤りを受け取れる）。読んだことは記録する。
pub(crate) fn optional<T>(ctx: &Context<'_>, f: impl FnOnce(&Context<'_>) -> T) -> T {
    let log = ReadLog::new();
    let value = f(&ctx.reading_into(&log));
    for target in log.into_targets() {
        ctx.note_read(target, false);
    }
    value
}

/// 対象の設定を書くファイルが読めなかったなら、そのファイルの設定のパス（`analysis.power` など）。
fn unread_file(ctx: &Context<'_>, target: &Target) -> Option<SettingPath> {
    let Target::Param(ParamPath::Setting(path)) = target else {
        return None;
    };
    ctx.design
        .unread_setting(path)
        .map(|(file, _)| file.clone())
}

/// 読めなかった設定のファイル `file` の不足の理由（ファイル名と行と、`fune check` の診断のコード）。
fn unread_reason(ctx: &Context<'_>, file: &SettingPath) -> String {
    let Some((_, d)) = ctx.design.unread_setting(file) else {
        return REASON.to_owned();
    };
    let at = match (&d.file, d.line) {
        (Some(name), Some(line)) => format!("{name}, line {line}"),
        (Some(name), None) => name.clone(),
        (None, _) => file.to_string(),
    };
    format!(
        "{at}: the file cannot be read, so none of its settings are used (see `{}` in `fune check`)",
        d.code
    )
}

/// 設定のファイル `files` のうち読めなかったものを不足入力にする（射影を通さずに設定を読む集計。配分の `budget` など）。
pub fn require_files(ctx: &Context<'_>, files: &[SettingPath]) -> Result<(), MissingInputs> {
    checked(ctx, |ctx| {
        for file in files.iter().filter(|f| ctx.is_unread(f)) {
            ctx.note(file.clone());
        }
        Ok(())
    })
}

/// 対象が、形が誤っていて読み込みが除いた部品の属性か。
fn is_malformed(ctx: &Context<'_>, target: &Target) -> bool {
    let Target::Param(ParamPath::Attr { part, attr, .. }) = target else {
        return false;
    };
    ctx.resolved
        .parts
        .get(part.as_str())
        .is_some_and(|p| is_malformed_attr(p, attr.as_str()))
}

/// 部品 `p` の属性 `attr` が、形が誤っていて読み込みが除いた値か。
pub(crate) fn is_malformed_attr(p: &ResolvedPart, attr: &str) -> bool {
    p.attr.get(attr).is_some_and(|v| v.malformed)
}
