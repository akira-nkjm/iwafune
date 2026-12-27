//! 読み込みがファイルごと飛ばしたもの（`Design::unread_file`）の不足入力。欄ごとではなく、ファイルを 1 件で名指しし、行と診断のコードを示す。
//! どの読み出しが当たるかは `malformed`（読み出しの記録）と `context`（選んだケース・モード・形態）が決め、文と、まとめ方だけをここに置く。

use crate::missing::MissingInputs;
use fune_model::{Design, Target};
use std::collections::BTreeSet;

/// 選んだ `entity`（ケース・モード・形態）が設計に無いときの不足: ファイルが読めなかったならそのファイル、無いなら選択元 `selected_by`。
pub(crate) fn absent(
    design: &Design,
    entity: &Target,
    selected_by: Target,
    reason: &str,
) -> MissingInputs {
    let mut missing = MissingInputs::new();
    match unread_file(design, entity) {
        Some(file) => push_unread(design, BTreeSet::from([file]), &mut missing),
        None => missing.push(selected_by, reason),
    }
    missing
}

/// 読めなかったファイルが書く対象の不足を `missing` から除き、そのファイルを返す。
pub(crate) fn take_unread(design: &Design, missing: &mut MissingInputs) -> BTreeSet<Target> {
    let mut unread = BTreeSet::new();
    missing.retain(|t| match unread_file(design, t) {
        Some(file) => {
            unread.insert(file);
            false
        }
        None => true,
    });
    unread
}

/// 読めなかったファイル `unread` の不足を足す。「どれかの部品」「モードが無い」「基準の要求が無い」などの不足は、読めなかったファイルのせいかもしれないので除く。
pub(crate) fn push_unread(design: &Design, unread: BTreeSet<Target>, missing: &mut MissingInputs) {
    let any = |of: fn(&Target) -> bool| unread.iter().any(|t| *t == Target::Project || of(t));
    let parts = any(|t| {
        matches!(
            t,
            Target::Part { .. } | Target::Catalog { .. } | Target::KindDef { .. }
        )
    });
    let modes = any(|t| matches!(t, Target::Mode { .. }));
    let maneuvers = any(|t| matches!(t, Target::Maneuver { .. }));
    let criteria = any(|t| matches!(t, Target::Requirement { .. }));
    missing.retain(|t| match t {
        Target::AnyPart { .. } => !parts,
        Target::Modes => !modes,
        Target::Maneuvers => !maneuvers,
        Target::Criterion { .. } => !criteria,
        _ => true,
    });
    for file in unread {
        if let Some(reason) = unread_reason(design, &file) {
            missing.push(file, reason);
        }
    }
}

/// 対象を書くファイルが読めなかったなら、そのファイルの対象（`analysis.power`・部品など）。
pub(crate) fn unread_file(design: &Design, target: &Target) -> Option<Target> {
    design.unread_file(target).map(|(file, _)| file.clone())
}

/// 読めなかったファイル `file` の不足の理由（読めているか、ファイルが無ければ `None`。ファイル名と行と、`fune check` の診断のコード）。
pub fn unread_reason(design: &Design, file: &Target) -> Option<String> {
    let (_, d) = design.unread_file(file)?;
    let at = match (&d.file, d.line) {
        (Some(name), Some(line)) => format!("{name}, line {line}"),
        (Some(name), None) => name.clone(),
        (None, _) => file.to_string(),
    };
    let lost = match file {
        Target::Param(_) | Target::Project => "none of its settings are used",
        _ => "nothing in it is used",
    };
    Some(format!(
        "{at}: the file cannot be read, so {lost} (see `{}` in `fune check`)",
        d.code
    ))
}
