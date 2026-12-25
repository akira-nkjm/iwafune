//! 部品が持つ円錐（噴流・視野・アンテナのビーム）を、部品座標で読む。円錐を持つもの（担い手）の表 [`CARRIERS`] もここ。
//!
//! **どの部品が、どの属性から円錐（軸・半頂角）を持つかの対応はこの表だけ**（担い手を増やすのは表の 1 行。判定・規則・出力は解析が共通に持つ）。
//!
//! 遮りの判定（[`super::cone_clearance`]。機体座標に直して使う）と、3D の表示（service が `PartRow.cones` で返す [`drawn_cones`]）が
//! **同じ読み方と同じ頂点の規則**を使うためのまとまり。頂点は、ノズルの位置 → 部品の `cone_apex` → 軸が部品の箱から出る点
//! （`sat_analysis::structure::cone_clearance::own_box_exit`）→ 箱が無ければ部品の原点、の順に決まる。

use crate::context::Context;
use crate::missing::MissingInputs;
use crate::parts::{SENSOR_ROLES, written};
use crate::quantity;
use fune_model::Target;
use fune_model::builtin::Role;
use fune_model::resolve::{ResolvedPart, SiValue};
use fune_model::value::{Quantity, SiNozzle, Value};
use sat_analysis::structure::cone_clearance::{ConeKind, judgeable_half_angle, own_box_exit};
use sat_astro::math::Vec3;
use sat_units::typed::Length;
use std::collections::BTreeMap;

/// 担い手の表の 1 行: 役割の部品が、どの属性から円錐を持つか。
pub struct CarrierRow {
    /// 円錐を持つ部品の役割
    pub roles: &'static [Role],
    pub kind: ConeKind,
    /// 軸の向きの属性（部品座標の単位ベクトル）
    pub axis_attr: &'static str,
    /// 軸の向きに掛ける符号（円錐が開く向きは `sign × 属性の向き`）
    pub axis_sign: f64,
    /// 半頂角の属性（スカラーの角度）
    pub half_angle_attr: &'static str,
    /// 属性の値に掛けて半頂角にする係数（半頂角そのものの属性なら 1、全角（ビーム幅）なら 0.5）
    pub half_angle_scale: f64,
}

/// スラスタの役割（推進系のスラスタを含む）。
const THRUSTER_ROLES: &[Role] = &[Role::Thruster, Role::PropulsionThruster];

/// 担い手の表。**ここに 1 行足せば、解析の判定に載る**（役割・軸の属性と符号・半頂角の属性とその係数を 1 行）。
pub const CARRIERS: &[CarrierRow] = &[
    // 噴流: 排気は推力の向き（`direction`）の反対へ出る。半頂角は任意の属性 `plume_half_angle`
    CarrierRow {
        roles: THRUSTER_ROLES,
        kind: ConeKind::Plume,
        axis_attr: "direction",
        axis_sign: -1.0,
        half_angle_attr: "plume_half_angle",
        half_angle_scale: 1.0,
    },
    // センサの視野: 視線（`boresight`）のまわりに `fov_half_angle`。`aocs.sensor_fov` と同じセンサの役割
    CarrierRow {
        roles: SENSOR_ROLES,
        kind: ConeKind::FieldOfView,
        axis_attr: "boresight",
        axis_sign: 1.0,
        half_angle_attr: "fov_half_angle",
        half_angle_scale: 1.0,
    },
    // アンテナのビーム: ボアサイト（`boresight`）のまわりに、半値全幅 `beamwidth` の半分。どちらも任意の属性で、無ければ判定せず一覧に残す
    // （全方向のアンテナ・低利得のアンテナは、ボアサイトを持たないので自然に外れる）
    CarrierRow {
        roles: &[Role::Antenna],
        kind: ConeKind::Beam,
        axis_attr: "boresight",
        axis_sign: 1.0,
        half_angle_attr: "beamwidth",
        half_angle_scale: 0.5,
    },
];

/// 円錐の頂点の属性（部品座標の位置）。どの種類の円錐にも効く。
const APEX_ATTR: &str = "cone_apex";
/// ノズルの属性（噴流だけが読む）。
const NOZZLES_ATTR: &str = "nozzles";

/// 部品座標の円錐 1 つ。読めない・書かれていない欄は `None`。
#[derive(Debug, Clone, PartialEq)]
pub struct PartCone {
    pub kind: ConeKind,
    /// どのノズルのものか（`nozzles` を書いた部品だけ）
    pub nozzle: Option<String>,
    /// 書かれた頂点 [m]
    pub apex: Option<Vec3>,
    /// 円錐が開く向き（長さは書かれたまま）
    pub axis: Option<Vec3>,
    /// 半頂角 [rad]
    pub half_angle: Option<f64>,
}

/// 描ける円錐 1 つ（部品座標。頂点は決まった点、軸は単位ベクトル）。
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnCone {
    pub kind: ConeKind,
    /// 半頂角の属性（1 部品に円錐がいくつあっても、属性とノズルの組で見分けられる）
    pub attr: String,
    pub nozzle: Option<String>,
    pub apex: Vec3,
    pub axis: Vec3,
    pub half_angle: f64,
}

/// 担い手の表の 1 行について、部品の円錐を読む（ノズルを書いた噴流はノズルの数だけ、ほかは 1 つ）。
/// 書かれているのに（単位や次元が）読めない頂点とノズルは、既定の頂点や 1 本の噴流に黙って替えず、不足入力に記録して、
/// それを使う円錐を返さない（どのノズルにも位置があれば、使われない `cone_apex` は読まない）。
pub fn part_cones(
    ctx: &Context<'_>,
    p: &ResolvedPart,
    row: &CarrierRow,
    m: &mut MissingInputs,
) -> Vec<PartCone> {
    let nozzles = match row.kind {
        ConeKind::Plume => written_nozzles(ctx, p, m),
        ConeKind::FieldOfView | ConeKind::Beam => Ok(None),
    };
    let Ok(nozzles) = nozzles else {
        return Vec::new();
    };
    let apex = if nozzles.is_some_and(|n| n.values().all(|n| n.position.is_some())) {
        Ok(None)
    } else {
        written_apex(ctx, p, m)
    };
    let half_angle = ctx
        .scalar(p, row.half_angle_attr)
        .map(|v| v * row.half_angle_scale);
    if let Some(nozzles) = nozzles {
        return nozzles
            .iter()
            .filter_map(|(name, n)| {
                let apex = match n.position {
                    Some(at) => Some(Vec3::from_array(at)),
                    None => apex.ok()?,
                };
                Some(PartCone {
                    kind: row.kind,
                    nozzle: Some(name.clone()),
                    apex,
                    axis: Some(Vec3::from_array(n.exhaust)),
                    half_angle: n.half_angle.or(half_angle),
                })
            })
            .collect();
    }
    let Ok(apex) = apex else {
        return Vec::new();
    };
    vec![PartCone {
        kind: row.kind,
        nozzle: None,
        apex,
        axis: ctx
            .vec3(p, row.axis_attr)
            .map(|v| Vec3::from_array(v).scale(row.axis_sign)),
        half_angle,
    }]
}

/// 書かれているのに読めない値（不足入力には記録済み）。
#[derive(Debug, Clone, Copy)]
struct Unreadable;

/// 書かれた頂点（無ければ `None`）。書かれているのに読めない（単位が読めない・長さでない・有限でない数がある）なら記録する。
fn written_apex(
    ctx: &Context<'_>,
    p: &ResolvedPart,
    m: &mut MissingInputs,
) -> Result<Option<Vec3>, Unreadable> {
    let value = ctx
        .vec3(p, APEX_ATTR)
        .filter(|v| v.iter().all(|c| c.is_finite()));
    let authored = p.attr.get(APEX_ATTR).and_then(|v| v.authored.as_ref());
    let length = match authored {
        Some(Value::Vec3(v)) => {
            quantity::si::<Length>(&Quantity::new(v.x, v.unit.clone().unwrap_or_default())).is_ok()
        }
        _ => false,
    };
    if written(p, APEX_ATTR) && (value.is_none() || !length) {
        m.push(Target::attr(&p.id, APEX_ATTR), "Cone apex");
        return Err(Unreadable);
    }
    Ok(value.map(Vec3::from_array))
}

/// 書かれたノズル（無ければ `None`）。書かれているのに読めなければ記録する。
fn written_nozzles<'p>(
    ctx: &Context<'_>,
    p: &'p ResolvedPart,
    m: &mut MissingInputs,
) -> Result<Option<&'p BTreeMap<String, SiNozzle>>, Unreadable> {
    match ctx.attr(p, NOZZLES_ATTR) {
        Some(SiValue::Nozzles(n)) => Ok(Some(n)),
        _ if written(p, NOZZLES_ATTR) => {
            m.push(Target::attr(&p.id, NOZZLES_ATTR), "Nozzles");
            Err(Unreadable)
        }
        _ => Ok(None),
    }
}

/// 3D に描く円錐: 噴流（担い手の表の行）と、視野（属性の定義の `fov_axis` が半角と軸を結ぶもの。独自の属性も含む）。
/// 軸か半角が無い・読めない円錐は描かない。判定できない半角の噴流も、判定済みに見えないよう描かない
/// （視野は 90° 以上でも、広い視野として描く）。書かれているのに読めない頂点やノズルがある円錐も、違う場所に描かないよう描かない。
pub fn drawn_cones(ctx: &Context<'_>, p: &ResolvedPart) -> Vec<DrawnCone> {
    let half_size = ctx
        .vec3(p, "size")
        .filter(|s| s.iter().all(|v| v.is_finite() && *v > 0.0))
        .map(|s| s.map(|v| v / 2.0));
    // 読めない値は、それを使う円錐だけを消す（ノズルが読めなくても、視野は描く）。不足入力として伝えるのは判定の側
    let mut unread = MissingInputs::new();
    let mut out: Vec<(String, PartCone)> = CARRIERS
        .iter()
        .filter(|row| row.kind == ConeKind::Plume && p.role.is_some_and(|r| row.roles.contains(&r)))
        .flat_map(|row| {
            part_cones(ctx, p, row, &mut unread)
                .into_iter()
                .map(|c| (row.half_angle_attr.to_owned(), c))
        })
        .collect();
    if let Ok(apex) = written_apex(ctx, p, &mut unread) {
        out.extend(fov_cones(ctx, p, apex));
    }
    out.into_iter()
        .filter_map(|(attr, c)| drawn(attr, c, half_size))
        .collect()
}

/// 視野の円錐（属性の定義の `fov_axis` が半角と軸を結ぶもの。頂点は部品の `cone_apex`）。
fn fov_cones(ctx: &Context<'_>, p: &ResolvedPart, apex: Option<Vec3>) -> Vec<(String, PartCone)> {
    p.attr
        .keys()
        .filter_map(|attr| {
            let axis = ctx.design.attribute(attr)?.fov_axis.as_ref()?;
            let cone = PartCone {
                kind: ConeKind::FieldOfView,
                nozzle: None,
                apex,
                axis: ctx.vec3(p, axis.as_str()).map(Vec3::from_array),
                half_angle: ctx.scalar(p, attr),
            };
            Some((attr.clone(), cone))
        })
        .collect()
}

fn drawn(attr: String, c: PartCone, half_size: Option<[f64; 3]>) -> Option<DrawnCone> {
    let axis = c.axis?.normalized()?;
    let half_angle = c.half_angle.filter(|h| match c.kind {
        ConeKind::Plume => judgeable_half_angle(*h),
        ConeKind::FieldOfView | ConeKind::Beam => h.is_finite() && *h > 0.0,
    })?;
    let apex = c
        .apex
        .unwrap_or_else(|| axis.scale(own_box_exit(axis.to_array(), half_size)));
    Some(DrawnCone {
        kind: c.kind,
        attr,
        nozzle: c.nozzle,
        apex,
        axis,
        half_angle,
    })
}
