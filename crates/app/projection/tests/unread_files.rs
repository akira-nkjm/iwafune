//! 書かれているのに読み込みがファイルごと飛ばしたもの（`toml.syntax`・`toml.schema`）を、書かれていないものとして扱わない
//! （設定は #839、部品・カタログ品・モードなどは #847、要求は #870）。読んだ解析は、既定値や残りの部品だけで計算を続けず、ファイルを名指しする不足入力を返す。

use fune_model::Design;
use fune_projection::{Context, MissingInput, MissingInputs, ProjectionError, project_json};
use fune_store::FileSet;
use fune_store::read::design_of;
use std::path::Path;

/// 設定のファイルと、そのファイルが書く設定のパス。
const FILES: &[(&str, &str)] = &[
    ("analysis/aocs.toml", "analysis.aocs"),
    ("analysis/cdh.toml", "analysis.cdh"),
    ("analysis/comm.toml", "analysis.comm"),
    ("analysis/common.toml", "analysis.common"),
    ("analysis/power.toml", "analysis.power"),
    ("analysis/propulsion.toml", "analysis.propulsion"),
    ("analysis/structure.toml", "analysis.structure"),
    ("analysis/thermal.toml", "analysis.thermal"),
    ("budget/policy.toml", "budget.policy"),
    ("conditions/launch.toml", "conditions.launch"),
    ("conditions/orbit.toml", "conditions.orbit"),
    (
        "conditions/ground/TOKYO_GS.toml",
        "conditions.ground.TOKYO_GS",
    ),
];

/// ファイルを読むが、デモでは既定値と同じ値になるので、ファイルを消しても入力が変わらない解析。これ以外の、入力の変わらない解析は、
/// ファイルが読めなくても止まらない（使わない設定まで読むようになった解析は、ここに無いので落ちる）。
const READ_BUT_SAME_AS_DEFAULT: &[(&str, &str)] = &[
    // 選ぶ地上局（デモは全局と同じ）
    ("analysis/comm.toml", "comm.visibility"),
    // 総回転数を数える基本のモード（デモは書かない）
    ("analysis/power.toml", "power.joint_drive"),
    // 搭載推薬の余裕
    ("analysis/propulsion.toml", "structure.modal_estimate"),
    // 円錐の届く距離
    ("analysis/structure.toml", "structure.cone_clearance"),
    // 最低固有振動数
    ("conditions/launch.toml", "structure.modal_estimate"),
];

/// デモの全ファイル（デモに無い推進系の設定を足す）。
fn demo_files() -> FileSet {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    let mut files = fune_store::load(&root).expect("the demo should load").files;
    files.insert(
        "analysis/propulsion.toml",
        "dry_mass = { value = 9.0, unit = \"kg\" }\n",
    );
    files
}

/// `file` の先頭に知らないキーを足した設計。
fn with_unknown_key(files: &FileSet, file: &str) -> Design {
    let mut files = files.clone();
    let text = files.get(file).expect(file).to_owned();
    files.insert(file, format!("some_future_key = 0.1\n{text}"));
    design_of(&files)
}

fn run(design: &Design, id: &str, case: Option<&str>) -> Result<String, Vec<MissingInput>> {
    let resolved = fune_model::resolve(design);
    let ctx = match Context::new(design, &resolved, case) {
        Ok(ctx) => ctx,
        Err(m) => return Err(m.into_vec()),
    };
    match project_json(id, &ctx) {
        Ok(input) => Ok(input.to_string()),
        Err(ProjectionError::Missing(m)) => Err(m.into_vec()),
        Err(e) => panic!("{id}: {e}"),
    }
}

/// どの設定のファイルでも、ファイルの有無で入力が変わる解析は、読めないファイルを 1 件で名指しする。変わらない解析は、
/// [`READ_BUT_SAME_AS_DEFAULT`] のほかは止めない。
#[test]
fn every_analysis_that_uses_an_unread_file_names_it() {
    let files = demo_files();
    let written = design_of(&files);
    assert!(written.load_diagnostics.is_empty());
    let check = |(file, path): &(&str, &str)| {
        let mut removed = files.clone();
        removed.remove(file);
        let (removed, unread) = (design_of(&removed), with_unknown_key(&files, file));
        let mut used = 0;
        for id in fune_projection::entries().iter().map(|e| e.id) {
            for case in [None, Some("hot_imaging")] {
                let at = format!("{file}, {id}, case {case:?}");
                let ok = run(&written, id, case);
                let got = run(&unread, id, case);
                let uses = ok != run(&removed, id, case);
                let reads = uses || READ_BUT_SAME_AS_DEFAULT.contains(&(*file, id));
                used += usize::from(uses);
                match got {
                    // 任意の見積もりが読めなかったことは、入力の中に理由として残る
                    Ok(input) => assert!(!uses || input.contains(&format!("{path}: ")), "{at}"),
                    Err(missing) => {
                        let named = missing.iter().filter(|m| m.path == *path).count();
                        assert!(named == 1 || !reads, "{at}: {missing:?}");
                        assert!(reads || ok.is_err(), "{at}: {missing:?}");
                        assert!(
                            !missing
                                .iter()
                                .any(|m| m.path.starts_with(&format!("{path}."))),
                            "{at}: {missing:?}"
                        );
                    }
                }
            }
        }
        // 共通の設定は、部品の遮蔽の既定値のほかは、既定ケースとして実行の入口が読む
        assert!(used > 0, "{file} is not used by any analysis");
    };
    std::thread::scope(|s| {
        for entry in FILES {
            s.spawn(|| check(entry));
        }
    });
}

/// フェーズが姿勢則を上書きしているモードの解析は、設計の姿勢則を使わないので、`analysis/aocs.toml` が読めなくても止まらない。
#[test]
fn a_law_written_in_the_phase_does_not_need_the_unread_design_file() {
    let mut files = demo_files();
    let id = "power.orbit_generation";
    let without = run(
        &with_unknown_key(&files, "analysis/aocs.toml"),
        id,
        Some("hot_imaging"),
    );
    assert_eq!(without.unwrap_err()[0].path, "analysis.aocs");

    // デモのケースのフェーズ
    let phase = "phases/NOMINAL_OPS.toml";
    let text = files.get(phase).expect(phase).to_owned();
    let law = "[law.MISSION]\nlaw = \"sun_pointing\"\naxis = { x = 1.0, y = 0.0, z = 0.0 }\n";
    files.insert(phase, format!("{text}\n{law}"));
    let written = run(&design_of(&files), id, Some("hot_imaging")).unwrap();
    let unread = with_unknown_key(&files, "analysis/aocs.toml");
    assert_eq!(run(&unread, id, Some("hot_imaging")).unwrap(), written);
}

/// 前のマヌーバが中心天体を替えた後の遷移の巡航は、設計の軌道を使わないので、`conditions/orbit.toml` が読めなくても止まらない。
#[test]
fn a_cruise_after_a_change_of_the_central_body_does_not_need_the_unread_orbit() {
    let transfer = |id: &str, body: &str, dates: [&str; 2], after: &str| {
        format!(
            "id = \"{id}\"\ncategory = \"insertion\"\nmethod = \"impulsive\"\n{after}\n[target]\nbody = \"{body}\"\n\
             perigee_altitude = {{ value = 300.0, unit = \"km\" }}\napogee_altitude = {{ value = 33000.0, unit = \"km\" }}\n\n\
             [transfer]\ndeparture = \"{}\"\narrival = \"{}\"\n",
            dates[0], dates[1]
        )
    };
    let mut files = demo_files();
    files.insert(
        "maneuvers/TO_MARS.toml",
        transfer(
            "TO_MARS",
            "mars",
            ["2028-12-10T00:00:00Z", "2029-09-25T00:00:00Z"],
            "",
        ),
    );
    files.insert(
        "maneuvers/TO_EARTH.toml",
        transfer(
            "TO_EARTH",
            "earth",
            ["2030-12-20T00:00:00Z", "2031-10-10T00:00:00Z"],
            "after = \"TO_MARS\"\n",
        ),
    );
    let trajectory = |files: &FileSet, maneuver: &str, unread: Option<&str>| {
        let mut files = files.clone();
        files.insert(
            "phases/CRUISE.toml",
            format!(
                "id = \"CRUISE\"\n\n[orbit]\nsource = \"transfer\"\nmaneuver = \"{maneuver}\"\n"
            ),
        );
        files.insert("cases/cruise.toml", "id = \"cruise\"\nphase = \"CRUISE\"\n");
        let design = match unread {
            Some(file) => with_unknown_key(&files, file),
            None => design_of(&files),
        };
        let resolved = fune_model::resolve(&design);
        let ctx = Context::new(&design, &resolved, Some("cruise")).unwrap();
        let mut missing = MissingInputs::new();
        let t = fune_projection::malformed::checked_into(&ctx, &mut missing, |ctx, m| {
            ctx.trajectory(m)
        });
        let paths: Vec<String> = missing.into_vec().into_iter().map(|m| m.path).collect();
        (t.map(|t| format!("{t:?}")), paths)
    };
    let (written, missing) = trajectory(&files, "TO_EARTH", None);
    assert!(written.is_some() && missing.is_empty(), "{missing:?}");
    assert_eq!(
        trajectory(&files, "TO_EARTH", Some("conditions/orbit.toml")),
        (written, Vec::new())
    );
    // 最初の遷移の出発の天体は、設計の軌道から決まる
    assert_eq!(
        trajectory(&files, "TO_MARS", Some("conditions/orbit.toml")).1,
        ["conditions.orbit"]
    );
    // 前のマヌーバが読めなければ、出発の天体が決まらない
    let before = "maneuvers/TO_MARS.toml";
    assert_eq!(
        trajectory(&files, "TO_EARTH", Some(before)).1,
        ["maneuvers.TO_MARS"]
    );
}

/// 理由は、ファイルの名前と行と、`fune check` の診断のコードを示す。構文の誤りも同じ扱い。
#[test]
fn the_reason_names_the_file_the_line_and_the_diagnostic() {
    let files = demo_files();
    let missing = run(
        &with_unknown_key(&files, "analysis/power.toml"),
        "power.energy_balance",
        None,
    )
    .unwrap_err();
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert_eq!(missing[0].path, "analysis.power");
    assert_eq!(
        missing[0].reason,
        "analysis/power.toml, line 1: the file cannot be read, so none of its settings are used (see `toml.schema` in `fune check`)"
    );

    let mut broken = files.clone();
    broken.insert("analysis/power.toml", "orbits = 3\ninitial_soc = = 1\n");
    let missing = run(&design_of(&broken), "power.energy_balance", None).unwrap_err();
    assert!(
        missing[0]
            .reason
            .starts_with("analysis/power.toml, line 2: ")
            && missing[0].reason.contains("`toml.syntax`"),
        "{missing:?}"
    );
}

/// ケースを選ばずに既定ケースを使う解析は、既定ケースを書くファイルが読めなければ止まる。ケースを選べば止まらない。
#[test]
fn an_unread_default_case_stops_only_the_runs_that_would_use_it() {
    let design = with_unknown_key(&demo_files(), "analysis/common.toml");
    for id in ["power.orbit_generation", "power.energy_balance"] {
        let missing = run(&design, id, None).unwrap_err();
        assert!(missing.iter().any(|m| m.path == "analysis.common"), "{id}");
        assert!(run(&design, id, Some("hot_imaging")).is_ok(), "{id}");
    }
    assert!(run(&design, "power.mode_load", None).is_ok());
}

/// 部品・カタログ品・種別・モード・要求などのファイル（役割や使われ方が違うものを 1 つずつ）。
const ENTITIES: &[&str] = &[
    "parts/power/BAT.toml",
    "parts/power/SAP_PY.toml",
    "parts/comm/STX.toml",
    "parts/propulsion/EPT.toml",
    "parts/aocs/STT.toml",
    "catalog/sband_tx_2m.toml",
    "catalog/disp_6u_rs.toml",
    "modes/DOWNLINK.toml",
    "maneuvers/RAISE.toml",
    "phases/NOMINAL_OPS.toml",
    "configurations/STOWED.toml",
    "cases/hot_imaging.toml",
    "requirements/R_BAT_TEMP.toml",
    "requirements/R_DOD.toml",
    "requirements/R_FREQ_AXIAL.toml",
    "requirements/R_LINK_MARGIN.toml",
    "requirements/R_MASS.toml",
    "requirements/R_MISSION.toml",
    "requirements/R_STT_SUN.toml",
    "fune.toml",
];

/// 部品やモードのファイルでも同じ: ファイルの有無で入力が変わる解析は、読めないファイルを 1 件で名指しする。
#[test]
fn every_analysis_that_uses_an_unread_part_or_mode_names_it() {
    let files = demo_files();
    let written = design_of(&files);
    let check = |file: &str| {
        let mut removed = files.clone();
        removed.remove(file);
        let (removed, unread) = (design_of(&removed), with_unknown_key(&files, file));
        let mut stopped = 0;
        for id in fune_projection::entries().iter().map(|e| e.id) {
            for case in [None, Some("hot_imaging")] {
                let at = format!("{file}, {id}, case {case:?}");
                let ok = run(&written, id, case);
                let uses = ok != run(&removed, id, case);
                let reason = format!("{file}, line 1: ");
                match run(&unread, id, case) {
                    Ok(input) => assert!(!uses || input.contains(&reason), "{at}"),
                    Err(missing) => {
                        stopped += usize::from(ok.is_ok());
                        let named = missing.iter().filter(|m| m.reason.starts_with(&reason));
                        assert!(
                            named.count() == 1 || (!uses && ok.is_err()),
                            "{at}: {missing:?}"
                        );
                    }
                }
            }
        }
        assert!(stopped > 0, "{file} is not used by any analysis");
    };
    std::thread::scope(|s| {
        for file in ENTITIES {
            s.spawn(|| check(file));
        }
    });
}

/// 読めないファイルと関係のない解析は、これまでと同じ入力で計算する。
#[test]
fn an_analysis_unrelated_to_the_unread_file_still_runs() {
    let files = demo_files();
    let written = design_of(&files);
    for (file, id) in [
        ("parts/power/BAT.toml", "comm.link_budget"),
        ("parts/power/BAT.toml", "orbit.geometry"),
        ("parts/comm/STX.toml", "orbit.geometry"),
        ("catalog/sband_tx_2m.toml", "orbit.geometry"),
        ("modes/DOWNLINK.toml", "structure.mass_properties"),
        ("modes/DOWNLINK.toml", "comm.link_budget"),
        ("maneuvers/RAISE.toml", "power.energy_balance"),
        ("cases/cold_safe.toml", "power.energy_balance"),
        ("requirements/R_DOD.toml", "comm.link_budget"),
        ("requirements/R_POWER.toml", "power.energy_balance"),
        ("requirements/R_DEPLOY.toml", "structure.mass_properties"),
    ] {
        let got = run(&with_unknown_key(&files, file), id, None);
        assert!(got.is_ok(), "{file}, {id}: {got:?}");
        assert_eq!(got, run(&written, id, None), "{file}, {id}");
    }
}

/// 選んだケースのファイルが読めなければ、「無いケース」ではなくファイルと行を示す。
#[test]
fn the_selected_case_names_its_unread_file() {
    let design = with_unknown_key(&demo_files(), "cases/hot_imaging.toml");
    let missing = run(&design, "power.energy_balance", Some("hot_imaging")).unwrap_err();
    assert!(
        missing[0]
            .reason
            .starts_with("cases/hot_imaging.toml, line 1: "),
        "{missing:?}"
    );
}

/// 不足入力のうち、ファイル `file` を名指しするものだけが並ぶか。
fn names_only(missing: &[MissingInput], file: &str) -> bool {
    let at = format!("{file}, line 1: ");
    missing.len() == 1 && missing[0].reason.starts_with(&at)
}

/// ケースのフェーズが読めなければ、そこに書かれた形態が分からないので、基準の配置で計算しない。フェーズを使わない実行は止まらない。
#[test]
fn an_unread_phase_stops_the_analyses_that_take_the_configuration_from_it() {
    let phase = "phases/NOMINAL_OPS.toml";
    let design = with_unknown_key(&demo_files(), phase);
    let id = "structure.mass_properties";
    let missing = run(&design, id, Some("hot_imaging")).unwrap_err();
    assert!(names_only(&missing, phase), "{missing:?}");
    assert!(run(&design, id, None).is_ok());
}

/// 質量だけを使う解析（外形は任意）も、読めない部品を除いた質量で計算しない。
#[test]
fn a_total_mass_does_not_leave_out_an_unread_part() {
    let mut files = demo_files();
    let propulsion = |f: &str| {
        ["parts/propulsion/", "maneuvers/", "analysis/propulsion"]
            .iter()
            .any(|dir| f.starts_with(dir))
    };
    let removed: Vec<String> = files
        .paths()
        .filter(|f| propulsion(f))
        .map(Into::into)
        .collect();
    for file in removed {
        files.remove(&file);
    }
    let orbit = "conditions/orbit.toml";
    let text = files.get(orbit).expect(orbit).to_owned();
    let area = "[decay]\ndrag_area = { value = 0.05, unit = \"m^2\" }\n";
    files.insert(orbit, format!("{text}\n{area}"));
    let id = "orbit.decay";
    assert!(run(&design_of(&files), id, None).is_ok());
    let part = "parts/power/BAT.toml";
    let missing = run(&with_unknown_key(&files, part), id, None).unwrap_err();
    assert!(names_only(&missing, part), "{missing:?}");
}

/// 取付先のファイルが読めないときは、位置や姿勢を使う解析だけを止める。属性だけを読む解析は、同じ入力で計算する。
#[test]
fn an_unread_mount_stops_only_the_analyses_that_use_the_pose() {
    let files = demo_files();
    let frame = "parts/structure/BUS_FRAME.toml";
    let (written, unread) = (design_of(&files), with_unknown_key(&files, frame));
    let link = run(&unread, "comm.link_budget", None);
    assert!(link.is_ok(), "{link:?}");
    assert_eq!(link, run(&written, "comm.link_budget", None));
    for id in ["power.orbit_generation", "aocs.sensor_fov"] {
        let ok = run(&written, id, Some("hot_imaging")).is_ok();
        let missing = run(&unread, id, Some("hot_imaging")).unwrap_err();
        assert!(ok && names_only(&missing, frame), "{id}: {missing:?}");
    }
}

/// 読めない要求があっても、その要求が決めない基準の要求が無いことは、別の不足として残る。
#[test]
fn an_unread_requirement_does_not_hide_a_criterion_it_does_not_set() {
    let mut files = demo_files();
    let mission = "requirements/R_MISSION.toml";
    let subjects = |design: &Design, id: &str| -> Vec<String> {
        let missing = run(design, id, None).err().unwrap_or_default();
        missing.iter().map(|m| m.path.clone()).collect()
    };
    let (dod, input) = (
        "requirement[power.energy_balance/dod]",
        "requirement[input/mission_duration]",
    );
    files.remove("requirements/R_DOD.toml");
    let unread = with_unknown_key(&files, mission);
    files.remove(mission);
    let absent = design_of(&files);
    let mut both = 0;
    for id in fune_projection::entries().iter().map(|e| e.id) {
        let before = subjects(&absent, id);
        if before.iter().any(|p| p == dod) && before.iter().any(|p| p == input) {
            both += 1;
            let after = subjects(&unread, id);
            assert!(after.iter().any(|p| p == dod), "{id}: {after:?}");
            assert!(!after.iter().any(|p| p == input), "{id}: {after:?}");
        }
    }
    assert!(both > 0, "no analysis needs both");
}

/// 影を切った太陽電池の解析は、パネルとその取付先だけを使う。関係のない部品が読めなくても同じ入力で計算し、取付先が読めなければ止まる。
#[test]
fn a_solar_analysis_without_shadows_needs_only_the_panels_and_their_mounts() {
    let (id, battery) = ("power.solar_sunlit", "parts/power/BAT.toml");
    let shadowed = demo_files();
    let missing = run(&with_unknown_key(&shadowed, battery), id, None).unwrap_err();
    assert!(names_only(&missing, battery), "{missing:?}");

    let mut files = shadowed;
    let power = "analysis/power.toml";
    let text = files.get(power).expect(power).to_owned();
    files.insert(power, format!("shadowing = false\n{text}"));
    let written = run(&design_of(&files), id, None);
    assert!(written.is_ok(), "{written:?}");
    assert_eq!(run(&with_unknown_key(&files, battery), id, None), written);
    for part in ["parts/power/SP_PX.toml", "parts/structure/BUS_FRAME.toml"] {
        let missing = run(&with_unknown_key(&files, part), id, None).unwrap_err();
        assert!(names_only(&missing, part), "{part}: {missing:?}");
    }
}

/// 軌道ビューの区間の一覧は、読めないフェーズを黙って除かない。どのフェーズも読めないときに、フェーズの無い設計とみなさない。
#[test]
fn the_orbit_view_keeps_a_leg_for_each_unread_phase() {
    let mut files = demo_files();
    let legs = |files: &FileSet| {
        let design = design_of(files);
        let resolved = fune_model::resolve(&design);
        let legs = fune_projection::orbit_view::legs(&Context::bare(&design, &resolved));
        let row = |l: fune_projection::orbit_view::ViewLeg| {
            let unread = |m: MissingInputs| names_only(&m.into_vec(), "phases/LEOP.toml");
            (l.phase, l.orbit.is_ok(), l.orbit.err().is_some_and(unread))
        };
        legs.into_iter().map(row).collect::<Vec<_>>()
    };
    let leg = |id: &str, ok: bool| (Some(id.to_owned()), ok, !ok);
    let text = files.get("phases/LEOP.toml").unwrap().to_owned();
    files.insert("phases/LEOP.toml", format!("some_future_key = 1\n{text}"));
    let rest = [leg("NOMINAL_OPS", true), leg("DISPOSAL", true)];
    assert_eq!(legs(&files), [&rest[..], &[leg("LEOP", false)]].concat());
    files.remove("phases/NOMINAL_OPS.toml");
    files.remove("phases/DISPOSAL.toml");
    assert_eq!(legs(&files), [leg("LEOP", false)]);
    files.remove("phases/LEOP.toml");
    assert_eq!(legs(&files), [(None, true, false)]);
}
