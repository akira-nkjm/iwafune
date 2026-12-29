//! 解析の実行の中身: ID で解析の型を選び（`fune_projection::with_analysis`）、入力の組み立てと計算を**型のまま**行う。
//! JSON は型付きの入力・出力から 1 回だけ書き出し、型に戻さない（ここで JSON から型を読むのは、依頼が JSON で与えた・上書きした入力だけ）。

use super::{TypedRun, channels, dims, labels, patch, weather};
use crate::dto::{
    AnalysisInputSource, AnalysisLabel, AnalysisRunStatus, RunAnalysisRequest, SpaceWeatherVersion,
};
use crate::error::{Result, ServiceError};
use crate::workspace::Snapshot;
use fune_projection::configuration_policy::ConfigurationSource;
use fune_projection::{
    AnalysisVisitor, Context, MissingInput, ProjectionError, Projects, PropagationLog,
    PropagationReport, with_analysis,
};
use sat_analysis::spec::AnalysisError;
use sat_astro::ephem::CentralBody;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::any::Any;
use std::collections::BTreeMap;
use std::rc::Rc;

/// 実行の結果を組み立てる途中の値。
#[derive(Clone)]
pub(super) struct Outcome {
    pub(super) status: AnalysisRunStatus,
    pub(super) dims: BTreeMap<String, String>,
    pub(super) labels: BTreeMap<String, AnalysisLabel>,
    pub(super) table_columns: BTreeMap<String, Vec<String>>,
    /// 型のままの入力と出力（中身は `TypedRun<A>`。`A` は解析の ID で決まる。入力を組み立てられなかったときは None）
    pub(super) typed: Option<Rc<dyn Any>>,
    /// 入力の JSON（型付きの入力から書き出したもの。依頼が JSON で与えた・上書きした入力は、その JSON のまま）
    pub(super) input: Option<Value>,
    /// 出力の JSON（型付きの出力から書き出し、時系列の表示名と表示単位を足したもの）
    pub(super) output: Option<Value>,
    pub(super) missing: Vec<MissingInput>,
    pub(super) error: Option<String>,
    /// 解析ケースのモード（KPI の電力のモードの選び方に使う。入力を丸ごと与えたときは None）
    pub(super) case_mode: Option<String>,
    pub(super) configuration: Option<(String, ConfigurationSource)>,
    /// 入力に足した宇宙天気の表の版
    pub(super) space_weather: Option<SpaceWeatherVersion>,
    /// 重い任意の出力（頼まれて、解析が持つときだけ）
    pub(super) detail: Option<Value>,
    /// 軌道の伝播の扱い（[`super::propagation::orbit_propagation_checks`]）
    pub(super) propagation: Option<PropagationReport>,
}

impl Outcome {
    fn failed(error: String) -> Self {
        Self {
            status: AnalysisRunStatus::Failed,
            dims: BTreeMap::new(),
            labels: BTreeMap::new(),
            table_columns: BTreeMap::new(),
            typed: None,
            input: None,
            output: None,
            missing: Vec::new(),
            error: Some(error),
            case_mode: None,
            configuration: None,
            space_weather: None,
            detail: None,
            propagation: None,
        }
    }
}

/// 計算の前に決まっている、結果に添える値。
#[derive(Default)]
struct Attached {
    case_mode: Option<String>,
    configuration: Option<(String, ConfigurationSource)>,
    space_weather: Option<SpaceWeatherVersion>,
    propagation: Option<PropagationReport>,
}

// 解析の実行の中身を計算した回数（このスレッドの。計算が 1 回だけかをテストで数える）。
#[cfg(test)]
thread_local! {
    pub(crate) static INNER_RUNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// 解析 `id` を実行する（`snapshot` は、入力を丸ごと与える依頼では要らない）。
pub(super) fn run_inner(
    id: &str,
    req: &RunAnalysisRequest,
    snapshot: Option<&Snapshot>,
    case: Option<&str>,
) -> Result<Outcome> {
    struct Run<'a> {
        req: &'a RunAnalysisRequest,
        snapshot: Option<&'a Snapshot>,
        case: Option<&'a str>,
    }
    impl AnalysisVisitor for Run<'_> {
        type Out = Result<Outcome>;
        fn visit<A: Projects>(self) -> Self::Out {
            let detail = self.req.detail;
            match &self.req.source {
                AnalysisInputSource::Given { input } => Ok(evaluate::<A>(
                    parse::<A>(input),
                    input.clone(),
                    Attached::default(),
                    detail,
                )),
                source => {
                    let snapshot = self.snapshot.ok_or_else(|| {
                        ServiceError::Internal("No design for the analysis".to_owned())
                    })?;
                    let patch = match source {
                        AnalysisInputSource::Patched { patch } => Some(patch),
                        _ => None,
                    };
                    let explicit = self.req.configuration.as_deref();
                    run_design::<A>(snapshot, self.case, explicit, patch, detail)
                }
            }
        }
    }
    #[cfg(test)]
    INNER_RUNS.with(|c| c.set(c.get() + 1));
    let run = Run {
        req,
        snapshot,
        case,
    };
    with_analysis(id, run).unwrap_or_else(|| Err(ServiceError::not_found("analysis", id)))
}

/// 設計（依頼の `ops` があれば書き込まずに当てたもの）から入力を組み立てて実行する。`patch` は組み立てた入力の JSON への上書き。
fn run_design<A: Projects>(
    snapshot: &Snapshot,
    case: Option<&str>,
    explicit: Option<&str>,
    patch: Option<&Value>,
    detail: bool,
) -> Result<Outcome> {
    let log = PropagationLog::new();
    let ctx = Context::new(&snapshot.design, &snapshot.resolved, case)
        .map(|ctx| ctx.with_propagation(Some(&log)));
    let (input, configuration) = match &ctx {
        Ok(ctx) => A::project(ctx, explicit),
        Err(missing) => (Err(missing.clone().into()), None),
    };
    let configuration = configuration.map(|(id, source)| (id.to_owned(), source));
    let input = match input {
        Ok(input) => input,
        Err(ProjectionError::Missing(m)) => {
            return Ok(Outcome {
                status: AnalysisRunStatus::MissingInputs,
                missing: crate::fixes::complete(snapshot, m.into_vec()),
                error: None,
                configuration,
                ..Outcome::failed(String::new())
            });
        }
        Err(e @ ProjectionError::NotImplemented(_)) => {
            return Ok(Outcome {
                configuration,
                ..Outcome::failed(e.to_string())
            });
        }
        Err(e) => return Err(ServiceError::Analysis(e.to_string())),
    };
    let mut attached = Attached {
        case_mode: ctx
            .ok()
            .and_then(|c| c.case_mode().map(|m| m.id.to_string())),
        configuration,
        space_weather: None,
        propagation: log.report(),
    };
    let (input, json) = match patch {
        None => {
            let mut input = input;
            attached.space_weather = weather::attach(&mut input);
            let json = to_json(&input)?;
            (Ok(input), json)
        }
        Some(patch) => {
            let mut json = patch::merge_patch(to_json(&input)?, patch);
            let mut input = parse::<A>(&json);
            if let Ok(input) = &mut input {
                attached.space_weather = weather::attach_patched(input, &mut json, patch);
            }
            (input, json)
        }
    };
    Ok(evaluate::<A>(input, json, attached, detail))
}

/// 依頼が与えた入力の JSON を型にする。
fn parse<A: Projects>(json: &Value) -> Result<A::Input, AnalysisError> {
    A::Input::deserialize(json).map_err(|e| AnalysisError::Json(e.to_string()))
}

fn to_json<T: Serialize>(value: &T) -> Result<Value> {
    serde_json::to_value(value)
        .map_err(|e| ServiceError::Analysis(ProjectionError::Json(e.to_string()).to_string()))
}

/// 型付きの入力で解析を実行し、出力の JSON と表示情報も作る。`json` は結果に載せる入力。
fn evaluate<A: Projects>(
    input: Result<A::Input, AnalysisError>,
    json: Value,
    attached: Attached,
    detail: bool,
) -> Outcome {
    let (input, done) = match input {
        Ok(input) => {
            let done =
                sat_analysis::catalog::run_typed_detailed::<A>(&input, detail).and_then(|d| {
                    let json = serde_json::to_value(&d.output)
                        .map_err(|e| AnalysisError::Json(e.to_string()))?;
                    Ok((d, json))
                });
            (Some(input), done)
        }
        Err(e) => (None, Err(e)),
    };
    match done {
        Ok((done, mut output)) => {
            channels::fix_channels(&mut output);
            let (dims, labels, table_columns) = output_meta(&done.output, &output);
            Outcome {
                status: AnalysisRunStatus::Ok,
                dims,
                labels,
                table_columns,
                typed: Some(Rc::new(TypedRun::<A> {
                    input,
                    output: Some(done.output),
                })),
                input: Some(json),
                output: Some(output),
                missing: Vec::new(),
                error: None,
                case_mode: attached.case_mode,
                configuration: attached.configuration,
                space_weather: attached.space_weather,
                detail: done.detail,
                propagation: attached.propagation,
            }
        }
        Err(e) => Outcome {
            typed: Some(Rc::new(TypedRun::<A> {
                input,
                output: None,
            })),
            input: Some(json),
            configuration: attached.configuration,
            propagation: attached.propagation,
            ..Outcome::failed(e.to_string())
        },
    }
}

/// 型付きの出力 `output`（JSON は `json`）の、量の葉ごとの次元（JSON Pointer → 次元名）・語彙の値の表示名（JSON Pointer → 表示名）・
/// 表の列順。
pub(super) fn output_meta<T: Serialize>(output: &T, json: &Value) -> OutputDisplay {
    meta_labels(dims::meta_of(output), channels::central_of_output(json))
}

type OutputDisplay = (
    BTreeMap<String, String>,
    BTreeMap<String, AnalysisLabel>,
    BTreeMap<String, Vec<String>>,
);

/// 集めた次元と列挙の値から、列挙の値の表示名を引く（`labels::value_label`）。
fn meta_labels(meta: dims::OutputMeta, central: CentralBody) -> OutputDisplay {
    let labels = meta
        .variants
        .iter()
        .filter_map(|(at, (ty, value))| {
            Some((at.clone(), labels::value_label_about(ty, value, central)?))
        })
        .collect();
    (meta.dims, labels, meta.table_columns)
}
