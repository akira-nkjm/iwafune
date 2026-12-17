//! `structure.launch_fit`: 許容の外形が無ければ外形を判定しないので、取付の根の候補が複数あるという曖昧さで解析を止めない。
//! 許容の外形があれば（外形を判定する）、曖昧さは不足入力になる。

use fune_model::Design;
use fune_projection::{Context, ProjectionError, project_json};
use fune_store::FileSet;
use fune_store::read::design_of;
use sat_analysis::spec::Analysis;
use sat_analysis::structure::LaunchFit;

const FUNE: &str = "[project]\nname = \"t\"\n[[catalog]]\nname = \"local\"\npath = \"catalog\"\n";
const LAUNCH: &str = "dispenser = \"local/disp\"\n";
const PART: &str = "[attr]\nsize = { x = 0.1, y = 0.2, z = 0.3, unit = \"m\" }\nmass = { value = 4.0, unit = \"kg\" }\n";

fn design(dispenser: &str) -> Design {
    let mut set = FileSet::new();
    set.insert("fune.toml", FUNE);
    set.insert("catalog/disp.toml", dispenser);
    set.insert("conditions/launch.toml", LAUNCH);
    // どれも取付を持たない、寸法つきの部品が 2 つ（取付の根の候補が複数）
    set.insert("parts/A.toml", PART);
    set.insert("parts/B.toml", PART);
    design_of(&set)
}

fn missing(d: &Design) -> Result<(), Vec<String>> {
    let resolved = fune_model::resolve(d);
    let ctx = Context::new(d, &resolved, None).unwrap();
    match project_json(LaunchFit::ID, &ctx) {
        Ok(_) => Ok(()),
        Err(ProjectionError::Missing(m)) => {
            Err(m.into_vec().into_iter().map(|x| x.reason).collect())
        }
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn an_ambiguous_root_does_not_stop_the_analysis_when_no_envelope_is_judged() {
    let d = design(
        "kind = \"dispenser\"\n[attr]\nmax_payload_mass = { value = 50.0, unit = \"kg\" }\n",
    );
    assert_eq!(missing(&d), Ok(()));
}

#[test]
fn an_ambiguous_root_is_missing_when_an_envelope_is_judged() {
    let d = design(
        "kind = \"dispenser\"\n[attr]\nlaunch_envelope = { x = 110.0, y = 240.0, z = 380.0, unit = \"mm\" }\n",
    );
    let reasons = missing(&d).unwrap_err();
    assert!(
        reasons.iter().any(|r| r.contains("ambiguous")),
        "{reasons:?}"
    );
}
