//! 型レベル次元と別名の共有定義。
use crate::{Dimension as RuntimeDimension, Rational};
#[path = "typed/aliases.rs"]
mod aliases;
#[path = "typed/private.rs"]
pub(crate) mod private;
pub use aliases::*;
/// 実行時の次元と厳密に対応する型レベルの物理次元。
///
/// 型レベルと実行時の表現を一致させるためにトレイトを封印し、
/// 次元は名前付きの別名を通じて提供する。
pub trait Dimension: private::Sealed {
    /// この型レベルの次元に対応する実行時の次元。
    const DIM: RuntimeDimension;
}
