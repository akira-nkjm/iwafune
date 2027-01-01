//! 部品ファイルの編集（属性・フィールド・取付・ポート）と、新しい部品ファイルの正規形。

use super::Edits;
use super::doc::{self, set, set_opt, string, strings, table_mut, table_opt};
use super::joint::joint_table;
use super::sync::{is_header_table, place_after, put, sync_table};
use crate::codec::{
    encode_quantity, encode_quaternion, encode_state_cell, encode_value, encode_vector,
};
use crate::error::StoreError;
use crate::profile as format;
use fune_model::design::{Joint, Mount, MountLoad, Part, PartField, PartFieldName, Pose};
use fune_model::value::{Authored, Scalar, Value};
use toml_edit::{DocumentMut, Item, Table};

/// `[mount]` の表。
fn mount_table(mount: &Mount) -> Table {
    let mut t = Table::new();
    t.insert("on", string(mount.on.as_str()));
    if let Some(point) = &mount.point {
        t.insert("point", string(point));
    }
    if let Some(load) = &mount.load {
        t.insert("load", Item::Table(load_table(load)));
    }
    t
}

fn load_table(load: &MountLoad) -> Table {
    let mut t = Table::new();
    if let Some(count) = load.fastener_count {
        t.insert("fastener_count", toml_edit::value(i64::from(count)));
    }
    for (key, _, quantity) in load.allowables() {
        if let Some(q) = quantity {
            t.insert(key, Item::Value(encode_quantity(q)));
        }
    }
    t
}

/// `[pose]`・`[mount_points.<名前>]` の表。
fn pose_table(pose: &Pose) -> Table {
    let mut t = Table::new();
    if let Some(p) = &pose.position {
        t.insert("position", Item::Value(encode_vector(p, None)));
    }
    if let Some(q) = &pose.orientation {
        t.insert("orientation", Item::Value(encode_quaternion(q, None)));
    }
    t
}

/// 部品ファイルの見出しの表の正規の順。
pub const PART_SECTIONS: &[&str] = &["mount", "pose", "joint", "mount_points", "attr", "ports"];

/// 部品ファイルを編集する（新しく足した表は正規の位置に置く）。
fn edit_part<T>(
    edits: &mut Edits,
    file: &str,
    f: impl FnOnce(&mut DocumentMut) -> Result<T, StoreError>,
) -> Result<T, StoreError> {
    edits.edit(file, |doc| {
        let out = f(doc)?;
        doc::order_tables(doc, PART_SECTIONS);
        Ok(out)
    })
}

/// 表を置き換える（無ければ作って `=` を揃える。`None` なら消す）。
fn sync_section(
    doc: &mut DocumentMut,
    key: &str,
    desired: Option<Table>,
) -> Result<(), StoreError> {
    match desired {
        Some(t) => {
            let fresh = !doc.contains_key(key);
            let table = table_mut(doc, &[key])?;
            sync_table(table, t);
            if fresh {
                format::align_table(table);
            }
        }
        None => {
            doc.as_table_mut().remove(key);
        }
    }
    Ok(())
}

/// 型付きのフィールド → ファイルの値（None なら書かない。員数 1・空の候補は既定なので書かない）。
/// 新しいファイルの見出しと 1 フィールドの書き込みで共通。
fn field_item(field: &PartField) -> Option<Item> {
    match field {
        PartField::Label(v) | PartField::Description(v) | PartField::Kind(v) => {
            v.as_deref().map(string)
        }
        PartField::Catalog(v) => v.as_deref().map(string),
        PartField::Redundancy(fune_model::design::Redundancy::None) => None,
        PartField::Redundancy(r) => Some(string(r.as_str())),
        PartField::Count(1) => None,
        PartField::Count(n) => Some(Item::Value(i64::from(*n).into())),
        PartField::Maturity(m) => m.map(|m| string(m.as_str())),
        PartField::Candidates(c) if c.is_empty() => None,
        PartField::Candidates(c) => Some(strings(c.iter().map(|id| id.as_str()))),
    }
}

/// 見出しのキー（正規の順は `PartFieldName` の宣言の順）。
fn insert_header(top: &mut Table, part: &Part) {
    for &key in PartFieldName::ALL {
        if let Some(item) = field_item(&PartField::of(part, key)) {
            top.insert(key.as_str(), item);
        }
    }
}

/// 新しい部品ファイルの本文（正規形: 見出しのキー → mount → pose → joint → mount_points → attr → ports）。
pub fn new_part_text(part: &Part) -> String {
    let mut doc = DocumentMut::new();
    let top = doc.as_table_mut();
    insert_header(top, part);
    if let Some(m) = &part.mount {
        top.insert("mount", Item::Table(mount_table(m)));
    }
    if let Some(p) = &part.pose {
        top.insert("pose", Item::Table(pose_table(p)));
    }
    if let Some(j) = &part.joint {
        top.insert("joint", Item::Table(joint_table(j)));
    }
    if !part.mount_points.is_empty() {
        let mut points = Table::new();
        points.set_implicit(true);
        for (name, pose) in &part.mount_points {
            points.insert(name, Item::Table(pose_table(pose)));
        }
        top.insert("mount_points", Item::Table(points));
    }
    if !part.attr.is_empty() {
        let mut attr = Table::new();
        for (id, value) in &part.attr {
            attr.insert(id.as_str(), encode_value(value));
        }
        top.insert("attr", Item::Table(attr));
    }
    if !part.ports.is_empty() {
        let mut ports = Table::new();
        ports.set_implicit(true);
        for (name, binding) in &part.ports {
            let mut t = Table::new();
            if let Some(net) = &binding.net {
                t.insert("net", string(net.as_str()));
            }
            ports.insert(name, Item::Table(t));
        }
        top.insert("ports", Item::Table(ports));
    }
    format::finish(doc)
}

/// 属性の値を丸ごと書く（状態ごとの値は状態ごとの行に合わせる）。
pub fn set_attr(
    edits: &mut Edits,
    file: &str,
    attr: &str,
    value: &Authored<Value>,
) -> Result<(), StoreError> {
    edit_part(edits, file, |doc| {
        let table = table_mut(doc, &["attr"])?;
        let added = !table.contains_key(attr);
        put(table, attr, encode_value(value));
        if added {
            place_sorted(table, attr);
        }
        Ok(())
    })
}

/// 新しく足した属性 `key` を、正規の順（ID の昇順。新しいファイルの書き手 `new_part_text` が `BTreeMap` の順に書く）での
/// 直前の属性のすぐ後ろに置く（直前が無ければ先頭）。既にある属性は動かさない（手で並べ替えたファイルは並べ替えない）。
/// 値の行（`x = { … }`）は値の行どうし、見出しの表（`[attr.x]`）は見出しの表どうしで直前を探す
/// （値の行は常に見出しの表より前に出力されるため）。見出しの表の出力の順は位置で決まるので、直前の表と同じ位置にして
/// 表の中の並び（同じ位置なら先に並んだ方が先）で後ろに出す。
fn place_sorted(table: &mut Table, key: &str) {
    let header = table.get(key).is_some_and(is_header_table);
    let same_kind = |k: &str, item: &Item| k != key && is_header_table(item) == header;
    let siblings: Vec<(String, Option<isize>)> = table
        .iter()
        .filter(|(k, item)| same_kind(k, item))
        .map(|(k, item)| (k.to_string(), item.as_table().and_then(Table::position)))
        .collect();
    let latest = siblings
        .iter()
        .filter(|(k, _)| k.as_str() < key)
        .max_by(|a, b| a.0.cmp(&b.0));
    place_after(table, key, latest.map(|(k, _)| k.as_str()));
    if header {
        let position = match latest {
            Some((_, p)) => *p,
            None => siblings.iter().filter_map(|(_, p)| *p).min(),
        };
        if let (Some(position), Some(Item::Table(t))) = (position, table.get_mut(key)) {
            t.set_position(Some(position));
        }
    }
}

/// 状態ごとの値の 1 セルを書く（`[attr.<attr>]` の 1 行）。
pub fn set_attr_state(
    edits: &mut Edits,
    file: &str,
    attr: &str,
    state: &str,
    cell: &Authored<Scalar>,
) -> Result<(), StoreError> {
    edit_part(edits, file, |doc| {
        let fresh = table_opt(doc, &["attr", attr]).is_none();
        let table = table_mut(doc, &["attr", attr])?;
        put(table, state, encode_state_cell(state, cell));
        if fresh {
            // 新しい属性の表（`[attr.power]`）も、値ごと書く場合と同じ正規の位置に置く
            place_sorted(table_mut(doc, &["attr"])?, attr);
        }
        Ok(())
    })
}

/// 属性の上書きを消す（`state` があればそのセルだけ）。消したら true。
pub fn unset_attr(
    edits: &mut Edits,
    file: &str,
    attr: &str,
    state: Option<&str>,
) -> Result<bool, StoreError> {
    edit_part(edits, file, |doc| {
        let removed = match state {
            Some(state) => {
                table_opt(doc, &["attr", attr]).is_some_and(|t| doc::remove_aligned(t, state))
            }
            None => table_opt(doc, &["attr"]).is_some_and(|t| doc::remove_aligned(t, attr)),
        };
        doc::drop_if_empty(doc, &["attr", attr]);
        doc::drop_if_empty(doc, &["attr"]);
        Ok(removed)
    })
}

/// 型付きのフィールドを書く。
pub fn set_field(edits: &mut Edits, file: &str, field: &PartField) -> Result<(), StoreError> {
    let item = field_item(field);
    edit_part(edits, file, |doc| {
        set_opt(doc.as_table_mut(), field.name(), item);
        Ok(())
    })
}

/// 取付と姿勢を書く。
pub fn place(
    edits: &mut Edits,
    file: &str,
    mount: Option<&Mount>,
    pose: Option<&Pose>,
) -> Result<(), StoreError> {
    edit_part(edits, file, |doc| {
        sync_section(doc, "mount", mount.map(mount_table))?;
        sync_section(doc, "pose", pose.map(pose_table))?;
        Ok(())
    })
}

/// 取付の許容荷重だけを書き替える。
pub fn set_mount_load(
    edits: &mut Edits,
    file: &str,
    load: Option<&MountLoad>,
) -> Result<(), StoreError> {
    edit_part(edits, file, |doc| {
        if let Some(load) = load {
            sync_table(table_mut(doc, &["mount", "load"])?, load_table(load));
        } else if let Some(mount) = table_opt(doc, &["mount"]) {
            mount.remove("load");
        }
        Ok(())
    })
}

/// 関節 `[joint]` を書く（None なら消す）。
pub fn set_joint(edits: &mut Edits, file: &str, joint: Option<&Joint>) -> Result<(), StoreError> {
    edit_part(edits, file, |doc| {
        sync_section(doc, "joint", joint.map(joint_table))
    })
}

/// 取付先の ID を書き換える（名前の変更に伴う）。
pub fn rename_mount_target(edits: &mut Edits, file: &str, to: &str) -> Result<(), StoreError> {
    edit_part(edits, file, |doc| {
        if let Some(t) = table_opt(doc, &["mount"]) {
            set(t, "on", string(to));
        }
        Ok(())
    })
}

/// ポートのネット所属を書く（None ならポートの表ごと消す）。
pub fn set_port(
    edits: &mut Edits,
    file: &str,
    port: &str,
    net: Option<&str>,
) -> Result<(), StoreError> {
    edit_part(edits, file, |doc| {
        match net {
            Some(net) => set(table_mut(doc, &["ports", port])?, "net", string(net)),
            None => {
                if let Some(ports) = table_opt(doc, &["ports"]) {
                    ports.remove(port);
                }
                doc::drop_if_empty(doc, &["ports"]);
            }
        }
        Ok(())
    })
}

/// 取付点を書く（None なら消す）。
pub fn set_mount_point(
    edits: &mut Edits,
    file: &str,
    point: &str,
    pose: Option<&Pose>,
) -> Result<(), StoreError> {
    edit_part(edits, file, |doc| {
        match pose {
            Some(p) => {
                let fresh = table_opt(doc, &["mount_points", point]).is_none();
                let table = table_mut(doc, &["mount_points", point])?;
                sync_table(table, pose_table(p));
                if fresh {
                    format::align_table(table);
                }
            }
            None => {
                if let Some(points) = table_opt(doc, &["mount_points"]) {
                    points.remove(point);
                }
                doc::drop_if_empty(doc, &["mount_points"]);
            }
        }
        Ok(())
    })
}
