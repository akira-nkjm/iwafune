//! 姿勢則の欄の検査（診断にするだけ。矛盾の判断は `AttitudeLawSetting::problems`）。
//! **警告**にする: 姿勢則の種類と欄は 1 つずつ書くので、途中の状態（種類を替えて向け先をまだ書いていない）を
//! 書き込みの拒否にしない。足りない向け先は解析の不足入力（`Context::attitude_law`）が言う。

use super::settings::Scope;
use crate::design::AttitudeLawSetting;

/// 姿勢則 1 つの欄の矛盾を診断にする。`at` は `scope` の中でこの姿勢則の表がある場所のキーの列
/// （解析の設定なら `["law", モード]`、フェーズの上書きなら空）。
pub(super) fn check_law(scope: &mut Scope<'_, '_>, at: &[&str], law: &AttitudeLawSetting) {
    for problem in law.problems() {
        let keys: Vec<&str> = at.iter().copied().chain([problem.key]).collect();
        scope.warning(&keys, "setting.law_key", problem.message);
    }
}
