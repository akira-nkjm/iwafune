//! `serde_roundtrip` の Op の見本に使う部品（ネットとマヌーバ）。

use fune_model::design::{Net, NetKind};
use fune_model::value::Quantity;
use fune_ops::Op;

pub fn net() -> Net {
    let mut n = Net::new("P5V_PL", NetKind::Power);
    n.label = Some("5 V 系".into());
    n.source = "PCDU.OUT2".parse().ok();
    n.rail = Some(Quantity::new(5.0, "V"));
    n
}

/// 目標の軌道と制約を持つマヌーバ。
pub fn maneuver() -> fune_model::design::Maneuver {
    serde_json::from_value(serde_json::json!({
        "id": "RAISE", "label": "軌道上昇", "category": "insertion", "method": "low_thrust",
        "thruster": "EPT", "after": "LEOP", "target": { "altitude": { "value": 600.0, "unit": "km" } },
        "constraints": { "sunlit_only": true, "mode": "THRUST" }
    }))
    .unwrap()
}

/// 軌道と姿勢則の上書きを持つフェーズ。
pub fn phase() -> fune_model::design::Phase {
    serde_json::from_value(serde_json::json!({
        "id": "LEOP", "label": "初期運用", "order": 1, "start": "分離", "end": "全系の確認",
        "duration": { "value": 30.0, "unit": "d" }, "modes": ["SAFE", "NOMINAL"],
        "orbit": { "altitude": { "value": 450.0, "unit": "km" }, "inclination": { "value": 97.4, "unit": "deg" } },
        "law": { "NOMINAL": { "law": "nadir_pointing" } }
    }))
    .unwrap()
}

/// 範囲の制約・量化・確かめる先を持つ要求。
pub fn requirement() -> fune_model::design::Requirement {
    serde_json::from_value(serde_json::json!({
        "id": "R_MASS", "statement": "質量の上限", "statement_en": "Mass limit", "quantity": "Mass",
        "source": "sys_judgement",
        "constraint": { "kind": "at_most", "value": { "value": 12.0, "unit": "kg" } },
        "quantify": { "all_cases": true }, "verify": { "budget": "mass" }
    }))
    .unwrap()
}

/// 状態の表の取り込み（CSV は 2 行）。
pub fn table() -> Op {
    Op::ImportTable {
        table: fune_model::design::DataTable {
            id: "PROBE".into(),
            label: Some("Probe".into()),
            table_type: fune_model::design::DataTableType::States,
            central: fune_model::design::CentralBodyKind::Earth,
            frame: fune_model::design::TableFrame::Equatorial,
            epoch: Some("2030-01-01T00:00:00Z".into()),
            units: fune_model::design::DataTableUnits {
                time: Some("s".into()),
                position: "km".into(),
                velocity: "km/s".into(),
            },
            rows: None,
        },
        data: "time,x,y,z,vx,vy,vz\n0,7000,0,0,0,7.5,0\n60,6985,450,0,-0.5,7.5,0\n".into(),
        file: "probe.oem".into(),
        segment: Some(2),
        replace: false,
    }
}
