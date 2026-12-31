//! 形状データの書き出し（`fune geometry export`）の部品の行。部品の配置・形・質量・発熱・表面の光学特性を、特定の CAD や
//! 解析ソフトに依存しない SI の値にまとめる。**ここは集めるだけ**: 配置は [`crate::body_boxes::placed`] と [`pose::fixed_motion`]、質量は
//! [`crate::parts::mass_or_missing`]、発熱の源と表面材は [`crate::thermal`]、発熱の式は解析の `ThermalLoad::dissipation`、
//! 配置の誤りは検査の `fune_model::check::placement`。
//! 書かれていない寸法・質量と、書かれているのに読めない値は、行を省かずに値を `None` にして不足入力に記録する。

use crate::body_boxes::placed;
use crate::context::Context;
use crate::malformed;
use crate::missing::MissingInputs;
use crate::parts::{has_value, mass_or_missing, written};
use crate::pose;
use crate::thermal;
use crate::unread::unread_file;
use fune_model::Target;
use fune_model::resolve::ResolvedPart;
use fune_model::role::STATE_MAIN;
use sat_analysis::structure::BodyShape;
use sat_analysis::thermal::{ThermalCoating, ThermalLoad};
use sat_units::typed::{
    Dimension, Dimensionless, Fraction, Length, Power, Qty, SpecificHeatCapacity, Temperature,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::TS;

/// 部品 1 つの形状データ（SI。`None` は書かれていないか読めない値）。
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct GeometryPart {
    pub id: String,
    pub label: Option<String>,
    pub kind: Option<String>,
    /// 員数（同じ位置・姿勢の台数）。質量・発熱は 1 台あたり
    pub count: u32,
    /// `size` に内接する形
    pub shape: Option<BodyShape>,
    /// 外接する箱の辺の長さ（部品座標系）[m]
    pub size: Option<[f64; 3]>,
    /// 部品の原点（箱の中心）の機体座標での位置 [m]
    pub position: [f64; 3],
    /// 部品座標系 → 機体座標系の回転（w, x, y, z）
    pub orientation: [f64; 4],
    pub mount: Option<GeometryMount>,
    /// 1 台あたりの質量 [kg]
    pub mass: Option<f64>,
    /// 材料の名前（`analysis/structure.toml` の `[material.<名前>]`）
    pub material: Option<String>,
    /// 板厚 [m]
    pub thickness: Option<f64>,
    /// 比熱 [J/(kg·K)]
    pub specific_heat: Option<f64>,
    /// 動作の許容温度の下限と上限 [K]
    pub temp_op: Option<[f64; 2]>,
    /// 生存の許容温度の下限と上限 [K]
    pub temp_survival: Option<[f64; 2]>,
    /// 1 台あたりの発熱（電力を持たない部品は `None`）
    pub dissipation: Option<GeometryDissipation>,
    pub optics: GeometryOptics,
}

/// 取付先の部品と取付点。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct GeometryMount {
    pub on: String,
    pub point: Option<String>,
}

/// 1 台あたりの発熱 [W]。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct GeometryDissipation {
    /// `by_state` に無い状態の発熱
    pub default: Option<f64>,
    /// 状態ごとの発熱
    pub by_state: BTreeMap<String, f64>,
}

/// 外側の表面の光学特性。`coatings` があれば、一様な吸収率・放射率ではなくそちらを使う（熱解析と同じ）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct GeometryOptics {
    /// 太陽光の吸収率
    pub absorptivity: Option<f64>,
    /// 赤外の放射率
    pub emissivity: Option<f64>,
    /// 表面材と面積割合（熱の設定の `[surface.<部品>]`）
    pub coatings: Vec<ThermalCoating>,
}

/// 設計の全部品の行（部品 ID の昇順）と、書かれていない寸法・質量・読めない値。配置は `ctx` の形態のもので、
/// `configuration` はその形態の ID（読めない姿勢を、書いてあるファイルで名指しするため）。
pub fn parts(ctx: &Context<'_>, configuration: Option<&str>) -> (Vec<GeometryPart>, MissingInputs) {
    let mut missing = MissingInputs::new();
    let rows = malformed::checked_into(ctx, &mut missing, |ctx, m| {
        ctx.parts()
            .map(|p| {
                placement(ctx, p, configuration, m);
                part(ctx, p, m)
            })
            .collect()
    });
    (rows, missing)
}

/// 解決が代わりの値（0・恒等・取付先なし）に置き換えた配置の書き方を、検査と同じ文で記録する（`fune_model::check::placement`）。
/// 全部品を書き出すので、取付先の誤りは取付先の部品の分で出る。取付先のファイルごと読めないときは、そのファイルの不足だけを出す。
fn placement(
    ctx: &Context<'_>,
    p: &ResolvedPart,
    configuration: Option<&str>,
    m: &mut MissingInputs,
) {
    let Some(part) = ctx.design.parts.get(p.id.as_str()) else {
        return;
    };
    let on_unread = part.mount.as_ref().is_some_and(|mount| {
        let on = Target::Part {
            id: mount.on.to_string(),
        };
        unread_file(ctx.design, &on).is_some()
    });
    for d in fune_model::check::placement(ctx.design, part, configuration) {
        if let Some(target) = d.target
            && !(on_unread && matches!(target, Target::Mount { .. }))
        {
            m.push(target, d.message);
        }
    }
}

fn part(ctx: &Context<'_>, p: &ResolvedPart, m: &mut MissingInputs) -> GeometryPart {
    let mut at = placed(ctx, p);
    if let Some(motion) = pose::fixed_motion(ctx, &p.id, m) {
        (at.position, at.orientation) = motion.pose(at.position, at.orientation);
    }
    let size = ctx.vec3_written::<Length>(p, "size", "Part envelope", m);
    let size = finite(p, "size", size, m);
    if size.is_none() && !written(p, "size") {
        m.push(Target::attr(&p.id, "size"), "Part envelope");
    }
    GeometryPart {
        id: at.id,
        label: p.label.clone(),
        kind: p.kind.clone(),
        count: p.count_or_one(),
        shape: size.and(shape(ctx, p, at.shape, m)),
        size,
        position: [at.position.x, at.position.y, at.position.z],
        orientation: at.orientation.to_wxyz(),
        mount: p.mount.as_ref().map(|t| GeometryMount {
            on: t.on.clone(),
            point: t.point.clone(),
        }),
        mass: mass(ctx, p, m),
        material: symbol(ctx, p, "material", "Material name", m),
        thickness: scalar::<Length>(ctx, p, "thickness", "Thickness", m),
        specific_heat: scalar::<SpecificHeatCapacity>(ctx, p, "specific_heat", "Specific heat", m),
        temp_op: temperatures(ctx, p, "temp_op", m),
        temp_survival: temperatures(ctx, p, "temp_survival", m),
        dissipation: dissipation(ctx, p, m),
        optics: optics(ctx, p, m),
    }
}

/// 書かれた値のうち有限の数だけを通す。JSON は `nan`・`inf` を `null` にするので、有限でなければ `None` にして記録する。
fn finite<T: Numbers>(
    p: &ResolvedPart,
    attr: &str,
    value: Option<T>,
    m: &mut MissingInputs,
) -> Option<T> {
    let value = value?;
    if value.all_finite() {
        return Some(value);
    }
    m.push(Target::attr(&p.id, attr), NOT_FINITE);
    None
}

/// 有限でない数を書いたときの理由。
const NOT_FINITE: &str = "Every number must be finite";

/// 書き出す数の組。
trait Numbers {
    fn all_finite(&self) -> bool;
}

impl Numbers for f64 {
    fn all_finite(&self) -> bool {
        self.is_finite()
    }
}

impl<const N: usize> Numbers for [f64; N] {
    fn all_finite(&self) -> bool {
        self.iter().all(|v| v.is_finite())
    }
}

/// スカラーの属性（SI）。書かれているのに読めないか、有限でなければ記録する。
fn scalar<D: Dimension>(
    ctx: &Context<'_>,
    p: &ResolvedPart,
    attr: &str,
    reason: &str,
    m: &mut MissingInputs,
) -> Option<f64> {
    let value = ctx.scalar_written::<D>(p, attr, reason, m);
    finite(p, attr, value, m)
}

/// 質量。種別が質量の属性を持たない部品も、質量が無いことを記録する。
fn mass(ctx: &Context<'_>, p: &ResolvedPart, m: &mut MissingInputs) -> Option<f64> {
    let mass = mass_or_missing(ctx, p, m);
    if mass.is_none() && !p.attr.contains_key("mass") {
        m.push(Target::attr(&p.id, "mass"), "Part mass");
    }
    finite(p, "mass", mass, m)
}

/// 許容温度の下限と上限 [K]。
fn temperatures(
    ctx: &Context<'_>,
    p: &ResolvedPart,
    attr: &str,
    m: &mut MissingInputs,
) -> Option<[f64; 2]> {
    let range = ctx
        .range_written::<Temperature>(p, attr, "Allowed temperature range", m)
        .map(|(low, high)| [low.value(), high.value()]);
    finite(p, attr, range, m)
}

/// 列挙の属性。書かれているのに読めなければ記録する。
fn symbol(
    ctx: &Context<'_>,
    p: &ResolvedPart,
    attr: &str,
    reason: &str,
    m: &mut MissingInputs,
) -> Option<String> {
    let value = ctx.symbol(p, attr).map(str::to_owned);
    if value.is_none() && has_value(p, attr) {
        m.push(Target::attr(&p.id, attr), reason);
    }
    value
}

/// 形。`body_boxes::shape_of` は知らない値を箱と読むので、書き出しでは箱と言い切らずに記録する。
fn shape(
    ctx: &Context<'_>,
    p: &ResolvedPart,
    read: BodyShape,
    m: &mut MissingInputs,
) -> Option<BodyShape> {
    let known = |attr: &str, symbols: &[&str]| {
        !has_value(p, attr) || ctx.symbol(p, attr).is_some_and(|s| symbols.contains(&s))
    };
    let mut ok = true;
    if !known("shape", &["box", "cylinder", "sphere"]) {
        m.push(Target::attr(&p.id, "shape"), "Shape inside the envelope");
        ok = false;
    }
    let cylinder = ctx.symbol(p, "shape") == Some("cylinder");
    if cylinder && !known("shape_axis", &["x", "y", "z"]) {
        m.push(Target::attr(&p.id, "shape_axis"), "Cylinder axis");
        ok = false;
    }
    ok.then_some(read)
}

fn optics(ctx: &Context<'_>, p: &ResolvedPart, m: &mut MissingInputs) -> GeometryOptics {
    let why = "Outer-surface absorptivity and emissivity";
    let mut read = |attr: &str| scalar::<Dimensionless>(ctx, p, attr, why, m);
    let (absorptivity, emissivity) = (read("absorptivity"), read("emissivity"));
    let settings = ctx.thermal_settings();
    let mut coatings = settings
        .and_then(|s| thermal::coatings(s, &p.id, m))
        .unwrap_or_default();
    coatings.retain(|c| {
        let ok = [c.absorptivity, c.emissivity].all_finite();
        if !ok {
            m.push(thermal::thermal(&["coating", &c.id]), NOT_FINITE);
        }
        let share = c.area_fraction.value().is_finite();
        if !share {
            m.push(thermal::thermal(&["surface", &p.id, &c.id]), NOT_FINITE);
        }
        ok && share
    });
    GeometryOptics {
        absorptivity,
        emissivity,
        coatings,
    }
}

/// 1 台あたりの発熱（消費電力を持つ部品だけ）。電力（どれかの状態だけでも）・熱になる割合・RF 出力が読めないか、どれかの状態の発熱を計算できなければ、
/// 電力の全部や `default` を発熱と読ませないように、全体を `None` にする。
fn dissipation(
    ctx: &Context<'_>,
    p: &ResolvedPart,
    m: &mut MissingInputs,
) -> Option<GeometryDissipation> {
    // 熱解析と同じく、サーモスタット付きのヒータは電力が書かれていなくても不足を記録する
    if has_value(p, "setpoint") {
        return thermostat(ctx, p, m);
    }
    if !has_value(p, "power") {
        return None;
    }
    let mut found = MissingInputs::new();
    let source = thermal::source_of(ctx, p, &p.id, &mut found);
    let unreadable = ["power", "heat_fraction", "rf_output"]
        .iter()
        .any(|attr| found.contains(&Target::attr(&p.id, *attr)));
    m.extend(found);
    let source = source.filter(|_| !unreadable)?;
    let mut heat = |power, rf_output| per_unit(p, power, rf_output, source.heat_fraction, m);
    let default = match source.power.default {
        Some(power) => Some(heat(power, source.rf_output.default)?),
        None => None,
    };
    let states: BTreeSet<&String> = source
        .power
        .by_state
        .keys()
        .chain(source.rf_output.by_state.keys())
        .collect();
    let mut by_state = BTreeMap::new();
    for state in states {
        if let Some(power) = source.power.get(state) {
            by_state.insert(state.clone(), heat(power, source.rf_output.get(state))?);
        }
    }
    Some(GeometryDissipation { default, by_state })
}

/// サーモスタット付きのヒータの発熱: 熱解析と同じく、オンの電力がそのまま熱になる（平均ではない）。設定温度が読めなければ、
/// どちらの規則の発熱か分からないので `None`。
fn thermostat(
    ctx: &Context<'_>,
    p: &ResolvedPart,
    m: &mut MissingInputs,
) -> Option<GeometryDissipation> {
    let why = "Heater set point (a range of temperatures)";
    ctx.range_written::<Temperature>(p, "setpoint", why, m)?;
    let on = per_unit(p, thermal::on_power(ctx, p, m)?, None, None, m)?;
    Some(GeometryDissipation {
        default: None,
        by_state: BTreeMap::from([(STATE_MAIN.to_owned(), on)]),
    })
}

/// 電力 1 つの、1 台あたりの発熱 [W]（式と検査は `ThermalLoad::dissipation`）。計算できなければ記録する。
fn per_unit(
    p: &ResolvedPart,
    power: Qty<Power>,
    rf_output: Option<Qty<Power>>,
    heat_fraction: Option<Fraction>,
    m: &mut MissingInputs,
) -> Option<f64> {
    let load = ThermalLoad {
        node: p.id.clone(),
        count: 1,
        power,
        rf_output,
        heat_fraction,
    };
    load.dissipation()
        .map_err(|e| m.push(Target::attr(&p.id, "power"), e.to_string()))
        .ok()
        .map(Qty::value)
}
