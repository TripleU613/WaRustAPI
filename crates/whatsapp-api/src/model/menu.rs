//! Received Android lists. All labels and identifiers are untrusted.
use super::message::LocationThumbnail;
use serde::{Deserialize, Serialize};

/// Android list type, from BtQ.forNumber.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MenuKind {
    /// User can select one row.
    SingleSelect,
    /// Product selection.
    ProductList,
}

/// A private list message. Receiving a menu does not act on it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListMenu {
    /// List discriminator.
    pub kind: MenuKind,
    /// Display heading.
    pub title: String,
    /// Main text.
    pub description: String,
    /// Button label.
    pub button: String,
    /// Footer label.
    pub footer: String,
    /// Original section order.
    pub sections: Vec<MenuSection>,
    /// Product information when the owner is representable.
    pub catalog: Option<ProductCatalog>,
}

macro_rules! private_debug {
    ($name:ident) => {
        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(concat!(stringify!($name), "([redacted])"))
            }
        }
    };
}
private_debug!(ListMenu);
private_debug!(MenuSection);
private_debug!(MenuRow);
private_debug!(ProductCatalog);
private_debug!(ProductSection);

/// One ordered list section.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuSection {
    /// Heading, possibly empty for the first section.
    pub title: String,
    /// Ordered entries, including repeated IDs.
    pub rows: Vec<MenuRow>,
}

/// A single list choice.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuRow {
    /// Display name.
    pub title: String,
    /// Optional description, empty by default.
    pub description: String,
    /// Sender-provided row ID.
    pub id: String,
}

/// Embedded product metadata. No external catalog lookup occurs.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductCatalog {
    /// Claimed business identity.
    pub owner: String,
    /// Header product identifier.
    pub header_id: String,
    /// Signature-checked, unrendered image bytes.
    pub thumbnail: Option<LocationThumbnail>,
    /// Ordered product groups.
    pub sections: Vec<ProductSection>,
}

/// Product section with unverified product IDs.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductSection {
    /// Display heading.
    pub title: String,
    /// Product IDs in wire order.
    pub ids: Vec<String>,
}
