//! 設定（`conditions/`・`analysis/`・`budget/`）→ キーと値の一覧（`analysis.power.dod_max = 0.3`）。
//! 葉の列挙は `Design::setting_entries`、ファイルの位置は `fune_store::layout::locate_setting`。ここは表示用の型にするのと、
//! 設定を見せる系の対応（[`system_of`]）だけ。

use crate::dto::{QuantityView, SettingView, ValueData};
use crate::query::values::{authored_quantity, display_of};
use crate::units::number_text;
use fune_model::design::{AnalysisSystem, BudgetKind, Design, SettingEntry};
use fune_model::path::{SettingPath, SettingScope};
use fune_model::value::SettingValue;
use fune_model::value::units::to_si;
use sat_analysis::spec::System;

/// 設定の一覧（種類 → キーの順）。書かれていない任意の値は `unset` で出す（GUI が埋められるように）。
pub(crate) fn settings(design: &Design) -> Vec<SettingView> {
    design
        .setting_entries()
        .iter()
        .map(|e| setting_view(design, e))
        .collect()
}

/// 設定の葉 1 つを表示用に。
pub(crate) fn setting_view(design: &Design, e: &SettingEntry) -> SettingView {
    let value = e.value.as_ref().map_or(ValueData::Unset, value_data);
    let (group, keys, _) = split_setting(&e.path);
    let band = match (e.path.scope, e.path.segments.as_slice(), &value) {
        (SettingScope::Analysis, [system, link, _, field], ValueData::Text { value })
            if system == AnalysisSystem::Comm.as_str() && link == "link" && field == "band" =>
        {
            Some(value.as_str())
        }
        _ => None,
    };
    let display = band.map_or_else(
        || display_of(&value),
        |id| Some(fune_model::display_name::band_name(design, id)),
    );
    SettingView {
        scope: e.path.scope,
        system: setting_system(&e.path),
        group: group.to_string(),
        field: keys.join("."),
        key: e.path.to_string(),
        display,
        value,
        file: fune_store::layout::locate_setting(design, &e.path).map(|l| l.file),
        choices: choices_of(design, &e.path),
    }
}

/// 選んで入れる欄（設計の軌道の `source`・`maneuver`、打ち上げ条件の `configuration`）の選択肢。
fn choices_of(design: &Design, path: &SettingPath) -> Vec<fune_projection::Choice> {
    match (path.scope, path.segments.as_slice()) {
        (SettingScope::Conditions, [orbit, key]) if orbit == "orbit" => {
            super::orbit_choices::orbit_choices(design, key)
        }
        (SettingScope::Conditions, [launch, key])
            if launch == "launch" && key == "configuration" =>
        {
            super::orbit_choices::configuration_choices(design)
        }
        _ => Vec::new(),
    }
}

/// 設定のパス → 設定ファイルごとのまとまり（`conditions.orbit` など）・ファイルの中のキー・ファイル（相対パス）。
/// ファイルに対応しないパスは、まとまりがパス全体でキーが空、ファイルが None。
pub(crate) fn split_setting(path: &SettingPath) -> (SettingPath, Vec<String>, Option<String>) {
    let (file, keys) = match fune_store::layout::setting_location(path) {
        Ok((file, keys)) => (Some(file), keys),
        Err(_) => (None, Vec::new()),
    };
    let group = SettingPath {
        scope: path.scope,
        segments: path.segments[..path.segments.len().saturating_sub(keys.len())].to_vec(),
    };
    (group, keys, file)
}

/// 設定を見せる系。**設定と系の対応はここだけ**（Web の系のページはこの欄で選ぶ）。
/// `analysis/<系>.toml` はその系、配分（`budget/allocation.toml`）は質量 → 構造・電力 → 電源・データ量 → C&DH。
/// 共通解析設定（`analysis.common`）・ミッション（軌道・打ち上げ・地上局）とマージン方針（`budget.policy`）はどの系にも属さない。
pub(crate) fn setting_system(path: &SettingPath) -> Option<System> {
    let first = path.segments.first()?.as_str();
    match path.scope {
        // 解析の設定のファイル名は系の綴り（`AnalysisSystem`）そのもの
        SettingScope::Analysis => first
            .parse::<AnalysisSystem>()
            .ok()
            .map(fune_projection::system::to_analysis),
        SettingScope::Budget => Some(budget_system(first.parse::<BudgetKind>().ok()?)),
        SettingScope::Conditions => None,
    }
}

/// バジェットの種類を見せる系（質量 → 構造・電力 → 電源・データ量 → C&DH）。**バジェットと系の対応はここだけ**
/// （配分の設定の `SettingView.system` と、バジェットの `BudgetView.system`）。
pub(crate) fn budget_system(kind: BudgetKind) -> System {
    match kind {
        BudgetKind::Mass => System::Structure,
        BudgetKind::Power => System::Power,
        BudgetKind::Data => System::Cdh,
    }
}

/// 無次元の数値（線形の比）。熱の表面の表も使う。
pub(crate) fn number(x: f64) -> QuantityView {
    QuantityView {
        value: x,
        unit: String::new(),
        si: x,
        dimension: "Dimensionless".to_owned(),
        display: number_text(x),
    }
}

pub(crate) fn value_data(v: &SettingValue) -> ValueData {
    let scalar = |nominal| ValueData::Scalar {
        nominal,
        min: None,
        max: None,
    };
    match v {
        SettingValue::Number(x) => scalar(number(*x)),
        SettingValue::Integer(i) => scalar(number(*i as f64)),
        SettingValue::Quantity(q) => scalar(authored_quantity(q, None)),
        SettingValue::Bool(b) => ValueData::Bool { value: *b },
        SettingValue::Text(s) => ValueData::Text { value: s.clone() },
        SettingValue::Quaternion(q) => ValueData::Quat {
            w: q.w,
            x: q.x,
            y: q.y,
            z: q.z,
        },
        SettingValue::List(items) => ValueData::Text {
            value: items.join(", "),
        },
        SettingValue::Curve(c) => {
            let si =
                |xs: &[f64], unit: &str| xs.iter().map(|x| to_si(*x, unit).unwrap_or(*x)).collect();
            ValueData::Curve {
                at: c.at.clone(),
                at_unit: c.at_unit.clone(),
                values: c.values.clone(),
                unit: c.unit.clone(),
                si_at: si(&c.at, &c.at_unit),
                si_values: si(&c.values, &c.unit),
            }
        }
        SettingValue::Vector(vec) => {
            let unit = vec.unit.clone().unwrap_or_default();
            let si = |x: f64| to_si(x, &unit).unwrap_or(x);
            ValueData::Vector {
                x: vec.x,
                y: vec.y,
                z: vec.z,
                si: [si(vec.x), si(vec.y), si(vec.z)],
                unit,
                frame: vec.frame.clone(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 区切りが空の設定パスでも panic せず、ファイルに対応しないパスとして返す。
    #[test]
    fn empty_setting_path_has_no_file() {
        for scope in [
            SettingScope::Conditions,
            SettingScope::Analysis,
            SettingScope::Budget,
        ] {
            let path = SettingPath {
                scope,
                segments: Vec::new(),
            };
            let (group, keys, file) = split_setting(&path);
            assert_eq!(group, path);
            assert!(keys.is_empty() && file.is_none(), "{scope:?}");
            assert!(setting_system(&path).is_none());
        }
    }
}

#[cfg(test)]
mod launch_configuration_tests {
    use super::*;

    /// 打ち上げ条件の形態は、何も書かれていない設計でも欄が出る（未設定。選択肢は設計の形態）ので、GUI で選んで入れられる。
    #[test]
    fn launch_configuration_is_listed_even_when_unset() {
        let views = settings(&Design::default());
        let s = views
            .iter()
            .find(|s| s.key == "conditions.launch.configuration")
            .expect("listed");
        assert!(matches!(s.value, ValueData::Unset));
        assert!(s.choices.is_empty());
    }
}
