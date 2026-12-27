//! 別のもの（部品・カタログ品・通信の回線・マヌーバ）を指す欄の候補（`Fix::PickRef`）。選べるものはここで設計から絞り、
//! 受け取る側（CLI・Web）は並べるだけ。カタログ品の位置づけの綴りと種別の判定は `fune_model::design::launch` のものを使い、
//! ここに種別の表を持たない。

use super::{ANY, Design, MissingInput, Role, Target, pattern_matches, quote};
use fune_model::design::{LaunchInterface, LinkDirection};
use fune_model::path::{SettingPath, SettingScope};
use fune_projection::{Choice, Fix, RefKind};

/// 欄の場所（対象と表示パス）。
type Site<'a> = (&'a Target, &'a str);

/// 欄が指すものの絞り込み（部品の役割・カタログ品の種別。使わない方は空）。
#[derive(Default)]
struct Scope {
    roles: Vec<Role>,
    kinds: Vec<String>,
}

/// 選ぶ候補の組み立て。
fn pick(
    (target, path): Site<'_>,
    what: RefKind,
    scope: Scope,
    choices: Vec<Choice>,
    command: String,
    add_command: Option<String>,
) -> Fix {
    Fix::PickRef {
        target: target.clone(),
        path: path.to_owned(),
        what,
        roles: scope.roles,
        kinds: scope.kinds,
        choices,
        command,
        add_command,
    }
}

/// 部品の ID → 選べる値（表示名は部品の `label`、無ければ ID）。部品を指す欄の候補はこれで作る。
pub(super) fn part_choices(design: &Design, parts: Vec<String>) -> Vec<Choice> {
    parts
        .into_iter()
        .map(|id| Choice {
            label: design
                .parts
                .get(id.as_str())
                .and_then(|p| p.label.clone())
                .unwrap_or_else(|| id.clone()),
            label_en: None,
            value: id,
        })
        .collect()
}

/// 部品を選ぶ候補。`parts` は選べる部品の ID（表示名は部品の `label`）。
pub(super) fn pick_part(
    design: &Design,
    (target, m): (&Target, &MissingInput),
    roles: &[Role],
    parts: Vec<String>,
    command: String,
) -> Fix {
    let choices = part_choices(design, parts);
    let scope = Scope {
        roles: roles.to_vec(),
        kinds: Vec::new(),
    };
    let add = Some("fune part add <ID> --kind <kind>".to_owned());
    pick(
        (target, &m.path),
        RefKind::Part,
        scope,
        choices,
        command,
        add,
    )
}

/// 設定の欄がカタログ品を指すなら、その品を選ぶ候補。打ち上げ条件の全体（`conditions.launch`）が無いときは、
/// 打ち上げ機を選ぶ欄で代える。そうでなければ None。
pub(super) fn catalog_item(design: &Design, s: &SettingPath) -> Option<Fix> {
    let whole = pattern_matches(SettingScope::Conditions, &["launch"], s);
    if !whole && !pattern_matches(SettingScope::Conditions, &["launch", ANY], s) {
        return None;
    }
    let which: LaunchInterface = if whole {
        LaunchInterface::Launcher
    } else {
        s.segments.get(1)?.parse().ok()?
    };
    let kind = which.kind_id();
    let choices = design
        .catalog
        .values()
        .filter(|c| design.is_launch_kind_of(c.kind.as_str(), which))
        .map(|c| Choice {
            value: c.id.to_string(),
            label: fune_model::display_name::name_or_id(c.label.as_deref(), c.id.as_str()),
            label_en: c.label_en.clone(),
        })
        .collect();
    let field = SettingPath::conditions(&["launch", which.as_str()]);
    let (path, target) = (field.to_string(), Target::from(field));
    let scope = Scope {
        roles: Vec::new(),
        kinds: vec![kind.to_owned()],
    };
    let command = format!("fune set {} <item>", quote(&path));
    let add = Some(format!("fune catalog add local/<ID> --kind {kind}"));
    Some(pick(
        (&target, &path),
        RefKind::CatalogItem,
        scope,
        choices,
        command,
        add,
    ))
}

/// `analysis.comm.data_downlink`: 下り（`direction = "down"`）の回線の名前から選ぶ候補。
pub(super) fn comm_downlink(
    design: &Design,
    site: (&Target, &MissingInput),
    s: &SettingPath,
) -> Option<Fix> {
    if !pattern_matches(SettingScope::Analysis, &["comm", "data_downlink"], s) {
        return None;
    }
    let choices = design
        .analysis
        .comm
        .iter()
        .flat_map(|c| c.links.iter())
        .filter(|(_, l)| l.direction == LinkDirection::Down)
        .map(|(name, _)| Choice {
            value: name.clone(),
            label: name.clone(),
            label_en: None,
        })
        .collect();
    let command = format!("fune set {} <link>", quote(&site.1.path));
    let add = "fune link add <ID> --direction down --part <part> --band <band>";
    let add = Some(add.to_owned());
    Some(pick(
        (site.0, &site.1.path),
        RefKind::CommLink,
        Scope::default(),
        choices,
        command,
        add,
    ))
}

/// 打ち上げ条件の形態を選ぶ候補。
pub(super) fn launch_configuration(
    design: &Design,
    (target, m): (&Target, &MissingInput),
    s: &SettingPath,
) -> Option<Fix> {
    pattern_matches(SettingScope::Conditions, &["launch", "configuration"], s).then(|| {
        configuration(
            design,
            (target, &m.path),
            format!("fune set {} <configuration>", quote(&m.path)),
        )
    })
}

/// フェーズの見出しを保ったまま形態を選ぶ候補（コマンドの組み立ては `to_cli`）。
pub(super) fn phase_configuration(
    design: &Design,
    (target, m): (&Target, &MissingInput),
    id: &str,
) -> Option<Fix> {
    let mut phase = design.phases.get(id)?.clone();
    phase.configuration = Some("<configuration>".into());
    phase.orbit = None;
    phase.law.clear();
    let command = fune_ops::to_cli(&fune_ops::Op::SetPhase { phase })
        .into_iter()
        .next()?;
    Some(configuration(design, (target, &m.path), command))
}

fn configuration(design: &Design, site: Site<'_>, command: String) -> Fix {
    let choices = design
        .configurations
        .values()
        .map(|c| Choice {
            value: c.id.to_string(),
            label: fune_model::display_name::name_or_id(c.label.as_deref(), c.id.as_str()),
            label_en: c.label_en.clone(),
        })
        .collect();
    pick(
        site,
        RefKind::Configuration,
        Scope::default(),
        choices,
        command,
        Some("fune configuration add <ID>".to_owned()),
    )
}

/// 時刻ごとの状態の表（`tables/<ID>`。ID の順）の選択肢。
pub(crate) fn state_tables(design: &Design) -> Vec<Choice> {
    design
        .tables
        .values()
        .map(|t| Choice {
            value: t.id.to_string(),
            label: fune_model::display_name::name_or_id(t.label.as_deref(), t.id.as_str()),
            label_en: None,
        })
        .collect()
}

/// `conditions.orbit.table`: 時刻ごとの状態の表から選ぶ候補。表は 2 つのファイルを置いて足す（足すコマンドは無い）。
pub(super) fn orbit_table(
    design: &Design,
    site: (&Target, &MissingInput),
    s: &SettingPath,
) -> Option<Fix> {
    if !pattern_matches(SettingScope::Conditions, &["orbit", "table"], s) {
        return None;
    }
    Some(pick(
        (site.0, &site.1.path),
        RefKind::Table,
        Scope::default(),
        state_tables(design),
        format!("fune set {} <table>", quote(&site.1.path)),
        None,
    ))
}

/// `conditions.orbit.maneuver`: 日付つきの遷移（`[transfer]`）を持つマヌーバから選ぶ候補（巡航の軌道を取るマヌーバ）。
pub(super) fn orbit_maneuver(
    design: &Design,
    site: (&Target, &MissingInput),
    s: &SettingPath,
) -> Option<Fix> {
    if !pattern_matches(SettingScope::Conditions, &["orbit", "maneuver"], s) {
        return None;
    }
    let choices = design
        .ordered_maneuvers()
        .into_iter()
        .filter(|m| m.transfer.is_some())
        .map(|m| Choice {
            value: m.id.to_string(),
            label: fune_model::display_name::name_or_id(m.label.as_deref(), m.id.as_str()),
            label_en: None,
        })
        .collect();
    let command = format!("fune set {} <maneuver>", quote(&site.1.path));
    let add = "fune maneuver add <ID> --category insertion --method impulsive --body <body> --depart <date> --arrive <date>";
    Some(pick(
        (site.0, &site.1.path),
        RefKind::Maneuver,
        Scope::default(),
        choices,
        command,
        Some(add.to_owned()),
    ))
}
