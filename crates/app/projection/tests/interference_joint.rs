//! 関節の可動範囲の干渉と円錐の遮りの射影: `[joint]` を持つ部品が動かす箱（`pose::moving_joints`）と、支点・軸・範囲
//! （`pose::joint_motion`）が解析の入力に載り、小さな設計の手計算（角と隙間）と合うこと。関節の無い設計は入力も出力も変わらない。

use fune_model::Design;
use fune_projection::{Context, structure};
use fune_store::FileSet;
use fune_store::read::design_of;
use sat_analysis::spec::{Analysis, Verdict};
use sat_analysis::structure::{ConeClearance, Interference};

const FRAME: &str = "[attr]\nsize = { x = 1.0, y = 1.0, z = 1.0, unit = \"m\" }\n";
/// FRAME の中の一辺 0.2 m の箱 B（中心 (0.3, 0, 0)）。z 軸まわりの関節で ±90° 回る
const B: &str = "[mount]\non = \"FRAME\"\n\n[pose]\nposition = { x = 0.3, y = 0.0, z = 0.0 }\n\n[joint]\naxis = { x = 0.0, y = 0.0, z = 1.0 }\nlaw = \"fixed\"\nrange = { min = -90.0, max = 90.0, unit = \"deg\" }\n\n[attr]\nsize = { x = 0.2, y = 0.2, z = 0.2, unit = \"m\" }\n";
/// B の上の隙間 0.02 m（y が 0.12〜0.32 m）にある箱 C
const C: &str = "[mount]\non = \"FRAME\"\n\n[pose]\nposition = { x = 0.3, y = 0.22, z = 0.0 }\n\n[attr]\nsize = { x = 0.2, y = 0.2, z = 0.2, unit = \"m\" }\n";
/// B に取り付けた小さな箱（一辺 0.01 m）。B の座標系で (0.2, 0, 0) にあるので、書かれた姿勢では機体座標で (0.5, 0, 0) にあり、
/// B と一緒に B の原点のまわりを半径 0.2 m で回る
const CHILD: &str = "[mount]\non = \"B\"\n\n[pose]\nposition = { x = 0.2, y = 0.0, z = 0.0 }\n\n[attr]\nsize = { x = 0.01, y = 0.01, z = 0.01, unit = \"m\" }\n";

fn design(b: &str) -> Design {
    let mut set = FileSet::new();
    set.insert("fune.toml", "[project]\nname = \"t\"\n");
    for (path, text) in [
        ("parts/FRAME.toml", FRAME),
        ("parts/B.toml", b),
        ("parts/C.toml", C),
        ("parts/CHILD.toml", CHILD),
    ] {
        set.insert(path, text);
    }
    design_of(&set)
}

/// 関節の `fixed` を `sun_tracking` にして範囲を走査させる（`track` は軸と平行でない向き）。
fn tracking() -> String {
    B.replace(
        "law = \"fixed\"",
        "law = \"sun_tracking\"\ntrack = { x = 1.0, y = 0.0, z = 0.0 }",
    )
}

fn interference(d: &Design) -> sat_analysis::structure::InterferenceOutput {
    let resolved = fune_model::resolve(d);
    let ctx = Context::bare(d, resolved.in_configuration(None));
    let input = structure::interference(&ctx).expect("no missing input");
    Interference::run(&input).expect("the analysis runs")
}

/// 書かれた姿勢（B と C の隙間 0.02 m）では重ならない。B の上の端は `0.1·(|cosθ| + |sinθ|)` まで上がり、C の下面（0.12 m）に
/// 届くのは `cosθ + sinθ ≥ 1.2`、つまり θ ≈ 13.05° から 76.95°（と、その負の側）。5° の格子では ±15° から ±75°。
/// B に取り付けた CHILD も関節に動かされる（入力の `moves` に入る）。回転の中心は B の原点 (0.3, 0, 0) なので、CHILD
/// （B の座標系で (0.2, 0, 0)、一辺 0.01 m）の中心は `(0.3 + 0.2cosθ, 0.2sinθ)`、箱の張り出しは `0.005(cosθ + sinθ)`。C
/// （x が 0.2〜0.4 m、y が 0.12〜0.32 m）に重なるには `0.3 + 0.2cosθ − 0.005(cosθ + sinθ) ≤ 0.4`（θ ≳ 59°。60° で 6.8 mm 食い込み、
/// 55° は 7.7 mm 外）で、y は θ の上端 90° までずっと C の中（0.2 m）。5° の格子では 60° から 90°。負の側は y が負で C に届かない。
#[test]
fn a_joint_on_a_part_sweeps_its_box_and_what_is_mounted_on_it() {
    let out = interference(&design(&tracking()));
    assert!(out.overlaps.is_empty(), "clear at the written pose");
    let b = out
        .joint_overlaps
        .iter()
        .find(|p| (p.first.as_str(), p.second.as_str()) == ("B", "C"))
        .expect("B reaches C over the range");
    assert!(!b.at_written_pose);
    let intervals = &b.by_joint[0].intervals;
    assert_eq!(b.by_joint[0].joint, "B");
    let deg = |a: sat_units::typed::Qty<sat_units::typed::Angle>| a.value().to_degrees();
    assert_eq!(intervals.len(), 2);
    assert!(
        (deg(intervals[0].from_angle) + 75.0).abs() < 1e-9
            && (deg(intervals[0].to_angle) + 15.0).abs() < 1e-9
    );
    assert!(
        (deg(intervals[1].from_angle) - 15.0).abs() < 1e-9
            && (deg(intervals[1].to_angle) - 75.0).abs() < 1e-9
    );
    assert_eq!(out.joint_sweeps[0].id, "B");
    let child = out
        .joint_overlaps
        .iter()
        .find(|p| (p.first.as_str(), p.second.as_str()) == ("C", "CHILD"))
        .expect("CHILD turns with the joint and reaches C");
    assert!(!child.at_written_pose);
    let angles = &child.by_joint[0].intervals;
    assert_eq!(angles.len(), 1);
    assert!(
        (deg(angles[0].from_angle) - 60.0).abs() < 1e-9
            && (deg(angles[0].to_angle) - 90.0).abs() < 1e-9
    );
    let d = design(&tracking());
    let resolved = fune_model::resolve(&d);
    let ctx = Context::bare(&d, resolved.in_configuration(None));
    let input = structure::interference(&ctx).expect("no missing input");
    assert!(input.joints[0].moves.iter().any(|m| m == "CHILD"));
    assert_eq!(
        out.checks
            .iter()
            .find(|c| c.key == "overlap:B:C")
            .unwrap()
            .verdict,
        Verdict::Warning
    );
}

/// `fixed` の関節（角度 0）は書かれた姿勢と同じなので何も足さない。関節の無い設計は新しい欄が出ない。
#[test]
fn a_fixed_joint_at_zero_and_no_joint_add_nothing() {
    let out = interference(&design(B));
    assert!(out.joint_overlaps.is_empty() && out.joint_sweeps.is_empty());
    let no_joint = B.replace(
        "[joint]\naxis = { x = 0.0, y = 0.0, z = 1.0 }\nlaw = \"fixed\"\nrange = { min = -90.0, max = 90.0, unit = \"deg\" }\n\n",
        "",
    );
    let plain = interference(&design(&no_joint));
    let json = serde_json::to_value(&plain).unwrap();
    assert!(json.get("joint_overlaps").is_none() && json.get("joint_sweeps").is_none());
    let d = design(&no_joint);
    let resolved = fune_model::resolve(&d);
    let ctx = Context::bare(&d, resolved.in_configuration(None));
    let input = serde_json::to_value(structure::interference(&ctx).unwrap()).unwrap();
    assert!(input.get("joints").is_none());
}

/// 円錐: センサ S（原点、視線 +x、半頂角 20°）が z 軸まわりの関節で 0〜60° 回る。動かない小さな箱 T は原点から 47° の向き 0.5 m にあり、
/// 視野の縁が届くのは θ + 20° ≥ 47°、つまり θ = 27°。5° の格子の最初の侵入のサンプルは 30°。
#[test]
fn a_carrier_on_a_joint_turns_its_cone() {
    const S: &str = "kind = \"sun_sensor\"\n\n[mount]\non = \"FRAME\"\n\n[joint]\naxis = { x = 0.0, y = 0.0, z = 1.0 }\nlaw = \"sun_tracking\"\ntrack = { x = 1.0, y = 0.0, z = 0.0 }\nrange = { min = 0.0, max = 60.0, unit = \"deg\" }\n\n[attr]\nsize = { x = 0.01, y = 0.01, z = 0.01, unit = \"m\" }\nboresight = { x = 1.0, y = 0.0, z = 0.0 }\nfov_half_angle = { value = 20.0, unit = \"deg\" }\n";
    let (x, y) = (
        0.5 * 47f64.to_radians().cos(),
        0.5 * 47f64.to_radians().sin(),
    );
    let target = format!(
        "[mount]\non = \"FRAME\"\n\n[pose]\nposition = {{ x = {x}, y = {y}, z = 0.0 }}\n\n[attr]\nsize = {{ x = 0.001, y = 0.001, z = 0.001, unit = \"m\" }}\n"
    );
    let mut set = FileSet::new();
    set.insert("fune.toml", "[project]\nname = \"t\"\n");
    for (path, text) in [
        ("parts/FRAME.toml", FRAME),
        ("parts/S.toml", S),
        ("parts/T.toml", target.as_str()),
    ] {
        set.insert(path, text);
    }
    let d = design_of(&set);
    let resolved = fune_model::resolve(&d);
    let ctx = Context::bare(&d, resolved.in_configuration(None));
    let input = structure::cone_clearance(&ctx).expect("no missing input");
    assert_eq!(input.joints.len(), 1);
    assert!(input.joints[0].moves.iter().any(|m| m == "S"));
    let out = ConeClearance::run(&input).expect("the analysis runs");
    assert!(
        out.cones[0].obstructions.is_empty(),
        "outside the cone at the written pose"
    );
    let hit = &out.joint_obstructions[0];
    assert_eq!((hit.carrier.as_str(), hit.part.as_str()), ("S", "T"));
    let first = hit.by_joint[0].intervals[0].from_angle.value().to_degrees();
    assert!((first - 30.0).abs() < 1e-9, "{first}");
}
