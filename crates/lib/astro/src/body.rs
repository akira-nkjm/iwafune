//! 天体の型と定数（暦の位置計算には依存しない）。
use crate::constants::*;
use serde::{Deserialize, Serialize};
/// 天体。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Body {
    Sun,
    Moon,
    Mercury,
    Venus,
    Mars,
    Jupiter,
    Saturn,
    Uranus,
    Neptune,
}

impl Body {
    /// 重力定数 μ [m³/s²]。
    pub fn gm(self) -> f64 {
        match self {
            Body::Sun => GM_SUN,
            Body::Moon => GM_MOON,
            Body::Mercury => GM_MERCURY,
            Body::Venus => GM_VENUS,
            Body::Mars => GM_MARS,
            Body::Jupiter => GM_JUPITER,
            Body::Saturn => GM_SATURN,
            Body::Uranus => GM_URANUS,
            Body::Neptune => GM_NEPTUNE,
        }
    }
}

/// 軌道の中心天体。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum CentralBody {
    #[default]
    Earth,
    Moon,
    Sun,
    Mercury,
    Venus,
    Mars,
    Jupiter,
    Saturn,
    Uranus,
    Neptune,
}

/// 中心天体で大気・磁場のモデルが使えるか。**0 を返す環境関数の 0 が「無い」のか「モデルが無い」のかを分ける。**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvironmentModel {
    /// モデルがある（地球）
    Modelled,
    /// この天体には（この精度では）無い。0 が物理的に正しい（月の大気・磁場など）
    Absent,
    /// 天体には有るがモデルが無い。0 は正しくない（火星・金星の大気、木星の磁場など）
    NotModelled,
}

impl CentralBody {
    /// 暦の天体（地球は暦の原点なので `None`）。
    pub fn as_body(self) -> Option<Body> {
        match self {
            CentralBody::Earth => None,
            CentralBody::Moon => Some(Body::Moon),
            CentralBody::Sun => Some(Body::Sun),
            CentralBody::Mercury => Some(Body::Mercury),
            CentralBody::Venus => Some(Body::Venus),
            CentralBody::Mars => Some(Body::Mars),
            CentralBody::Jupiter => Some(Body::Jupiter),
            CentralBody::Saturn => Some(Body::Saturn),
            CentralBody::Uranus => Some(Body::Uranus),
            CentralBody::Neptune => Some(Body::Neptune),
        }
    }

    /// 重力定数 μ [m³/s²]。
    pub fn gm(self) -> f64 {
        self.as_body().map_or(MU_EARTH, Body::gm)
    }

    /// 赤道半径 [m]（J2 の基準半径。高度の基準にも使う）。
    pub fn radius_m(self) -> f64 {
        match self {
            CentralBody::Earth => R_EARTH,
            CentralBody::Moon => R_MOON,
            CentralBody::Sun => R_SUN,
            CentralBody::Mercury => R_MERCURY,
            CentralBody::Venus => R_VENUS,
            CentralBody::Mars => R_MARS,
            CentralBody::Jupiter => R_JUPITER,
            CentralBody::Saturn => R_SATURN,
            CentralBody::Uranus => R_URANUS,
            CentralBody::Neptune => R_NEPTUNE,
        }
    }

    /// 親の天体（この天体が回っている天体）。月は地球、地球と惑星は太陽、太陽は `None`。
    /// パッチドコニックの遷移（`transfer::patched_conic`）が親子・兄弟の関係を引く。
    pub fn parent(self) -> Option<CentralBody> {
        match self {
            CentralBody::Sun => None,
            CentralBody::Moon => Some(CentralBody::Earth),
            _ => Some(CentralBody::Sun),
        }
    }

    /// 暦に載っている中心天体のすべて。
    pub const ALL: [CentralBody; 10] = [
        CentralBody::Earth,
        CentralBody::Moon,
        CentralBody::Sun,
        CentralBody::Mercury,
        CentralBody::Venus,
        CentralBody::Mars,
        CentralBody::Jupiter,
        CentralBody::Saturn,
        CentralBody::Uranus,
        CentralBody::Neptune,
    ];

    /// この天体を回る天然衛星（[`CentralBody::parent`] がこの天体の天体）。地球なら月。
    /// 太陽は空。太陽の「子」は惑星で、衛星ではない。
    pub fn natural_satellites(self) -> Vec<CentralBody> {
        if self == CentralBody::Sun {
            return Vec::new();
        }
        Self::ALL
            .into_iter()
            .filter(|b| b.parent() == Some(self))
            .collect()
    }

    /// 設計で使う太陽距離の慣例値 [m]: 地球と月（地球と同じ日心距離）は 1 AU。それ以外は `None`
    /// （日心距離の変化が大きいので、解析が太陽距離か太陽光の強さを入力として求める）。
    pub fn nominal_sun_distance_m(self) -> Option<f64> {
        match self {
            CentralBody::Earth | CentralBody::Moon => Some(AU),
            _ => None,
        }
    }

    /// 設計で使う太陽光の強さの慣例値 [W/m²]（[`CentralBody::nominal_sun_distance_m`] の距離での値）。慣例の距離が無い天体は `None`。
    /// 熱の定常解析の固定の向き（最悪ケース）が太陽光の強さを書かなかったときに使う。
    pub fn nominal_solar_flux_w_m2(self) -> Option<f64> {
        self.nominal_sun_distance_m()
            .map(crate::illumination::solar_flux_w_m2)
    }

    /// 中心天体の既定のアルベド（反射率。地球 [`EARTH_ALBEDO`]、月 [`MOON_ALBEDO`]、太陽は反射が無いので 0）。値を持たない天体は `None`。
    /// **天体ごとの既定のアルベドはここだけ**（熱の外面と電源の太陽電池が使う）。
    pub fn default_albedo(self) -> Option<f64> {
        match self {
            CentralBody::Earth => Some(EARTH_ALBEDO),
            CentralBody::Moon => Some(MOON_ALBEDO),
            CentralBody::Sun => Some(0.0),
            _ => None,
        }
    }

    /// 大気のモデル（[`crate::atmosphere::density_about_kg_m3`]）が使えるか。地球だけがモデルを持つ。
    /// 月・水星は大気が無い（水星の外気圏は無視できる）。それ以外は大気があるがモデルが無い。
    pub fn atmosphere_model(self) -> EnvironmentModel {
        match self {
            CentralBody::Earth => EnvironmentModel::Modelled,
            CentralBody::Moon | CentralBody::Mercury => EnvironmentModel::Absent,
            _ => EnvironmentModel::NotModelled,
        }
    }

    /// 磁場のモデル（[`crate::geomag::field_about_eci_t`]）が使えるか。地球だけがモデルを持つ。
    /// 月・金星・火星は全球の双極子磁場が無い（火星の地殻磁場は無視する）。それ以外は磁場があるがモデルが無い。
    pub fn magnetic_field_model(self) -> EnvironmentModel {
        match self {
            CentralBody::Earth => EnvironmentModel::Modelled,
            CentralBody::Moon | CentralBody::Venus | CentralBody::Mars => EnvironmentModel::Absent,
            _ => EnvironmentModel::NotModelled,
        }
    }

    /// J2（[`CentralBody::radius_m`] を基準半径とする）。
    pub fn j2(self) -> f64 {
        match self {
            CentralBody::Earth => J2_EARTH,
            CentralBody::Moon => J2_MOON,
            CentralBody::Sun => J2_SUN,
            CentralBody::Mercury => J2_MERCURY,
            CentralBody::Venus => J2_VENUS,
            CentralBody::Mars => J2_MARS,
            CentralBody::Jupiter => J2_JUPITER,
            CentralBody::Saturn => J2_SATURN,
            CentralBody::Uranus => J2_URANUS,
            CentralBody::Neptune => J2_NEPTUNE,
        }
    }
}
