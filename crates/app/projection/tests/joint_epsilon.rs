//! 関節の「角度が決まらない」境目の一致。モデルの検査（`joint.track_parallel`）が通す `track` は、軸との外積の大きさが
//! `JOINT_TRACK_PARALLEL_SIN` 以上で、解析が角度を決められない境目 `PROJECTION_EPSILON` より大きい。
//! つまり検査を通った `track` で、角度が決まらないのは太陽が軸の方向にあるときだけ（モデルと sat-astro は互いに依存しないので、両方を見るここで確かめる）。

use fune_model::check::JOINT_TRACK_PARALLEL_SIN;
use sat_astro::math::Vec3;
use sat_astro::math::joint::{PROJECTION_EPSILON, align_angle};

#[test]
fn a_track_the_check_accepts_always_has_a_defined_angle() {
    const { assert!(JOINT_TRACK_PARALLEL_SIN > PROJECTION_EPSILON) };
    // 検査の境目のすぐ外の `track`（軸 z から sin = 2 × 境目だけ傾く）でも、太陽が軸と別の向きなら角度が決まる
    let tilt = 2.0 * JOINT_TRACK_PARALLEL_SIN;
    let track = Vec3::new(tilt, 0.0, 1.0);
    assert!(align_angle(Vec3::Z, track, Vec3::new(1.0, 1.0, 0.0)).is_some());
}

/// 範囲の幅の上限は、モデルの検査と解析の走査で同じ値（モデルと解析は互いに依存しないので、両方を見るここで確かめる）。
#[test]
fn the_joint_range_width_limit_is_the_same_in_the_check_and_the_sweep() {
    assert_eq!(
        fune_model::check::JOINT_RANGE_MAX_WIDTH_RAD,
        sat_analysis::structure::joint_range::MAX_TRAVEL
    );
}
