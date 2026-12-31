//! 要素で書いた軌道の数値伝播（`propagator = "numerical"`）の力に使う、設計の機体の値（質量・抗力の面積・Cd・Cr・太陽輻射圧の面積）。
//! **値の出どころは `orbit.decay` と同じ**（質量は構造の質量の合計 `mass_geometry::total_mass`、抗力の面積は `[decay]` の `drag_area` か
//! 部品の箱の平均の投影面積 `sat_analysis::orbit::decay::drag_area_of`、Cd は `analysis.aocs.drag_coefficient`、
//! 書かれていなければ sat-astro の既定値）で、ここに「質量」「抗力の面積」の第二の決め方は無い。Cr は `analysis.aocs.srp_coefficient`（書かれていなければ sat-astro の既定値）、太陽輻射圧の面積は `analysis.aocs.srp_area` が書かれていればその値、無ければ抗力と同じ面積。
//! どの力を入れてどれを外すかは sat-astro（`ForceConfig::element_orbit_with_craft`）が決める。ここは値を集めて渡すだけ。

use crate::Context;
use crate::malformed::{is_malformed_attr, optional};
use crate::missing::MissingInputs;
use crate::orbit::decay_drag_area;
use crate::quantity::setting_opt;
use fune_model::design::{AnalysisSystem, setting_dims as dims};
use sat_analysis::orbit::decay::drag_area_of;
use sat_analysis::structure::interference::InterferenceBox;
use sat_astro::AstroError;
use sat_astro::ephem::CentralBody;
use sat_astro::force::{CraftValues, ELEMENT_ORBIT_ZONAL_DEGREE, ElementOrbitForces, ForceConfig};

/// 設計の機体の値（足りない値は `None`。足りないことは不足入力にしない: 力を外して伝える）。
pub(crate) fn craft_values(ctx: &Context<'_>) -> CraftValues {
    optional(ctx, read)
}

fn read(ctx: &Context<'_>) -> CraftValues {
    // 足りない入力の記録は使わない（解析の入力としての不足は、その解析自身が知らせる）
    let mut sink = MissingInputs::new();
    // 質量の不足（欄が空の部品）があるときは、部分合計を機体質量にせず「質量なし」として力を外す
    let mut mass_missing = MissingInputs::new();
    let mass_kg = crate::mass_geometry::total_mass(ctx, &mut mass_missing)
        .filter(|_| mass_missing.is_empty())
        .map(|mass| mass.value());
    let decay = ctx.orbit_settings().and_then(|o| o.decay.as_ref());
    let given = decay_drag_area(ctx, decay, &mut sink);
    // 書かれているのに読めない面積は「未指定」ではない: 部品の箱へ黙って替えず、面積なしとして力を外す
    let drag_written = decay.is_some_and(|d| d.drag_area.is_some());
    // 形の誤った寸法の部品があるときも同じ: その部品を除いた箱の面積は小さすぎる
    let box_unreadable = ctx.parts().any(|p| is_malformed_attr(p, "size"));
    let boxes: Vec<InterferenceBox> = match given {
        Some(_) => Vec::new(),
        None if drag_written || box_unreadable => Vec::new(),
        None => crate::body_boxes::boxes(ctx)
            .boxes
            .into_iter()
            .map(InterferenceBox::from)
            .collect(),
    };
    // 姿勢系の設定のファイルが読めなければ、係数と面積が書かれているかも分からない: 既定の係数で計算せず、面積なしとして力を外す
    let aocs_unread = ctx.is_unread(&AnalysisSystem::Aocs.setting_path());
    // 読めない関節も同じ: 角度の分からない部品を書かれた姿勢の面積で数えず、面積なしとして力を外す
    let mut joint_missing = MissingInputs::new();
    let joints = if boxes.is_empty() {
        Vec::new()
    } else {
        crate::swept_joints::swept_joints(ctx, &mut joint_missing)
    };
    let drag_area_m2 = drag_area_of(given, &boxes, &joints)
        .ok()
        .filter(|_| !aocs_unread && joint_missing.is_empty())
        .map(|a| a.area.value());
    let aocs = ctx.aocs_settings();
    let srp_area_written = aocs.is_some_and(|a| a.srp_area.is_some());
    let written_srp_area = setting_opt(
        &dims::AOCS_SRP_AREA,
        &[],
        aocs.and_then(|a| a.srp_area.as_ref()),
        &mut sink,
    )
    .map(|a| a.value());
    CraftValues {
        mass_kg,
        drag_area_m2,
        drag_coefficient: aocs.and_then(|a| a.drag_coefficient),
        srp_area_m2: if srp_area_written {
            written_srp_area
        } else {
            drag_area_m2
        },
        reflectivity: aocs.and_then(|a| a.srp_coefficient),
    }
}

/// 中心天体 `central` の要素の軌道の数値伝播の力（設計の機体の値で抗力・太陽輻射圧を足し、値の無い力は外した理由と一緒に返す）。
/// `OrbitSpec::with_numerical_mean` に渡す力の組を作るのも、`fune check` の注意の元もここ（結果の注意と `fune check` が同じ組を読む）。
pub(crate) fn element_orbit_forces(
    ctx: &Context<'_>,
    central: CentralBody,
) -> Result<ElementOrbitForces, AstroError> {
    ForceConfig::element_orbit_with_craft(central, ELEMENT_ORBIT_ZONAL_DEGREE, &craft_values(ctx))
}
