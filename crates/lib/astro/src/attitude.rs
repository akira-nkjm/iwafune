//! 姿勢則（目標姿勢の決め方）→ 機体姿勢。**姿勢則はここだけ。**
//!
//! 2 軸の合わせ込み（TRIAD）: 主軸は厳密に合わせ、副軸は主軸に直交する成分だけを合わせる。
//! 主軸と副軸の目標が平行になる特異な場合（β = ±90° の太陽指向など）は、別の基準へ切り替える（`pick_secondary`）。
//! 主軸の向き先は太陽・中心天体・任意の天体、副軸の基準は天体・軌道面の法線・速度方向（[`SecondaryReference`]）。

use crate::body::CentralBody;
use crate::math::{Mat3, Quat, Vec3};
use crate::orbit::OrbitState;
use crate::time::Epoch;
use serde::{Deserialize, Serialize};

/// 姿勢則で主軸を省略した場合の機体 +Z 軸。
pub const DEFAULT_PRIMARY_AXIS: Vec3 = Vec3::Z;
/// 姿勢則で副軸（速度方向を含む）を省略した場合の機体 +X 軸。
pub const DEFAULT_SECONDARY_AXIS: Vec3 = Vec3::X;
/// 慣性固定の姿勢則で向きを省略した場合の機体 → 慣性系の回転（恒等 = 機体軸が慣性軸に一致）。
pub const DEFAULT_INERTIAL_ORIENTATION: Quat = Quat::IDENTITY;

/// 副軸を合わせる基準の向き。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SecondaryReference {
    /// 機体から見た天体の向き（太陽もここ）
    Body(CentralBody),
    /// 軌道面の法線 `r × v`
    OrbitNormal,
    /// 慣性速度の向き
    Velocity,
}

/// 姿勢則。軸はすべて機体座標系の単位ベクトル。`reference` が `None` なら、その姿勢則の既定の基準
/// （[`AttitudeLaw::secondary_reference`]）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "law", rename_all = "snake_case")]
pub enum AttitudeLaw {
    /// `axis` を太陽に向け、`secondary` を基準（既定は軌道面の法線）にできるだけ合わせる。
    SunPointing {
        axis: Vec3,
        secondary: Vec3,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reference: Option<SecondaryReference>,
    },
    /// `axis` を中心天体の中心に向け、`along_track` を基準（既定は速度方向）にできるだけ合わせる。
    NadirPointing {
        axis: Vec3,
        along_track: Vec3,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reference: Option<SecondaryReference>,
    },
    /// `axis` を天体 `target` に向け、`secondary` を基準（既定は速度方向）にできるだけ合わせる。
    /// `target` が中心天体なら、同じ軸・基準のナディア指向と厳密に一致する。
    BodyPointing {
        target: CentralBody,
        axis: Vec3,
        secondary: Vec3,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reference: Option<SecondaryReference>,
    },
    /// 慣性空間に固定。
    Inertial { q_body_to_eci: Quat },
}

impl AttitudeLaw {
    /// 副軸を合わせる基準（書かれていなければ姿勢則ごとの既定: 太陽指向は軌道面の法線、ナディア指向・天体指向は速度方向）。
    /// 慣性固定は 2 軸を合わせないので `None`。**既定の基準はここだけ。**
    pub fn secondary_reference(&self) -> Option<SecondaryReference> {
        match self {
            Self::SunPointing { reference, .. } => {
                Some(reference.unwrap_or(SecondaryReference::OrbitNormal))
            }
            Self::NadirPointing { reference, .. } | Self::BodyPointing { reference, .. } => {
                Some(reference.unwrap_or(SecondaryReference::Velocity))
            }
            Self::Inertial { .. } => None,
        }
    }
}

/// 姿勢を決める時刻の状況（軌道の中心天体・時刻・中心天体からの位置速度・機体から太陽への向き）。
#[derive(Debug, Clone, Copy)]
pub struct AttitudeContext<'a> {
    /// 軌道の中心天体（`state` の原点）
    pub central: CentralBody,
    pub epoch: Epoch,
    pub state: &'a OrbitState,
    /// 機体から太陽への単位ベクトル（ECI）
    pub sun_dir_eci: Vec3,
}

impl AttitudeContext<'_> {
    /// 機体から天体 `body` への単位ベクトル（ECI）。向きが決まらない（機体が天体の中心にある）ときは、
    /// 太陽と他の天体は +X、中心天体は −X（ナディアの従来の既定）。
    fn direction_to(&self, body: CentralBody) -> Vec3 {
        let central = body == self.central;
        let dir = if body == CentralBody::Sun {
            self.sun_dir_eci.normalized()
        } else {
            // 中心天体の中心は原点（暦の位置の差を取らず、ナディアと同じ計算にする）
            let rel = if central {
                Vec3::ZERO
            } else {
                body.position_eci_m(self.epoch) - self.central.position_eci_m(self.epoch)
            };
            (rel - self.state.r_eci).normalized()
        };
        dir.unwrap_or(if central { -Vec3::X } else { Vec3::X })
    }

    /// 基準の向きと、それが主軸の向きと平行なときに代わりに使う向き（順に試す）。
    fn reference(&self, reference: SecondaryReference) -> (Vec3, [Vec3; 2]) {
        let none = Vec3::ZERO;
        let velocity = self.state.v_eci.normalized().unwrap_or(none);
        let normal = self.state.orbit_normal();
        match reference {
            SecondaryReference::OrbitNormal => (normal, [velocity, none]),
            SecondaryReference::Velocity => (self.state.v_eci, [none, none]),
            SecondaryReference::Body(b) => (self.direction_to(b), [normal, velocity]),
        }
    }
}

/// その時刻の機体姿勢（機体 → ECI の回転）。**姿勢則から姿勢を作るのはここだけ。**
pub fn body_to_eci(law: &AttitudeLaw, ctx: &AttitudeContext<'_>) -> Quat {
    let (primary, axis, secondary) = match law {
        AttitudeLaw::SunPointing {
            axis, secondary, ..
        } => (CentralBody::Sun, *axis, *secondary),
        AttitudeLaw::NadirPointing {
            axis, along_track, ..
        } => (ctx.central, *axis, *along_track),
        AttitudeLaw::BodyPointing {
            target,
            axis,
            secondary,
            ..
        } => (*target, *axis, *secondary),
        AttitudeLaw::Inertial { q_body_to_eci } => return q_body_to_eci.normalized(),
    };
    let reference = law
        .secondary_reference()
        .unwrap_or(SecondaryReference::Velocity);
    let target1 = ctx.direction_to(primary);
    let (preferred, mut fallbacks) = ctx.reference(reference);
    // 速度方向の基準が主軸と平行なら、主軸と軌道面の法線に直交する向き（面内で主軸に垂直）
    if reference == SecondaryReference::Velocity {
        fallbacks[0] = ctx.state.orbit_normal().cross(target1);
    }
    let target2 = pick_secondary(target1, preferred, &fallbacks);
    align_two_axes(axis, target1, secondary, target2)
}

/// 2 つの単位ベクトルを「平行」とみなす外積の大きさ（sin 角）の下限。副軸の目標の選択（[`pick_secondary`]）と
/// 2 軸から基底を作るとき（[`align_two_axes`]）が同じ値で判定する（**平行の判定基準はここだけ**）。
const NEAR_PARALLEL_SIN: f64 = 1e-6;

/// 主軸の目標 `primary` と平行に近い副軸の目標を避ける。`preferred` が使えなければ `fallbacks` を順に、
/// どれも使えなければ `primary` の任意の直交方向。**特異な場合の切り替えはここだけ。**
fn pick_secondary(primary: Vec3, preferred: Vec3, fallbacks: &[Vec3]) -> Vec3 {
    let ok = |v: Vec3| {
        v.normalized()
            .is_some_and(|u| u.cross(primary).norm() > NEAR_PARALLEL_SIN)
    };
    std::iter::once(preferred)
        .chain(fallbacks.iter().copied())
        .find(|v| ok(*v))
        .unwrap_or_else(|| primary.any_orthogonal())
}

/// 機体の主軸 `body1` を `ref1` に厳密に、副軸 `body2` を `ref2` にできるだけ合わせる姿勢（機体 → 基準）。
///
/// 機体側の 2 軸が平行（または 0）のときは副軸に主軸の任意の直交方向を使う。
pub fn align_two_axes(body1: Vec3, ref1: Vec3, body2: Vec3, ref2: Vec3) -> Quat {
    let triad = |a: Vec3, b: Vec3| {
        let x = a.normalized().unwrap_or(Vec3::X);
        // 外積が（単位ベクトルどうしで）微小なら 2 軸は平行とみなす。丸め誤差の大きさの外積を正規化すると、
        // x に直交しない向きになって姿勢が壊れる。
        let y = b
            .normalized()
            .map(|bn| x.cross(bn))
            .filter(|c| c.norm() > NEAR_PARALLEL_SIN)
            .and_then(Vec3::normalized)
            .unwrap_or_else(|| x.any_orthogonal());
        let z = x.cross(y);
        Mat3::from_columns(x, y, z)
    };
    let body = triad(body1, body2);
    let reference = triad(ref1, ref2);
    Quat::from_matrix(&reference.mul(&body.transpose()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::{MU_EARTH, R_EARTH};
    use crate::ephem::Body;
    use core::f64::consts::PI;

    fn leo_state() -> OrbitState {
        let r = R_EARTH + 550e3;
        let v = (MU_EARTH / r).sqrt();
        // 傾斜 60° の円軌道、昇交点
        let i = 60f64.to_radians();
        OrbitState {
            r_eci: Vec3::new(r, 0.0, 0.0),
            v_eci: Vec3::new(0.0, v * i.cos(), v * i.sin()),
        }
    }

    fn epoch() -> Epoch {
        Epoch::parse("2027-04-01T00:00:00Z").expect("epoch")
    }

    fn at(central: CentralBody, state: &OrbitState, sun: Vec3) -> AttitudeContext<'_> {
        AttitudeContext {
            central,
            epoch: epoch(),
            state,
            sun_dir_eci: sun,
        }
    }

    fn earth(state: &OrbitState, sun: Vec3) -> AttitudeContext<'_> {
        at(CentralBody::Earth, state, sun)
    }

    fn sun_law(axis: Vec3, secondary: Vec3) -> AttitudeLaw {
        AttitudeLaw::SunPointing {
            axis,
            secondary,
            reference: None,
        }
    }

    fn close(a: Vec3, b: Vec3) {
        assert!((a - b).norm() < 1e-9, "{a:?} != {b:?}");
    }

    #[test]
    fn sun_pointing_aligns_axis_and_secondary() {
        let s = leo_state();
        let sun = Vec3::new(0.3, 0.9, -0.2).normalized().expect("nonzero");
        let q = body_to_eci(&sun_law(Vec3::Z, Vec3::Y), &earth(&s, sun));
        close(q.rotate(Vec3::Z), sun);
        // 副軸は主軸に直交したまま、軌道法線に最も近い向き
        let y = q.rotate(Vec3::Y);
        let n = s.orbit_normal();
        let n_perp = (n - sun * n.dot(sun)).normalized().expect("non-parallel");
        close(y, n_perp);
    }

    #[test]
    fn sun_pointing_survives_beta_90() {
        let s = leo_state();
        let q = body_to_eci(&sun_law(Vec3::X, Vec3::Z), &earth(&s, s.orbit_normal()));
        close(q.rotate(Vec3::X), s.orbit_normal());
        assert!(q.w.is_finite());
    }

    #[test]
    fn nadir_pointing_aligns_with_velocity() {
        let s = leo_state();
        let law = AttitudeLaw::NadirPointing {
            axis: Vec3::Z,
            along_track: Vec3::X,
            reference: None,
        };
        let q = body_to_eci(&law, &earth(&s, Vec3::X));
        close(q.rotate(Vec3::Z), -s.r_eci.normalized().expect("nonzero"));
        close(q.rotate(Vec3::X), s.v_eci.normalized().expect("nonzero"));
    }

    #[test]
    fn inertial_returns_normalized_quaternion() {
        let q = Quat {
            w: 2.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        let law = AttitudeLaw::Inertial { q_body_to_eci: q };
        assert_eq!(
            body_to_eci(&law, &earth(&leo_state(), Vec3::X)),
            Quat::IDENTITY
        );
    }

    /// 円軌道 r = (R, 0, 0)・v = (0, V, 0)（軌道法線は +Z）で、太陽が +Y。手計算:
    /// 太陽指向（主軸 +Z・副軸 +X）は 機体 Z → Y・X → Z・Y = Z×X → Y×Z = X（機体の X, Y, Z が慣性の Z, X, Y へ）。
    /// 地球指向（主軸 +Z・副軸 +X、基準は速度）は Z → −X・X → Y・Y = Z×X → (−X)×Y = −Z。
    /// 2 つの姿勢の差（慣性系での回転）は X → −Z・Y → −X・Z → Y で、行列の跡が 0 なので回転角は acos((0 − 1)/2) = 120°。
    fn circular() -> OrbitState {
        OrbitState {
            r_eci: Vec3::new(7.0e6, 0.0, 0.0),
            v_eci: Vec3::new(0.0, 7.5e3, 0.0),
        }
    }

    #[test]
    fn slew_between_sun_and_body_pointing_is_the_hand_rotation_angle() {
        let s = circular();
        let ctx = earth(&s, Vec3::Y);
        let q_sun = body_to_eci(&sun_law(Vec3::Z, Vec3::X), &ctx);
        let body = AttitudeLaw::BodyPointing {
            target: CentralBody::Earth,
            axis: Vec3::Z,
            secondary: Vec3::X,
            reference: None,
        };
        let q_body = body_to_eci(&body, &ctx);
        close(q_sun.rotate(Vec3::X), Vec3::Z);
        close(q_sun.rotate(Vec3::Y), Vec3::X);
        close(q_sun.rotate(Vec3::Z), Vec3::Y);
        close(q_body.rotate(Vec3::X), Vec3::Y);
        close(q_body.rotate(Vec3::Y), -Vec3::Z);
        close(q_body.rotate(Vec3::Z), -Vec3::X);
        assert!((q_sun.angle_to(q_body) - 2.0 * PI / 3.0).abs() < 1e-12);
    }

    /// 中心天体を向く天体指向は、同じ軸・基準のナディア指向と厳密に一致する（どの基準でも）。
    #[test]
    fn pointing_at_the_central_body_is_nadir_pointing() {
        let s = leo_state();
        let sun = Vec3::new(0.3, 0.9, -0.2).normalized().expect("nonzero");
        let refs = [
            None,
            Some(SecondaryReference::OrbitNormal),
            Some(SecondaryReference::Velocity),
            Some(SecondaryReference::Body(CentralBody::Sun)),
        ];
        for reference in refs {
            let nadir = AttitudeLaw::NadirPointing {
                axis: Vec3::Y,
                along_track: Vec3::Z,
                reference,
            };
            let body = AttitudeLaw::BodyPointing {
                target: CentralBody::Earth,
                axis: Vec3::Y,
                secondary: Vec3::Z,
                reference,
            };
            let ctx = earth(&s, sun);
            assert_eq!(body_to_eci(&nadir, &ctx), body_to_eci(&body, &ctx));
        }
    }

    /// 太陽を向く天体指向は、同じ軸・基準の太陽指向と厳密に一致する。
    #[test]
    fn pointing_at_the_sun_is_sun_pointing() {
        let s = leo_state();
        let sun = Vec3::new(0.3, 0.9, -0.2).normalized().expect("nonzero");
        let ctx = earth(&s, sun);
        let body = AttitudeLaw::BodyPointing {
            target: CentralBody::Sun,
            axis: Vec3::Z,
            secondary: Vec3::Y,
            reference: Some(SecondaryReference::OrbitNormal),
        };
        assert_eq!(
            body_to_eci(&body, &ctx),
            body_to_eci(&sun_law(Vec3::Z, Vec3::Y), &ctx)
        );
    }

    /// 月周回の機体から地球を向く。地球から月への位置 m（暦）と機体の位置 r から、地球の向きは
    /// (−m − r)/|−m − r|（手計算の式）。主軸はそれに一致し、副軸は「地球の向き」と「太陽の向き」の張る面の中で
    /// 太陽に最も近い（TRIAD: 副軸は面内、かつ主軸に直交する）。
    #[test]
    fn lunar_orbiter_points_at_the_earth_with_the_sun_as_secondary() {
        let r = Vec3::new(0.0, 1.8374e6, 0.0);
        let v = Vec3::new(-1.633e3, 0.0, 0.0);
        let s = OrbitState { r_eci: r, v_eci: v };
        let m = crate::ephem::position_eci_m(Body::Moon, epoch());
        let to_earth = Vec3::new(-m.x - r.x, -m.y - r.y, -m.z - r.z)
            .normalized()
            .expect("nonzero");
        let sun = Vec3::new(0.0, 0.6, 0.8);
        let law = AttitudeLaw::BodyPointing {
            target: CentralBody::Earth,
            axis: Vec3::Z,
            secondary: Vec3::X,
            reference: Some(SecondaryReference::Body(CentralBody::Sun)),
        };
        let q = body_to_eci(&law, &at(CentralBody::Moon, &s, sun));
        close(q.rotate(Vec3::Z), to_earth);
        // 副軸: 太陽の向きから地球の向きの成分を除いた向き
        let sun_perp = (sun - to_earth * sun.dot(to_earth))
            .normalized()
            .expect("non-parallel");
        close(q.rotate(Vec3::X), sun_perp);
        // 副軸は主軸に直交し、3 軸は右手系
        assert!(q.rotate(Vec3::X).dot(q.rotate(Vec3::Z)).abs() < 1e-12);
        close(
            q.rotate(Vec3::Y),
            q.rotate(Vec3::Z).cross(q.rotate(Vec3::X)),
        );
    }

    /// 主軸と副軸の目標が平行（地球を向きながら基準も地球）なら、軌道面の法線に切り替える。
    /// 太陽が地球の向きと平行（太陽を基準にしたとき）も同じ。
    #[test]
    fn parallel_references_fall_back_to_the_orbit_normal() {
        let r = Vec3::new(0.0, 1.8374e6, 0.0);
        let s = OrbitState {
            r_eci: r,
            v_eci: Vec3::new(-1.633e3, 0.0, 0.0),
        };
        let m = crate::ephem::position_eci_m(Body::Moon, epoch());
        let to_earth = Vec3::new(-m.x - r.x, -m.y - r.y, -m.z - r.z)
            .normalized()
            .expect("nonzero");
        let normal = s.orbit_normal();
        let n_perp = (normal - to_earth * normal.dot(to_earth))
            .normalized()
            .expect("non-parallel");
        let ctx = at(CentralBody::Moon, &s, to_earth);
        for reference in [
            SecondaryReference::Body(CentralBody::Earth),
            SecondaryReference::Body(CentralBody::Sun),
        ] {
            let law = AttitudeLaw::BodyPointing {
                target: CentralBody::Earth,
                axis: Vec3::Z,
                secondary: Vec3::X,
                reference: Some(reference),
            };
            let q = body_to_eci(&law, &ctx);
            close(q.rotate(Vec3::Z), to_earth);
            close(q.rotate(Vec3::X), n_perp);
        }
    }

    /// 速度方向が主軸と平行（動径方向の軌道）なら、法線と主軸の外積（面内で主軸に垂直）に切り替える。
    #[test]
    fn velocity_reference_parallel_to_the_primary_uses_the_in_plane_perpendicular() {
        let s = OrbitState {
            r_eci: Vec3::new(7.0e6, 0.0, 0.0),
            v_eci: Vec3::new(-1.0e3, 0.0, 0.0),
        };
        let q = body_to_eci(
            &AttitudeLaw::NadirPointing {
                axis: Vec3::Z,
                along_track: Vec3::X,
                reference: None,
            },
            &earth(&s, Vec3::Y),
        );
        // 法線は定まらない（+Z とする）ので、切り替え先は Z × (−X) = −Y
        close(q.rotate(Vec3::Z), -Vec3::X);
        close(q.rotate(Vec3::X), -Vec3::Y);
    }

    #[test]
    fn default_references_are_those_of_the_original_laws() {
        let laws = [
            (sun_law(Vec3::Z, Vec3::X), SecondaryReference::OrbitNormal),
            (
                AttitudeLaw::NadirPointing {
                    axis: Vec3::Z,
                    along_track: Vec3::X,
                    reference: None,
                },
                SecondaryReference::Velocity,
            ),
        ];
        for (law, expected) in laws {
            assert_eq!(law.secondary_reference(), Some(expected));
        }
    }

    /// 機体側の 2 軸がほぼ平行（外積が丸め誤差の大きさ）でも、主軸は厳密に合い、姿勢は直交のまま。
    #[test]
    fn nearly_parallel_body_axes_keep_the_primary_axis_exact() {
        let b1 = Vec3::new(1.0, 2.0, 3.0);
        let b2 = Vec3::new(1.0 + 4e-16, 2.0 - 4e-16, 3.0 + 4e-16);
        let (r1, r2) = (Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, 1.0, 0.0));
        let q = align_two_axes(b1, r1, b2, r2);
        let got = q.rotate(b1.normalized().expect("unit"));
        assert!((got - r1).norm() < 1e-12, "{got:?}");
        let n = q.w * q.w + q.x * q.x + q.y * q.y + q.z * q.z;
        assert!((n - 1.0).abs() < 1e-12, "{n}");
    }
}
