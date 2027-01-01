//! 部品の組ごとの消費電力（電源の出力チャンネルに何 W 要るか）。モードごとの計算は `mode_load` のものをそのまま使い、
//! 組に属する部品の分だけを足して、モード（日照中と蝕中）の中で最大のものを取る。

use super::{ModeLoadInput, ModeLoadMode, evaluate_sunlit, instant_peak};
use crate::spec::AnalysisError;
use sat_units::typed::{Power, Qty};
use std::collections::BTreeSet;

/// 部品の組 1 つの消費電力（成長余裕は含まない）。
#[derive(Debug, Clone, PartialEq)]
pub struct GroupLoad {
    /// モードごとの平均の合計のうち、最大のもの。数えられた部品が無ければ `None`
    pub nominal: Option<Qty<Power>>,
    /// 1 つのモードで同時に取りうる最大（各部品がそのモードで最も大きい状態にあるとき）の合計のうち、最大のもの
    pub peak: Option<Qty<Power>>,
    /// どれかのモードで数えられなかった部品（電力の値が無い・モードに割り当てが無い）。合計はその分だけ小さい
    pub uncounted: BTreeSet<String>,
}

/// 部品の組ごとの消費電力。日照中と蝕中は別の場面として比べる。
pub fn group_loads(
    input: &ModeLoadInput,
    groups: &[BTreeSet<String>],
) -> Result<Vec<GroupLoad>, AnalysisError> {
    let mut scenes = Vec::new();
    for mode in &input.modes {
        scenes.push(evaluate_sunlit(input, mode)?);
        if !mode.eclipse.is_empty() {
            scenes.push(evaluate_sunlit(input, &mode.in_eclipse())?);
        }
    }
    Ok(groups.iter().map(|g| group_load(&scenes, g)).collect())
}

fn group_load(scenes: &[ModeLoadMode], group: &BTreeSet<String>) -> GroupLoad {
    let mut out = GroupLoad {
        nominal: None,
        peak: None,
        uncounted: BTreeSet::new(),
    };
    for scene in scenes {
        let (mut mean, mut peak) = (Qty::<Power>::ZERO, Qty::<Power>::ZERO);
        let mut counted = false;
        for id in group {
            let part = scene.parts.iter().find(|p| &p.part == id);
            let Some((part, value)) = part.and_then(|p| Some((p, p.mean?))) else {
                out.uncounted.insert(id.clone());
                continue;
            };
            counted = true;
            mean = mean + value;
            peak = peak + instant_peak(part);
        }
        if counted {
            out.nominal = Some(larger(out.nominal, mean));
            out.peak = Some(larger(out.peak, peak));
        }
    }
    out
}

fn larger(a: Option<Qty<Power>>, b: Qty<Power>) -> Qty<Power> {
    match a {
        Some(a) if a > b => a,
        _ => b,
    }
}
