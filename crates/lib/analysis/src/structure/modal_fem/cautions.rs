//! 結果の注意（`checks`）。モデルの組み方で結果が意味を失う場合に、理由を結果に残す。
//! つながらないパネル（剛体のモードだけが出る原因）と、レールの支持が辺の上でなく最も近い節点を使ったこと（[`super::supports`]）。

use super::input::ModalFemInput;
use super::mesh::{Mesh, merge_tolerance};
use crate::spec::{Check, Verdict, quantity_text};
use sat_units::typed::Length;
use std::collections::HashSet;

/// 判定のキー: ほかのパネル・フレームの部材と節点を共有しないパネルがある。
pub const UNCONNECTED_KEY: &str = "modal_fem_unconnected_panels";

/// ほかのパネルとも、フレームの部材とも節点を共有しないパネルの ID（パネルが 1 枚だけのモデルでは無い）。
pub fn unconnected_panels(mesh: &Mesh) -> Vec<String> {
    if mesh.panels.len() < 2 && mesh.frames.is_empty() {
        return Vec::new();
    }
    let joined: HashSet<usize> = mesh.joints.iter().flat_map(|j| [j.a, j.b]).collect();
    let member_nodes: HashSet<usize> = mesh.members().flat_map(|m| m.nodes).collect();
    mesh.panels
        .iter()
        .enumerate()
        .filter(|(i, p)| !joined.contains(i) && !p.nodes.iter().any(|n| member_nodes.contains(n)))
        .map(|(_, p)| p.id.clone())
        .collect()
}

/// つながらないパネルの注意（無ければ `None`）。許容差の由来（設定か既定か）と、直し方を添える。
pub fn unconnected_check(mesh: &Mesh, input: &ModalFemInput) -> Option<Check> {
    let ids = unconnected_panels(mesh);
    if ids.is_empty() {
        return None;
    }
    let tol = quantity_text::<Length>(merge_tolerance(input));
    let origin = if input.merge_tolerance.is_some() {
        "the `analysis.structure.modal.joint_tolerance` setting"
    } else {
        "the default, from the thickest panel"
    };
    Some(Check::new(
        UNCONNECTED_KEY,
        "Panels not connected to the model",
        Verdict::Warning,
        format!(
            "{} share no node with any other panel or frame member, so they are not joined to the rest of the model and move as loose plates (a model made only of such panels gives rigid-body modes alone). Panel edges join when they lie within the joint tolerance of the neighbour's mid-surface: it is {tol} ({origin}). Close the gap in the placement or raise `analysis.structure.modal.joint_tolerance`",
            ids.join(", "),
        ),
    ))
}
