//! 構造の射影: 質量特性・形状・取付荷重・振動。
//! 部品の箱は `crate::body_boxes`、質量特性の入力は `crate::mass_geometry`、承知済みの組（干渉と円錐で共通）の射影は子の `acknowledged`、`structure.interference` の射影は子の `interference`、干渉と円錐の遮りが可動範囲を走査する関節の射影は子の `joints`、`structure.cone_clearance`（噴流・視野）の射影は子の `cone_clearance`、担い手の表と部品座標での円錐の読み方（判定と 3D の表示が共有）は子の `part_cones`、`structure.external_geometry`（外形の面積）の射影は子の `external_geometry`、`structure.modal_fem`（有限要素の固有値解析）の射影は子の `modal_fem`、電源と熱が影を数えるための部品の箱の入力は子の `shadowing`、パネルの読み出しは子の `panel`（`modal_estimate` と共有）。

mod acknowledged;
mod cone_clearance;
mod external_geometry;
mod interference;
mod joints;
mod modal_fem;
mod panel;
mod part_cones;
mod shadowing;
mod static_load;

pub use crate::body_boxes::{BodyBox, BodyBoxes, Placed, boxes, placed};
pub use crate::mass_geometry::{items, mass_properties, summary};
pub use acknowledged::acknowledgements;
pub use cone_clearance::cone_clearance;
pub use external_geometry::external_geometry;
pub use interference::interference;
pub use joints::swept_joints;
pub use modal_fem::modal_fem;
pub(crate) use modal_fem::modal_fem_with_mass;
pub(crate) use panel::material;
pub use part_cones::{CARRIERS, CarrierRow, DrawnCone, PartCone, drawn_cones, part_cones};
pub use shadowing::shadowing;
pub use static_load::static_load;

use crate::context::Context;
use crate::launch::{LaunchValues, frequency_limits};
use crate::launch_mass::LaunchMass;
use crate::missing::MissingInputs;
use fune_model::Target;
use fune_model::builtin::Role;
use sat_analysis::structure::ModalEstimateInput;
use sat_analysis::structure::launch_fit::tightest_min_frequency;
use sat_analysis::structure::modal_estimate::{
    ModalEstimateMounted, ModalEstimatePanel, ModalEstimateRequirements,
};
use sat_units::typed::Qty;

/// パネル 1 枚（読み方は [`panel::read`]。取付けられた部品の質量を非構造質量にする）。
fn panel(
    ctx: &Context<'_>,
    p: &fune_model::resolve::ResolvedPart,
    launch_mass: &LaunchMass,
    m: &mut MissingInputs,
) -> Option<ModalEstimatePanel> {
    let read = panel::read(ctx, p, m)?;
    let mut sides = read.size;
    sides.sort_by(|a, b| b.total_cmp(a));
    let mounted = mounted_on(ctx, &p.id, launch_mass, m);
    Some(ModalEstimatePanel {
        id: p.id.clone(),
        length_a: Qty::from_raw(sides[0]),
        length_b: Qty::from_raw(sides[1]),
        thickness: read.thickness,
        youngs_modulus: read.youngs_modulus,
        poisson_ratio: read.poisson_ratio,
        density: read.density,
        mounted,
    })
}

/// `structure.modal_estimate`: 材料（`analysis.structure.material`）と外形・板厚を持つパネル（role = panel）。
pub fn modal_estimate(ctx: &Context<'_>) -> Result<ModalEstimateInput, MissingInputs> {
    let mut m = MissingInputs::new();
    let mass = LaunchMass::read(ctx, &mut m);
    m.finish(|| Some(()))?;
    modal_estimate_with_mass(ctx, &mass)
}

/// 同じ搭載推薬を使う簡易振動数の入力。
pub(crate) fn modal_estimate_with_mass(
    ctx: &Context<'_>,
    mass: &LaunchMass,
) -> Result<ModalEstimateInput, MissingInputs> {
    let mut m = MissingInputs::new();
    let panels: Vec<ModalEstimatePanel> = crate::parts::by_role(ctx, Role::Panel)
        .filter_map(|p| panel(ctx, p, mass, &mut m))
        .collect();
    // 見積もる対象が 1 つも無い設計は、計算の失敗ではなく入力の不足として知らせる
    if crate::parts::by_role(ctx, Role::Panel).next().is_none() {
        m.push(
            Target::any_of_roles(&[Role::Panel], None),
            "No panel part (role = panel)",
        );
    }
    // 最低固有振動数: ディスペンサー・打ち上げ機の値が基本の限度で、要求（`structure.modal_estimate` の `lateral`・`axial`）は
    // それを厳しくする側にだけ働く（効く 1 つの選び方は `structure.launch_fit` の `tightest_min_frequency`）。無ければ判定しない
    let launch = LaunchValues::new(ctx);
    let frequency =
        |key: &str| tightest_min_frequency(&frequency_limits(ctx, &launch, key)).map(|l| l.value);
    let requirements = ModalEstimateRequirements {
        lateral: frequency(sat_checkkey::family::LATERAL),
        axial: frequency(sat_checkkey::family::AXIAL),
        panel: None,
    };
    m.finish(|| {
        Some(ModalEstimateInput {
            panels,
            beams: Vec::new(),
            requirements,
            uncounted_unloading: mass.uncounted_unloading.clone(),
        })
    })
}

/// パネルに載る部品（1 個あたりの質量と員数。合計は解析が求める）。
fn mounted_on(
    ctx: &Context<'_>,
    panel: &str,
    mass: &LaunchMass,
    m: &mut MissingInputs,
) -> Vec<ModalEstimateMounted> {
    ctx.resolved
        .parts
        .values()
        .filter_map(|c| {
            let (kg, count) = if c.mount.as_ref().is_some_and(|mt| mt.on == panel) {
                mass.part(ctx, c, m)?
            } else {
                let propellant = mass.propellant_at(&c.id)?;
                let carrier = ctx.resolved.mount_ancestors(&c.id).into_iter().find(|id| {
                    ctx.resolved
                        .parts
                        .get(*id)
                        .is_some_and(|p| p.role == Some(Role::Panel))
                });
                if carrier != Some(panel) {
                    return None;
                }
                (propellant, 1)
            };
            Some(ModalEstimateMounted {
                id: c.id.clone(),
                mass: kg,
                count,
            })
        })
        .collect()
}
