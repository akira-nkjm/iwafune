//! 構造の新しい解析（打ち上げ適合・干渉・円錐の遮り・外形の面積・有限要素の固有値）の KPI の値（`kpi_table!` から引く）。

use super::{Ctx, Measured, one, smallest};
use crate::dto::KpiTally;
use sat_analysis::structure::cone_clearance::ConeReport;
use sat_analysis::structure::modal_fem::ModalFemModeClass;
use sat_analysis::structure::{
    ConeClearanceOutput, ExternalGeometryOutput, InterferenceOutput, LaunchFitOutput,
    ModalFemOutput,
};

/// 打ち上げ適合の最小の余裕（質量・包絡の軸・固有振動数のうち、余裕を持つもの。どれも持たなければ None）。
/// 固有振動数の余裕は、見積もり（有限要素か梁の式）が無ければ持たない（その判定は行の判定に出る）。
/// 探した範囲で適合とした向きの余裕は下界。
pub(super) fn launch_fit_margin(o: &LaunchFitOutput, _: Ctx<'_>) -> Option<Measured> {
    smallest(
        o.mass
            .iter()
            .filter_map(|m| m.margin)
            .chain(o.envelope.iter().filter_map(|a| a.margin))
            .chain(o.frequencies.iter().filter_map(|f| f.margin)),
    )
}

/// 干渉: 判定した組のうち重なっている組の数（判定した組が無ければ None）。承知済みの組は `flagged` に数えず、`acknowledged` に数える。
/// 関節の可動範囲だけで重なる組（`joint_overlaps`）も同じ規則で数える（書かれた姿勢で重なる組は 1 組を 2 度は数えない）。
pub(super) fn interference_overlaps(o: &InterferenceOutput, _: Ctx<'_>) -> Option<KpiTally> {
    let ranged = || o.joint_overlaps.iter().filter(|p| !p.at_written_pose);
    let acknowledged = o.overlaps.iter().filter(|p| p.acknowledged).count()
        + ranged().filter(|p| p.acknowledged).count();
    counted(
        o.pairs_judged,
        o.overlaps.len() + ranged().count() - acknowledged,
        acknowledged,
    )
}

/// 円錐の遮り: 判定した円錐のうち部品が入っている担い手の数（判定した円錐が無ければ None）。承知でない部品が入っている担い手は
/// `flagged`、入っている部品がすべて承知済みの担い手は `acknowledged` に数える。関節の可動範囲だけで入る部品
/// （`joint_obstructions`）も同じ規則で数える。関節を走査できず（`unswept_joints`）、承知でない所見も無いときは、確かめきれていないので値を出さない。
pub(super) fn cone_obstructions(o: &ConeClearanceOutput, _: Ctx<'_>) -> Option<KpiTally> {
    let ranged = |c: &ConeReport| {
        o.joint_obstructions
            .iter()
            .filter(|x| x.carrier == c.id)
            .count()
    };
    let open = |c: &&ConeReport| {
        c.obstructions.iter().any(|x| !x.acknowledged)
            || o.joint_obstructions
                .iter()
                .any(|x| x.carrier == c.id && !x.acknowledged)
    };
    let any = |c: &&ConeReport| !c.obstructions.is_empty() || ranged(c) > 0;
    let flagged = o.cones.iter().filter(open).count();
    // 走査できなかった関節があるのに所見が無いときは、「すべて OK」と言えない（その関節の範囲は確かめていない）。
    // KPI は出さず、詳細の警告と `unswept_joints` に任せる（所見があれば、それは数える）。
    if flagged == 0 && !o.unswept_joints.is_empty() {
        return None;
    }
    let acknowledged = o.cones.iter().filter(|c| any(c) && !open(c)).count();
    counted(o.cones_judged, flagged, acknowledged)
}

/// 外形の投影面積の平均（全方向の平均）。
pub(super) fn projected_area_mean(o: &ExternalGeometryOutput, _: Ctx<'_>) -> Option<Measured> {
    one(o.mean_projected_area)
}

/// 有限要素の固有値解析の最低の固有振動数（剛体のモードを除く最初のモード。局所のモードも含む）。要求の判定は無い。
pub(super) fn first_frequency(o: &ModalFemOutput, _: Ctx<'_>) -> Option<Measured> {
    smallest(
        o.modes
            .iter()
            .filter(|m| m.class != ModalFemModeClass::Rigid)
            .map(|m| m.frequency),
    )
}

fn counted(checked: u32, flagged: usize, acknowledged: usize) -> Option<KpiTally> {
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    (checked > 0).then(|| KpiTally {
        checked,
        flagged: count(flagged),
        acknowledged: Some(count(acknowledged)),
    })
}
