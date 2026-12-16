//! 名前付きの次元の別名（`Length`・`Power` など）。次元の指数の組はここだけに書く。

use super::private::{Dim, Rat};
use typenum::{N1, N2, N3, P1, P2, P3, P4, Z0};

type Zero = Rat<Z0, P1>;
type One = Rat<P1, P1>;
type Two = Rat<P2, P1>;
type Three = Rat<P3, P1>;
type Four = Rat<P4, P1>;
type NegativeOne = Rat<N1, P1>;
type NegativeTwo = Rat<N2, P1>;
type NegativeThree = Rat<N3, P1>;
type Half = Rat<P1, P2>;
type NegativeHalf = Rat<N1, P2>;
type NegativeThreeHalves = Rat<N3, P2>;

// rustdoc の公開宣言に読みやすい名前を残すため、各公開名は非表示の別名を経由する。
// 安定版 Rust でこの構成を使うと、生成した文書に typenum の実装が展開されない。
#[doc(hidden)]
pub type __Dimensionless = Dim<Zero, Zero, Zero, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __Length = Dim<One, Zero, Zero, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __Mass = Dim<Zero, One, Zero, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __Time = Dim<Zero, Zero, One, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __ElectricCurrent = Dim<Zero, Zero, Zero, One, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __Temperature = Dim<Zero, Zero, Zero, Zero, One, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __AmountOfSubstance = Dim<Zero, Zero, Zero, Zero, Zero, One, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __LuminousIntensity = Dim<Zero, Zero, Zero, Zero, Zero, Zero, One, Zero, Zero>;
#[doc(hidden)]
pub type __Angle = Dim<Zero, Zero, Zero, Zero, Zero, Zero, Zero, One, Zero>;
#[doc(hidden)]
pub type __Information = Dim<Zero, Zero, Zero, Zero, Zero, Zero, Zero, Zero, One>;
#[doc(hidden)]
pub type __Frequency = Dim<Zero, Zero, NegativeOne, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __InverseSquareTime = Dim<Zero, Zero, NegativeTwo, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __Velocity = Dim<One, Zero, NegativeOne, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __Acceleration = Dim<One, Zero, NegativeTwo, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __AngularVelocity = Dim<Zero, Zero, NegativeOne, Zero, Zero, Zero, Zero, One, Zero>;
#[doc(hidden)]
pub type __Force = Dim<One, One, NegativeTwo, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __Energy = Dim<Two, One, NegativeTwo, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __Torque = Dim<Two, One, NegativeTwo, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __MomentOfInertia = Dim<Two, One, Zero, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __AngularMomentum = Dim<Two, One, NegativeOne, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __Power = Dim<Two, One, NegativeThree, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __Voltage = Dim<Two, One, NegativeThree, NegativeOne, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __MagneticFluxDensity =
    Dim<Zero, One, NegativeTwo, NegativeOne, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __MagneticDipoleMoment = Dim<Two, Zero, Zero, One, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __Area = Dim<Two, Zero, Zero, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __MassDensity = Dim<NegativeThree, One, Zero, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __MassFlowRate = Dim<Zero, One, NegativeOne, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __Pressure = Dim<NegativeOne, One, NegativeTwo, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __GravitationalParameter =
    Dim<Three, Zero, NegativeTwo, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __SquareRootTime = Dim<Zero, Zero, Half, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __SquareRootFrequency = Dim<Zero, Zero, NegativeHalf, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __AccelerationNoiseDensity =
    Dim<One, Zero, NegativeThreeHalves, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __AngularRandomWalk = Dim<Zero, Zero, NegativeHalf, Zero, Zero, Zero, Zero, One, Zero>;
#[doc(hidden)]
pub type __ElectricCharge = Dim<Zero, Zero, One, One, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __Volume = Dim<Three, Zero, Zero, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __ThermalConductance =
    Dim<Two, One, NegativeThree, Zero, NegativeOne, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __ThermalConductivity =
    Dim<One, One, NegativeThree, Zero, NegativeOne, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __HeatTransferCoefficient =
    Dim<Zero, One, NegativeThree, Zero, NegativeOne, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __SpecificHeatCapacity =
    Dim<Two, Zero, NegativeTwo, Zero, NegativeOne, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __SpecificEnergy = Dim<Two, Zero, NegativeTwo, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __Irradiance = Dim<Zero, One, NegativeThree, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __DataRate = Dim<Zero, Zero, NegativeOne, Zero, Zero, Zero, Zero, Zero, One>;
#[doc(hidden)]
pub type __SolidAngle = Dim<Zero, Zero, Zero, Zero, Zero, Zero, Zero, Two, Zero>;
#[doc(hidden)]
pub type __LuminousFlux = Dim<Zero, Zero, Zero, Zero, Zero, Zero, One, Two, Zero>;
#[doc(hidden)]
pub type __Illuminance = Dim<NegativeTwo, Zero, Zero, Zero, Zero, Zero, One, Two, Zero>;
#[doc(hidden)]
pub type __Resistance = Dim<Two, One, NegativeThree, NegativeTwo, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __Capacitance = Dim<NegativeTwo, NegativeOne, Four, Two, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __Inductance = Dim<Two, One, NegativeTwo, NegativeTwo, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __Conductance = Dim<NegativeTwo, NegativeOne, Three, Two, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __MagneticFlux = Dim<Two, One, NegativeTwo, NegativeOne, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __AbsorbedDose = Dim<Two, Zero, NegativeTwo, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __AbsorbedDoseRate = Dim<Two, Zero, NegativeThree, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __ParticleFlux = Dim<NegativeTwo, Zero, NegativeOne, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __ParticleFluence = Dim<NegativeTwo, Zero, Zero, Zero, Zero, Zero, Zero, Zero, Zero>;
#[doc(hidden)]
pub type __Impulse = Dim<One, One, NegativeOne, Zero, Zero, Zero, Zero, Zero, Zero>;

/// 無次元量の次元（`1`）。
pub type Dimensionless = __Dimensionless;
/// 長さの次元（`L`、例 `m`）。
pub type Length = __Length;
/// 質量の次元（`M`、例 `kg`）。
pub type Mass = __Mass;
/// 時間の次元（`T`、例 `s`）。
pub type Time = __Time;
/// 電流の次元（`I`、例 `A`）。
pub type ElectricCurrent = __ElectricCurrent;
/// 熱力学温度の次元（`K`）。
pub type Temperature = __Temperature;
/// 温度差の次元（`K`）。
///
/// **[`Temperature`] と次元が同一**（差は絶対温度と同じ SI の K）。同じ型のエイリアスなので取り違えはコンパイル時には弾けない。
/// 違いは表示（絶対温度は `degC`、差は 273.15 を引かず `K`）だけで、`Qty<TemperatureDifference>` の欄は
/// `TemperatureDifferenceKind::serialize` で種類を記録し、整形には `TemperatureDifferenceKind` を渡す。
pub type TemperatureDifference = __Temperature;
/// 物質量の次元（`mol`）。
pub type AmountOfSubstance = __AmountOfSubstance;
/// 光度の次元（`cd`）。
pub type LuminousIntensity = __LuminousIntensity;
/// 角度の次元（`rad`）。無次元比と区別する。
pub type Angle = __Angle;
/// 情報量の次元（`bit`）。無次元比と区別する。
pub type Information = __Information;
/// 周波数の次元（`T^-1`、例 `Hz`）。
pub type Frequency = __Frequency;
/// 時間の二乗の逆数の次元（`T^-2`、例 `s^-2`）。
pub type InverseSquareTime = __InverseSquareTime;
/// 速度の次元（`L T^-1`、例 `m/s`）。
pub type Velocity = __Velocity;
/// 加速度の次元（`L T^-2`、例 `m/s^2`）。
pub type Acceleration = __Acceleration;
/// 角速度の次元（`Angle T^-1`、例 `rad/s`）。
pub type AngularVelocity = __AngularVelocity;
/// 力の次元（`M L T^-2`、例 `N`）。
pub type Force = __Force;
/// エネルギーの次元（`M L^2 T^-2`、例 `J`）。
///
/// **[`Torque`] と次元が同一**（SI では rad は無次元なので `J` と `N*m` は同じ次元）。
/// 次元検査はこの 2 つを区別しない。使い分けは単位の綴り（`J` と `N*m`）で担保する。
pub type Energy = __Energy;
/// トルクの次元（`M L^2 T^-2`、例 `N*m`）。
///
/// **[`Energy`] と次元が同一**。`Torque` と `Energy` は同じ型のエイリアスなので、
/// コンパイル時にも実行時にも取り違えは弾けない。読み手への意図表明として使い分ける。
pub type Torque = __Torque;
/// 慣性モーメントの次元（`M L^2`、例 `kg*m^2`）。
pub type MomentOfInertia = __MomentOfInertia;
/// 角運動量の次元（`M L^2 T^-1`、例 `N*m*s`）。
pub type AngularMomentum = __AngularMomentum;
/// 電力・仕事率の次元（`M L^2 T^-3`、例 `W`）。
pub type Power = __Power;
/// 電位差の次元（`M L^2 T^-3 I^-1`、例 `V`）。
pub type Voltage = __Voltage;
/// 磁束密度の次元（`M T^-2 I^-1`）。
pub type MagneticFluxDensity = __MagneticFluxDensity;
/// 磁気双極子モーメントの次元（`I L^2`、例 `A*m^2`）。
pub type MagneticDipoleMoment = __MagneticDipoleMoment;
/// 面積の次元（`L^2`、例 `m^2`）。
pub type Area = __Area;
/// 質量密度の次元（`M L^-3`、例 `kg/m^3`）。
pub type MassDensity = __MassDensity;
/// 質量流量の次元（`M T^-1`、例 `kg/s`）。
pub type MassFlowRate = __MassFlowRate;
/// 圧力の次元（`M L^-1 T^-2`、例 `Pa`）。
pub type Pressure = __Pressure;
/// 標準重力パラメータの次元（`L^3 T^-2`、例 `m^3/s^2`）。
pub type GravitationalParameter = __GravitationalParameter;
/// 時間の平方根の次元（`T^1/2`、例 `s^(1/2)`）。
pub type SquareRootTime = __SquareRootTime;
/// 周波数の平方根の次元（`T^-1/2`、例 `Hz^(1/2)`）。
pub type SquareRootFrequency = __SquareRootFrequency;
/// 加速度雑音密度の次元（`L T^-3/2`、例 `m/s^2/Hz^(1/2)`）。
///
/// 慣行の `µg/√Hz` の `g` は重力加速度だが、[`crate::parse_unit`] の `g` はグラム。
/// 綴るときは `ug0/Hz^(1/2)` と書く（`ug/Hz^(1/2)` は質量になり次元が合わない）。
pub type AccelerationNoiseDensity = __AccelerationNoiseDensity;
/// 角度ランダムウォークの次元（`Angle T^-1/2`、例 `deg/h^(1/2)`）。
///
/// 慣行の `deg/√hr` は `√` を文法に持たないので `deg/h^(1/2)` と綴る。
pub type AngularRandomWalk = __AngularRandomWalk;
/// 電荷の次元（`T I`、例 `C`）。
pub type ElectricCharge = __ElectricCharge;
/// 体積の次元（`L^3`、例 `m^3`）。
pub type Volume = __Volume;
/// 熱コンダクタンスの次元（`M L^2 T^-3 K^-1`、例 `W/K`）。
pub type ThermalConductance = __ThermalConductance;
/// 熱伝導率の次元（`L M T^-3 K^-1`、例 `W/(m*K)`）。材料の熱の伝わりやすさを表す。
pub type ThermalConductivity = __ThermalConductivity;
/// 熱伝達率の次元（`M T^-3 K^-1`、例 `W/(m^2*K)`）。接触面積当たりの熱コンダクタンス。
pub type HeatTransferCoefficient = __HeatTransferCoefficient;
/// 比熱容量の次元（`L^2 T^-2 K^-1`、例 `J/(kg*K)`）。
pub type SpecificHeatCapacity = __SpecificHeatCapacity;
/// 比エネルギーの次元（`L^2 T^-2`、例 `J/kg`・`km^2/s^2`）。惑星間出発の特性エネルギー C3 などに使う。
/// [`AbsorbedDose`]（Gy = J/kg）と指数が同じで、次元から名前を引くと `SpecificEnergy` になる。
pub type SpecificEnergy = __SpecificEnergy;
/// 放射照度の次元（`M T^-3`、例 `W/m^2`）。
pub type Irradiance = __Irradiance;
/// データレートの次元（`Information T^-1`、例 `bit/s`）。
pub type DataRate = __DataRate;
/// 立体角の次元（`Angle^2`、例 `sr`）。
pub type SolidAngle = __SolidAngle;
/// 光束の次元（`J Angle^2`、例 `lm`）。
pub type LuminousFlux = __LuminousFlux;
/// 照度の次元（`J Angle^2 L^-2`、例 `lx`）。
pub type Illuminance = __Illuminance;
/// 電気抵抗の次元（`M L^2 T^-3 I^-2`、例 `ohm`）。
pub type Resistance = __Resistance;
/// 静電容量の次元（`M^-1 L^-2 T^4 I^2`、例 `F`）。
pub type Capacitance = __Capacitance;
/// インダクタンスの次元（`M L^2 T^-2 I^-2`、例 `H`）。
pub type Inductance = __Inductance;
/// 電気コンダクタンスの次元（`M^-1 L^-2 T^3 I^2`、例 `S`）。
pub type Conductance = __Conductance;
/// 磁束の次元（`M L^2 T^-2 I^-1`、例 `Wb`）。
pub type MagneticFlux = __MagneticFlux;
/// 吸収線量の次元（`L^2 T^-2`、例 `Gy`）。
///
/// `Gy`（吸収線量）と `Sv`（線量当量）はどちらも `J/kg` で、速度の 2 乗・比エネルギーとも
/// 次元が同一。次元検査はこれらを区別しない。線量当量用の別名は置かず、使い分けは単位の
/// 綴りで担保する。
/// 表示（型から名前を引く）には `AbsorbedDoseKind` を使う（次元の型からは `SpecificEnergy` になり km²/s² で出る）。
pub type AbsorbedDose = __AbsorbedDose;
/// 吸収線量率の次元（`L^2 T^-3`、例 `Gy/yr`）。軌道上の放射線環境の評価に使う。
pub type AbsorbedDoseRate = __AbsorbedDoseRate;
/// 粒子フラックスの次元（`L^-2 T^-1`、例 `cm^-2/s`）。捕捉粒子の全方向フラックスなどを表す。
pub type ParticleFlux = __ParticleFlux;
/// 粒子フルエンスの次元（`L^-2`、例 `cm^-2`）。粒子フラックスの時間積分。
pub type ParticleFluence = __ParticleFluence;
/// 力積（運動量）の次元（`M L T^-1`、例 `N*s`）。推進の総インパルスや最小インパルスビットに使う。
pub type Impulse = __Impulse;
