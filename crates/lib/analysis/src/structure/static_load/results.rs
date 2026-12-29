//! 取付先と個別接続の荷重包絡、許容値に対する余裕と判定。

use super::*;
use crate::spec::{quantity_text, ratio_margin, ratio_margin_verdict};
use sat_units::typed::Dimensionless;
use std::collections::BTreeSet;

pub(super) fn mount_results(
    input: &StaticLoadInput,
    carried: &BTreeMap<&str, f64>,
    n_ax: f64,
    n_lat: f64,
) -> Result<Vec<(Option<String>, StaticLoadMountResult)>, AnalysisError> {
    // 取付先は部品の ID と打ち上げ機（`None`）を別のキーにする
    let mut groups: BTreeMap<Option<&str>, Vec<&StaticLoadItem>> = BTreeMap::new();
    for item in &input.items {
        groups.entry(item.mount.as_deref()).or_default().push(item);
    }
    let mut rows = Vec::new();
    let row = |mount: Option<&str>, part: Option<&str>, children: &[&StaticLoadItem]| {
        let interface = input.interface(mount, part);
        let needs_arm = n_lat > 0.0
            && interface
                .is_some_and(|i| i.allowable_moment.is_some() || i.ultimate_moment.is_some());
        let mut mass = 0.0;
        let mut moment = 0.0;
        for c in children {
            let cm = carried.get(c.id.as_str()).copied().unwrap_or_default();
            if needs_arm && cm > 0.0 && c.cg_height.is_none() {
                return Err(AnalysisError::InvalidInput(format!(
                    "{} on {} has lateral load and a moment allowable, but its cg_height is missing",
                    c.id,
                    mount_label(mount)
                )));
            }
            mass += cm;
            moment += cm * G0 * n_lat * c.cg_height.map_or(0.0, Qty::value);
        }
        let loads = (mass, mass * G0 * n_ax, mass * G0 * n_lat, moment);
        Ok((
            mount.map(str::to_owned),
            mount_result(input, mount, part, interface, loads),
        ))
    };
    // 結果の並びは表示名の順（打ち上げ機の行は `LV` の位置）
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by_key(|(mount, _)| mount_label(*mount));
    for (mount, children) in groups {
        rows.push(row(mount, None, &children)?);
        for child in children {
            if input.interface(mount, Some(&child.id)).is_some() {
                rows.push(row(mount, Some(&child.id), &[child])?);
            }
        }
    }
    Ok(rows)
}

fn mount_result(
    input: &StaticLoadInput,
    mount: Option<&str>,
    part: Option<&str>,
    interface: Option<&StaticLoadInterface>,
    (mass, axial, lateral, moment): (f64, f64, f64, f64),
) -> StaticLoadMountResult {
    let count = f64::from(interface.and_then(|i| i.fastener_count).unwrap_or(1));
    let tension = axial / count;
    let shear = lateral / count;
    let margins = if let Some(i) = interface {
        let yield_limits = i.yield_limits();
        let ultimate_limits = i.ultimate_limits();
        std::array::from_fn(|index| {
            let demand = [tension, shear, moment][index];
            [
                yield_limits[index].and_then(|a| ratio_margin(a, input.safety_factor() * demand)),
                ultimate_limits[index]
                    .and_then(|a| ratio_margin(a, input.ultimate_factor() * demand)),
            ]
            .into_iter()
            .flatten()
            .min_by(|a, b| a.value().total_cmp(&b.value()))
        })
    } else {
        [None; 3]
    };
    let [margin_axial, margin_lateral, margin_moment] = margins;
    let min_margin = margins
        .into_iter()
        .flatten()
        .min_by(|a, b| a.value().total_cmp(&b.value()));
    let legacy_mount = mount.is_some()
        && part.is_none()
        && !input
            .interfaces
            .iter()
            .any(|i| i.mount.as_deref() == mount && i.part.is_some());
    let verdict = (legacy_mount || interface.is_some_and(StaticLoadInterface::has_limits))
        .then(|| ratio_margin_verdict(min_margin, MS_WARNING_BAND));
    StaticLoadMountResult {
        mount: mount_label(mount),
        carried_mass: Qty::from_raw(mass),
        axial: Qty::from_raw(axial),
        lateral: Qty::from_raw(lateral),
        moment: Qty::from_raw(moment),
        margin_axial,
        margin_lateral,
        margin_moment,
        min_margin,
        verdict,
        part: part.map(str::to_owned),
        tension_per_fastener: part.map(|_| Qty::from_raw(tension)),
        shear_per_fastener: part.map(|_| Qty::from_raw(shear)),
    }
}

/// 取付部の判定。アンロードの推薬を数えられなかったタンクを支える取付は、荷重が実際より小さいので、行も判定も適合にしない。
pub(super) fn checks_of(
    input: &StaticLoadInput,
    rows: &mut [(Option<String>, StaticLoadMountResult)],
    total_mass: f64,
) -> Vec<Check> {
    let uncounted = input.uncounted_unloading.as_ref();
    let above = uncounted.map_or_else(BTreeSet::new, |u| carriers(&input.items, &u.tanks));
    let mut out = Vec::new();
    for (mount, row) in rows {
        let check = interface_check(input, mount.as_deref(), row, total_mass);
        let short = input.items.iter().any(|it| {
            it.mount == *mount
                && row.part.as_ref().is_none_or(|p| *p == it.id)
                && above.contains(it.id.as_str())
        });
        if short {
            row.verdict = row.verdict.map(UncountedUnloading::hold);
            out.extend(check.map(UncountedUnloading::hold_check));
        } else {
            out.extend(check);
        }
    }
    out.extend(uncounted.map(UncountedUnloading::check));
    out
}

/// タンクと、それを支える部品（取付を根までたどる。輪は [`carried_masses`] が先に断る）。
fn carriers<'a>(items: &'a [StaticLoadItem], tanks: &[String]) -> BTreeSet<&'a str> {
    let mut out = BTreeSet::new();
    for tank in tanks {
        let mut node = items.iter().find(|it| it.id == *tank);
        while let Some(it) = node {
            out.insert(it.id.as_str());
            node = items
                .iter()
                .find(|p| it.mount.as_deref() == Some(p.id.as_str()));
        }
    }
    out
}

fn interface_check(
    input: &StaticLoadInput,
    mount: Option<&str>,
    row: &StaticLoadMountResult,
    total_mass: f64,
) -> Option<Check> {
    let iface = input.interface(mount, row.part.as_deref())?;
    let one_fastener = mount.is_some()
        && iface.fastener_count.is_none()
        && row.carried_mass.value() > SINGLE_FASTENER_MASS_SHARE * total_mass;
    if !iface.has_limits() && !one_fastener && mount.is_some() {
        return None;
    }
    let mut text = margin_message(input, iface, row.min_margin);
    if let Some(support) = &iface.support {
        text.push_str(&format!(". Catalog support: {support}"));
    }
    if one_fastener {
        text.push_str(". No fastener count is given. The result assumes a single fastener");
    }
    let (key, label) = match &row.part {
        Some(part) => (
            sat_checkkey::mount_connection(part),
            format!("{part} mount on {}", row.mount),
        ),
        None => (
            sat_checkkey::mount_interface(&row.mount),
            format!("{} mount", row.mount),
        ),
    };
    Some(
        Check::new(&key, &label, row.verdict.unwrap_or(Verdict::Warning), text)
            .with_ratio_margin(row.min_margin),
    )
}

fn margin_message(
    input: &StaticLoadInput,
    iface: &StaticLoadInterface,
    margin: Option<Fraction>,
) -> String {
    if let Some(worst) = margin {
        let factor = quantity_text::<Dimensionless>(input.safety_factor());
        let worst = quantity_text::<Fraction>(worst.value());
        if iface.has_ultimate() {
            let ultimate = quantity_text::<Dimensionless>(input.ultimate_factor());
            format!(
                "Minimum margin of safety MS = {worst} (yield factor {factor}, ultimate factor {ultimate})"
            )
        } else {
            format!("Minimum margin of safety MS = {worst} (safety factor {factor})")
        }
    } else if iface.has_limits() {
        "Zero load for all supplied allowable values".to_owned()
    } else {
        "No allowable values are given".to_owned()
    }
}
