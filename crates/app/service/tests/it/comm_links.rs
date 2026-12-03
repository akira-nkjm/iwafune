//! 通信の回線の一覧（`GET /design` の `links`）。デモの設計の回線と一致する（名前順）。
use fune_model::design::LinkDirection;
use fune_service::Workspace;
use std::path::Path;

#[test]
fn the_demo_lists_its_links_in_name_order() {
    let ws =
        Workspace::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u"))
            .unwrap();
    let view = fune_service::query::design_view(&ws).unwrap();
    let ids: Vec<&str> = view.links.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ids, ["s_down", "uhf_down", "uhf_up"]);
    let s = &view.links[0];
    assert_eq!(s.direction, LinkDirection::Down);
    assert_eq!((s.part.as_str(), s.band.as_str()), ("STX", "s_band"));
    assert_eq!(s.data_rate.as_ref().unwrap().si, 2_000_000.0);
    assert_eq!(s.data_rate_override, None);
    assert_eq!(s.file, "analysis/comm.toml");
    assert_eq!(s.group, "analysis.comm.link.s_down");
    assert_eq!(view.links[2].direction, LinkDirection::Up);
}

#[test]
fn a_link_rate_override_has_editor_text_and_an_effective_quantity() {
    use crate::common_report::demo_copy;
    use fune_service::dto::{ApplyRequest, SetText};
    use fune_service::{edit, query};

    let (_tmp, ws) = demo_copy();
    let op = edit::set_op(
        &ws,
        &SetText {
            path: "analysis.comm.link.s_down.data_rate".into(),
            value: "64 kbit/s".into(),
            ..Default::default()
        },
    )
    .unwrap();
    edit::apply(
        &ws,
        &ApplyRequest {
            ops: vec![op],
            base_revision: None,
            dry_run: false,
        },
    )
    .unwrap();
    let view = query::design_view(&ws).unwrap();
    let link = view.links.iter().find(|l| l.id == "s_down").unwrap();
    assert_eq!(link.data_rate.as_ref().unwrap().si, 64_000.0);
    assert_eq!(link.data_rate_override.as_deref(), Some("64 kbit/s"));
}
