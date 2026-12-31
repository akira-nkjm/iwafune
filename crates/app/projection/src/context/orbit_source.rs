//! 軌道の出どころ（`source`）ごとの組み立て。**効いている軌道を解析に渡す `Trajectory` にするのは [`Context::trajectory`] だけ**
//! （出どころの分岐はここだけ。解析の入力を作る側は軌道の出どころを知らない）。
//!
//! - `elements`: ケプラー要素の軌道（[`Context::orbit`]）。数値は出どころを足す前と同じ。
//! - `transfer`: 日付つきの遷移のマヌーバ（`maneuver`）の巡航の軌道。元期は出発の天体の影響圏を出る時刻、中心は共通の親、期間は到着の天体の影響圏に入るまで（影響圏の中の双曲線の弧は解析しない）。
//!   日付の読み方は `maneuver_dates::parse`、巡航の区間は `sat_astro::transfer::cruise_leg`（Lambert の弧 `cruise_orbit` を影響圏の外に切り出す）（`propulsion.maneuvers` の
//!   日付つきの遷移と同じ `lambert_arc`）。親のまわりの二体の軌道（接触要素）で、期間（`Trajectory::with_span`）が 1 回限りにする。
//!   遷移の軌道が楕円でないときは不足入力として理由を返す（状態ベクトルの出どころが受け持つ）。
//!   途中のスイングバイ（`[[transfer.flybys]]`）のある遷移は、通過の日を境にした脚ごとの弧の連鎖（`Trajectory::Arcs`。
//!   `sat_astro::transfer::cruise_trajectory`）。境で位置は連続・速度が跳び、通過の天体の影響圏の中は解かない（通過は一瞬）。
//!   影響圏で切るのは最初の弧の始めと最後の弧の終わりだけ。通過のない遷移は弧 1 本（従来と同じ軌道）。
//!
//! - `state`: 状態ベクトル（`epoch`・`central`・`position`・`velocity`・`span`）。`sat_astro::orbit::StateSpec`（既存の数値伝播。
//!   力の設定は書かせず、原点の天体で決まる慣例の既定 `ForceConfig::deep_space_defaults`）。向きは ECI。期間は 1 回限り（`Cycle::OneOff`）。
//!
//! - `libration`: ラグランジュ点（`primary`・`secondary`・`point`・`epoch`）、`amplitude_z` を書けばそのまわりのハロー軌道（`branch`）。
//!   `sat_astro::orbit::SynodicSpec`（円制限三体問題の軌道を暦の 2 天体の位置に載せたもの。軌道維持は見積もらない）。原点は副天体。
//!   繰り返しは周期的（ハローの周期、固定点は 2 天体の公転周期）。
//!
//! - `table`: 時刻ごとの状態の表（`table` が指す `tables/<ID>`）。`sat_astro::orbit::TableSpec`（行の間は補間、表の範囲の外はエラー）。
//!   表の組み立て（単位・座標系・時刻）は `crate::orbit_table::build`。元期・中心天体・期間は表のもの。期間は 1 回限り。
//!
//! ケプラー要素が本当に要る解析は [`Context::orbit`] を使い、出どころが `elements` でなければ対象外になる。

use super::Context;
use crate::maneuver_dates;
use crate::missing::MissingInputs;
use crate::orbit_central::{central_body, halo_branch, libration_point};
use crate::unread::unread_reason;
use fune_model::Target;
use fune_model::design::setting_dims as dims;
use fune_model::design::{CentralBodyKind, DataTable, Maneuver, OrbitSettings, OrbitSource};
use fune_model::path::SettingPath;
use sat_astro::ephem::CentralBody;
use sat_astro::orbit::{HaloSpec, OrbitState, StateSpec, SynodicSpec, TableSpec, Trajectory};
use sat_astro::time::Epoch;
use sat_astro::transfer::FlybyStop;
use sat_units::typed::Qty;

/// ラグランジュ点の軌道が読む欄（`note` する欄）。
const LIBRATION_KEYS: [&str; 7] = [
    "source",
    "epoch",
    "primary",
    "secondary",
    "point",
    "amplitude_z",
    "branch",
];

impl Context<'_> {
    /// 効いている軌道の出どころ（軌道の設定が無ければ `elements`）。
    pub fn orbit_source(&self) -> OrbitSource {
        self.orbit_settings()
            .map_or(OrbitSource::Elements, OrbitSettings::source_kind)
    }

    /// 解析に渡す軌道（時刻での状態・中心天体・元期・繰り返しの長さ）。出どころごとに組み立てる。
    /// 作れなければ不足入力に記録して `None`。ケプラー要素が要る解析は [`Context::orbit`]。
    pub fn trajectory(&self, m: &mut MissingInputs) -> Option<Trajectory> {
        match self.orbit_settings() {
            Some(o) if o.source_kind() == OrbitSource::Transfer => self.transfer_trajectory(o, m),
            Some(o) if o.source_kind() == OrbitSource::State => self.state_trajectory(o, m),
            Some(o) if o.source_kind() == OrbitSource::Libration => self.libration_trajectory(o, m),
            Some(o) if o.source_kind() == OrbitSource::Table => self.table_trajectory(o, m),
            _ => self.orbit(m).map(Trajectory::Elements),
        }
    }

    /// [`Context::case_trajectory`] の、伝播の指定を当てる前の軌道（ケースの `epoch` から始める）。
    pub(crate) fn start_at_case_epoch(&self, m: &mut MissingInputs) -> Option<Trajectory> {
        let orbit = self.trajectory(m);
        let Some((case, text)) = self.case.and_then(|c| Some((c, c.epoch.as_deref()?))) else {
            return orbit;
        };
        // 軌道を作れなくても、ケースの元期の誤りは記録する
        let target = Target::case(case.id.as_str(), Some("epoch"));
        self.note(target.clone());
        let start = match Epoch::parse(text) {
            Ok(start) => start,
            Err(e) => {
                m.push(target, format!("Cannot parse the case epoch ({e})"));
                return None;
            }
        };
        let orbit = orbit?;
        let started = if self.is_inputs_only() {
            orbit.check_start(start).map(|()| orbit)
        } else {
            orbit.starting_at(start)
        };
        match started {
            Ok(orbit) => Some(orbit),
            Err(e) => {
                m.push(target, format!("Cannot start at the case epoch ({e})"));
                None
            }
        }
    }

    /// `source = "state"`: 元期・原点の天体・位置・速度・期間から、既存の数値伝播で伝播する軌道。足りない欄・読めない欄は不足入力に記録する。
    fn state_trajectory(&self, o: &OrbitSettings, m: &mut MissingInputs) -> Option<Trajectory> {
        for key in ["source", "epoch", "central", "position", "velocity", "span"] {
            self.note(self.orbit_target(&[key]));
        }
        let overrides = self.reject_case_overrides(m);
        let epoch = self.epoch(o, m);
        let central = o.central.map(central_body).unwrap_or_default();
        let r = self.orbit_vector::<sat_units::typed::Length>(
            &dims::ORBIT_POSITION,
            o.position.as_ref(),
            "Position of the state orbit (x, y, z with a length unit; from the centre of the origin body, in the J2000 mean-equator inertial frame)",
            m,
        );
        let v = self.orbit_vector::<sat_units::typed::Velocity>(
            &dims::ORBIT_VELOCITY,
            o.velocity.as_ref(),
            "Velocity of the state orbit (x, y, z with a velocity unit; same frame as the position)",
            m,
        );
        let span: Option<Qty<sat_units::typed::Time>> = self.orbit_setting(
            &dims::ORBIT_SPAN,
            o.span.as_ref(),
            "Span of the state orbit (the duration from the epoch that the analyses evaluate)",
            m,
        );
        let state = OrbitState {
            r_eci: r?,
            v_eci: v?,
        };
        let spec = StateSpec::with_defaults(epoch?, central, state, span?.value(), None);
        if let Err(e) = spec.validate() {
            m.push(
                self.orbit_target(&["position"]),
                format!("Cannot use the state orbit ({e})"),
            );
            return None;
        }
        overrides.then_some(Trajectory::State(spec))
    }

    /// `source = "libration"`: 主天体・副天体・ラグランジュ点・元期（と、書けばハロー軌道の z 振幅・枝）から、円制限三体問題の軌道を
    /// 暦の 2 天体の位置に載せた軌道。足りない欄・読めない欄は不足入力に記録する。
    fn libration_trajectory(&self, o: &OrbitSettings, m: &mut MissingInputs) -> Option<Trajectory> {
        for key in LIBRATION_KEYS {
            self.note(self.orbit_target(&[key]));
        }
        let overrides = self.reject_case_overrides(m);
        let epoch = self.epoch(o, m);
        let body = |kind: Option<CentralBodyKind>, key: &str, what: &str, m: &mut MissingInputs| {
            m.need(kind.map(central_body), self.orbit_target(&[key]), what)
        };
        let primary = body(
            o.primary,
            "primary",
            "Primary body of the libration orbit (the body the secondary orbits, such as the sun)",
            m,
        );
        let secondary = body(
            o.secondary,
            "secondary",
            "Secondary body of the libration orbit (the origin of the orbit, such as the earth)",
            m,
        );
        let point = m.need(
            o.point.map(libration_point),
            self.orbit_target(&["point"]),
            "Libration point of the orbit (l1 to l5)",
        );
        let amplitude = match o.amplitude_z.as_ref() {
            None => Some(None),
            Some(q) => self
                .orbit_setting(
                    &dims::ORBIT_AMPLITUDE_Z,
                    Some(q),
                    "z-amplitude of the halo orbit",
                    m,
                )
                .map(Some),
        };
        let halo = amplitude?.map(|a| HaloSpec {
            amplitude_z_m: a.value(),
            // 枝を書かなければ sat-astro の既定の枝
            branch: o.branch.map(halo_branch).unwrap_or_default(),
        });
        let spec = SynodicSpec::new(epoch?, primary?, secondary?, point?, halo);
        if let Err(e) = spec.validate() {
            m.push(
                self.orbit_target(&["secondary"]),
                format!("Cannot use the libration orbit ({e})"),
            );
            return None;
        }
        overrides.then_some(Trajectory::Synodic(spec))
    }

    /// `source = "table"`: `table` が指す表の全体を使う軌道。表が無い・使えないなら、理由を不足入力に記録する。
    fn table_trajectory(&self, o: &OrbitSettings, m: &mut MissingInputs) -> Option<Trajectory> {
        for key in ["source", "table"] {
            self.note(self.orbit_target(&[key]));
        }
        let overrides = self.reject_case_overrides(m);
        let target = self.orbit_target(&["table"]);
        let table = self.states_table(o, target.clone(), m)?;
        let id = &table.id;
        let built = match crate::orbit_table::build(table) {
            Ok(Some(built)) => built,
            Ok(None) => {
                m.push(
                    target,
                    format!(
                        "The rows of table {id} cannot be read (tables/{id}.csv); see fune check"
                    ),
                );
                return None;
            }
            Err(problem) => {
                m.push(
                    target,
                    format!("Cannot use table {id} ({})", problem.message),
                );
                return None;
            }
        };
        overrides
            .then(|| Trajectory::Table(TableSpec::new(built.time_zero, built.central, built.table)))
    }

    /// 軌道の設定 `o` の `table` が指す表（書かれていない・読めなければ `target` の不足入力に記録して `None`）。
    fn states_table(
        &self,
        o: &OrbitSettings,
        target: impl Into<Target>,
        m: &mut MissingInputs,
    ) -> Option<&DataTable> {
        let Some(id) = o.table.as_deref() else {
            m.push(
                target,
                "Table of states to take the orbit from (tables/<ID>)",
            );
            return None;
        };
        let table = self.design.tables.get(id);
        if table.is_none() {
            m.push(
                target,
                format!("Table {id} cannot be read (tables/{id}.toml); see fune check"),
            );
        }
        table
    }

    /// `source = "transfer"`: マヌーバの日付つきの遷移の巡航の軌道。
    fn transfer_trajectory(&self, o: &OrbitSettings, m: &mut MissingInputs) -> Option<Trajectory> {
        self.note(self.orbit_target(&["source"]));
        self.note(self.orbit_target(&["maneuver"]));
        let overrides = self.reject_case_overrides(m);
        let maneuver = self.transfer_maneuver(o, m)?;
        let id = maneuver.id.as_str();
        // 日付のどれかが読めなくても、ほかの日付の誤りも記録する
        let flybys = self.transfer_flybys(maneuver, m);
        let dates = match maneuver_dates::parse(maneuver) {
            Some(Ok(dates)) => dates,
            Some(Err(problems)) => {
                for (key, why) in problems {
                    m.push(Target::maneuver(id, Some(&format!("transfer.{key}"))), why);
                }
                return None;
            }
            None => {
                m.push(
                    self.orbit_target(&["maneuver"]),
                    format!("Maneuver {id} has no dated [transfer] (departure and arrival) to take an orbit from"),
                );
                return None;
            }
        };
        let to = self.maneuver_target_body(maneuver, m)?;
        // 読めないマヌーバは実行の順も目標の天体も分からず、この遷移の前に中心天体を替えたかもしれない
        let mut unread = self
            .design
            .unread_files()
            .map(|(file, _)| file)
            .filter(|t| matches!(t, Target::Maneuver { .. }))
            .peekable();
        if unread.peek().is_some() {
            for file in unread {
                let reason = unread_reason(self.design, file);
                m.push(file.clone(), reason.unwrap_or_default());
            }
            return None;
        }
        // 前のマヌーバが中心天体を替えていなければ、出発の天体は設計の軌道から決まる（表の軌道なら、表が要る）
        if maneuver_dates::central_changed_before(self.design, maneuver).is_none()
            && let Some(o) = self.design_orbit_settings()
            && o.source_kind() == OrbitSource::Table
        {
            self.states_table(o, SettingPath::conditions(&["orbit", "table"]), m)?;
        }
        let from = maneuver_dates::central_before(self.design, maneuver)?;
        let orbit = self.cruise_orbit(maneuver, (from, to), dates, &flybys?, m)?;
        overrides.then_some(orbit)
    }

    /// `maneuver` が指すマヌーバ（書かれていない・無ければ不足入力に記録して `None`）。
    fn transfer_maneuver(&self, o: &OrbitSettings, m: &mut MissingInputs) -> Option<&Maneuver> {
        let target = self.orbit_target(&["maneuver"]);
        let Some(id) = o.maneuver.as_deref() else {
            m.push(
                target,
                "Maneuver with a dated [transfer] to take the cruise orbit from",
            );
            return None;
        };
        let found = self.maneuver(id);
        if found.is_none() {
            m.push(target, format!("Maneuver {id} not found"));
        }
        found
    }

    /// 遷移の到着の天体（マヌーバの `target.body`）。
    fn maneuver_target_body(&self, x: &Maneuver, m: &mut MissingInputs) -> Option<CentralBody> {
        let target = Target::maneuver(x.id.as_str(), Some("target.body"));
        self.note(target.clone());
        m.need(
            x.target.body.map(crate::context::central_body),
            target,
            "Target body of the transfer maneuver",
        )
    }

    /// 途中のスイングバイ（`[[transfer.flybys]]`。日付の順。無ければ空）。読めない日付はすべて不足入力に記録して `None`。
    /// 近点の高度の下限は巡航の軌道に効かない（通過は一瞬で、位置は天体の位置を通る）ので読まない。
    fn transfer_flybys(&self, x: &Maneuver, m: &mut MissingInputs) -> Option<Vec<FlybyStop>> {
        self.note(Target::maneuver(x.id.as_str(), Some("transfer.flybys")));
        let mut out = Some(Vec::new());
        for read in maneuver_dates::parse_flybys(x) {
            match read {
                Ok((body, date)) => {
                    if let Some(stops) = &mut out {
                        stops.push(FlybyStop {
                            body,
                            date,
                            min_altitude_m: None,
                        });
                    }
                }
                Err(why) => {
                    m.push(
                        Target::maneuver(x.id.as_str(), Some("transfer.flybys")),
                        why,
                    );
                    out = None;
                }
            }
        }
        out
    }

    /// 巡航の軌道（Lambert の弧を親のまわりの二体の軌道にし、両端の天体の影響圏の外の区間に切り出す。期間はその長さ）。
    /// 途中の通過があれば、通過の日を境にした弧の連鎖（`sat_astro::transfer::cruise_trajectory`。通過のない遷移は弧 1 本）。
    fn cruise_orbit(
        &self,
        x: &Maneuver,
        (from, to): (CentralBody, CentralBody),
        (departure, arrival): (Epoch, Epoch),
        flybys: &[FlybyStop],
        m: &mut MissingInputs,
    ) -> Option<Trajectory> {
        for key in ["departure", "arrival"] {
            self.note(Target::maneuver(
                x.id.as_str(),
                Some(&format!("transfer.{key}")),
            ));
        }
        if sat_astro::transfer::is_parent_child(from, to) {
            m.push(
                self.orbit_target(&["maneuver"]),
                format!(
                    "Maneuver {} is a transfer between a body and its own moon, which is not available as a transfer orbit (only transfers between bodies orbiting the same parent)",
                    x.id
                ),
            );
            return None;
        }
        let built = self.cruise(x.id.as_str(), || {
            sat_astro::transfer::cruise_trajectory(from, to, departure, arrival, flybys)
                .map_err(|e| e.to_string())
        });
        match built {
            Ok(orbit) => Some(orbit),
            Err(e) => {
                m.push(
                    self.orbit_target(&["maneuver"]),
                    format!("Cannot take the cruise orbit from maneuver {} ({e})", x.id),
                );
                None
            }
        }
    }

    /// 巡航の軌道に効かないケースの上書き（`sun_distance`・`beta`）が書かれていれば不足入力に記録する（`true` なら無い）。
    /// どちらも要素の軌道の値を置き換える指定で、日付から決まる軌道には当てられない。
    fn reject_case_overrides(&self, m: &mut MissingInputs) -> bool {
        let Some(case) = self.case else {
            return true;
        };
        let mut clean = true;
        for (key, written) in [
            ("sun_distance", case.sun_distance.is_some()),
            ("beta", case.beta.is_some()),
        ] {
            if written {
                clean = false;
                self.note(Target::case(case.id.as_str(), Some(key)));
                m.push(
                    Target::case(case.id.as_str(), Some(key)),
                    self.not_applicable_override(&format!("The case's {key}")),
                );
            }
        }
        clean
    }

    /// β 角の指定（熱の条件の `beta`）を当てられるか。ケプラー要素の軌道だけが当てられる（RAAN を置き換える）。
    /// 当てられない軌道なら、`target` を対象に理由を不足入力として記録して `false`。
    pub(crate) fn beta_applies(&self, target: impl Into<Target>, m: &mut MissingInputs) -> bool {
        if self.orbit_source() == OrbitSource::Elements {
            return true;
        }
        m.push(target, self.not_applicable_override("The beta angle"));
        false
    }

    /// 要素の軌道に限る指定（`what`）が、要素でない軌道に当たったときの理由。
    fn not_applicable_override(&self, what: &str) -> String {
        format!(
            "Not applicable: {what} applies only to an orbit given by Kepler elements, but the orbit in effect has source = \"{}\"",
            self.orbit_source()
        )
    }
}
