//! 表・図の見出しと注記の日本語・英語の対。**書き出す文言はここだけ**（設計データの名前・解析の表示名は service が渡す）。
//! 画面や解析の語彙に同じ語がある場合（回線の向き・「その他」など）はそちらの表示名を使い、ここには足さない。
//! 文言の `{}` は引数で順に置き換える（[`tr`]）。

use crate::model::Lang;

/// 文言の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Text {
    // 共通
    Item,
    Quantity,
    Parameter,
    Value,
    Unit,
    Node,
    Component,
    Minimum,
    Maximum,
    Verdict,
    VerdictOk,
    VerdictWarning,
    VerdictViolation,
    CaseDefault,
    NotAvailable,
    ModelRevision,
    SignificantFigures,
    // 質量表
    MassCaption,
    UnitMass,
    Mass,
    Growth,
    MassWithGrowth,
    Subtotal,
    TotalDry,
    Limit,
    SystemMargin,
    Margin,
    Propellant,
    HarnessAllowance,
    Harness,
    TotalWet,
    MassNote,
    // モードごとの電力表
    PowerCaption,
    TotalWithoutMargin,
    TotalWithMargin,
    EclipseWithoutMargin,
    EclipseWithMargin,
    PeakWithMargin,
    PowerNote,
    // 回線バジェット
    LinkInputCaption,
    LinkResultCaption,
    Frequency,
    TxPower,
    TxGain,
    TxLoss,
    RxGain,
    RxLoss,
    NoiseTemperature,
    RxGOverT,
    AtmosphericLoss,
    PolarizationLoss,
    PointingLoss,
    OtherLoss,
    DataRate,
    RequiredEbN0,
    Altitude,
    Elevation,
    SlantRange,
    RangeMin,
    LightTime,
    Eirp,
    Fspl,
    ExtraLoss,
    GOverT,
    CN0,
    EbN0,
    LinkMargin,
    MaxDataRate,
    Pfd,
    PfdLimit,
    PfdMargin,
    PfdUnit,
    RequiredMargin,
    LinkNote,
    // 温度
    ThermalCaption,
    AllowableRange,
    ThermalNote,
    ThermalHistoryCaption,
    PowerHistoryCaption,
    PowerHistoryFirstMode,
    Time,
    Temperature,
    Power,
    StateOfCharge,
    Generation,
    Load,
    ChargePower,
    DischargePower,
    Eclipse,
    AllowableLegend,
    RangeStorage,
    RangeOperating,
    RangePerformance,
    ValueMassTotal,
    ValueMassLimit,
    ValueMassMargin,
    // 軌道と地上軌跡の図
    OrbitCaption,
    GroundTrackCaption,
    DesignOrbit,
    Longitude,
    Latitude,
    DistanceFromCentre,
    OrbitViewNote,
    EclipticViewNote,
    OnePeriodNote,
    CoarsePathNote,
    NotDrawnNote,
    CoastlineNote,
    MarkDeparture,
    MarkFlyby,
    MarkArrival,
    // 電源のチャンネル
    ChannelsCaption,
    ChannelsCaptionNone,
    Channel,
    Voltage,
    ConnectedTo,
    NominalPower,
    MaximumPower,
    Remarks,
    Regulated,
    Unregulated,
    ChannelFree,
    ChannelNoLoad,
    ChannelDownstream,
    ChannelsNote,
    ChannelsUncounted,
    ChannelsShared,
    ChannelsNoPower,
    ChannelsUndecided,
    // 関節
    JointsCaption,
    JointMassCaption,
    JointPart,
    JointInConfiguration,
    JointInMode,
    JointAxis,
    JointLaw,
    JointTarget,
    JointRange,
    JointRangeAndRate,
    JointUsed,
    JointLawSunTracking,
    JointLawStationTracking,
    JointLawFixed,
    JointFree,
    JointSmallest,
    JointLargest,
    JointSwept,
    JointsCombined,
    JointInertia,
    JointCentreOfMass,
    JointPrincipalMoment,
    JointPrincipalChange,
    JointsNote,
    JointMassNote,
    JointAngle,
    JointAngleCaption,
    JointAngleNote,
    JointAngleNoteOneOff,
    JointRangeLegend,
    UnloadingUncounted,
    HarnessUncounted,
    ExampleMass,
    ExampleModePower,
    ExamplePowerChannels,
    ExampleLinkBudget,
    ExampleThermalResult,
    ExampleThermalHistory,
    ExamplePowerHistory,
    ExampleOrbit,
    ExampleGroundTrack,
    ExampleJoints,
}

/// （日本語, 英語）。
fn pair(t: Text) -> (&'static str, &'static str) {
    use Text::*;
    match t {
        Item => ("項目", "Item"),
        Quantity => ("数量", "Qty"),
        Parameter => ("項目", "Parameter"),
        Value => ("値", "Value"),
        Unit => ("単位", "Unit"),
        Node => ("節点", "Node"),
        Component => ("機器", "Component"),
        Minimum => ("最低", "Min"),
        Maximum => ("最高", "Max"),
        Verdict => ("判定", "Verdict"),
        VerdictOk => ("適合", "OK"),
        VerdictWarning => ("注意", "Warning"),
        VerdictViolation => ("不適合", "Violation"),
        CaseDefault => ("既定のケース", "default case"),
        NotAvailable => ("算出できません: {}", "Not available: {}"),
        ModelRevision => ("モデルの revision: {}", "Model revision: {}"),
        SignificantFigures => (
            "数値は有効数字 {} 桁。",
            "Values are given to {} significant figures.",
        ),
        MassCaption => ("質量バジェット", "Mass budget"),
        UnitMass => ("単体質量", "Unit mass"),
        Mass => ("質量", "Mass"),
        Growth => ("成長余裕", "Growth"),
        MassWithGrowth => ("余裕込み質量", "Mass with growth"),
        Subtotal => ("{} 小計", "{} subtotal"),
        TotalDry => (
            "合計（乾燥・成長余裕込み）",
            "Total (dry, with growth margin)",
        ),
        Limit => ("上限", "Limit"),
        SystemMargin => (
            "システムマージン（上限に対する割合 {}）",
            "System margin ({} of the limit)",
        ),
        Margin => ("余裕", "Margin"),
        HarnessAllowance => ("ハーネスの暫定見積もり", "Harness allowance"),
        Harness => ("ハーネス", "Harness"),
        Propellant => ("推薬", "Propellant"),
        TotalWet => ("合計（推薬込み）", "Total (wet)"),
        MassNote => (
            "質量は成長余裕（成熟度ごと）を含む。余裕は上限からシステムマージンを引いた量との差。推薬には成長余裕を掛けない。",
            "Masses include the growth margin set per maturity. The margin is measured against the limit less the system margin. No growth margin is applied to propellant.",
        ),
        PowerCaption => ("モードごとの消費電力", "Power consumption by mode"),
        TotalWithoutMargin => ("合計（余裕なし）", "Total (without margin)"),
        TotalWithMargin => ("合計（成長余裕込み）", "Total (with growth margin)"),
        EclipseWithoutMargin => ("蝕中の合計（余裕なし）", "Eclipse total (without margin)"),
        EclipseWithMargin => (
            "蝕中の合計（成長余裕込み）",
            "Eclipse total (with growth margin)",
        ),
        PeakWithMargin => ("ピーク（成長余裕込み）", "Peak (with growth margin)"),
        PowerNote => (
            "機器の欄は成長余裕を含まない平均消費電力（括弧内は状態と割合）。合計は余裕なしと成長余裕込みの両方を示す。",
            "Component cells are mean power without growth margin (state and time fraction in brackets). Totals are given both without and with the growth margin.",
        ),
        LinkInputCaption => ("回線バジェットの入力: {}", "Link budget inputs: {}"),
        LinkResultCaption => ("回線バジェットの結果: {}", "Link budget results: {}"),
        Frequency => ("周波数", "Frequency"),
        TxPower => ("送信電力", "Tx power"),
        TxGain => ("送信アンテナ利得", "Tx antenna gain"),
        TxLoss => ("送信側の損失", "Tx loss"),
        RxGain => ("受信アンテナ利得", "Rx antenna gain"),
        RxLoss => ("受信側の損失", "Rx loss"),
        NoiseTemperature => ("システム雑音温度", "System noise temperature"),
        RxGOverT => ("受信 G/T（与えられた値）", "Rx G/T (given)"),
        AtmosphericLoss => ("大気損失", "Atmospheric loss"),
        PolarizationLoss => ("偏波損失", "Polarization loss"),
        PointingLoss => ("指向損失", "Pointing loss"),
        OtherLoss => ("その他の損失", "Other loss"),
        DataRate => ("データレート", "Data rate"),
        RequiredEbN0 => ("所要 Eb/N0", "Required Eb/N0"),
        Altitude => ("高度", "Altitude"),
        Elevation => ("仰角", "Elevation"),
        SlantRange => ("斜距離", "Slant range"),
        RangeMin => ("最小の距離", "Minimum distance"),
        LightTime => (
            "光の片道時間（最大の距離）",
            "One-way light time (maximum distance)",
        ),
        Eirp => ("EIRP", "EIRP"),
        Fspl => ("自由空間損失", "Free-space loss"),
        ExtraLoss => ("そのほかの経路損失", "Other path losses"),
        GOverT => ("受信 G/T", "Rx G/T"),
        CN0 => ("C/N0", "C/N0"),
        EbN0 => ("Eb/N0", "Eb/N0"),
        LinkMargin => ("回線余裕", "Link margin"),
        MaxDataRate => (
            "要求余裕で通せる最大データレート",
            "Maximum data rate at the required margin",
        ),
        Pfd => (
            "地表の電力束密度（PFD）",
            "Power flux density at the ground (PFD)",
        ),
        PfdLimit => ("PFD の限度", "PFD limit"),
        PfdMargin => ("PFD の余裕", "PFD margin"),
        PfdUnit => (
            "dBW/m²（基準帯域あたり）",
            "dBW/m² (per reference bandwidth)",
        ),
        RequiredMargin => ("要求余裕", "Required margin"),
        LinkNote => (
            "回線余裕 = Eb/N0 − 所要 Eb/N0。判定は要求余裕に対して行う。",
            "Link margin = Eb/N0 minus required Eb/N0. The verdict is against the required margin.",
        ),
        ThermalCaption => ("温度解析の結果（{}）", "Thermal analysis results ({})"),
        AllowableRange => ("許容範囲（{}）", "Allowable range ({})"),
        ThermalNote => (
            "ケースの列は定常解析の節点温度。最低・最高はケース全体の範囲。判定には不確かさ {} と注意の帯 {} を含む。",
            "Case columns are steady-state node temperatures. Min and max span all cases. Verdicts include an uncertainty of {} and a warning band of {}.",
        ),
        ThermalHistoryCaption => (
            "節点温度の時間変化（{}）",
            "Node temperatures over time ({})",
        ),
        PowerHistoryCaption => (
            "発電・消費電力と電池の充電状態の時間変化（{}）",
            "Generation, load and battery state of charge over time ({})",
        ),
        PowerHistoryFirstMode => (
            "{}。モードが複数あるため、先頭のモード（{}）だけを描いています",
            "{}. The case has several modes; only the first mode ({}) is drawn",
        ),
        Time => ("経過時間", "Elapsed time"),
        Temperature => ("温度", "Temperature"),
        Power => ("電力", "Power"),
        StateOfCharge => ("充電状態", "State of charge"),
        Generation => ("発電", "Generation"),
        Load => ("消費", "Load"),
        ChargePower => ("充電", "Charge"),
        DischargePower => ("放電", "Discharge"),
        Eclipse => ("蝕", "Eclipse"),
        AllowableLegend => ("許容範囲（{}）: {}", "Allowable range ({}): {}"),
        RangeStorage => ("保管", "storage"),
        RangeOperating => ("動作", "operating"),
        RangePerformance => ("性能", "performance"),
        ValueMassTotal => (
            "質量の合計（乾燥・成長余裕込み）",
            "Total dry mass with growth margin",
        ),
        ValueMassLimit => ("質量の上限", "Mass limit"),
        ValueMassMargin => ("質量の余裕", "Mass margin"),
        OrbitCaption => ("軌道（中心天体: {}）", "Orbits (central body: {})"),
        GroundTrackCaption => ("地上軌跡（{}）", "Ground tracks ({})"),
        DesignOrbit => ("設計の軌道", "Design orbit"),
        Longitude => ("経度", "Longitude"),
        Latitude => ("緯度", "Latitude"),
        DistanceFromCentre => ("中心からの距離", "Distance from the centre"),
        OrbitViewNote => (
            "J2000 平均赤道の慣性座標を決まった向きから見た平行投影（上が地球の北）。点線は天体に隠れる部分。",
            "Parallel projection of the J2000 mean equatorial inertial frame from a fixed direction (the north of the Earth is up). The dotted parts are behind the body.",
        ),
        EclipticViewNote => (
            "J2000 平均黄道面への射影（黄道の北から見る）。破線は惑星の軌道。天体の大きさは縮尺どおりではない。",
            "Projection on the J2000 mean ecliptic plane, seen from the ecliptic north. The dashed lines are the orbits of the planets. The bodies are not drawn to scale.",
        ),
        OnePeriodNote => (
            "周期的な軌道は 1 周分を描く: {}",
            "One revolution is drawn for a periodic orbit: {}",
        ),
        CoarsePathNote => (
            "周回が多いので点の間隔（中心から見た角）を広げて描くフェーズ: {}",
            "Phases with many revolutions, drawn with points further apart (angle seen from the centre): {}",
        ),
        NotDrawnNote => (
            "軌道を作れず描いていないフェーズ: {}",
            "Phases not drawn because their orbit cannot be built: {}",
        ),
        CoastlineNote => (
            "海岸線は Natural Earth 1:110m。",
            "Coastlines: Natural Earth 1:110m.",
        ),
        MarkDeparture => ("{}: 出発（{}）", "{}: departure ({})"),
        MarkFlyby => ("{}: 通過（{}）", "{}: flyby ({})"),
        MarkArrival => ("{}: 到着（{}）", "{}: arrival ({})"),
        ChannelsCaption => (
            "電源のチャンネルの割り当て（{}）",
            "Power channel assignment ({})",
        ),
        ChannelsCaptionNone => ("電源のチャンネルの割り当て", "Power channel assignment"),
        Channel => ("CH", "CH"),
        Voltage => ("電圧", "Voltage"),
        ConnectedTo => ("接続先", "Connected to"),
        NominalPower => ("ノミナル", "Nominal"),
        MaximumPower => ("最大", "Max"),
        Remarks => ("補足", "Remarks"),
        Regulated => ("安定化", "regulated"),
        Unregulated => ("非安定化", "unregulated"),
        ChannelFree => ("（空き）", "(free)"),
        ChannelNoLoad => ("（接続先なし）", "(nothing connected)"),
        ChannelDownstream => ("その先: {}", "Downstream: {}"),
        ChannelsNote => (
            "消費電力は接続先とその先の部品の合計で、成長余裕を含まない。ノミナルはモードごとの平均の最大、最大は 1 つのモードで同時に取りうる最大。",
            "Power is the sum over the connected parts and the parts they feed, without growth margin. Nominal: the largest mode average; Max: the largest simultaneous load within one mode.",
        ),
        ChannelsUncounted => (
            "消費電力に数えていない部品（電力の値か、モードの割り当てが無い）: {}。",
            "Not counted in the power (no power value, or not assigned in every mode): {}.",
        ),
        ChannelsShared => (
            "複数のチャンネルから給電される部品は、それぞれのチャンネルに全量を数えている: {}。",
            "Fed by several channels and counted in full on each: {}.",
        ),
        ChannelsNoPower => (
            "消費電力は算出できません: {}。",
            "The power is not available: {}.",
        ),
        ChannelsUndecided => (
            "ネットに供給元が書かれていないため、載せていないポート: {}。",
            "Ports left out because their net has no source: {}.",
        ),
        JointsCaption => ("関節（{}）", "Joints ({})"),
        JointMassCaption => (
            "関節の可動範囲での重心と主慣性モーメントの範囲",
            "Centre of mass and principal moments over the joint range",
        ),
        ExampleMass => ("質量", "Mass"),
        ExampleModePower => ("モード別の電力", "Power by mode"),
        ExampleLinkBudget => ("リンクバジェット", "Link budget"),
        ExampleThermalResult => ("熱解析の結果", "Thermal results"),
        ExampleThermalHistory => ("温度履歴", "Temperature history"),
        ExamplePowerHistory => ("電力とバッテリーの履歴", "Power and battery history"),
        ExampleOrbit => ("軌道", "Orbits"),
        ExampleGroundTrack => ("地上軌跡", "Ground tracks"),
        ExamplePowerChannels => ("電源のチャンネル", "Power channels"),
        ExampleJoints => ("関節", "Joints"),
        JointPart => ("部品", "Part"),
        JointInConfiguration => ("{}（形態 {}）", "{} (configuration {})"),
        JointInMode => ("{}（モード {}）", "{} (mode {})"),
        JointAxis => ("軸（部品の座標系）", "Axis (part frame)"),
        JointLaw => ("則", "Law"),
        JointTarget => ("向ける方向 / 固定角", "Tracked direction / fixed angle"),
        JointRange => ("可動範囲", "Range"),
        JointRangeAndRate => ("{}（最大 {}）", "{} (at most {})"),
        JointUsed => ("この軌道で使う角度", "Angle used over the orbit"),
        JointLawSunTracking => ("太陽追尾", "Sun tracking"),
        JointLawStationTracking => ("地上局追尾", "Ground station tracking"),
        JointLawFixed => ("固定", "Fixed"),
        JointFree => ("制限なし（全周）", "free (full turn)"),
        JointSmallest => ("最小", "Min"),
        JointLargest => ("最大", "Max"),
        JointSwept => (
            "{} を {} 点で走査（刻み {}）",
            "{} swept over {} samples (step {})",
        ),
        JointsCombined => (
            "{} を同時に動かした {} 姿勢（組み合わせの刻み {}）",
            "{} moved together in {} poses (combinations every {})",
        ),
        JointInertia => (
            "機体の {} 軸まわりの慣性モーメント",
            "Moment of inertia about the body {} axis",
        ),
        JointCentreOfMass => ("重心 {}（機体座標系）", "Centre of mass {} (body frame)"),
        JointPrincipalMoment => (
            "主慣性モーメント（昇順の {} 番目）",
            "Principal moment {} (ascending order)",
        ),
        JointPrincipalChange => (
            "主慣性モーメントの変化（書かれた姿勢に対する最大の比）",
            "Principal moment change (largest, relative to the written pose)",
        ),
        JointsNote => (
            "角度は右手系の回転で、0 が書かれた姿勢。太陽追尾の角度は軌道の各サンプルで太陽に向く角度で、範囲があればその中に収め、駆動の角速度の上限があればそれより速くは回らない。使う角度は解析のケースのモード（姿勢則と関節の則）と形態による。形態やモードの行は、その間だけ部品の則に代わる則で、両方にあれば形態の則を使う。",
            "Angles are right-handed rotations; 0 is the written pose. A sun-tracking angle is the one that turns the tracked direction toward the Sun at each orbit sample, kept inside the range if there is one and turning no faster than the drive rate limit if there is one. The angle used depends on the mode (attitude law and joint law) and the configuration of the analysis case. A configuration or mode row is a law that replaces the part's own law there; if both have one, the configuration's is used.",
        ),
        HarnessUncounted => (
            "次のハーネスの質量が分からず、合計に数えていない（実際はこれより重い。括弧内は足りない値）: {}。",
            "The mass of these harnesses is not known and is not counted in the total (the real mass is higher; missing values in brackets): {}.",
        ),
        UnloadingUncounted => (
            "{} に入る RCS アンロードの推薬の全部または一部を計算できず、推薬込みの質量に数えていない（実際はこれより重い可能性がある）。",
            "Some or all of the RCS unloading propellant in {} cannot be computed and is not counted in the wet mass (the real mass may be higher).",
        ),
        JointMassNote => (
            "見出しの質量特性は書かれた姿勢の値（固定の関節は書かれた角度）。ここは関節ごとに可動範囲を走査し、その部品と取り付いた部品を関節の軸まわりに回した範囲（固定の関節は走査しない）。",
            "The headline mass properties are for the written pose, with a fixed joint at its angle. Here each joint is swept over its range, turning the part and everything mounted on it about the axis (a fixed joint is not swept).",
        ),
        JointAngle => ("関節の角度", "Joint angle"),
        JointAngleCaption => ("関節の角度の時間変化（{}）", "Joint angles over time ({})"),
        JointAngleNote => (
            "角度 0 が書かれた姿勢。描くのは計算した最初の 1 周で、太陽電池か、太陽電池に影を落とす部品を動かす関節（電源の解析が使う角度）。",
            "Zero is the written pose. The figure shows the first computed orbit, for the joints that move a solar panel or a part that can shade one (the angles the power analysis uses).",
        ),
        JointAngleNoteOneOff => (
            "角度 0 が書かれた姿勢。繰り返さない軌道なので計算した期間の全体を描く。描くのは、太陽電池か、太陽電池に影を落とす部品を動かす関節（電源の解析が使う角度）。",
            "Zero is the written pose. The orbit does not repeat, so the figure shows the whole computed span, for the joints that move a solar panel or a part that can shade one (the angles the power analysis uses).",
        ),
        JointRangeLegend => ("可動範囲（{}）: {}", "Range ({}): {}"),
    }
}

/// 言語に合う固定の文言。
pub fn t(lang: Lang, text: Text) -> &'static str {
    let (ja, en) = pair(text);
    match lang {
        Lang::Ja => ja,
        Lang::En => en,
    }
}

/// `{}` を引数で順に置き換えた文言。
pub fn tr(lang: Lang, text: Text, args: &[&str]) -> String {
    let mut out = String::new();
    let mut args = args.iter();
    let mut rest = t(lang, text);
    while let Some(at) = rest.find("{}") {
        out.push_str(&rest[..at]);
        out.push_str(args.next().copied().unwrap_or(""));
        rest = &rest[at + 2..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_are_filled_in_order() {
        assert_eq!(
            tr(Lang::En, Text::AllowableLegend, &["operating", "BAT"]),
            "Allowable range (operating): BAT"
        );
        assert_eq!(t(Lang::Ja, Text::Item), "項目");
    }
}

#[cfg(test)]
mod regressions {
    use super::*;

    #[test]
    fn japanese_principal_moment_uses_one_argument() {
        assert_eq!(
            tr(Lang::Ja, Text::JointPrincipalMoment, &["2"]),
            "主慣性モーメント（昇順の 2 番目）"
        );
    }
}
