//! カタログ品と共有カタログの出典の参照（`<カタログ名>/<ID>`）。

use serde::{Deserialize, Serialize};
use std::{borrow::Borrow, fmt, ops::Deref};

/// 出所付きの参照。診断で元の値を示せるように、読み込んだ文字列はそのまま保つ。
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CatalogRef(String);

impl CatalogRef {
    /// カタログ名と ID から参照を作る。ID の規則は検査が確認する。
    pub fn new(catalog: &str, item: &str) -> Self {
        Self(format!("{catalog}/{item}"))
    }

    /// 保存される文字列。
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// カタログ名を省いた値かどうかを区切りの有無で判定する。
    pub fn is_unqualified(text: &str) -> bool {
        !text.contains('/')
    }

    /// 参照の形に合う場合に、カタログ名と ID を返す。
    pub fn split(reference: &str) -> Option<(&str, &str)> {
        let (catalog, item) = reference.split_once('/')?;
        (!catalog.is_empty() && !item.is_empty() && !item.contains('/')).then_some((catalog, item))
    }
}

impl Borrow<str> for CatalogRef {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<str> for CatalogRef {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Deref for CatalogRef {
    type Target = str;

    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl From<String> for CatalogRef {
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl From<&str> for CatalogRef {
    fn from(text: &str) -> Self {
        Self(text.to_owned())
    }
}

impl PartialEq<String> for CatalogRef {
    fn eq(&self, other: &String) -> bool {
        self.as_str() == other
    }
}

impl fmt::Debug for CatalogRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl fmt::Display for CatalogRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// API では文字列のまま渡す。
impl ts_rs::TS for CatalogRef {
    type WithoutGenerics = Self;
    type OptionInnerType = Self;

    fn name(_: &ts_rs::Config) -> String {
        "string".to_owned()
    }

    fn inline(cfg: &ts_rs::Config) -> String {
        Self::name(cfg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn catalog_ref_round_trips_as_a_string_in_json_and_toml() {
        let reference = CatalogRef::new("local", "wheel");
        assert_eq!(CatalogRef::split(&reference), Some(("local", "wheel")));
        let json = r#""local/wheel""#;
        assert_eq!(serde_json::to_string(&reference).unwrap(), json);
        assert_eq!(serde_json::from_str::<CatalogRef>(json).unwrap(), reference);

        let text = "item = \"local/wheel\"\n";
        let refs = BTreeMap::from([("item".to_owned(), reference)]);
        assert_eq!(toml::to_string(&refs).unwrap(), text);
        assert_eq!(
            toml::from_str::<BTreeMap<String, CatalogRef>>(text).unwrap(),
            refs
        );
    }

    #[test]
    fn invalid_authored_text_is_retained_for_diagnostics() {
        for text in ["wheel", "/wheel", "local/", "local/wheel/extra"] {
            let reference = CatalogRef::from(text);
            assert_eq!(reference.as_str(), text);
            assert!(CatalogRef::split(&reference).is_none());
        }
    }
}
