//! 高度低下の解析（`orbit.decay`）の入力に、宇宙天気の表から日付で引いた列を足し、使った表の版を返す。
//!
//! 表の読み込みは `data::space_weather::loaded`、日付からの引き方は `sat_astro::atmosphere::space_weather::space_weather_at`、
//! 引く日付の間隔は解析（`sat_analysis::orbit::decay::dated_schedule`）が決める。表が無い・読めないときは列を足さず
//! （解析はプリセットの条件だけを返す）、版も残さない。表の外の日付は既定のプリセット（中程度）になり、
//! どこからプリセットになったかは解析の出力（`weather_sources`）が返す。

use crate::data::space_weather::loaded;
use crate::dto::SpaceWeatherVersion;
use sat_analysis::orbit::OrbitDecay;
use sat_analysis::orbit::decay::{OrbitDecayInput, dated_schedule};
use sat_analysis::spec::Analysis;
use sat_astro::atmosphere::space_weather::{SolarActivity, space_weather_at};
use serde_json::Value;

/// 上書き適用後の `orbit.decay` の入力に日付で引いた列を足し、表の版を返す。
/// 上書きが列を指定・削除した場合や、入力全体を置き換えた場合はそのまま返す。
pub(super) fn attach(
    id: &str,
    mut input: Value,
    patch: Option<&Value>,
) -> (Value, Option<SpaceWeatherVersion>) {
    if id != OrbitDecay::ID
        || patch.is_some_and(|p| !p.is_object() || p.get("dated_weather").is_some())
    {
        return (input, None);
    }
    let Ok(Some(table)) = loaded() else {
        return (input, None);
    };
    let Ok(typed) = serde_json::from_value::<OrbitDecayInput>(input.clone()) else {
        return (input, None);
    };
    // `run` が断る入力には、長い期間の列を作らない（断られる前の無駄な計算とメモリを避ける）。
    if typed.check().is_err() {
        return (input, None);
    }
    let Some(fields) = input.as_object_mut() else {
        return (input, None);
    };
    let fallback = SolarActivity::default();
    let span = typed.span_s().max(typed.station_keeping_span_s());
    let Ok(schedule) = dated_schedule(typed.orbit.epoch, span, fallback, |epoch| {
        space_weather_at(Some(&table.table), epoch, fallback)
    }) else {
        return (input, None);
    };
    let Ok(schedule) = serde_json::to_value(schedule) else {
        return (input, None);
    };
    fields.insert("dated_weather".to_owned(), schedule);
    (input, Some(table.version.clone()))
}
