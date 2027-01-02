//! 参照の索引: ある ID（部品・グループ・モード・ネット・カタログ品）を、どのエンティティのどのキーが持っているか。
//!
//! **参照の所在の知識はここだけ**。名前の変更と削除に伴う書き換え（`fune_store::write::refs`）、カタログ品の削除の拒否
//! （fune-ops）、カタログ品を使っている部品の一覧（`Design::catalog_part_users`。service の `CatalogItemView.users`）が、
//! どれもこの索引を引く。参照先が無いかの検査（`ref.*`）は向きが逆なので `check` にある。
//!
//! | 参照先 | 参照元（[`RefSite`]） |
//! |---|---|
//! | 部品 | スラスタの `[attr.tank]`（推薬を取るタンク）・要求の `[verify].check` が名指す部品（`intrusion:<部品>`・`heater:<部品>`・`interface:<取付先>`・`panel:<部品>` など）・モードの `[states]` と `[eclipse]` のキー・ネットの `source` / `master`・ハーネスの `from` / `to`・子部品の `mount.on`・配分のキー・`analysis/comm.toml` の `[link.*].part` / `antenna`・`analysis/thermal.toml` の `[nodes]` と `[surface]` と `[heat_node]` と `[subdivide]` のキー・図の `[nodes]` と `[edge]` のキー（線のキーの端の `部品.ポート`）・マヌーバの `thruster`・形態の `[pose]` のキー・`analysis/structure.toml` の `[[acknowledged]]` の `first` / `second`・部品の属性のうち定義が `references = "part"` のもの（`tank` 以外。独自の属性）・追加の解析の入力のパス |
//! | グループ | 配分のキー・図の `[nodes]` のキー |
//! | モード | ケースの `mode`・`analysis/power.toml` の `[mode_share]` のキーと `[[sequence]]`・`[[sequences.<名前>.segments]]` の `mode` と `base_mode`・`analysis/aocs.toml` の `[law]` のキー・`analysis/thermal.toml` の `[case.*].mode`・マヌーバの `[constraints].mode`・フェーズの `modes` と `[law]` のキー |
//! | フェーズ | ケースの `phase` |
//! | 形態 | 打ち上げ条件の `configuration`・フェーズの `configuration`・`analysis/structure.toml` の `[[acknowledged]]` の `configuration` |
//! | ネット | 部品のポートの `net`・ハーネスの `nets`・図の `[nodes]` のキーと `[edge]` のキー（線のキーのネットと分岐点の端） |
//! | カタログ品 | 部品の `catalog`・`candidates`・ハーネスの `wire`・`conditions/launch.toml` の `launcher`・`dispenser` |
//! | カタログ（`[[catalog]]` の名前。出所を外すのを拒むためだけ。書き換えはしない） | 部品の `catalog`・`candidates`・ハーネスの `wire`・打ち上げ条件の `launcher`・`dispenser` のうち `<名前>/…` のもの |
//! | 地上局 | `analysis/comm.toml` の `stations`・要求の `[verify].check` が名指す局（`margin:<回線>@<局>`・`link_closes:<局>`）・追加の解析の入力のパス |
//! | 熱の節点（`analysis/thermal.toml` の `[nodes]` のキー） | 要求の `[verify].check` が名指す節点（`range_low:<節点>:<種類>`。節点の名前を変える Op は無いので、消すのを拒むためだけ） |
//! | ハーネス区間 | 参照元は無い（ほかのエンティティはハーネスの ID を持たない。名前の変更の索引を揃えるための空の索引） |
//! | 解析ケース | `analysis/common.toml` の `default_case`・要求の `[quantify].cases` |
//! | 出典 | 部品とカタログ品の属性の値の `from.source`（状態ごとのセルも）・カタログ品の `source` と `datasheet`・要求の `source` |
//! | マヌーバ | ほかのマヌーバの `after`・設計の軌道（`conditions/orbit.toml`）とフェーズの `[orbit]` の `maneuver` |
//! | 通信の回線 | `analysis/comm.toml` の `data_downlink`・要求の `[verify].check` が名指す回線（`margin:<回線>@<局>`）・追加の解析の入力のパス |
//! | 種別（名前の変更と、プロジェクト独自の定義の削除の拒否に使う） | 部品とカタログ品の `kind`・種別の `extends` |
//! | 属性（同上） | 種別の `required` / `optional`・部品とカタログ品の属性の値・属性定義の `fov_axis`・追加の解析の入力のパス |
//!
//! 語彙（[`Referent`]・[`RefSite`]）は `sites`。参照先の種類ごとの組み立ては、このファイル（部品・グループ・ネット・カタログ・地上局・定義）と
//! `modes`（モード・フェーズ・形態）・`records`（運用のエンティティ）・`views`（図の線）・`checks`（要求の判定のキー）・`tools`（追加の解析の入力のパス。部品・属性・地上局・回線）。

use super::CatalogRef;
use super::{Design, EntityKind, LaunchInterface};

mod checks;
mod modes;
mod records;
mod sites;
mod tools;
mod views;

pub use sites::{HarnessEnd, NetEnd, RefSite, Referent};

/// 部品が自分の属性として書いたタンクの部品の ID（`[attr.tank]`。カタログ品の値は部品を指せないので見ない）。
pub fn tank_of(part: &super::Part) -> Option<&str> {
    match &part.attr.get(TANK_ATTR)?.value {
        crate::value::Value::Text(t) | crate::value::Value::Enum(t) => Some(t.as_str()),
        _ => None,
    }
}

/// スラスタが推薬を取るタンクを書く属性の ID（組み込みの属性。**この綴りの正本はここ**）。
pub const TANK_ATTR: &str = "tank";

impl Design {
    /// `to` を参照している場所（参照元の種類の順、同じ種類の中は ID の順）。
    pub fn references(&self, to: Referent) -> Vec<RefSite> {
        let mut out = self.record_references(to);
        out.extend(self.tool_input_refs(to));
        out
    }

    fn record_references(&self, to: Referent) -> Vec<RefSite> {
        match to {
            Referent::Part(id) => self.part_refs(id),
            Referent::Group(id) => self.group_refs(id),
            Referent::Mode(id) => self.mode_refs(id),
            Referent::Phase(id) => self.phase_refs(id),
            Referent::Configuration(id) => self.configuration_refs(id),
            Referent::Net(id) => self.net_refs(id),
            Referent::Catalog(reference) => self.catalog_refs(|r| r == reference),
            Referent::CatalogSource(name) => {
                self.catalog_refs(|r| CatalogRef::split(r).is_some_and(|(s, _)| s == name))
            }
            Referent::Station(id) => self.station_refs(id),
            Referent::Kind(id) => self.kind_refs(id),
            Referent::Attribute(id) => self.attribute_refs(id),
            Referent::Harness(id) => self.harness_refs(id),
            Referent::Case(id) => self.case_refs(id),
            Referent::Source(id) => self.source_refs(id),
            Referent::Maneuver(id) => self.maneuver_refs(id),
            Referent::Link(id) => self.link_refs(id),
            Referent::ThermalNode(name) => self.thermal_node_refs(name),
        }
    }

    /// 部品の関節の則を上書きするモードと形態。
    pub fn joint_override_refs(&self, id: &str) -> Vec<RefSite> {
        let modes = self.modes.values().filter(|m| m.joint.contains_key(id));
        let configurations = self
            .configurations
            .values()
            .filter(|c| c.joint.contains_key(id));
        modes
            .map(|m| RefSite::ModeJoint {
                mode: m.id.to_string(),
            })
            .chain(configurations.map(|c| RefSite::ConfigurationJoint {
                configuration: c.id.to_string(),
            }))
            .collect()
    }

    fn part_refs(&self, id: &str) -> Vec<RefSite> {
        let mut out: Vec<RefSite> = self
            .modes
            .values()
            .filter(|m| m.states.contains_key(id) || m.eclipse.contains_key(id))
            .map(|m| RefSite::ModeRow {
                mode: m.id.to_string(),
            })
            .collect();
        out.extend(
            self.configurations
                .values()
                .filter(|c| c.pose.contains_key(id))
                .map(|c| RefSite::ConfigurationPose {
                    configuration: c.id.to_string(),
                }),
        );
        out.extend(self.joint_override_refs(id));
        for net in self.nets.values() {
            for (end, port) in [(NetEnd::Source, &net.source), (NetEnd::Master, &net.master)] {
                if let Some(port) = port.as_ref().filter(|p| p.part == id) {
                    out.push(RefSite::NetPort {
                        net: net.id.to_string(),
                        end,
                        port: port.clone(),
                    });
                }
            }
        }
        for h in self.harnesses.values() {
            for (end, port) in [(HarnessEnd::From, &h.from), (HarnessEnd::To, &h.to)] {
                if port.part == id {
                    out.push(RefSite::HarnessPort {
                        harness: h.id.to_string(),
                        end,
                        port: port.clone(),
                    });
                }
            }
        }
        out.extend(
            self.parts
                .values()
                .filter(|p| p.mount.as_ref().is_some_and(|m| m.on.as_str() == id))
                .map(|p| RefSite::MountOn {
                    part: p.id.to_string(),
                }),
        );
        out.extend(self.node_refs(id));
        out.extend(self.view_edge_refs(|k| k.mentions_part(id)));
        if let Some(comm) = &self.analysis.comm {
            out.extend(
                comm.links
                    .iter()
                    .filter(|(_, l)| l.part == id)
                    .map(|(link, _)| RefSite::CommLink { link: link.clone() }),
            );
            out.extend(
                comm.links
                    .iter()
                    .filter(|(_, l)| l.antenna.as_deref() == Some(id))
                    .map(|(link, _)| RefSite::CommLinkAntenna { link: link.clone() }),
            );
        }
        if let Some(thermal) = &self.analysis.thermal {
            out.extend(
                thermal
                    .nodes
                    .iter()
                    .filter(|(_, parts)| parts.iter().any(|p| p == id))
                    .map(|(node, _)| RefSite::ThermalNode { node: node.clone() }),
            );
            if thermal.surface.contains_key(id) {
                out.push(RefSite::ThermalSurface);
            }
            if thermal.heat_node.contains_key(id) {
                out.push(RefSite::ThermalHeatNode);
            }
            if thermal.subdivide.contains_key(id) {
                out.push(RefSite::ThermalSubdivide);
            }
            out.extend(self.per_part_node_refs(thermal, id));
        } else {
            // 熱の設定が無くても、既定の 1 部品 1 節点の節点を名指す判定のキーは部品の改名・削除の対象
            out.extend(self.per_part_node_refs(&super::ThermalSettings::default(), id));
        }
        out.extend(
            self.maneuvers
                .values()
                .filter(|m| m.thruster.as_ref().is_some_and(|t| t.as_str() == id))
                .map(|m| RefSite::ManeuverThruster {
                    maneuver: m.id.to_string(),
                }),
        );
        out.extend(
            self.parts
                .values()
                .filter(|p| tank_of(p) == Some(id))
                .map(|p| RefSite::PartTank {
                    part: p.id.to_string(),
                }),
        );
        out.extend(
            self.part_attr_refs()
                .filter(|(_, _, to)| *to == id)
                .map(|(part, attr, _)| RefSite::PartAttr {
                    part: part.id.to_string(),
                    attr: attr.to_owned(),
                }),
        );
        out.extend(self.acknowledged_refs(|a| a.first == id || a.second == id, true));
        out.extend(self.check_key_refs(EntityKind::Part, id));
        out
    }

    /// 部品が自分の属性として書いた、別の部品を指す値（属性定義の `references = "part"` の文字列の値）。
    /// 順に `(書いた部品, 属性の ID, 指す先の部品の ID)`。`tank` は専用の参照元（`RefSite::PartTank`）なので、ここには含めない。
    pub fn part_attr_refs(&self) -> impl Iterator<Item = (&super::Part, &str, &str)> {
        self.parts.values().flat_map(move |part| {
            part.attr.iter().filter_map(move |(attr, authored)| {
                let attr = attr.as_str();
                let def = self.attribute(attr)?;
                if attr == TANK_ATTR || def.references != Some(super::AttrReference::Part) {
                    return None;
                }
                match &authored.value {
                    crate::value::Value::Text(t) | crate::value::Value::Enum(t) => {
                        Some((part, attr, t.as_str()))
                    }
                    _ => None,
                }
            })
        })
    }

    /// 承知済みの組（`analysis/structure.toml` の `[[acknowledged]]`）のうち `hit` に当たるもの（番号の順）。`part` は部品の参照か（偽は形態の参照）。
    pub(super) fn acknowledged_refs(
        &self,
        hit: impl Fn(&super::AcknowledgedFinding) -> bool,
        part: bool,
    ) -> Vec<RefSite> {
        let Some(structure) = &self.analysis.structure else {
            return Vec::new();
        };
        structure
            .acknowledged
            .iter()
            .enumerate()
            .filter(|(_, a)| hit(a))
            .map(|(index, _)| {
                if part {
                    RefSite::AcknowledgedPart { index }
                } else {
                    RefSite::AcknowledgedConfiguration { index }
                }
            })
            .collect()
    }

    fn group_refs(&self, id: &str) -> Vec<RefSite> {
        self.node_refs(id)
    }

    /// 部品とグループに共通の参照元（配分のキー・図のノード）。
    fn node_refs(&self, id: &str) -> Vec<RefSite> {
        let alloc = self
            .budget
            .allocation
            .iter()
            .filter(|(_, a)| a.alloc.contains_key(id))
            .map(|(kind, _)| RefSite::Allocation { kind });
        let views = self
            .views
            .values()
            .filter(|v| v.nodes.contains_key(id))
            .map(|v| RefSite::ViewNode { view: v.id.clone() });
        alloc.chain(views).collect()
    }

    fn net_refs(&self, id: &str) -> Vec<RefSite> {
        let mut out = Vec::new();
        for part in self.parts.values() {
            for (port, binding) in &part.ports {
                if binding.net.as_ref().is_some_and(|n| n.as_str() == id) {
                    out.push(RefSite::PortNet {
                        part: part.id.to_string(),
                        port: port.clone(),
                    });
                }
            }
        }
        out.extend(
            self.harnesses
                .values()
                .filter(|h| h.nets.iter().any(|n| n.as_str() == id))
                .map(|h| RefSite::HarnessNet {
                    harness: h.id.to_string(),
                }),
        );
        // 図の配置のネットのノード（見た目だけ。部品・グループのノードと同じキー）
        out.extend(
            self.views
                .values()
                .filter(|v| v.nodes.contains_key(id))
                .map(|v| RefSite::ViewNode { view: v.id.clone() }),
        );
        out.extend(self.view_edge_refs(|k| k.mentions_net(id)));
        out
    }

    /// カタログ品の参照のうち `hit` に当たるもの。部品ごとに（ID 順）選択中 → 候補、そのあとハーネス。
    /// カタログの名前（`Referent::CatalogSource`）は品が読めていない（共有カタログを取得していない）ときも参照の文字列で探す。
    fn catalog_refs(&self, hit: impl Fn(&str) -> bool) -> Vec<RefSite> {
        let mut out = Vec::new();
        for p in self.parts.values() {
            let part = || p.id.to_string();
            if p.catalog.as_deref().is_some_and(&hit) {
                out.push(RefSite::PartCatalog { part: part() });
            }
            if p.candidates.iter().any(|c| hit(c)) {
                out.push(RefSite::PartCandidate { part: part() });
            }
        }
        out.extend(
            self.harnesses
                .values()
                .filter(|h| h.wire.as_deref().is_some_and(&hit))
                .map(|h| RefSite::HarnessWire {
                    harness: h.id.to_string(),
                }),
        );
        out.extend(
            LaunchInterface::NEAREST_FIRST
                .into_iter()
                .filter(|w| self.launch_selection(*w).is_some_and(&hit))
                .map(|which| RefSite::LaunchSelection { which }),
        );
        out
    }

    /// 地上局を使っているもの（通信の解析の `stations`（空なら全局を使うので、どの局も参照されない）→ 判定のキーが名指す要求）。
    fn station_refs(&self, id: &str) -> Vec<RefSite> {
        let listed = self
            .analysis
            .comm
            .as_ref()
            .is_some_and(|c| c.stations.iter().any(|s| s == id));
        let mut out = Vec::new();
        if listed {
            out.push(RefSite::CommStation);
        }
        out.extend(self.check_key_refs(EntityKind::Station, id));
        out
    }

    /// 種別を使っているもの: 部品 → カタログ品 → 継承している種別の順。
    fn kind_refs(&self, id: &str) -> Vec<RefSite> {
        let parts = self
            .parts
            .values()
            .filter(|p| p.kind.as_ref().is_some_and(|k| k.as_str() == id))
            .map(|p| RefSite::PartKind {
                part: p.id.to_string(),
            });
        let items = self
            .catalog
            .iter()
            .filter(|(_, c)| c.kind.as_str() == id)
            .map(|(reference, _)| RefSite::CatalogKind {
                item: reference.to_string(),
            });
        let kinds = self
            .kinds
            .values()
            .filter(|k| k.extends.as_ref().is_some_and(|e| e.as_str() == id))
            .map(|k| RefSite::KindExtends {
                kind: k.id.to_string(),
            });
        parts.chain(items).chain(kinds).collect()
    }

    /// 属性を使っているもの: 種別 → 部品 → カタログ品の順。種別はプロジェクト独自のものだけ
    /// （組み込みの種別が挙げるのは組み込みの属性なので、プロジェクト独自の属性の削除には関わらない）。
    fn attribute_refs(&self, id: &str) -> Vec<RefSite> {
        let kinds = self
            .kinds
            .values()
            .filter(|k| {
                k.required
                    .iter()
                    .chain(&k.optional)
                    .any(|a| a.as_str() == id)
            })
            .map(|k| RefSite::KindAttribute {
                kind: k.id.to_string(),
            });
        let parts = self
            .parts
            .values()
            .filter(|p| p.attr.contains_key(id))
            .map(|p| RefSite::PartAttribute {
                part: p.id.to_string(),
            });
        let items = self
            .catalog
            .iter()
            .filter(|(_, c)| c.attr.contains_key(id))
            .map(|(reference, _)| RefSite::CatalogAttribute {
                item: reference.to_string(),
            });
        let fov = self
            .attributes
            .values()
            .filter(|a| a.fov_axis.as_ref().is_some_and(|x| x.as_str() == id))
            .map(|a| RefSite::AttributeFovAxis {
                attribute: a.id.to_string(),
            });
        kinds.chain(parts).chain(items).chain(fov).collect()
    }
}
