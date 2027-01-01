//! この文脈で有効な関節の則。**射影が関節（`[joint]`）を読むのはここを通す**（どの則が有効かは `Design::joint_in` が決める）。

use super::Context;
use fune_model::Target;
use fune_model::design::JointSource;
use fune_model::resolve::{JointSi, joint_si};

/// 有効な関節と、その則の書かれた場所。
pub(crate) struct JointInEffect {
    pub(crate) joint: JointSi,
    /// 則（`law`・`track`・`angle`）の欄の対象。軸と範囲は、上書きがあっても部品の欄
    pub(crate) law_at: Target,
}

impl<'a> Context<'a> {
    /// 関節の則をモード `mode` のものにした文脈（無いモードと `None` は、モードの上書きを使わない）。形態と部品の則はそのまま。
    pub(crate) fn with_joint_mode(&self, mode: Option<&str>) -> Self {
        Self {
            joint_mode: Some(mode.and_then(|id| self.mode(id))),
            ..*self
        }
    }

    /// 部品 `id` の有効な関節（関節の無い部品は `None`）。形態はこの文脈の形態、モードは [`Context::with_joint_mode`] のモード、
    /// 指定が無ければケースのモード。打ち上げ向けの解析は形態の姿勢のまま計算し、ここを呼ばない。
    pub(crate) fn joint(&self, id: &str) -> Option<JointInEffect> {
        self.part(id)?.joint.as_ref()?;
        let part = self.design.parts.get(id)?;
        let mode = self.joint_mode.unwrap_or_else(|| self.case_mode());
        let configuration = self.configuration().map(|(id, _)| id);
        let (joint, source) =
            self.design
                .joint_in(part, configuration, mode.map(|m| m.id.as_str()))?;
        let law_at = match source {
            JointSource::Part => Target::Part { id: id.to_owned() },
            JointSource::Mode(mode) => Target::mode(mode, Some(id)),
            JointSource::Configuration(c) => Target::configuration(c, Some(&format!("joint.{id}"))),
        };
        if source != JointSource::Part {
            self.note(law_at.clone());
        }
        Some(JointInEffect {
            joint: joint_si(&joint),
            law_at,
        })
    }
}
