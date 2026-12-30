//! 高度低下の解析（`orbit.decay`）: 設定の編集が CLI / HTTP で同じファイルを書くことと、宇宙天気の表の有無で
//! 日付で引いた条件と表の版が結果に入る・入らないこと。
use crate::common;
use common::{assert_same_files, demo_copy, fune, post_json, run_cli};
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;

const HEADER: &str = "DATE,BSRN,ND,KP1,KP2,KP3,KP4,KP5,KP6,KP7,KP8,KP_SUM,AP1,AP2,AP3,AP4,AP5,AP6,AP7,AP8,AP_AVG,CP,C9,ISN,F10.7_OBS,F10.7_ADJ,F10.7_DATA_TYPE,F10.7_OBS_CENTER81,F10.7_OBS_LAST81,F10.7_ADJ_CENTER81,F10.7_ADJ_LAST81";

/// 試験用の作った表（デモの元期 2027-04-01 の前後の日ごとの予測と、2 か月分の月ごとの予測。その後は表の外）。
const ROWS: &str = "\
2027-03-31,2640,1,13,13,13,13,13,13,13,13,104,5,5,5,5,5,5,5,5,5,0.2,1,90,120.0,118.0,PRD,121.0,119.0,119.0,117.0
2027-04-01,2640,2,13,13,13,13,13,13,13,13,104,5,5,5,5,5,5,5,5,5,0.2,1,90,121.0,119.0,PRD,121.0,119.0,119.0,117.0
2027-05-01,2641,4,,,,,,,,,,,,,,,,,,,,,80,118.0,116.0,PRM,118.0,117.0,116.0,115.0
2027-06-01,2642,5,,,,,,,,,,,,,,,,,,,,,75,115.0,113.0,PRM,115.0,114.0,113.0,112.0
";

fn analyze(root: &Path, data_dir: &Path) -> Value {
    let out = fune()
        .env("IWAFUNE_DATA_DIR", data_dir)
        .args([
            "-C",
            root.to_str().unwrap(),
            "--json",
            "analyze",
            "orbit.decay",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn write_weather_table(dir: &Path) {
    std::fs::write(dir.join("SW-All.csv"), format!("{HEADER}\r\n{ROWS}")).unwrap();
}

/// 宇宙天気の表がある環境で動いているか。表の場所の環境変数をほかの試験と共有しないよう、最初の呼び出しでは
/// 同じ試験を子プロセスで動かして false を返す（呼んだ試験はそこで終わる）。
fn has_weather_table() -> bool {
    const TEST_DATA: &str = "IWAFUNE_TEST_ORBIT_DECAY_DATA";
    if std::env::var_os(TEST_DATA).is_none() {
        let data = tempfile::tempdir().unwrap();
        write_weather_table(data.path());
        let test = std::thread::current();
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test.name().unwrap(), "--nocapture"])
            .env(TEST_DATA, "1")
            .env("IWAFUNE_DATA_DIR", data.path())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return false;
    }
    true
}

/// HTTP から上書きした入力で解析する（表のある環境の中だけ。[`has_weather_table`]）。
fn analyze_patched(patch: Value) -> Option<Value> {
    if !has_weather_table() {
        return None;
    }
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_temp, root) = demo_copy();
    Some(post_json(
        &rt,
        &root,
        "/api/v1/analyses/orbit.decay",
        json!({"source": {"kind": "patched", "patch": patch}}),
    ))
}

/// ミリ秒より細かい元期でも、設計のままの実行・空の上書き・結果に載った入力からの計算し直しが同じ結果になる
/// （計算に使う元期と、結果に載る元期が同じ。違えば、日の境で表の別の日を引く）。
#[test]
fn an_epoch_finer_than_a_millisecond_gives_one_result() {
    if !has_weather_table() {
        return;
    }
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_temp, root) = demo_copy();
    let path = root.join("conditions/orbit.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let edited = text.replace("2027-04-01T00:00:00Z", "2027-03-31T23:59:59.9996Z");
    assert_ne!(edited, text);
    std::fs::write(&path, edited).unwrap();
    let run = |body: Value| post_json(&rt, &root, "/api/v1/analyses/orbit.decay", body);

    let design = run(json!({}));
    assert_eq!(design["status"], "ok");
    assert_eq!(design["input"]["orbit"]["epoch"], "2027-04-01T00:00:00Z");
    // 4 月 1 日の F10.7 には表の 3 月 31 日の値を使う
    let weather = &design["output"]["cases"][3]["initial_weather"];
    assert_eq!(weather["f107"], json!(120.0));

    let patched = run(json!({"source": {"kind": "patched", "patch": {}}}));
    let given = run(json!({"source": {"kind": "given", "input": design["input"]}}));
    assert_eq!(patched["input"], design["input"]);
    assert_eq!(patched["output"], design["output"]);
    // 与えた入力は文字列の JSON を通り、数の末尾の桁が読み取りで変わり得るので、表から引いた値だけを比べる
    let dated = &given["output"]["cases"][3];
    assert_eq!(dated["initial_weather"], *weather);
    assert_eq!(
        dated["weather_sources"],
        design["output"]["cases"][3]["weather_sources"]
    );
}

#[test]
fn dated_weather_uses_patched_epoch_and_span() {
    let day = 86_400;
    let Some(result) = analyze_patched(json!({
        "orbit": {"epoch": "2027-04-02T00:00:00Z"},
        "span": 28 * day,
        "mission_duration": day,
    })) else {
        return;
    };
    assert_eq!(result["status"], "ok");
    assert_eq!(result["space_weather"]["first_date"], "2027-03-31");
    let dated = &result["output"]["cases"][3];
    let samples = result["input"]["dated_weather"]["samples"]
        .as_array()
        .unwrap();
    // 4 月 2 日の F10.7 には表の 4 月 1 日の値を使い、列は 28 日で終わります。
    assert_eq!(
        (
            &dated["initial_weather"]["f107"],
            &samples.last().unwrap()["t"]
        ),
        (&json!(121.0), &json!(28.0 * f64::from(day)))
    );
    let times: Vec<_> = samples.iter().map(|sample| sample["t"].clone()).collect();
    assert_eq!(
        times,
        [
            json!(0.0),
            json!(27.0 * f64::from(day)),
            json!(28.0 * f64::from(day))
        ]
    );
}

#[test]
fn dated_weather_covers_station_keeping_past_lifetime_span() {
    let (_temp, root) = demo_copy();
    run_cli(
        &root,
        &["setting", "set", "conditions.orbit.decay.span", "1 d"],
    );
    let data = tempfile::tempdir().unwrap();
    write_weather_table(data.path());
    let result = analyze(&root, data.path());
    let dated = &result["output"]["cases"][3];
    let samples = result["input"]["dated_weather"]["samples"]
        .as_array()
        .unwrap();
    let mission = &result["output"]["used"]["station_keeping_span"];
    assert_eq!(*mission, 31_557_600.0);
    assert_eq!(samples.last().unwrap()["t"], *mission);
    // 4 月 1 日から 27 日刻みで進むと、表の最終日（6 月 30 日）を初めて越えるのは 7 月 18 日です。
    assert_eq!(
        dated["weather_sources"]["f107"]["preset_from"],
        "2027-07-18T00:00:00Z"
    );
}

#[test]
fn deleting_dated_weather_omits_table_version() {
    let Some(result) = analyze_patched(json!({"dated_weather": null, "span": 86_400})) else {
        return;
    };
    assert_eq!(result["status"], "ok");
    assert_eq!(result["output"]["cases"].as_array().unwrap().len(), 3);
    assert!(result["input"].get("dated_weather").is_none());
    assert!(result.get("space_weather").is_none());
}

#[test]
fn supplied_dated_weather_omits_table_version() {
    let weather = json!({
        "f107": 130.0, "f107a": 132.0, "ap": 7.0,
        "f107_source": "manual", "ap_source": "manual", "ap_history": null,
    });
    let schedule = json!({"fallback": "low", "samples": [{"t": 0.0, "weather": weather}]});
    let Some(result) = analyze_patched(json!({"dated_weather": schedule, "span": 86_400})) else {
        return;
    };
    assert_eq!(result["status"], "ok");
    assert_eq!(result["input"]["dated_weather"], schedule);
    assert_eq!(result["output"]["cases"][3]["initial_weather"], weather);
    assert!(result.get("space_weather").is_none());
}

#[test]
fn failed_decay_omits_table_version() {
    let Some(result) = analyze_patched(json!({"mass": 0, "span": 86_400})) else {
        return;
    };
    assert_eq!(result["status"], "failed");
    assert!(result.get("space_weather").is_none());
}

/// 検査で断られる入力には、日付で引いた列を作らない（長い期間でも、断る前に大きな列を作って運ばない）。
#[test]
fn rejected_decay_input_does_not_build_the_weather_series() {
    let Some(result) = analyze_patched(json!({"mass": 0, "span": 1.0e12})) else {
        return;
    };
    assert_eq!(result["status"], "failed");
    assert!(result.get("space_weather").is_none());
    assert!(result["input"]["dated_weather"].is_null(), "{result}");
}

#[test]
fn decay_settings_match_http() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (_cli_temp, cli_root) = demo_copy();
    let (_http_temp, http_root) = demo_copy();
    for (path, value) in [
        ("conditions.orbit.decay.band", "2 km"),
        ("conditions.orbit.decay.span", "10 yr"),
    ] {
        run_cli(&cli_root, &["setting", "set", path, value]);
        let op = post_json(
            &rt,
            &http_root,
            "/api/v1/ops/from_text",
            json!({"path": path, "value": value}),
        );
        post_json(&rt, &http_root, "/api/v1/ops", json!({"ops": [op]}));
        assert_same_files(&cli_root, &http_root, path);
    }
    let run = post_json(&rt, &http_root, "/api/v1/analyses/orbit.decay", json!({}));
    assert_eq!(run["status"], "ok");
    assert_eq!(run["kpis"].as_array().unwrap().len(), 3);
    let used = &run["output"]["used"];
    assert_eq!(used["band"], json!(2000.0));
    assert!(
        run["checks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["key"] == "max_lifetime")
    );
    let burns = &run["output"]["cases"][1]["station_keeping"]["burns"];
    assert!(burns.as_u64().unwrap() > 0, "{burns}");
}

#[test]
fn dated_condition_needs_the_space_weather_table() {
    let (_temp, root) = demo_copy();
    let empty = tempfile::tempdir().unwrap();
    let r = analyze(&root, empty.path());
    assert_eq!(r["status"], "ok");
    assert!(r.get("space_weather").is_none());
    let ids: Vec<_> = r["output"]["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].clone())
        .collect();
    assert_eq!(ids, [json!("low"), json!("moderate"), json!("high")]);

    let data = tempfile::tempdir().unwrap();
    write_weather_table(data.path());
    let r = analyze(&root, data.path());
    assert_eq!(r["status"], "ok");
    let version = &r["space_weather"];
    assert_eq!(version["first_date"], "2027-03-31");
    assert_eq!(version["last_date"], "2027-06-30");
    assert_eq!(version["sha256"].as_str().unwrap().len(), 64);
    let dated = &r["output"]["cases"][3];
    assert_eq!(dated["id"], "dated");
    assert_eq!(
        dated["condition"],
        json!({"kind": "dated", "fallback": "moderate"})
    );
    assert_eq!(dated["initial_weather"]["f107"], json!(120.0));
    assert_eq!(dated["initial_weather"]["f107_source"], "daily_predicted");
    let f107 = &dated["weather_sources"]["f107"];
    assert!(f107["predicted"].as_u64().unwrap() >= 2);
    assert!(f107["preset"].as_u64().unwrap() > 0);
    assert!(f107["preset_from"].as_str().unwrap().starts_with("2027-07"));
    // 月ごとの予測は Ap を持たないので、その月からは Ap だけプリセット
    assert!(
        dated["weather_sources"]["ap"]["preset_from"]
            .as_str()
            .unwrap()
            .starts_with("2027-05")
    );
    assert!(
        r["labels"]
            .as_object()
            .unwrap()
            .values()
            .any(|l| l["label_en"] == "Dated values from the space-weather table")
    );
}
