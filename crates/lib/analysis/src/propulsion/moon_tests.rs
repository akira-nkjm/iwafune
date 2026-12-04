//! 日付つきの親と子（地球 → 月）の遷移（`propulsion.maneuvers` の `transfer`）の解析。数値の検証（手計算・無日付との極限・
//! 近地点と遠地点）は `sat_astro::transfer::child` のテストにある。ここは配線を見る: ΔV が両端の噴射の和・結果と判定が出る・
//! 日付なしの数値が変わらない・通過は拒否・多体の確認と日付の探索は対象外。

use super::tests::{input, maneuver};
use super::*;
use crate::spec::{Analysis, Verdict};
use sat_astro::constants::{R_EARTH, R_MOON};
use sat_astro::ephem::CentralBody;
use sat_astro::time::Epoch;
use sat_astro::transfer::{Apsides, dated_parent_child_transfer, patched_conic};
use sat_units::typed::Qty;

fn epoch(s: &str) -> Epoch {
    Epoch::parse(s).unwrap()
}

const DEPART: &str = "2030-01-10T00:00:00Z";
const ARRIVE: &str = "2030-01-14T00:00:00Z";

/// 高度 200 km・傾斜角 `incl_deg` の駐車軌道から、月の高度 100 km の円軌道へ 4 日で向かう日付つきのマヌーバ。
fn moon_input(incl_deg: f64) -> PropulsionInput {
    let mut i = input(vec![ManeuverInput {
        target: OrbitTarget {
            body: Some(CentralBody::Moon),
            altitude: Some(Qty::from_raw(100e3)),
            ..OrbitTarget::default()
        },
        transfer: Some(DatedTransferInput {
            departure: epoch(DEPART),
            arrival: epoch(ARRIVE),
            departure_by: DepartureProvider::Spacecraft,
            flybys: Vec::new(),
        }),
        ..maneuver("LOI", DvCategory::Insertion, TransferMethod::Impulsive, 0.0)
    }]);
    i.initial_orbit = sat_astro::orbit::OrbitSpec::circular(
        epoch("2030-01-01T00:00:00Z"),
        Qty::from_raw(200e3),
        Qty::from_raw(incl_deg.to_radians()),
        Qty::ZERO,
    );
    i
}

/// ΔV は両端の噴射の和で、`dated_parent_child_transfer` の値と同じ。結果は月への日付つきの遷移（超過速度は到着だけ）。
#[test]
fn the_moon_transfer_is_the_sum_of_its_two_burns() {
    let out = Maneuvers::run(&moon_input(28.5)).unwrap();
    let m = &out.maneuvers[0];
    let want = dated_parent_child_transfer(
        CentralBody::Earth,
        Apsides::circular(R_EARTH + 200e3),
        CentralBody::Moon,
        Some(Apsides::circular(R_MOON + 100e3)),
        epoch(DEPART),
        epoch(ARRIVE),
    )
    .unwrap();
    assert_eq!(m.burns.len(), 2);
    assert_eq!(m.burns[0].delta_v.value(), want.departure.delta_v_m_s);
    assert_eq!(
        m.burns[1].delta_v.value(),
        want.arrival.unwrap().delta_v_m_s
    );
    assert_eq!(
        m.delta_v.value(),
        m.burns[0].delta_v.value() + m.burns[1].delta_v.value()
    );
    assert_eq!(
        m.burns[0].v_inf, None,
        "the departure is on the conic about the Earth"
    );
    assert_eq!(m.burns[1].central, Some(CentralBody::Moon));
    let d = m.dated_transfer.as_ref().expect("dated result");
    assert_eq!(d.time_of_flight.value(), 4.0 * 86_400.0);
    assert_eq!(d.v_inf_departure.value(), 0.0);
    assert_eq!(d.v_inf_arrival.value(), want.v_inf_arrival_m_s.norm());
    assert!(m.notes.contains(&ManeuverNote::DatedLambert));
    // 文献の目安（TLI 約 3.1 km/s、LOI 約 0.8〜0.9 km/s）に近い
    let (tli, loi) = (m.burns[0].delta_v.value(), m.burns[1].delta_v.value());
    assert!((3000.0..3300.0).contains(&tli), "{tli}");
    assert!((700.0..1000.0).contains(&loi), "{loi}");
    // ΔV の予算にも同じ結果が載る
    let b = DvBudget::run(&moon_input(28.5)).unwrap();
    assert_eq!(b.dated_transfers.len(), 1);
    assert_eq!(b.dated_transfers[0].c3.value(), d.c3.value());
}

/// 軌道面: 月の赤緯が駐車軌道の傾斜角を超えると警告（面の変更は数えない）。届く傾斜角なら警告は無い。
#[test]
fn the_plane_warning_follows_the_moon_declination() {
    let declination = |i: &PropulsionInput| {
        Maneuvers::run(i).unwrap().maneuvers[0]
            .dated_transfer
            .as_ref()
            .unwrap()
            .departure_declination
            .value()
            .abs()
    };
    let dec = declination(&moon_input(28.5));
    assert!(dec > 0.0 && dec < 30f64.to_radians(), "{dec}");
    let keys = |incl: f64| -> Vec<(String, Verdict)> {
        Maneuvers::run(&moon_input(incl)).unwrap().maneuvers[0]
            .checks
            .iter()
            .map(|c| (c.key.clone(), c.verdict))
            .collect()
    };
    assert!(keys(0.0).iter().any(|(k, _)| k == "dated_transfer_plane"));
    assert!(!keys(90.0).iter().any(|(k, _)| k == "dated_transfer_plane"));
}

/// 日付のないマヌーバの数値は変わらない（無日付の地球 → 月は従来のパッチドコニック）。
#[test]
fn the_undated_earth_to_moon_numbers_are_unchanged() {
    let mut i = moon_input(28.5);
    i.maneuvers[0].transfer = None;
    let m = &Maneuvers::run(&i).unwrap().maneuvers[0];
    let pc = patched_conic(
        CentralBody::Earth,
        Apsides::circular(R_EARTH + 200e3),
        CentralBody::Moon,
        Some(Apsides::circular(R_MOON + 100e3)),
    )
    .unwrap();
    assert_eq!(m.delta_v.value(), pc.total_m_s());
    assert!(m.dated_transfer.is_none());
    assert!(m.notes.contains(&ManeuverNote::PatchedConic));
}

/// 通過・遠点を過ぎる長さは誤り（理由を述べる）。多体の確認と日付の探索は対象外（空）。
#[test]
fn unsupported_moon_cases_are_errors_or_out_of_scope() {
    let mut i = moon_input(28.5);
    i.maneuvers[0].transfer.as_mut().unwrap().flybys = vec![FlybyInput {
        body: CentralBody::Venus,
        date: epoch("2030-01-12T00:00:00Z"),
        min_altitude: None,
        powered: true,
    }];
    let e = Maneuvers::run(&i).unwrap_err().to_string();
    assert!(e.contains("swing-bys are not supported"), "{e}");
    let mut long = moon_input(28.5);
    long.maneuvers[0].transfer.as_mut().unwrap().arrival = epoch("2030-01-20T00:00:00Z");
    let e = Maneuvers::run(&long).unwrap_err().to_string();
    assert!(e.contains("arrival after the apoapsis"), "{e}");
    assert!(
        TransferCheck::run(&moon_input(28.5))
            .unwrap()
            .transfers
            .is_empty()
    );
    let w = launch_window::LaunchWindow::run(&launch_window::LaunchWindowInput {
        propulsion: moon_input(28.5),
        settings: Default::default(),
    })
    .unwrap();
    assert!(w.windows.is_empty());
}
