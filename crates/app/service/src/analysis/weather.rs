//! 高度低下の解析（`orbit.decay`）の入力に、宇宙天気の表から日付で引いた列を足し、使った表の版を返す。
//!
//! 表の読み込みは `data::space_weather::loaded`、日付からの引き方は `sat_astro::atmosphere::space_weather::space_weather_at`、
//! 引く日付の間隔は解析（`sat_analysis::orbit::decay::dated_schedule`）が決める。表が無い・読めないときは列を足さず
//! （解析はプリセットの条件だけを返す）、版も残さない。表の外の日付は既定のプリセット（中程度）になり、
//! どこからプリセットになったかは解析の出力（`weather_sources`）が返す。

use crate::data::space_weather::loaded;
use crate::dto::SpaceWeatherVersion;
use sat_analysis::orbit::decay::{OrbitDecayInput, dated_schedule};
use sat_astro::atmosphere::space_weather::{SolarActivity, space_weather_at};
use serde_json::Value;
use std::any::Any;

/// `orbit.decay` の入力に日付で引いた列を足し、表の版を返す（ほかの解析の入力はそのまま）。
pub(super) fn attach<I: 'static>(input: &mut I) -> Option<SpaceWeatherVersion> {
    attach_decay((input as &mut dyn Any).downcast_mut::<OrbitDecayInput>()?)
}

/// 上書きを当てた後の入力の版の [`attach`]。足した列は、結果に載せる入力の JSON（`json`）にも書く。
/// 上書きが列を指定・削除した場合や、入力全体を置き換えた場合はそのまま。
pub(super) fn attach_patched<I: 'static>(
    input: &mut I,
    json: &mut Value,
    patch: &Value,
) -> Option<SpaceWeatherVersion> {
    if !patch.is_object() || patch.get("dated_weather").is_some() {
        return None;
    }
    let input = (input as &mut dyn Any).downcast_mut::<OrbitDecayInput>()?;
    let fields = json.as_object_mut()?;
    let version = attach_decay(input)?;
    let schedule = serde_json::to_value(&input.dated_weather).ok()?;
    fields.insert("dated_weather".to_owned(), schedule);
    Some(version)
}

fn attach_decay(input: &mut OrbitDecayInput) -> Option<SpaceWeatherVersion> {
    let table = loaded().ok()??;
    // `run` が断る入力には、長い期間の列を作らない（断られる前の無駄な計算とメモリを避ける）。
    input.check().ok()?;
    let fallback = SolarActivity::default();
    let span = input.span_s().max(input.station_keeping_span_s());
    let schedule = dated_schedule(input.orbit.epoch, span, fallback, |epoch| {
        space_weather_at(Some(&table.table), epoch, fallback)
    })
    .ok()?;
    input.dated_weather = Some(schedule);
    Some(table.version.clone())
}
