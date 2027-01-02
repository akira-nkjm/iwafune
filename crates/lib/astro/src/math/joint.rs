//! 1 軸の関節の角度の数学（部品が軸のまわりに回る。太陽追尾・角度の範囲）。**軸まわりの角度で向きを合わせる計算と、
//! 角度の範囲への収め方はここだけ**。軸まわりにベクトルを回すのは [`Quat::from_axis_angle`] と [`Quat::rotate`]
//! （右手系。第 2 の回転の関数は持たない）。
//!
//! 角度 θ は軸 `a`（単位ベクトルにして使う）まわりの右手系の回転で、`θ = 0` が書かれたままの姿勢。
//! `track` を回して `target` に最も近づける角度は、2 つを軸に垂直な面へ射影した 2 本のベクトルのなす符号付きの角:
//! `θ = atan2( a · (t⊥ × s⊥), t⊥ · s⊥ )`（`t⊥ = t − (t·a)a`、`s⊥ = s − (s·a)a`）。射影した向きが合えば、
//! `R(a, θ)·t` と `s` のなす角は `s` の軸方向の成分だけで決まり、θ を動かしてもこれより小さくならない（軸から見て面の外れ分は残る）。

use super::{Quat, Vec3};
use core::f64::consts::{PI, TAU};

/// 軸に垂直な面へ射影した長さ（単位ベクトルに直したときの値）がこれ以下なら、向きが軸に沿っているとみなして角度を決めない。
/// 軸と 1e-9 rad 以内のずれ。**角度が決まらない境目はここだけ**。
pub const PROJECTION_EPSILON: f64 = 1e-9;

/// 軸 `axis` のまわりに `track` を回して `target` に最も近づける角度 [rad]（(−π, π]。`axis`・`track`・`target` は同じ座標系の
/// ベクトルで、長さは問わない）。軸・`track`・`target` のどれかが零ベクトルのとき、または `track` か `target` を軸に垂直な面へ射影した
/// 長さ（単位ベクトルにして）が [`PROJECTION_EPSILON`] 以下のとき（向きが軸に沿っていて角度が決まらない）は `None`。
pub fn align_angle(axis: Vec3, track: Vec3, target: Vec3) -> Option<f64> {
    let a = axis.normalized()?;
    let t = perpendicular(a, track.normalized()?)?;
    let s = perpendicular(a, target.normalized()?)?;
    let angle = a.dot(t.cross(s)).atan2(t.dot(s));
    Some(if angle <= -PI { angle + TAU } else { angle })
}

/// 単位ベクトル `v` の軸 `a`（単位）に垂直な成分。長さが [`PROJECTION_EPSILON`] 以下なら `None`。
fn perpendicular(a: Vec3, v: Vec3) -> Option<Vec3> {
    let p = v - a.scale(v.dot(a));
    (p.norm() > PROJECTION_EPSILON).then_some(p)
}

/// 角度の範囲 `[min, max]`（[rad]。`min < max`）の中で、`ideal` に最も近い角度 [rad]。近さは角度の差を (−π, π] に折り返して測る
/// （範囲の端を越えて回る向きの近さも見る）。`ideal` に 2π の整数倍を足した角度が範囲に入るなら、その中で絶対値が最小のもの
/// （範囲が 2π 未満なら高々 1 つ）。入らなければ、範囲の 2 つの端のうち近いほう（同じ近さなら `min`）。
pub fn clamp_angle(ideal: f64, min: f64, max: f64) -> f64 {
    // 同じ向きの候補の間隔は 2π。原点に最も近い候補を範囲内の回転数に制限する。
    let ideal = wrap_half_turn(ideal);
    let first = ((min - ideal) / TAU).ceil();
    let last = ((max - ideal) / TAU).floor();
    if first <= last {
        let turns = 0.0_f64.clamp(first, last);
        let candidate = turns.mul_add(TAU, ideal);
        if (min..=max).contains(&candidate) {
            return candidate;
        }
    }
    if wrapped_distance(min, ideal) <= wrapped_distance(max, ideal) {
        min
    } else {
        max
    }
}

/// 範囲 `[min, max]` の中の角度 `angle` と同じ向きになる範囲内の角度（2π の整数倍だけ違う）のうち、`near` に最も近いもの [rad]。
/// 範囲が 2π より狭ければ `angle` のまま。1 回転を超えて回れる関節が、ほぼ 1 周の逆回りをしないために使う。
pub fn nearest_turn(angle: f64, near: f64, min: f64, max: f64) -> f64 {
    let first = ((min - angle) / TAU).ceil();
    let last = ((max - angle) / TAU).floor();
    if first > last {
        return angle;
    }
    let turned = ((near - angle) / TAU)
        .round()
        .clamp(first, last)
        .mul_add(TAU, angle);
    // 範囲の端に当たる候補が、丸め誤差で外へ出ないようにする
    turned.clamp(min, max)
}

/// 角度 [rad] を 2π の整数倍だけずらして [−π, π] に折り返す（すでに中にある値は変えない）。
pub fn wrap_half_turn(angle: f64) -> f64 {
    let wrapped = angle % TAU;
    if wrapped.abs() > PI {
        wrapped - TAU.copysign(wrapped)
    } else {
        wrapped
    }
}

/// 2 つの角度 [rad] の差の大きさ（0〜π。折り返して測る）。
fn wrapped_distance(a: f64, b: f64) -> f64 {
    let d = (a % TAU - b).rem_euclid(TAU);
    d.min(TAU - d)
}

/// 軸 `axis` のまわりに角度 `angle_rad`（右手系）回した向き `R(axis, θ)·v`。軸が零ベクトルなら回さない。
pub fn rotate_about(axis: Vec3, angle_rad: f64, v: Vec3) -> Vec3 {
    Quat::from_axis_angle(axis, angle_rad).rotate(v)
}

/// 関節が動かす部品の剛体運動 `p' = rotation·p + offset`（書かれた姿勢の機体座標から、ある角度での機体座標へ）。
/// **部品の箱・位置・姿勢を関節の角度へ回す計算はここだけ**（質量特性の走査、電源と熱の影の幾何が共有する）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RigidMotion {
    pub rotation: Quat,
    pub offset: Vec3,
}

impl RigidMotion {
    /// 動かさない運動。
    pub const IDENTITY: Self = Self {
        rotation: Quat::IDENTITY,
        offset: Vec3::ZERO,
    };

    /// 支点 `pivot` を通る軸のまわりの回転 `rotation`。
    pub fn about_pivot(rotation: Quat, pivot: Vec3) -> Self {
        Self {
            rotation,
            offset: pivot - rotation.rotate(pivot),
        }
    }

    /// 支点 `pivot` を通る軸 `axis` のまわりに `angle_rad`（右手系）回す運動。
    pub fn about(axis: Vec3, angle_rad: f64, pivot: Vec3) -> Self {
        Self::about_pivot(Quat::from_axis_angle(axis, angle_rad), pivot)
    }

    /// この運動のあとに親の運動が加わった運動 `parent ∘ self`（子の関節の軸と支点は書かれた姿勢で与え、親が動かす）。
    pub fn under(self, parent: Self) -> Self {
        Self {
            rotation: parent.rotation.mul(self.rotation).normalized(),
            offset: parent.offset + parent.rotation.rotate(self.offset),
        }
    }

    /// 点の動いたあとの位置。
    pub fn point(&self, p: Vec3) -> Vec3 {
        self.offset + self.rotation.rotate(p)
    }

    /// 箱の中心と姿勢（部品 → 機体）を動かす。
    pub fn pose(&self, position: Vec3, orientation: Quat) -> (Vec3, Quat) {
        (
            self.point(position),
            self.rotation.mul(orientation).normalized(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f64 = 1e-12;

    fn deg(d: f64) -> f64 {
        d.to_radians()
    }

    fn sun(azimuth_deg: f64, elevation_deg: f64) -> Vec3 {
        Vec3::from_spherical(deg(azimuth_deg), deg(elevation_deg))
    }

    /// 手計算: 軸 z・track x・太陽が xy 面で x から 30° → R(z, θ)·x = (cos θ, sin θ, 0) が太陽に重なるのは θ = 30°。
    #[test]
    fn sun_in_the_plane_gives_its_azimuth() {
        let theta = align_angle(Vec3::Z, Vec3::X, sun(30.0, 0.0)).unwrap();
        assert!((theta - deg(30.0)).abs() < EPS, "{theta}");
        let theta = align_angle(Vec3::Z, Vec3::X, sun(-120.0, 0.0)).unwrap();
        assert!((theta - deg(-120.0)).abs() < EPS, "{theta}");
    }

    /// 手計算: 軸 z まわりの回転は z 成分を変えないので、太陽が面から 20° 外れていても角度は同じ 30° で、
    /// 追尾したあとの `R·track` と太陽のなす角（残りの入射角）は面からの外れ 20° そのもの。
    #[test]
    fn out_of_plane_component_leaves_the_elevation_as_residual() {
        let s = sun(30.0, 20.0);
        let theta = align_angle(Vec3::Z, Vec3::X, s).unwrap();
        assert!((theta - deg(30.0)).abs() < EPS, "{theta}");
        let turned = rotate_about(Vec3::Z, theta, Vec3::X);
        assert!((turned.angle_to(s) - deg(20.0)).abs() < 1e-9);
        // 角度をほかの値にすると残りは大きくなる
        let off = rotate_about(Vec3::Z, theta + deg(5.0), Vec3::X);
        assert!(off.angle_to(s) > deg(20.0));
    }

    #[test]
    fn length_of_the_inputs_does_not_matter() {
        let theta = align_angle(
            Vec3::new(0.0, 0.0, 7.0),
            Vec3::new(3.0, 0.0, 2.0),
            sun(30.0, 10.0) * 5.0,
        )
        .unwrap();
        assert!((theta - deg(30.0)).abs() < EPS);
    }

    #[test]
    fn tilted_axis_matches_hand_calculation() {
        // 軸 y・track z・太陽 x: R(y, θ)·z = (sin θ, 0, cos θ)。x に重なるのは θ = +90°（右手系）
        let theta = align_angle(Vec3::Y, Vec3::Z, Vec3::X).unwrap();
        assert!((theta - deg(90.0)).abs() < EPS, "{theta}");
    }

    #[test]
    fn undefined_when_the_sun_or_track_is_along_the_axis() {
        assert!(align_angle(Vec3::Z, Vec3::X, Vec3::Z).is_none());
        assert!(align_angle(Vec3::Z, Vec3::X, -Vec3::Z).is_none());
        assert!(align_angle(Vec3::Z, Vec3::Z, Vec3::X).is_none());
        assert!(align_angle(Vec3::ZERO, Vec3::X, Vec3::Y).is_none());
        assert!(align_angle(Vec3::Z, Vec3::ZERO, Vec3::Y).is_none());
        assert!(align_angle(Vec3::Z, Vec3::X, Vec3::ZERO).is_none());
        // 軸から 1e-6 rad ずれていれば決まる（境目は 1e-9）
        let near = Vec3::new(1e-6, 0.0, 1.0);
        assert!(align_angle(Vec3::Z, Vec3::X, near).is_some());
    }

    #[test]
    fn range_keeps_an_angle_inside_unchanged() {
        assert!((clamp_angle(deg(30.0), deg(-90.0), deg(90.0)) - deg(30.0)).abs() < EPS);
    }

    /// 手計算: 理想が 170°・範囲 ±90° → 端は 90°（差 80°）と −90°（差 260° → 折り返して 100°）なので 90°。
    #[test]
    fn range_picks_the_nearer_end() {
        assert!((clamp_angle(deg(170.0), deg(-90.0), deg(90.0)) - deg(90.0)).abs() < EPS);
        assert!((clamp_angle(deg(-170.0), deg(-90.0), deg(90.0)) - deg(-90.0)).abs() < EPS);
    }

    /// 折り返し: 理想が 175°・範囲 [−170°, −100°]（180° をまたいで反対側）→ −170° までは 15° なので −170°
    /// （単純に値を比べると −100° が近く見える誤りを避ける）。
    #[test]
    fn range_distance_wraps_around() {
        let got = clamp_angle(deg(175.0), deg(-170.0), deg(-100.0));
        assert!((got - deg(-170.0)).abs() < EPS, "{}", got.to_degrees());
    }

    /// 理想に 360° を足した角度が範囲に入るなら、その角度（範囲 [100°, 260°]、理想 −170° → 190°）。
    #[test]
    fn range_accepts_an_equivalent_angle_by_a_full_turn() {
        let got = clamp_angle(deg(-170.0), deg(100.0), deg(260.0));
        assert!((got - deg(190.0)).abs() < EPS, "{}", got.to_degrees());
    }

    #[test]
    fn range_wider_than_a_turn_keeps_the_smallest_equivalent() {
        let got = clamp_angle(deg(30.0), deg(-400.0), deg(400.0));
        assert!((got - deg(30.0)).abs() < EPS);
    }

    /// 手計算（範囲 ±270°）: −179° と同じ向きは 181° だけで、179° の近くなら 181°、0° の近くなら −179°。
    /// −80° と同じ向きの 280° は範囲の外なので、269° の近くでも −80°。
    #[test]
    fn nearest_turn_stays_close_inside_the_range() {
        let turn = |angle: f64, near: f64| {
            nearest_turn(deg(angle), deg(near), deg(-270.0), deg(270.0)).to_degrees()
        };
        assert!((turn(-179.0, 179.0) - 181.0).abs() < 1e-9);
        assert!((turn(-179.0, 0.0) + 179.0).abs() < 1e-9);
        assert!((turn(-80.0, 269.0) + 80.0).abs() < 1e-9);
        // 1 回転より狭い範囲では変えない
        let narrow = nearest_turn(deg(-170.0), deg(170.0), deg(-175.0), deg(175.0));
        assert_eq!(narrow, deg(-170.0));
    }

    #[test]
    fn rotation_is_right_handed() {
        let v = rotate_about(Vec3::Z, deg(90.0), Vec3::X);
        assert!((v - Vec3::Y).norm() < EPS);
    }

    #[test]
    fn remote_joint_range_does_not_stall() {
        let min = 1e17;
        let max = min + 16.0;
        assert_eq!(clamp_angle(0.0, min, max), min);
    }
}
