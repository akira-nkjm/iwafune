//! `layout` のテスト。

use super::*;

#[test]
fn classifies_files() {
    let cat = vec![("local".to_string(), "catalog".to_string())];
    assert_eq!(
        classify("parts/power/SAP_PY/CELLS.toml", &cat),
        FileRole::Part {
            dirs: vec!["power".into(), "SAP_PY".into()],
            id: "CELLS".into()
        }
    );
    assert_eq!(
        classify("modes/SAFE.toml", &cat),
        FileRole::Mode("SAFE".into())
    );
    assert_eq!(
        classify("phases/LEOP.toml", &cat),
        FileRole::Phase("LEOP".into())
    );
    // フェーズのファイルは平ら（入れ子は規約の外）
    assert_eq!(classify("phases/a/LEOP.toml", &cat), FileRole::Other);
    assert_eq!(
        classify("catalog/rw.toml", &cat),
        FileRole::Catalog {
            source: "local".into(),
            dirs: vec![],
            id: "rw".into()
        }
    );
    // ディレクトリの下も品（ID はファイル名。ディレクトリは置き場所だけ）
    assert_eq!(
        classify("catalog/vendor_a/wheels/rw.toml", &cat),
        FileRole::Catalog {
            source: "local".into(),
            dirs: vec!["vendor_a".into(), "wheels".into()],
            id: "rw".into()
        }
    );
    // 入れ子のカタログのディレクトリは、深い方が先
    let nested = vec![
        ("a".to_string(), "catalog".to_string()),
        ("b".to_string(), "catalog/b".to_string()),
    ];
    assert_eq!(
        classify("catalog/b/rw.toml", &nested),
        FileRole::Catalog {
            source: "b".into(),
            dirs: vec![],
            id: "rw".into()
        }
    );
    assert_eq!(
        classify("conditions/ground/TOKYO_GS.toml", &cat),
        FileRole::Ground("TOKYO_GS".into())
    );
    assert_eq!(
        classify("analysis/power.toml", &cat),
        FileRole::Analysis(AnalysisSystem::Power)
    );
    for s in AnalysisSystem::ALL {
        assert_eq!(classify(&analysis_file(*s), &cat), FileRole::Analysis(*s));
        let (file, _) = setting_location(&s.setting_path().child(&["x"])).unwrap();
        assert_eq!(file, analysis_file(*s));
    }
    assert_eq!(classify("analysis/other.toml", &cat), FileRole::Other);
    assert_eq!(classify("analysis/attitude.toml", &cat), FileRole::Other);
    assert_eq!(classify("README.md", &cat), FileRole::Other);
}

#[test]
fn maps_setting_paths_to_files() {
    let p = |s: &str| match fune_model::path::parse(s) {
        Ok(fune_model::path::ParamPath::Setting(p)) => p,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        setting_location(&p("analysis.power.dod_max")).ok(),
        Some(("analysis/power.toml".into(), vec!["dod_max".into()]))
    );
    assert_eq!(
        setting_location(&p("conditions.ground.TOKYO_GS.min_elevation")).ok(),
        Some((
            "conditions/ground/TOKYO_GS.toml".into(),
            vec!["min_elevation".into()]
        ))
    );
    assert_eq!(
        setting_location(&p("budget.mass.limit")).ok(),
        Some((
            "budget/allocation.toml".into(),
            vec!["mass".into(), "limit".into()]
        ))
    );
    assert!(setting_location(&p("analysis.nope.x")).is_err());
    assert!(setting_location(&p("analysis.attitude.law")).is_err());
}

/// 区切りが空の設定パスは、どの範囲でも panic せずエラーにする（HTTP の入力から届きうる）。
#[test]
fn empty_setting_paths_are_errors() {
    for scope in [
        SettingScope::Conditions,
        SettingScope::Analysis,
        SettingScope::Budget,
    ] {
        let path = SettingPath {
            scope,
            segments: Vec::new(),
        };
        assert!(
            matches!(setting_location(&path), Err(StoreError::SettingPath { .. })),
            "{scope:?}"
        );
        assert!(locate_setting(&Design::default(), &path).is_none());
    }
}

/// 旧配置は予約ディレクトリとして無視し、話題の解析ファイルは認めない。
#[test]
fn conditions_replace_the_reserved_mission_directory() {
    let cat = [];
    for path in [
        "mission/orbit.toml",
        "mission/launch.toml",
        "mission/ground/GS.toml",
    ] {
        assert_eq!(classify(path, &cat), FileRole::Reserved);
    }
    assert_eq!(
        classify("conditions/orbit.toml", &cat),
        FileRole::Conditions("orbit".into())
    );
    assert_eq!(
        classify("conditions/launch.toml", &cat),
        FileRole::Conditions("launch".into())
    );
    assert_eq!(classify("analysis/orbit.toml", &cat), FileRole::Other);
    // 古い区分 `mission` は設定のパスとして読まない（部品のパスなどとして読まれる）
    assert!(!matches!(
        fune_model::path::parse("mission.orbit.altitude"),
        Ok(fune_model::path::ParamPath::Setting(_))
    ));
}

#[test]
fn directories_are_parsed_with_the_id_rules() {
    assert_eq!(parse_subdir("."), Ok(vec![]));
    assert_eq!(
        parse_subdir("vendor_a/rw-x"),
        Ok(vec!["vendor_a".to_string(), "rw-x".to_string()])
    );
    for bad in ["", "a//b", "../x", "a/", "/a", "1a", "a.b", "con", "_a"] {
        assert!(parse_subdir(bad).is_err(), "{bad}");
    }
    assert_eq!(
        file_in_dir("catalog", &["a".into(), "b".into()], "rw"),
        "catalog/a/b/rw.toml"
    );
}

/// キャッシュに置く相対パスは、区切りやドライブを表す文字を含まない（#696）。
#[test]
fn cacheable_paths_exclude_escapes() {
    for ok in ["rw.toml", "a/b/rw.toml"] {
        assert!(is_cacheable(ok), "{ok}");
    }
    for bad in [
        "../x.toml",
        "a//b.toml",
        ".hidden.toml",
        "C:outside.toml",
        "a\\..\\x.toml",
        "a/b",
        "",
    ] {
        assert!(!is_cacheable(bad), "{bad}");
    }
}

/// 追加の解析のフォルダで設計データとして読むのは `tool.toml` だけ。隣の設定や下のディレクトリは、読まないが警告もしない。
/// `tools/` の直下のファイルは置き場所の間違いなので、知らないファイルとして扱う。
#[test]
fn only_the_settings_file_of_a_tool_folder_is_design_data() {
    let role = |path: &str| classify(path, &[]);
    assert_eq!(role("tools/drag/tool.toml"), FileRole::Tool("drag".into()));
    assert_eq!(tool_file("drag"), "tools/drag/tool.toml");
    for path in [
        "tools/drag/pyproject.toml",
        "tools/drag/data/table.csv",
        "tools/drag/sub/tool.toml",
    ] {
        assert!(is_tool_content(path), "{path}");
    }
    assert_eq!(role("tools/drag/pyproject.toml"), FileRole::Reserved);
    assert_eq!(role("tools/drag/sub/tool.toml"), FileRole::Reserved);
    assert_eq!(role("tools/drag.toml"), FileRole::Other);
    assert!(!is_tool_content("tools/drag"));
    assert!(!is_tool_content("tools/drag/tool.toml"));
}
