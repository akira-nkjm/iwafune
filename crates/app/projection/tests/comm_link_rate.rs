//! 同じ送受信機を使う回線ごとのレートと、送信量に数える回線を検証する。

use fune_model::value::Quantity;
use fune_model::{Design, Resolved};
use fune_projection::{Context, comm};
use sat_analysis::comm::{DataThroughput, LinkBudget};
use sat_analysis::spec::Analysis;
use std::path::Path;

fn demo() -> (Design, Resolved) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/demo-6u");
    let design = fune_store::load(&root).unwrap().design;
    let resolved = fune_model::resolve(&design);
    (design, resolved)
}

fn add_slow_link(design: &mut Design) {
    let comm = design.analysis.comm.as_mut().unwrap();
    let mut link = comm.links["s_down"].clone();
    link.data_rate = Some(Quantity::new(200.0, "kbit/s"));
    comm.links.insert("slow_down".into(), link);
}

#[test]
fn same_transceiver_can_use_different_rates() {
    let (mut design, resolved) = demo();
    let original = comm::link_budget(&Context::bare(&design, &resolved)).unwrap();
    let original_out = LinkBudget::run(&original).unwrap();
    add_slow_link(&mut design);

    let input = comm::link_budget(&Context::bare(&design, &resolved)).unwrap();
    let inherited = input.links.iter().find(|l| l.name == "s_down").unwrap();
    let slow = input.links.iter().find(|l| l.name == "slow_down").unwrap();
    assert_eq!(inherited.data_rate.value(), 2_000_000.0);
    assert_eq!(slow.data_rate.value(), 200_000.0);
    let out = LinkBudget::run(&input).unwrap();
    let original_margin = original_out
        .links
        .iter()
        .find(|l| l.name == "s_down")
        .unwrap();
    let inherited_margin = out
        .links
        .iter()
        .find(|l| l.name == "s_down")
        .unwrap()
        .margin_db;
    let slow_margin = out
        .links
        .iter()
        .find(|l| l.name == "slow_down")
        .unwrap()
        .margin_db;
    assert_eq!(inherited_margin, original_margin.margin_db);
    // 他の無線条件は同じなので、レートの比 10 に対する余裕の差は 10 log10(10) dB。
    let expected_db = 10.0 * (2_000_000.0_f64 / 200_000.0).log10();
    assert!((slow_margin.value() - inherited_margin.value() - expected_db).abs() < 1e-10);
}

#[test]
fn throughput_uses_the_rate_of_the_named_link() {
    let (mut design, resolved) = demo();
    add_slow_link(&mut design);
    let settings = design.analysis.comm.as_mut().unwrap();
    settings.data_downlink = Some("slow_down".into());
    settings.usable_pass_fraction = Some(0.5);
    settings.initial_backlog = Some(Quantity::new(100.0, "GB"));

    let input = comm::data_throughput(&Context::bare(&design, &resolved)).unwrap();
    assert_eq!(input.downlink.as_deref(), Some("slow_down"));
    assert_eq!(input.downlink_rate.value(), 200_000.0);
    let out = DataThroughput::run(&input).unwrap();
    let assigned_seconds: f64 = out.passes.iter().map(|p| p.assigned.value()).sum();
    // 待ちデータは十分なので、送信量は 200 kbit/s × 0.5 × 割り当て時間。
    let expected_bits = 100_000.0 * assigned_seconds;
    let downlinked_bits: f64 = out.days.iter().map(|day| day.downlinked.value()).sum();
    assert!(expected_bits > 0.0 && expected_bits < 100.0 * 8e9);
    assert!((downlinked_bits - expected_bits).abs() < 1e-6);
}
