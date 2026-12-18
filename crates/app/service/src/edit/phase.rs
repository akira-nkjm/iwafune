//! `fune phase add|set|set-field|unset-field` と `fune case set-phase|unset-phase` に打った引数 → `CreatePhase`・`SetPhase`・
//! `SetPhaseField`・`CopyPhaseOrbit`・`UnsetPhaseOrbit`・`UnsetPhaseLaw`・`SetCasePhase`（`POST /ops/from_command` の `phase_add`・`phase_set`・
//! `phase_field`・`phase_copy_orbit`・`phase_unset_orbit`・`phase_unset_law`・`case_phase`）。
//! **フェーズの旗と、軌道・姿勢則の欄の値の読み方はここだけ**（逆の向き = 編集の欄の初期値は `query::phases::phase_text`）。

use super::text::{given, invalid, list_from_text, quantity_from_text};
use crate::dto::PhaseText;
use crate::error::Result;
use fune_model::design::{AttitudeLawSetting, OrbitSettings, Phase};
use fune_model::value::{SettingValue, setting_from_text, setting_to_json};
use fune_ops::Op;
use std::collections::BTreeMap;

/// 打った引数 → `CreatePhase`（`create`）か `SetPhase`。軌道と姿勢則は `--field`・`--orbit` を書いたときだけ載せる
/// （`SetPhase` は載せなかった上書きを今のまま残し、載せたものは丸ごと置き換える）。
pub fn phase_op(t: &PhaseText, create: bool) -> Result<Op> {
    let phase = phase_of(t)?;
    Ok(if create {
        Op::CreatePhase { phase }
    } else {
        Op::SetPhase { phase }
    })
}

fn phase_of(t: &PhaseText) -> Result<Phase> {
    let (orbit, law) = overrides(t)?;
    Ok(Phase {
        id: t.id.trim().into(),
        label: given(&t.label).map(str::to_owned),
        order: given(&t.order)
            .map(|s| {
                s.trim()
                    .parse::<i64>()
                    .map_err(|_| invalid(format!("Order must be an integer: {s}")))
            })
            .transpose()?
            .unwrap_or(0),
        start: given(&t.start).map(str::to_owned),
        end: given(&t.end).map(str::to_owned),
        duration: given(&t.duration).map(quantity_from_text).transpose()?,
        modes: given(&t.modes)
            .map(list_from_text)
            .unwrap_or_default()
            .into_iter()
            .map(Into::into)
            .collect(),
        configuration: given(&t.configuration).map(Into::into),
        orbit,
        law,
    })
}

/// `--field PATH=VALUE` の列と `--orbit` → 軌道の上書き（`orbit.*` の欄か `--orbit` があるとき）と姿勢則の上書き（`law.*` の欄があるとき）。
/// 欄の値は `fune phase set-field` と同じ読み方（`field_value`）。欄を JSON の表に組んで、型付きの構造体として読み直す。
fn overrides(
    t: &PhaseText,
) -> Result<(Option<OrbitSettings>, BTreeMap<String, AttitudeLawSetting>)> {
    let mut orbit = serde_json::Map::new();
    let mut law = serde_json::Map::new();
    let mut orbit_given = t.orbit == Some(true);
    for entry in t.fields.iter().flatten() {
        let (path, text) = entry.split_once('=').ok_or_else(|| {
            invalid(format!(
                "Phase field `{entry}` must be PATH=VALUE (for example orbit.altitude=\"550 km\")"
            ))
        })?;
        let path = path.trim();
        let keys: Vec<&str> = path.split('.').collect();
        let (table, rest) = match keys.as_slice() {
            ["orbit", rest @ ..] if !rest.is_empty() => {
                orbit_given = true;
                (&mut orbit, rest)
            }
            ["law", mode, rest @ ..] if !rest.is_empty() && !mode.is_empty() => {
                (&mut law, &keys[1..])
            }
            _ => {
                return Err(invalid(format!(
                    "`{path}` is not a phase field path (orbit.<key> or law.<mode>.<key>)"
                )));
            }
        };
        if rest.iter().any(|k| k.is_empty()) {
            return Err(invalid(format!("`{path}` is not a phase field path")));
        }
        if keys.len() > MAX_FIELD_DEPTH {
            return Err(invalid(format!(
                "Phase field path `{}…` is deeper than {MAX_FIELD_DEPTH} keys",
                keys[..MAX_FIELD_DEPTH].join(".")
            )));
        }
        let value = field_value(path, text)?;
        insert_leaf(table, rest, setting_to_json(&value))
            .map_err(|clash| invalid(format!("Phase field `{path}` clashes with `{clash}`")))?;
    }
    let orbit = orbit_given
        .then(|| serde_json::from_value(orbit.into()))
        .transpose()
        .map_err(|e| invalid(format!("Invalid orbit override: {e}")))?;
    let law = serde_json::from_value(law.into())
        .map_err(|e| invalid(format!("Invalid attitude law override: {e}")))?;
    Ok((orbit, law))
}

/// 欄のパスのキーの数の上限（`law.<モード>.<キー>` の 3 より十分大きい。長いパスで表を深く作らせない）。
const MAX_FIELD_DEPTH: usize = 8;

/// 欄の JSON の表に、キーの列で葉を入れる（途中の表は作る）。途中に表でない値があるか、葉が既にある表を置き換えるときは、
/// 衝突したパス（先頭からのキー）を返す（後から書いた欄が黙って捨てられたり、表を消したりしないように）。
fn insert_leaf(
    table: &mut serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
    leaf: serde_json::Value,
) -> std::result::Result<(), String> {
    let Some((last, parents)) = keys.split_last() else {
        return Ok(());
    };
    let mut current = table;
    for (i, key) in parents.iter().enumerate() {
        let child = current
            .entry((*key).to_owned())
            .or_insert_with(|| serde_json::Value::Object(Default::default()));
        current = match child {
            serde_json::Value::Object(child) => child,
            _ => return Err(keys[..=i].join(".")),
        };
    }
    if matches!(current.get(*last), Some(serde_json::Value::Object(_))) {
        return Err(keys.join("."));
    }
    current.insert((*last).to_owned(), leaf);
    Ok(())
}

/// 欄の値の読み方（`set-field` と `--field` で同じ）。型は欄の見本（`field_shape`）か、文字列からの推し量り（`setting_from_text`）で決める。
fn field_value(path: &str, text: &str) -> Result<SettingValue> {
    let like = field_shape(path);
    let value = setting_from_text(text, like.as_ref()).map_err(invalid)?;
    // 非有限の数は JSON で null になり、欄が黙って消えるので拒む（量は `quantity_from_text` が拒む）
    if let SettingValue::Number(x) = value
        && !x.is_finite()
    {
        return Err(invalid(format!(
            "`{path}` must be a finite number, not `{text}`"
        )));
    }
    Ok(value)
}

/// `fune phase set-field <ID> <パス> <値>`（`value` が None なら `unset-field`）→ `SetPhaseField`。
/// 値の型は欄の見本（`OrbitSettings::field_shape`・`AttitudeLawSetting::field_shape`）か、文字列からの推し量り
/// （`setting_from_text`。整数 → 小数 → 真偽 → 量 → 文字列）で決める。
pub fn phase_field_op(phase: &str, path: &str, value: Option<&str>) -> Result<Op> {
    let value = value.map(|text| field_value(path, text)).transpose()?;
    Ok(Op::SetPhaseField {
        phase: phase.trim().to_owned(),
        path: path.trim().to_owned(),
        value,
    })
}

/// `fune phase copy-orbit <ID>` → `CopyPhaseOrbit`（設計の軌道を写すのは Op の適用で行う）。
pub fn copy_orbit_op(phase: &str) -> Op {
    Op::CopyPhaseOrbit {
        phase: phase.trim().to_owned(),
    }
}

/// `fune phase unset-orbit <ID>` → `UnsetPhaseOrbit`。
pub fn unset_orbit_op(phase: &str) -> Op {
    Op::UnsetPhaseOrbit {
        phase: phase.trim().to_owned(),
    }
}

/// `fune phase unset-law <ID> [<モード>]` → `UnsetPhaseLaw`（モードが無ければ全モード分）。
pub fn unset_law_op(phase: &str, mode: Option<&str>) -> Op {
    Op::UnsetPhaseLaw {
        phase: phase.trim().to_owned(),
        mode: mode.map(|m| m.trim().to_owned()),
    }
}

/// パス（`orbit.<キー>`・`law.<モード>.<キー>`）の欄の値の形の見本。
fn field_shape(path: &str) -> Option<SettingValue> {
    let keys: Vec<&str> = path.trim().split('.').collect();
    match keys.as_slice() {
        ["orbit", key] => OrbitSettings::field_shape(key),
        ["law", _mode, key] => AttitudeLawSetting::field_shape(key),
        _ => None,
    }
}

/// `fune case set-phase <ケース> <フェーズ>`（`phase` が None なら `unset-phase`）→ `SetCasePhase`。
pub fn case_phase_op(case: &str, phase: Option<&str>) -> Op {
    Op::SetCasePhase {
        case: case.trim().to_owned(),
        phase: phase.map(|p| p.trim().to_owned()).filter(|p| !p.is_empty()),
    }
}

/// `fune case set-epoch <ケース> <時刻>`（`epoch` が None か空なら `unset-epoch`）→ `SetCaseEpoch`。
/// 時刻は解析と同じ読み方（`Epoch::parse`）で調べ、読めなければ拒む。書くのは打った文字列そのまま（前後の空白は除く）。
/// 1 回限りの期間の外かどうかは軌道を見ないと分からないので、ここでは調べない（解析の不足入力 `cases.<ID>.epoch` が言う）。
pub fn case_epoch_op(case: &str, epoch: Option<&str>) -> Result<Op> {
    let epoch = epoch.map(str::trim).filter(|e| !e.is_empty());
    if let Some(text) = epoch {
        sat_astro::time::Epoch::parse(text)
            .map_err(|e| invalid(format!("Cannot read the case epoch `{text}` ({e})")))?;
    }
    Ok(Op::SetCaseEpoch {
        case: case.trim().to_owned(),
        epoch: epoch.map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::phases::phase_text;
    use fune_model::value::Quantity;

    fn text() -> PhaseText {
        PhaseText {
            id: "LEOP".into(),
            label: Some("Commissioning".into()),
            order: Some("1".into()),
            start: Some("Separation".into()),
            end: Some(String::new()),
            duration: Some(" 30 d".into()),
            modes: Some("SAFE, NOMINAL".into()),
            configuration: Some("STOWED".into()),
            ..Default::default()
        }
    }

    #[test]
    fn typed_text_becomes_a_phase_and_back() {
        let Op::SetPhase { phase } = phase_op(&text(), false).unwrap() else {
            panic!("not SetPhase");
        };
        assert_eq!(phase.order, 1);
        assert_eq!(phase.duration, Some(Quantity::new(30.0, "d")));
        assert_eq!(phase.modes.len(), 2);
        // 空の文字列は書かない
        assert_eq!(phase.end, None);
        let back = phase_op(&phase_text(&phase), true).unwrap();
        assert_eq!(back, Op::CreatePhase { phase });
    }

    #[test]
    fn fields_become_typed_overrides_and_bad_ones_are_rejected() {
        let mut t = text();
        t.fields = Some(vec![
            "orbit.altitude=550 km".into(),
            "law.SAFE.law=sun_pointing".into(),
            "law.SAFE.axis=0 0 1".into(),
        ]);
        let Op::SetPhase { phase } = phase_op(&t, false).unwrap() else {
            panic!("not SetPhase");
        };
        let orbit = phase.orbit.unwrap();
        assert_eq!(orbit.altitude, Some(Quantity::new(550.0, "km")));
        assert!(phase.law["SAFE"].axis.is_some());
        // `--orbit` だけなら空の上書き。何も書かなければ今のまま残す（None・空）
        let mut t = text();
        t.orbit = Some(true);
        let Op::SetPhase { phase } = phase_op(&t, false).unwrap() else {
            panic!("not SetPhase");
        };
        assert_eq!(phase.orbit, Some(OrbitSettings::default()));
        let Op::SetPhase { phase } = phase_op(&text(), false).unwrap() else {
            panic!("not SetPhase");
        };
        assert!(phase.orbit.is_none() && phase.law.is_empty());
        for bad in [
            "orbit.altitude",
            "label=x",
            "orbit.nope=1",
            "law.SAFE.axis=0 0 1",
            "law.SAFE=x",
        ] {
            let mut t = text();
            t.fields = Some(vec![bad.into()]);
            assert!(phase_op(&t, false).is_err(), "{bad}");
        }
    }

    /// 非有限の数・表でない途中の値・深すぎるパスは、黙って捨てずに拒む（#738 の査読）。
    #[test]
    fn non_finite_values_clashing_paths_and_deep_paths_are_rejected() {
        let rejected = |fields: &[&str]| {
            let mut t = text();
            t.fields = Some(fields.iter().map(|f| (*f).to_owned()).collect());
            phase_op(&t, false).is_err()
        };
        assert!(rejected(&["orbit.eccentricity=NaN"]));
        assert!(rejected(&["orbit.eccentricity=inf"]));
        assert!(rejected(&["orbit.label=ok", "orbit.label.nope=1"]));
        assert!(rejected(&[
            "law.SAFE.law=sun_pointing",
            "law.SAFE.law.nope=1"
        ]));
        assert!(rejected(&["orbit.a.b=1", "orbit.a=2"]));
        let deep = format!("orbit.{}=1", vec!["k"; 10_000].join("."));
        assert!(rejected(&[deep.as_str()]));
        // `set-field` も同じ読み方なので、非有限の数を拒む
        assert!(phase_field_op("P", "orbit.eccentricity", Some("NaN")).is_err());
    }

    #[test]
    fn bad_text_is_rejected() {
        let mut t = text();
        t.order = Some("first".into());
        assert!(phase_op(&t, false).is_err());
        let mut t = text();
        t.duration = Some("thirty days".into());
        assert!(phase_op(&t, false).is_err());
    }

    #[test]
    fn field_values_follow_the_shape_of_the_field() {
        let value = |path: &str, text: &str| match phase_field_op("P", path, Some(text)).unwrap() {
            Op::SetPhaseField { value, .. } => value.unwrap(),
            op => panic!("{op:?}"),
        };
        assert_eq!(
            value("orbit.altitude", "550 km"),
            SettingValue::Quantity(Quantity::new(550.0, "km"))
        );
        // 数値に見える文字列でも、文字列の欄は文字列
        assert_eq!(value("orbit.label", "1"), SettingValue::Text("1".into()));
        assert!(matches!(
            value("law.NOMINAL.axis", "0 0 1"),
            SettingValue::Vector(_)
        ));
        assert!(phase_field_op("P", "orbit.altitude", Some("")).is_ok());
    }

    #[test]
    fn a_case_epoch_is_read_like_the_analysis_reads_it() {
        let Op::SetCaseEpoch { case, epoch } =
            case_epoch_op(" hot ", Some(" 2031-05-02T00:00:00Z ")).unwrap()
        else {
            panic!("not SetCaseEpoch");
        };
        assert_eq!(
            (case.as_str(), epoch.as_deref()),
            ("hot", Some("2031-05-02T00:00:00Z"))
        );
        // 空は外す。読めない時刻は拒む
        assert!(matches!(
            case_epoch_op("hot", Some("  ")).unwrap(),
            Op::SetCaseEpoch { epoch: None, .. }
        ));
        assert!(case_epoch_op("hot", Some("next tuesday")).is_err());
    }
}
