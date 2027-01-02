//! ある時刻に衛星から見える地上局と、その方向。

use super::{GroundStation, Topocentric};
use crate::earth::{ecef_to_eci, eci_to_ecef};
use crate::ephem::CentralBody;
use crate::math::Vec3;
use crate::time::Epoch;

/// 衛星から見える地上局 1 つ。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StationSight {
    /// 渡した局の並びの番号
    pub station: usize,
    /// 衛星から局への単位ベクトル（ECI）
    pub direction_eci: Vec3,
    /// 局から見た衛星の仰角 [rad]
    pub elevation_rad: f64,
    /// 局と衛星の距離 [m]
    pub range_m: f64,
}

/// 天体 `central` を回る衛星（天体の中心からの位置 `r_eci` [m]）が、時刻 `epoch` に最低仰角以上で見える局のうち、仰角が最も高いもの
/// （同じなら先に並んだ局）。どの局も見えなければ `None`。地球以外の天体では、衛星が天体の陰にある間も見えない
/// （[`super::find_passes`] と同じ条件）。
pub fn station_in_view(
    stations: &[GroundStation],
    central: CentralBody,
    epoch: Epoch,
    r_eci: Vec3,
) -> Option<StationSight> {
    let sat = eci_to_ecef(r_eci + central.position_eci_m(epoch), epoch);
    let mut best: Option<StationSight> = None;
    for (station, s) in stations.iter().enumerate() {
        let topo = Topocentric::new(s);
        let look = topo.look(sat);
        let higher = best.is_none_or(|b| look.elevation_rad > b.elevation_rad);
        let hidden =
            || central != CentralBody::Earth && topo.occultation_margin(central, epoch, sat) < 0.0;
        if look.elevation_rad < s.min_elevation.value() || !higher || hidden() {
            continue;
        }
        let Some(direction) = (topo.pos - sat).normalized() else {
            continue;
        };
        best = Some(StationSight {
            station,
            direction_eci: ecef_to_eci(direction, epoch),
            elevation_rad: look.elevation_rad,
            range_m: look.range_m,
        });
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::earth::geodetic_to_ecef;
    use sat_units::typed::Qty;

    fn station(id: &str, lat_deg: f64, lon_deg: f64) -> GroundStation {
        GroundStation::with_defaults(
            id.to_owned(),
            Qty::from_raw(lat_deg.to_radians()),
            Qty::from_raw(lon_deg.to_radians()),
            None,
            Some(Qty::from_raw(10f64.to_radians())),
        )
    }

    /// 赤道の局の真上の衛星: 局は真下に見え、離れた局より仰角の高い局を選ぶ。反対側の局だけなら見えない。
    #[test]
    fn the_station_with_the_highest_elevation_is_chosen() {
        let epoch = Epoch::from_calendar(2026, 1, 1, 0, 0, 0.0);
        let below = geodetic_to_ecef(0.0, 0.0, 0.0);
        let r = ecef_to_eci(below * (1.0 + 500e3 / below.norm()), epoch);
        let stations = [
            station("FAR", 5.0, 0.0),
            station("BELOW", 0.0, 0.0),
            station("BEHIND", 0.0, 180.0),
        ];
        let seen = station_in_view(&stations, CentralBody::Earth, epoch, r).unwrap();
        assert_eq!(seen.station, 1);
        assert!((seen.direction_eci + r.normalized().unwrap()).norm() < 1e-9);
        assert!((seen.range_m - 500e3).abs() < 1e-3);
        assert!(station_in_view(&stations[2..], CentralBody::Earth, epoch, r).is_none());
    }

    /// 月を回る衛星は、月の手前では見え、月の向こう側では同じ仰角でも見えない。
    #[test]
    fn a_satellite_behind_its_central_body_is_not_seen() {
        let epoch = Epoch::from_calendar(2026, 1, 1, 0, 0, 0.0);
        let moon = CentralBody::Moon.position_eci_m(epoch);
        let toward = moon.normalized().unwrap();
        // 月の真下の経度・緯度の局
        let under = eci_to_ecef(toward, epoch);
        let at = [station(
            "UNDER",
            under.z.asin().to_degrees(),
            under.y.atan2(under.x).to_degrees(),
        )];
        let r = CentralBody::Moon.radius_m() + 100e3;
        let near = station_in_view(&at, CentralBody::Moon, epoch, -toward * r).unwrap();
        assert!(near.direction_eci.dot(-toward) > 0.999);
        assert!(station_in_view(&at, CentralBody::Moon, epoch, toward * r).is_none());
    }
}
