//! グラフのチャンネルと共通横軸・時間帯の表示定義。
use crate::analysis::channels::display_series;
use crate::analysis::labels::label;
use crate::dto::{DisplaySeries, PowerChartBand, PowerChartView, PowerModeView, ShadowPhase};
use sat_analysis::power::{
    energy_balance::EnergyBalanceOutput, orbit_generation::OrbitGenerationOutput,
};
use sat_astro::ephem::CentralBody;
use sat_astro::timeline::{SUNLIT_THRESHOLD, windows};

/// 電力収支のケース `index`（モード `mode`）のグラフ。
pub(super) fn build(out: &EnergyBalanceOutput, index: usize, mode: &str) -> Vec<PowerChartView> {
    let Some(case) = out.cases.get(index) else {
        return Vec::new();
    };
    let series = display_series(&case.series, CentralBody::default());
    let domain = [
        series.t.first().copied().unwrap_or(0.0),
        series.t.last().copied().unwrap_or(0.0),
    ];
    let mut bands = vec![PowerChartBand {
        start: domain[0],
        end: domain[1],
        eclipse: false,
        mode_index: index,
        label: mode.into(),
        shadow: None,
    }];
    bands.extend(out.eclipses.iter().map(|w| PowerChartBand {
        start: w.start.value(),
        end: w.end.value(),
        eclipse: true,
        mode_index: index,
        label: String::new(),
        shadow: None,
    }));
    let orbit = display_series(&out.series, CentralBody::default());
    bands.extend(shadow_bands(&orbit, index));
    [
        (
            "power",
            label("発電と負荷", "Generation and load"),
            vec!["generation", "load"],
            false,
        ),
        (
            "sunlit",
            label("照らされている割合 ν", "Illuminated fraction ν"),
            vec!["sunlit"],
            false,
        ),
        (
            "battery",
            label("充放電とシャント", "Charge, discharge and shunt"),
            vec!["charge_power", "discharge_power", "shunt_power"],
            false,
        ),
        (
            "soc",
            label("充電率（SOC）", "State of charge (SOC)"),
            vec!["soc"],
            true,
        ),
    ]
    .into_iter()
    .map(|(id, title, keys, soc)| {
        // ν は軌道側の系列（ケースの系列には無い）。時刻の列も軌道側のもの
        let source = if id == "sunlit" { &orbit } else { &series };
        let mut channels: Vec<_> = source
            .channels
            .iter()
            .filter(|c| {
                keys.contains(&c.channel.key.as_str())
                    || (id == "power"
                        && c.channel.kind == sat_analysis::spec::ChannelKind::PanelGeneration)
            })
            .cloned()
            .collect();
        if let Some(first) = channels.first() {
            let peak = channels
                .iter()
                .flat_map(|c| &c.channel.values)
                .fold(0.0_f64, |m, v| m.max(v.abs()));
            if let Some((unit, scale)) =
                crate::analysis::channels::linear_unit(peak, &first.channel.dimension)
            {
                for channel in &mut channels {
                    channel.display_unit = sat_units::format::unit_label(&unit);
                    channel.display_scale = scale;
                }
            }
        }
        let reference = if soc {
            channels
                .first()
                .map(|c| out.min_allowed_soc.value() * c.display_scale)
        } else if id == "sunlit" {
            channels.first().map(|c| SUNLIT_THRESHOLD * c.display_scale)
        } else {
            None
        };
        let reference_label = if soc {
            Some(label("許容 DoD", "Allowed DoD"))
        } else if id == "sunlit" {
            Some(label(
                "ν = 0.5（これ未満で蝕の負荷）",
                "ν = 0.5 (eclipse load below this)",
            ))
        } else {
            None
        };
        PowerChartView {
            id: id.into(),
            label: title,
            series: DisplaySeries {
                t: source.t.clone(),
                channels,
            },
            domain,
            show_time_axis: soc,
            bands: bands.clone(),
            reference,
            reference_label,
        }
    })
    .collect()
}

/// 電力収支が未実行でも、軌道発電の結果だけで発電のグラフを表示できる。
pub(super) fn orbital(out: &OrbitGenerationOutput) -> Vec<PowerModeView> {
    let mut series = display_series(&out.series, CentralBody::default());
    let shadow = shadow_bands(&series, 0);
    series.channels.retain(|c| c.channel.key != "sunlit");
    let domain = [
        series.t.first().copied().unwrap_or(0.0),
        series.t.last().copied().unwrap_or(0.0),
    ];
    let mut bands: Vec<_> = out
        .eclipses
        .iter()
        .map(|w| PowerChartBand {
            start: w.start.value(),
            end: w.end.value(),
            eclipse: true,
            mode_index: 0,
            label: String::new(),
            shadow: None,
        })
        .collect();
    bands.extend(shadow);
    bands.insert(
        0,
        PowerChartBand {
            start: domain[0],
            end: domain[1],
            eclipse: false,
            mode_index: 0,
            label: String::new(),
            shadow: None,
        },
    );
    vec![PowerModeView {
        id: "orbit".into(),
        label: match out.life {
            sat_analysis::power::solar::SolarLife::Bol => "BOL",
            sat_analysis::power::solar::SolarLife::Eol => "EOL",
        }
        .into(),
        verdict: None,
        sunlit: None,
        eclipse: None,
        charts: vec![PowerChartView {
            id: "generation".into(),
            label: label("太陽電池の発電", "Solar Cells generation"),
            series,
            domain,
            show_time_axis: true,
            bands,
            reference: None,
            reference_label: None,
        }],
    }]
}

/// 日照率 ν の系列から影の帯を作る。半影（0 < ν < 1）の区間と、本影（ν = 0）の区間。
/// 区間の端はサンプルの時刻（半影の帯の上に本影の帯を重ねて描く）。
fn shadow_bands(series: &DisplaySeries, mode_index: usize) -> Vec<PowerChartBand> {
    let Some(nu) = series.channels.iter().find(|c| c.channel.key == "sunlit") else {
        return Vec::new();
    };
    let t = &series.t;
    let values = &nu.channel.values;
    let phases = [
        (
            ShadowPhase::Penumbra,
            values.iter().map(|&v| v < 1.0).collect::<Vec<_>>(),
        ),
        (
            ShadowPhase::Umbra,
            values.iter().map(|&v| v <= 0.0).collect(),
        ),
    ];
    phases
        .into_iter()
        .flat_map(|(phase, flags)| {
            windows(t, &flags).into_iter().map(move |w| PowerChartBand {
                start: w.start.value(),
                end: w.end.value(),
                eclipse: false,
                mode_index,
                label: String::new(),
                shadow: Some(phase),
            })
        })
        .collect()
}
