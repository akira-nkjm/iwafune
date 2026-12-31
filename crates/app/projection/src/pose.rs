//! 取付の連鎖 ⇄ 機体座標での位置と姿勢。合成と逆変換は sat-astro の数学（`Quat`）で行う（姿勢の合成と逆変換はここだけ）。

use crate::context::{Context, JointInEffect};
use crate::missing::MissingInputs;
use fune_model::resolve::{JointRateLimit, JointSi, JointTravel, PoseSi, Resolved};
use fune_model::{Target, design::JointLaw};
use sat_analysis::joint::{
    JointLaws, SolarJointLaw, SolarJointRange, ThermalJoint, fixed_angle_allowed,
};
use sat_astro::math::joint::RigidMotion;
use sat_astro::math::{Quat, Vec3};
use sat_units::typed::{Angle, AngularVelocity, Qty};
use std::collections::{BTreeMap, BTreeSet};

/// 部品の機体座標での原点の位置 [m] と姿勢（部品 → 機体）。部品が無ければ None。取付の根は自分の `[pose]`
/// （書かれていなければ原点・恒等）。
pub fn body_pose(resolved: &Resolved, part: &str) -> Option<(Vec3, Quat)> {
    resolved.parts.get(part)?;
    Some(compose(&resolved.pose_chain(part)))
}

/// 部品の取付点の機体座標での位置 [m] と姿勢（取付点 → 機体）。取付の根は機体座標そのもの（原点・恒等。
/// 根の `[pose]` が機体座標での姿勢なので、取付点の座標系は機体座標になる）。
pub fn mount_frame(resolved: &Resolved, part: &str) -> Option<(Vec3, Quat)> {
    let rp = resolved.parts.get(part)?;
    let mut chain = resolved.pose_chain(part);
    // 連鎖の最後は部品自身の姿勢（取付のある部品は `mount.pose`、根は `root_pose`）。取付点の座標系にはそれを含めない
    if rp.mount.is_some() || rp.root_pose.is_some() {
        chain.pop();
    }
    Some(compose(&chain))
}

/// 機体座標の位置 [m]・姿勢（部品 → 機体）→ 取付点に対する相対位置 [m]・姿勢（`body_pose` の逆）。
/// GUI の 3D 配置で動かした結果をファイルの `pose` に直すのに使う。
pub fn body_to_mount_local(
    resolved: &Resolved,
    part: &str,
    position: Vec3,
    orientation: Quat,
) -> Option<(Vec3, Quat)> {
    let (origin, frame) = mount_frame(resolved, part)?;
    let inverse = frame.conjugate();
    Some((
        inverse.rotate(position - origin),
        inverse.mul(orientation).normalized(),
    ))
}

fn compose(chain: &[PoseSi]) -> (Vec3, Quat) {
    let mut position = Vec3::ZERO;
    let mut orientation = Quat::IDENTITY;
    for step in chain {
        let (p, q) = pose_of(step);
        position += orientation.rotate(p);
        orientation = orientation.mul(q).normalized();
    }
    (position, orientation)
}

fn pose_of(p: &PoseSi) -> (Vec3, Quat) {
    let [x, y, z] = p.position;
    let [w, qx, qy, qz] = p.orientation;
    (
        Vec3::new(x, y, z),
        Quat {
            w,
            x: qx,
            y: qy,
            z: qz,
        },
    )
}

/// 部品座標のベクトル → 機体座標（方向。正規化はしない）。
pub fn to_body(resolved: &Resolved, part: &str, v: Vec3) -> Vec3 {
    body_pose(resolved, part).map_or(v, |(_, q)| q.rotate(v))
}

/// 部品を動かす関節を持つ部品の ID（部品自身と取付の祖先のうち `[joint]` を持つもの。近いほうから）。
/// **関節がどの部品を動かすか（関節を持つ部品とその取付の子孫すべて）はここだけ**: 太陽電池の面の関節（`power::joints`）と
/// 質量特性の可動範囲（`mass_geometry`）と熱の外部入熱（`thermal::joints`）が共有する。
pub fn moving_joints<'a>(resolved: &'a Resolved, part: &'a str) -> Vec<&'a str> {
    std::iter::once(part)
        .chain(resolved.mount_ancestors(part))
        .filter(|id| resolved.parts.get(*id).is_some_and(|p| p.joint.is_some()))
        .collect()
}

/// 関節の支点 [m] と回転軸（機体座標。軸は部品座標の軸を部品 → 機体の姿勢で回したもので、正規化しない）と、その姿勢。
/// **関節の支点と軸の座標変換はここだけ**（`joint_motion` と質量特性の可動範囲が共有する）。
pub(crate) fn joint_pivot_axis(resolved: &Resolved, part: &str) -> Option<(Vec3, Vec3, Quat)> {
    let joint = resolved.parts.get(part)?.joint.as_ref()?;
    let (pivot, frame) = body_pose(resolved, part)?;
    let [x, y, z] = joint.axis;
    Some((pivot, frame.rotate(Vec3::new(x, y, z)), frame))
}

/// 関節の回転軸を単位ベクトルにする。ゼロの軸は、関節を黙って外さず、関節を持つ部品を名指しして不足入力に記録する（`None`）。
pub(crate) fn unit_axis(part: &str, axis: Vec3, m: &mut MissingInputs) -> Option<Vec3> {
    let unit = axis.normalized();
    if unit.is_none() {
        m.push(
            Target::Part {
                id: part.to_owned(),
            },
            "The joint axis must not be zero",
        );
    }
    unit
}

/// 関節の支点・軸・角度の則・可動範囲を、有効な形態の機体座標系で渡す。則は有効な形態とモードのもの（`Context::joint`）。
/// 地上局を追う則の局は空のまま渡す（可動範囲だけを見る解析は局を読まない。時刻ごとの角度には [`timed_motion`]）。
pub(crate) fn joint_motion(
    ctx: &Context<'_>,
    id: &str,
    m: &mut MissingInputs,
) -> Option<(Vec3, Vec3, SolarJointLaw, Option<SolarJointRange>)> {
    let JointInEffect { joint, law_at } = ctx.joint(id)?;
    let (pivot, axis, frame) = joint_pivot_axis(ctx.mounted(id), id)?;
    let body = |[x, y, z]: [f64; 3]| frame.rotate(Vec3::new(x, y, z));
    // 範囲と角度の両方が読めなければ、両方を記録する
    let range = joint_range(id, &joint, m);
    let law = match joint.law {
        JointLaw::SunTracking => SolarJointLaw::SunTracking {
            track: body(m.need(
                joint.track,
                law_at,
                "A sun_tracking joint needs `track` (the part-frame direction to turn toward the Sun)",
            )?),
        },
        JointLaw::StationTracking => SolarJointLaw::StationTracking {
            track: body(m.need(
                joint.track,
                law_at,
                "A station_tracking joint needs `track` (the part-frame direction to turn toward the ground station)",
            )?),
            stations: Vec::new(),
        },
        JointLaw::Fixed => SolarJointLaw::Fixed {
            angle: Qty::from_raw(m.need(
                joint.angle,
                law_at,
                "The joint `angle` cannot be read as an angle (see `fune check`)",
            )?),
        },
    };
    let range = range?.map(|[min, max]| SolarJointRange { min, max });
    Some((pivot, axis, law, range))
}

/// [`joint_motion`] に、地上局を追う則の局（通信の解析が使う局 [`Context::comm_stations`]）を入れたもの。時刻の順に角度を進める解析が使う。
fn timed_motion(
    ctx: &Context<'_>,
    id: &str,
    m: &mut MissingInputs,
) -> Option<(Vec3, Vec3, SolarJointLaw, Option<SolarJointRange>)> {
    let (pivot, axis, mut law, range) = joint_motion(ctx, id, m)?;
    if let SolarJointLaw::StationTracking { stations, .. } = &mut law {
        *stations = ctx.comm_stations(m);
        if stations.is_empty() {
            return None;
        }
    }
    Some((pivot, axis, law, range))
}

/// 部品 `part` を、地上局を追う関節（部品自身か取付の祖先）が動かすか。
pub(crate) fn tracks_station(ctx: &Context<'_>, part: &str) -> bool {
    moving_joints(ctx.mounted(part), part)
        .into_iter()
        .filter_map(|id| ctx.joint(id))
        .any(|j| j.joint.law == JointLaw::StationTracking)
}

/// 部品 `part` を動かす `fixed` の関節（部品自身と取付の祖先）が、書かれた姿勢から書かれた角度まで動かす運動。動かなければ `None`
/// （`fixed` の関節が無い・角度が 0）。連鎖した関節は近いほうから順に重ねる。追尾の関節は動かさない（角度 0）。
/// 読めない角度・ゼロの軸・範囲の外の角度は、関節を持つ部品を名指しして不足入力に記録し、その関節を重ねない。
/// **質量特性・姿勢の解析・形状データの書き出しで `fixed` の角度の姿勢を決めるのはここだけ**（質量特性の見出し・可動範囲の走査の支点と軸・スラスタ・箱が共有する。
/// 電源・熱・センサの視野は、追尾の関節と合わせて解析の側で姿勢を合成する）。
pub(crate) fn fixed_motion(
    ctx: &Context<'_>,
    part: &str,
    m: &mut MissingInputs,
) -> Option<RigidMotion> {
    moving_joints(ctx.mounted(part), part)
        .into_iter()
        .filter(|id| {
            ctx.joint(id)
                .is_some_and(|j| j.joint.law == JointLaw::Fixed)
        })
        .filter_map(|id| fixed_joint_motion(ctx, id, m))
        .reduce(RigidMotion::under)
}

/// `fixed` の関節 1 つの運動（書かれた姿勢の軸と支点で与える。角度 0 は `None`）。
fn fixed_joint_motion(ctx: &Context<'_>, id: &str, m: &mut MissingInputs) -> Option<RigidMotion> {
    let (pivot, axis, law, range) = joint_motion(ctx, id, m)?;
    let axis = unit_axis(id, axis, m)?;
    let SolarJointLaw::Fixed { angle } = law else {
        return None;
    };
    if !fixed_angle_allowed(angle, range) {
        let at = ctx
            .joint(id)
            .map_or_else(|| Target::Part { id: id.to_owned() }, |j| j.law_at);
        m.push(
            at,
            "The joint `angle` must be finite and inside its `range`",
        );
        return None;
    }
    let a = angle.value();
    (a != 0.0).then(|| RigidMotion::about(axis, a, pivot))
}

/// 関節の動ける範囲（書かれていなければ `Some(None)`）。書かれているのに読めなければ、制限なしとみなさず、関節を持つ部品を
/// 名指しして不足入力に記録する（`None`）。
pub(crate) fn joint_range(
    part: &str,
    joint: &JointSi,
    m: &mut MissingInputs,
) -> Option<Option<[Qty<Angle>; 2]>> {
    match joint.range {
        JointTravel::Free => Some(None),
        JointTravel::Range(range) => Some(Some(range.map(Qty::from_raw))),
        JointTravel::Unreadable => {
            m.push(
                Target::Part {
                    id: part.to_owned(),
                },
                "The joint `range` cannot be read as an angle (see `fune check`)",
            );
            None
        }
    }
}

/// 関節の駆動の角速度の上限（書かれていなければ `Some(None)`）。書かれているのに読めなければ、制限なしとみなさず、関節を持つ部品を
/// 名指しして不足入力に記録する（`None`）。時刻の順に角度を進める解析（電源・熱・センサの視野）だけが使う。
pub(crate) fn joint_max_rate(
    ctx: &Context<'_>,
    part: &str,
    m: &mut MissingInputs,
) -> Option<Option<Qty<AngularVelocity>>> {
    match ctx.joint(part)?.joint.max_rate {
        JointRateLimit::Unlimited => Some(None),
        JointRateLimit::Limit(rate) => Some(Some(Qty::from_raw(rate))),
        JointRateLimit::Unreadable => {
            m.push(
                Target::Part {
                    id: part.to_owned(),
                },
                "The joint `max_rate` cannot be read as a positive angular velocity (see `fune check`)",
            );
            None
        }
    }
}

/// モード `mode` で有効な則が、入力の関節 `joints`（ID と則）の則と違う関節と、その則。同じ関節は入れない
/// （上書きの無い設計の入力を変えない）。複数のモードを 1 つの入力で扱う解析（電力収支・日照時の発電・サイジング・熱の定常）が使う。
pub(crate) fn joint_laws_in<'j>(
    ctx: &Context<'_>,
    mode: Option<&str>,
    joints: impl IntoIterator<Item = (&'j String, &'j SolarJointLaw)>,
    m: &mut MissingInputs,
) -> JointLaws {
    let ctx = ctx.with_joint_mode(mode);
    joints
        .into_iter()
        .filter_map(|(id, written)| {
            let (_, _, law, _) = timed_motion(&ctx, id, m)?;
            (law != *written).then(|| (id.clone(), law))
        })
        .collect()
}

/// `parts` を動かす関節と、その親の関節（関節を持つ部品の ID 順）。熱の外部入熱とセンサの視線（`aocs.sensor_fov`）が共有する。
pub(crate) fn joints_of(
    ctx: &Context<'_>,
    parts: BTreeSet<&str>,
    m: &mut MissingInputs,
) -> Vec<ThermalJoint> {
    let mut moved: BTreeMap<_, (Option<&str>, Vec<String>)> = BTreeMap::new();
    for part in parts {
        let chain = moving_joints(ctx.mounted(part), part);
        for (i, &id) in chain.iter().enumerate() {
            let (_, attached) = moved
                .entry(id)
                .or_insert_with(|| (chain.get(i + 1).copied(), Vec::new()));
            if i == 0 {
                attached.push(part.to_owned());
            }
        }
    }
    moved
        .into_iter()
        .filter_map(|(id, (parent, parts))| {
            let max_rate = joint_max_rate(ctx, id, m);
            let (pivot, axis, law, range) = timed_motion(ctx, id, m)?;
            Some(ThermalJoint {
                id: id.to_owned(),
                parent: parent.map(str::to_owned),
                pivot,
                axis,
                law,
                range,
                max_rate: max_rate?,
                parts,
            })
        })
        .collect()
}
