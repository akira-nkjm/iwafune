//! 不足入力のうち、書かれているのに読めないもの（単位が読めない・次元が違う・形が違う）だけを選ぶ。
//! 値が書かれていないだけの不足を問題にしない場面（モードの無い設計のモード表示）で、読めない値を黙って通さないために使う。

use crate::context::Context;
use crate::missing::MissingInputs;
use crate::parts::written;
use fune_model::Target;
use fune_model::path::ParamPath;

/// `all` のうち、設計に値が書かれている対象の不足だけ（対象ごとに 1 件。理由は並べ替えて最初のもの）。
/// 部品そのものを指す不足（同じ関節の軸と範囲）と、スイングバイの表を指す不足（通過ごとの日付）は、1 つの対象に別の誤りがありうるので、理由ごとに残す。
/// 「どれかの部品の属性」（[`Target::AnyPart`]）の不足は、その属性を書いてあるのに読めない部品を名指しする不足に直す。
/// 部品の属性・部品の関節・設定・ケース・フェーズ・マヌーバの欄だけを見る（ほかの対象は、書かれているかをここでは決めない）。
pub fn unreadable(ctx: &Context<'_>, all: MissingInputs) -> MissingInputs {
    let mut out = MissingInputs::new();
    let mut seen = std::collections::BTreeSet::new();
    for m in all.into_vec() {
        let Some(target) = m.target else { continue };
        for target in written_targets(ctx, target) {
            let own_reason = holds_many_fields(&target).then(|| m.reason.clone());
            if seen.insert((target.clone(), own_reason)) {
                out.push(target, m.reason.clone());
            }
        }
    }
    out
}

/// 1 つの対象が、別々に誤りうる欄をまとめて指すか。
fn holds_many_fields(target: &Target) -> bool {
    match target {
        Target::Part { .. } => true,
        Target::Maneuver { field, .. } => field.as_deref() == Some("transfer.flybys"),
        _ => false,
    }
}

fn written_targets(ctx: &Context<'_>, target: Target) -> Vec<Target> {
    let parts = &ctx.resolved.parts;
    if ctx.design.unread_file(&target).is_some() {
        return vec![target];
    }
    let is_written = match &target {
        Target::Param(ParamPath::Attr { part, attr, .. }) => {
            parts.get(part.as_str()).is_some_and(|p| written(p, attr))
        }
        Target::Param(ParamPath::Setting(path)) => ctx.design.setting(path).is_some(),
        // 部品そのものを指す不足は、書かれた関節（`[joint]`）の誤りのとき
        Target::Part { id } => parts.get(id.as_str()).is_some_and(|p| p.joint.is_some()),
        // モードと形態を指す不足のうち、書かれた関節の則（`[joint.<部品>]`）の誤り
        Target::Mode {
            id,
            part: Some(part),
        } => {
            (ctx.design.modes.get(id.as_str())).is_some_and(|m| m.joint.contains_key(part.as_str()))
        }
        Target::Configuration {
            id,
            field: Some(field),
        } => field_written(ctx.design.configurations.get(id.as_str()), field),
        Target::Phase {
            id,
            field: Some(field),
        } => field_written(ctx.design.phases.get(id.as_str()), field),
        Target::Maneuver {
            id,
            field: Some(field),
        } => field_written(ctx.design.maneuvers.get(id.as_str()), field),
        // ケースの欄は、書かれているときだけ記録される
        Target::Case { field, .. } => field.is_some(),
        Target::AnyPart {
            roles,
            attr: Some(attr),
        } => {
            return parts
                .values()
                .filter(|p| roles.is_empty() || p.role.is_some_and(|r| roles.contains(&r)))
                .filter(|p| written(p, attr) && p.value(attr).is_none())
                .map(|p| Target::attr(&p.id, attr))
                .collect();
        }
        _ => false,
    };
    is_written.then_some(target).into_iter().collect()
}

/// フェーズ・マヌーバの欄（`orbit.altitude`・`law.<モード>.axis`・`transfer.departure` など）に値が書かれているか（空白だけの文字列は書かれていない）。
fn field_written<T: serde::Serialize>(entity: Option<&T>, field: &str) -> bool {
    let Some(json) = entity.and_then(|e| serde_json::to_value(e).ok()) else {
        return false;
    };
    field
        .split('.')
        .try_fold(&json, |value, key| value.get(key))
        .is_some_and(|v| !v.is_null() && v.as_str().is_none_or(|s| !s.trim().is_empty()))
}
