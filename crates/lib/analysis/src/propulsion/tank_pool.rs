//! タンクと推薬の対応の引き方（`propulsion.propellant` の振り分けが共有する葉のモジュール）: 推薬の名前、名指さないスラスタの分け先のタンク。

use super::input::PropulsionInput;

/// 推薬の名前（無ければ、種類が 1 つだけのときのその名前）。
pub(super) fn key_of(name: Option<&String>, only: Option<&String>) -> Option<String> {
    name.or(only).cloned()
}

/// 推薬の名前が 1 種類だけならその名前（スラスタにもタンクにも名前の無いものをその推薬とみなす）。
pub(super) fn only_name(input: &PropulsionInput) -> Option<&String> {
    let mut names: Vec<&String> = input
        .thrusters
        .iter()
        .filter_map(|t| t.propellant.as_ref())
        .chain(input.tanks.iter().filter_map(|t| t.propellant.as_ref()))
        .collect();
    names.sort();
    names.dedup();
    (names.len() == 1).then(|| names[0])
}

/// 名指さないスラスタの推薬（名前 `key`）の分け先のタンク（添字）: 同じ推薬のタンクのうち名指されていないもの（全部名指されていれば、その推薬のタンク全部）。
pub(super) fn pool_for(
    input: &PropulsionInput,
    only: Option<&String>,
    key: &Option<String>,
) -> Vec<usize> {
    let same: Vec<usize> = (0..input.tanks.len())
        .filter(|&j| &key_of(input.tanks[j].propellant.as_ref(), only) == key)
        .collect();
    let free: Vec<usize> = same
        .iter()
        .copied()
        .filter(|&j| !is_named(input, &input.tanks[j].id))
        .collect();
    if free.is_empty() { same } else { free }
}

/// スラスタがこのタンクを名指しているか。
pub(super) fn is_named(input: &PropulsionInput, tank: &str) -> bool {
    input.thruster_tanks.values().any(|t| t == tank)
}
