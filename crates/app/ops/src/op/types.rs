//! [`super::Op`] の変種が使う小さな型（図のノードの位置・モード表のセル・モードの移動先）。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// 図のノード 1 つの位置と大きさ（画面の整数座標）。`id` は部品・グループ・ネットの ID。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ViewNodePos {
    pub id: String,
    pub x: i32,
    pub y: i32,
    #[serde(default)]
    pub w: Option<i32>,
    #[serde(default)]
    pub h: Option<i32>,
}

/// モード表の 1 セル。`state` が None なら行を消す。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ModeCell {
    pub mode: String,
    pub part: String,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub duty: BTreeMap<String, f64>,
    #[serde(default)]
    pub active: Option<u32>,
    #[serde(default)]
    pub spare_state: Option<String>,
    #[serde(default)]
    pub eclipse: bool,
}

/// モードの移動先。相対指定は CLI と GUI とで同じ意味を持つ。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ModePosition {
    /// 指定モードの直前。
    Before(String),
    /// 指定モードの直後。
    After(String),
    /// 先頭。
    First,
    /// 末尾。
    Last,
}
