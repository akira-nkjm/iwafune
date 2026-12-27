//! 地球の海岸線（図に描くためだけの粗いデータ。解析には使わない）。出典はデータファイルの先頭に書いてある。

use std::sync::OnceLock;

const DATA: &str = include_str!("../../data/coastline_110m.txt");

/// 地球の海岸線の折れ線（経度 [deg]、緯度 [deg]。東と北が正、経度は −180〜180、0.1° に丸めてある）。
/// どの折れ線も経度 ±180° をまたがない（地図にそのまま引ける）。
pub fn coastline_deg() -> &'static [Vec<[f64; 2]>] {
    static LINES: OnceLock<Vec<Vec<[f64; 2]>>> = OnceLock::new();
    LINES.get_or_init(|| {
        DATA.lines()
            .filter(|l| !l.starts_with('#'))
            .map(|l| l.split_whitespace().filter_map(point).collect())
            .collect()
    })
}

/// `経度,緯度`（0.1° 単位の整数）を度にする。
fn point(text: &str) -> Option<[f64; 2]> {
    let (lon, lat) = text.split_once(',')?;
    let deg = |t: &str| t.parse::<i32>().ok().map(|v| f64::from(v) / 10.0);
    Some([deg(lon)?, deg(lat)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ファイルのすべての点が読めて、経度・緯度の範囲に入り、隣り合う点が離れない（±180° をまたぐ線が無い）。
    #[test]
    fn every_point_is_read_and_no_line_crosses_the_antimeridian() {
        let written: usize = DATA
            .lines()
            .filter(|l| !l.starts_with('#'))
            .map(|l| l.split_whitespace().count())
            .sum();
        let lines = coastline_deg();
        assert_eq!(lines.iter().map(Vec::len).sum::<usize>(), written);
        for line in lines {
            assert!(line.len() > 1);
            for [lon, lat] in line {
                assert!(lon.abs() <= 180.0 && lat.abs() < 90.0, "{lon} {lat}");
            }
            for w in line.windows(2) {
                assert!((w[0][0] - w[1][0]).abs() < 30.0, "{w:?}");
            }
        }
    }

    /// よく知られた岬の近くに海岸線がある（経度と緯度の取り違え・符号の誤りを見つける）。1:110m の簡略化を見込んで 1.5°。
    #[test]
    fn known_capes_are_on_the_coast() {
        for (name, lon, lat) in [
            ("Cape Agulhas", 20.0, -34.8),
            ("Cape Horn", -67.3, -56.0),
            ("Cape Comorin", 77.5, 8.1),
            ("Lizard Point", -5.2, 50.0),
        ] {
            let near = coastline_deg()
                .iter()
                .flatten()
                .map(|p| (p[0] - lon).hypot(p[1] - lat))
                .fold(f64::INFINITY, f64::min);
            assert!(near < 1.5, "{name}: {near}");
        }
    }
}
