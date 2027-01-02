//! 電源の分配器の出力チャンネル（どのポートが、どのネットで、どの部品に給電するか）。**チャンネルの数え方はここだけ。**
//! 設計の書き方（ネットの `source`・部品の `ports`）だけから決まり、解析は使わない。消費電力は呼び出し側が足す。

use super::net_class::{is_regulated, power_class, roles};
use crate::dto::PowerClass;
use fune_model::design::{Design, Net, NetKind};
use fune_model::path::PortRef;
use fune_model::resolve::Resolved;
use fune_model::role::Role;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// 電源の分配器 1 台。
pub(crate) struct PowerUnit<'a> {
    pub(crate) part: &'a str,
    /// 出力チャンネル（ポートの名前の順。数字は数として比べる）
    pub(crate) channels: Vec<PowerChannel<'a>>,
    /// 供給元の書かれていないネットにつながるポート（入力か出力かが決まらないので、チャンネルに数えない。太陽電池の入力は除く）
    pub(crate) undecided: Vec<PortRef>,
}

/// 出力チャンネル 1 つ。
pub(crate) struct PowerChannel<'a> {
    pub(crate) port: &'a str,
    /// 空きのチャンネルなら `None`
    pub(crate) feed: Option<Feed<'a>>,
}

/// チャンネルが給電するネットと部品。
pub(crate) struct Feed<'a> {
    pub(crate) net: &'a Net,
    pub(crate) regulated: bool,
    /// ネットに直接つながる部品（ID の順。分配器自身は除く）
    pub(crate) parts: BTreeSet<&'a str>,
    /// 直接つながる部品が、さらに別のネットで給電する先の部品（電池の先はたどらない）
    pub(crate) downstream: BTreeSet<&'a str>,
}

/// ネット → つながるポート（部品の `ports` から集める。部品 ID・ポート名の順）。
pub(crate) fn net_members(design: &Design) -> BTreeMap<&str, Vec<PortRef>> {
    let mut members: BTreeMap<&str, Vec<PortRef>> = BTreeMap::new();
    for p in design.parts.values() {
        for (port, binding) in &p.ports {
            if let Some(net) = &binding.net {
                members
                    .entry(net.as_str())
                    .or_default()
                    .push(PortRef::new(p.id.as_str(), port.as_str()));
            }
        }
    }
    members
}

/// 電源の分配器（ID の順）。役割が `pcdu` の部品と、電源のネットの供給元になっている部品（電池と太陽電池は除く）。
/// チャンネルが 1 つも無いものは出さない。
pub(crate) fn power_units<'a>(design: &'a Design, resolved: &'a Resolved) -> Vec<PowerUnit<'a>> {
    let supply = Supply {
        design,
        resolved,
        members: net_members(design),
    };
    design
        .parts
        .keys()
        .map(fune_model::id::Id::as_str)
        .filter(|id| match supply.role(id) {
            Some(Role::Battery | Role::SolarPanel) => false,
            Some(Role::Pcdu) => true,
            _ => supply.fed_by(id).next().is_some(),
        })
        .map(|id| supply.unit(id))
        .filter(|u| !u.channels.is_empty())
        .collect()
}

/// 設計の給電のつながり。
struct Supply<'a> {
    design: &'a Design,
    resolved: &'a Resolved,
    members: BTreeMap<&'a str, Vec<PortRef>>,
}

impl<'a> Supply<'a> {
    fn role(&self, part: &str) -> Option<Role> {
        self.resolved.parts.get(part).and_then(|p| p.role)
    }

    /// 部品が供給元の電源のネット（戻りは除く）と、その出力ポート。
    fn fed_by(&self, part: &str) -> impl Iterator<Item = (&'a str, &'a Net)> {
        self.design
            .nets
            .values()
            .filter(|n| n.kind == NetKind::Power && !n.is_return())
            .filter_map(|n| Some((n.source.as_ref()?, n)))
            .filter(move |(source, _)| source.part == part)
            .map(|(source, n)| (source.port.as_str(), n))
    }

    fn unit(&self, id: &'a str) -> PowerUnit<'a> {
        let mut channels: Vec<PowerChannel<'a>> = self
            .fed_by(id)
            .map(|(port, net)| PowerChannel {
                port,
                feed: Some(self.feed(id, net)),
            })
            .collect();
        let used: BTreeSet<&str> = channels.iter().map(|c| c.port).collect();
        let mut undecided = Vec::new();
        for (name, port) in self.resolved.parts.get(id).iter().flat_map(|p| &p.ports) {
            if port.kind != Some(NetKind::Power) || used.contains(name.as_str()) {
                continue;
            }
            match &port.net {
                None => channels.push(PowerChannel {
                    port: name,
                    feed: None,
                }),
                Some(net) if self.lacks_source(net) => undecided.push(PortRef::new(id, name)),
                Some(_) => {}
            }
        }
        channels.sort_by(|a, b| {
            let net = |c: &PowerChannel<'a>| c.feed.as_ref().map(|f| &f.net.id);
            port_order(a.port, b.port).then_with(|| net(a).cmp(&net(b)))
        });
        PowerUnit {
            part: id,
            channels,
            undecided,
        }
    }

    /// 供給元が書かれていない、太陽電池の入力でも戻りでもない電源のネットか。
    fn lacks_source(&self, net: &str) -> bool {
        let Some(net) = self.design.nets.get(net) else {
            return false;
        };
        let class = power_class(net, self.members_of(net), roles(self.resolved));
        net.source.is_none()
            && matches!(class, Some(PowerClass::Regulated | PowerClass::Unregulated))
    }

    fn members_of(&self, net: &Net) -> &[PortRef] {
        self.members.get(net.id.as_str()).map_or(&[], Vec::as_slice)
    }

    fn parts_on(&self, net: &Net) -> impl Iterator<Item = &'a str> {
        self.members_of(net)
            .iter()
            .filter_map(|m| self.design.parts.get(m.part.as_str()))
            .map(|p| p.id.as_str())
    }

    fn feed(&self, unit: &'a str, net: &'a Net) -> Feed<'a> {
        let parts: BTreeSet<&str> = self.parts_on(net).filter(|p| *p != unit).collect();
        let mut downstream = BTreeSet::new();
        let mut queue: Vec<&str> = parts.iter().copied().collect();
        while let Some(part) = queue.pop() {
            if self.role(part) == Some(Role::Battery) {
                continue;
            }
            for next in self.fed_by(part).flat_map(|(_, n)| self.parts_on(n)) {
                if next != unit && !parts.contains(next) && downstream.insert(next) {
                    queue.push(next);
                }
            }
        }
        Feed {
            net,
            regulated: is_regulated(net, self.members_of(net), roles(self.resolved)),
            parts,
            downstream,
        }
    }
}

/// ポートの名前の順。数字の並びは数として比べる（`OUT2` は `OUT10` より前）。
fn port_order(a: &str, b: &str) -> Ordering {
    chunks(a).cmp(&chunks(b)).then_with(|| a.cmp(b))
}

/// 名前を、数字でない並びと数の組に分ける（`OUT10A` → `("OUT", 10)`・`("A", 0)`）。
fn chunks(name: &str) -> Vec<(&str, u64)> {
    let mut out = Vec::new();
    let mut rest = name;
    while !rest.is_empty() {
        let text = rest
            .find(|c: char| c.is_ascii_digit())
            .unwrap_or(rest.len());
        let digits = rest[text..]
            .find(|c: char| !c.is_ascii_digit())
            .map_or(rest.len(), |n| text + n);
        // 桁があふれるほど長い数字は末尾に置く（同じ並びになるものは名前の綴りで決まる）
        let number = match &rest[text..digits] {
            "" => 0,
            d => d.parse().unwrap_or(u64::MAX),
        };
        out.push((&rest[..text], number));
        rest = &rest[digits..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_names_are_ordered_by_number() {
        let mut names = ["OUT10", "OUT2", "B1", "OUT2B", "3", "OUT02", "OUT"];
        names.sort_by(|a, b| port_order(a, b));
        assert_eq!(names, ["3", "B1", "OUT", "OUT02", "OUT2", "OUT2B", "OUT10"]);
    }
}
