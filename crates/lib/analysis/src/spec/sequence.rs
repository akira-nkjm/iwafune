//! 繰り返すモードの並び（区間の長さの並びを周期で回す）の中の位置。**時刻 t が並びのどの区間にあるかの判断はここだけ**
//! （電力の並びの評価 `power::energy_balance` と、熱の発熱区間 `thermal::transient` が使う）。

/// 区間の終わり（並びの先頭からの経過 [s]、昇順）`ends` を周期 `cycle`（`ends` の最後）で繰り返すとき、
/// 時刻 `t` [s]（並びの先頭を 0 とする）が入る区間の添字。周期で折り返した位相が `end` より小さい最初の区間で、
/// どれにも入らなければ（丸めで位相が周期に届いたとき）最後の区間。区間が無ければ `None`。
pub fn segment_at(ends: impl IntoIterator<Item = f64>, cycle: f64, t: f64) -> Option<usize> {
    let phase = t.rem_euclid(cycle);
    let mut last = None;
    for (i, end) in ends.into_iter().enumerate() {
        if phase < end {
            return Some(i);
        }
        last = Some(i);
    }
    last
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 手計算: 区間 0〜100 s・100〜250 s・250〜300 s の周期 300 s。350 s は位相 50 s で区間 0、
    /// 100 s ちょうどは区間 1、−10 s は位相 290 s で区間 2。区間が無ければ `None`。
    #[test]
    fn position_in_a_repeating_sequence_follows_the_phase() {
        let ends = [100.0, 250.0, 300.0];
        assert_eq!(segment_at(ends, 300.0, 350.0), Some(0));
        assert_eq!(segment_at(ends, 300.0, 100.0), Some(1));
        assert_eq!(segment_at(ends, 300.0, -10.0), Some(2));
        assert_eq!(segment_at([], 300.0, 10.0), None);
    }
}
