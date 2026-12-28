//! 準静的荷重の射影。接続と許容値を解決し、既存の質量特性と姿勢から力の腕を得る。

use super::placed;
use crate::context::Context;
use crate::launch::{LaunchValues, launch_path};
use crate::launch_mass::LaunchMass;
use crate::missing::MissingInputs;
use crate::pose::mount_frame;
use crate::quantity::{qty_opt, setting_opt};
use fune_model::Target;
use fune_model::design::launch::attr;
use fune_model::design::setting_dims::{self as dims, SettingQuantity};
use sat_analysis::structure::static_load::{
    StaticLoadCase, StaticLoadInput, StaticLoadInterface, StaticLoadItem,
};
use sat_analysis::structure::{MassPropertiesItem, mass_properties};
use sat_units::typed::{Acceleration, Qty};
use std::collections::{BTreeMap, BTreeSet};

/// 荷重倍数（`g0` の倍数）。`conditions/launch.toml` に書いた値が先で、無ければディスペンサー・打ち上げ機の属性 `attr_id`。
/// 書かれた値は単位が無ければそのまま、あれば `g0` に換算する（換算は sat-units）。
fn load_factor(
    q: Option<&fune_model::value::Quantity>,
    key: &SettingQuantity<Acceleration>,
    attr_id: &str,
    values: &LaunchValues<'_>,
    m: &mut MissingInputs,
) -> Option<f64> {
    let g0 = |si: f64| sat_units::parse_unit("g0").ok().map(|g| g.from_si(si));
    let Some(q) = q else {
        let found = values.scalar(attr_id).map(|f| f.value);
        return m
            .need(
                found,
                key.at(&[]),
                format!(
                    "Quasi-static load (g0): write it in conditions/launch.toml or give the `{attr_id}` attribute to the dispenser or launcher"
                ),
            )
            .and_then(g0);
    };
    if q.unit.is_empty() {
        return Some(q.value);
    }
    // 書かれているのに単位が読めない・加速度の単位でないときは、対象を名指しして不足入力にする（汎用の「入力を作れない」にしない）
    match crate::quantity::si::<Acceleration>(q) {
        Ok(si) => g0(si.value()),
        Err(e) => {
            m.push(key.at(&[]), format!("Quasi-static load (g0): {e}"));
            None
        }
    }
}

/// `structure.static_load`: 打ち上げ荷重（`conditions/launch.toml`）で、取付の木をたどった取付部の荷重。
pub fn static_load(ctx: &Context<'_>) -> Result<StaticLoadInput, MissingInputs> {
    let mut m = MissingInputs::new();
    let launch = ctx.design.conditions.launch.as_ref();
    let launch = m.need(
        launch,
        launch_path(&[]),
        "Launch conditions (conditions/launch.toml)",
    );
    let values = LaunchValues::new(ctx);
    let axial = launch.and_then(|l| {
        let key = &dims::LAUNCH_LOAD_AXIAL;
        load_factor(
            l.load_axial.as_ref(),
            key,
            attr::LOAD_AXIAL,
            &values,
            &mut m,
        )
    });
    let lateral = launch.and_then(|l| {
        let key = &dims::LAUNCH_LOAD_LATERAL;
        load_factor(
            l.load_lateral.as_ref(),
            key,
            attr::LOAD_LATERAL,
            &values,
            &mut m,
        )
    });
    let mass = LaunchMass::read(ctx, &mut m);
    let mut items = load_items(ctx, &mass, &mut m);
    let interfaces = interfaces(ctx, &items, &values, &mut m);
    set_heights(ctx, &mut items, &interfaces);
    let safety_factor = launch.and_then(|l| l.safety_factor_yield);
    m.finish(|| {
        let launch = launch?;
        let label = launch.label.clone();
        Some(StaticLoadInput {
            items,
            cases: vec![StaticLoadCase::launch(label, axial?, lateral?)],
            interfaces,
            safety_factor,
            safety_factor_ultimate: launch.safety_factor_ultimate,
            uncounted_unloading: mass.uncounted_unloading.clone(),
        })
    })
}

/// 質量のある部品の取付の祖先は、質量のない中間部品も（質量 0 の）節として渡す。
fn load_items(ctx: &Context<'_>, mass: &LaunchMass, m: &mut MissingInputs) -> Vec<StaticLoadItem> {
    let mut items = BTreeMap::new();
    let mut ancestors = BTreeSet::new();
    for p in ctx.resolved.parts.values() {
        if let Some((kg, count)) = mass.part(ctx, p, m) {
            items.insert(p.id.as_str(), load_item(p, kg, count));
            // 質量の属性を持たない部品が途中にあっても、その先の質量が打ち上げ機の接点に届くよう、取付の祖先は常に節にする
            ancestors.extend(ctx.resolved.mount_ancestors(&p.id));
        }
    }
    for id in ancestors {
        if let Some(p) = ctx.resolved.parts.get(id) {
            items
                .entry(id)
                .or_insert_with(|| load_item(p, Qty::from_raw(0.0), 1));
        }
    }
    items.into_values().collect()
}

fn load_item(
    p: &fune_model::resolve::ResolvedPart,
    mass: Qty<sat_units::typed::Mass>,
    count: u32,
) -> StaticLoadItem {
    StaticLoadItem::new(
        p.id.clone(),
        mass,
        count,
        p.mount.as_ref().map(|m| m.on.clone()),
        None,
    )
}

fn interfaces(
    ctx: &Context<'_>,
    items: &[StaticLoadItem],
    values: &LaunchValues<'_>,
    m: &mut MissingInputs,
) -> Vec<StaticLoadInterface> {
    let allowable = ctx
        .design
        .analysis
        .structure
        .as_ref()
        .and_then(|s| s.fastener_allowable.as_ref());
    let default = setting_opt(&dims::STRUCTURE_FASTENER_ALLOWABLE, &[], allowable, m);
    // 取付先は部品の ID と打ち上げ機（`None`）を別のキーにする
    let mut groups: BTreeMap<Option<&str>, Vec<&StaticLoadItem>> = BTreeMap::new();
    for item in items {
        groups.entry(item.mount.as_deref()).or_default().push(item);
    }
    // 並びは取付先の名前の順（打ち上げ機は `LV` の位置。入力の並びを変えない）
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by_key(|(mount, _)| {
        mount.unwrap_or(sat_analysis::structure::static_load::LAUNCH_VEHICLE_MOUNT)
    });
    let mut result = Vec::new();
    for (mount, children) in groups {
        if mount.is_none() {
            result.push(launch_interface(values));
        } else if children
            .iter()
            .any(|item| authored_load(ctx, &item.id).is_some())
        {
            result.extend(children.into_iter().map(|item| {
                let mut i = connection(ctx, item, m);
                if i.allowable_lateral.is_none() && i.ultimate_lateral.is_none() {
                    i.allowable_lateral = default;
                }
                i
            }));
        } else {
            result.push(StaticLoadInterface {
                mount: mount.map(str::to_owned),
                allowable_lateral: default,
                ..StaticLoadInterface::default()
            });
        }
    }
    result
}

fn authored_load<'a>(ctx: &'a Context<'_>, id: &str) -> Option<&'a fune_model::design::MountLoad> {
    ctx.design.parts.get(id)?.mount.as_ref()?.load.as_ref()
}

fn connection(
    ctx: &Context<'_>,
    item: &StaticLoadItem,
    m: &mut MissingInputs,
) -> StaticLoadInterface {
    let target = Target::Mount {
        part: item.id.clone(),
    };
    ctx.note(target.clone());
    let load = authored_load(ctx, &item.id);
    let mut force =
        |get: fn(&fune_model::design::MountLoad) -> Option<&fune_model::value::Quantity>| {
            qty_opt(load.and_then(get), target.clone(), m)
        };
    let allowable_lateral = force(|l| l.allowable_shear.as_ref());
    let allowable_axial = force(|l| l.allowable_tension.as_ref());
    let ultimate_lateral = force(|l| l.ultimate_shear.as_ref());
    let ultimate_axial = force(|l| l.ultimate_tension.as_ref());
    StaticLoadInterface {
        mount: item.mount.clone(),
        part: Some(item.id.clone()),
        fastener_count: load.and_then(|l| l.fastener_count),
        allowable_axial,
        allowable_lateral,
        ultimate_axial,
        ultimate_lateral,
        allowable_moment: qty_opt(
            load.and_then(|l| l.allowable_moment.as_ref()),
            target.clone(),
            m,
        ),
        ultimate_moment: qty_opt(load.and_then(|l| l.ultimate_moment.as_ref()), target, m),
        ..StaticLoadInterface::default()
    }
}

fn launch_interface(values: &LaunchValues<'_>) -> StaticLoadInterface {
    let scalar = |id| values.interface_scalar(id).map(|q| q.value);
    StaticLoadInterface {
        mount: None,
        support: values.interface_support(),
        allowable_axial: scalar(attr::ALLOWABLE_AXIAL).map(Qty::from_raw),
        allowable_lateral: scalar(attr::ALLOWABLE_LATERAL).map(Qty::from_raw),
        allowable_moment: scalar(attr::ALLOWABLE_MOMENT).map(Qty::from_raw),
        ultimate_axial: scalar(attr::ULTIMATE_AXIAL).map(Qty::from_raw),
        ultimate_lateral: scalar(attr::ULTIMATE_LATERAL).map(Qty::from_raw),
        ultimate_moment: scalar(attr::ULTIMATE_MOMENT).map(Qty::from_raw),
        ..StaticLoadInterface::default()
    }
}

/// 機軸方向の腕。打ち上げ接点の原点は機体座標の原点。
fn set_heights(
    ctx: &Context<'_>,
    items: &mut [StaticLoadItem],
    interfaces: &[StaticLoadInterface],
) {
    let by_part: BTreeSet<_> = interfaces
        .iter()
        .filter_map(|i| i.part.as_deref())
        .collect();
    let masses: Vec<_> = items
        .iter()
        .filter_map(|it| {
            let p = ctx.resolved.parts.get(it.id.as_str())?;
            Some((
                MassPropertiesItem {
                    id: it.id.clone(),
                    mass: it.mass,
                    count: it.count,
                    position: placed(ctx, p).position,
                    size: None,
                    orientation: None,
                    inertia: None,
                    shape: Default::default(),
                    moved_by: Vec::new(),
                },
                ctx.resolved.mount_ancestors(&it.id),
            ))
        })
        .collect();
    let all = masses
        .iter()
        .map(|(mass, _)| mass.clone())
        .collect::<Vec<_>>();
    let launch_height = mass_properties(&all)
        .ok()
        .map(|s| Qty::from_raw(s.center_of_mass.z.abs()));
    for item in items {
        if item.mount.is_none() {
            item.cg_height = launch_height;
        } else if by_part.contains(item.id.as_str())
            && let Some((point, _)) = mount_frame(ctx.resolved, &item.id)
        {
            let subtree: Vec<_> = masses
                .iter()
                .filter(|(mass, ancestors)| {
                    mass.id == item.id || ancestors.contains(&item.id.as_str())
                })
                .map(|(mass, _)| mass.clone())
                .collect();
            item.cg_height = mass_properties(&subtree)
                .ok()
                .map(|s| Qty::from_raw((s.center_of_mass.z - point.z).abs()));
        }
    }
}
