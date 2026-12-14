//! Private metadata from Android sticker pack messages.
mod custom_add;
pub use custom_add::{CustomPackAdd, CustomPackMerge, PackHeader, PackRowFacts, PackWrite};
mod picker;
pub use picker::{
    CustomPackPicker, CustomPackToolbar, PickerCell, PickerRow, PickerSection, PickerSelection,
    PickerTitle, StickerPicker,
};
mod tray;
pub use tray::{StickerTray, TrayBinding, TrayDraw, TrayFrame};
mod accessibility;
pub use accessibility::StickerDescription;
mod reaction_image;
pub use reaction_image::{
    PlaybackChange, ReactionImage, ReactionSizing, StickerDrawable, StickerPlayback, StickerScale,
};
mod reaction_cache;
pub use reaction_cache::{ReactionCache, ReactionCell, ReactionUpdate, ReactionView};
mod reactions;
pub(crate) use reactions::provider_key;
pub use reactions::{
    InstalledReactionPack, ReactionGrid, ReactionSticker, RecentReaction, StarredReaction,
};
#[cfg(feature = "sticker-archives")]
mod archive;
#[cfg(feature = "sticker-archives")]
pub(crate) use archive::webp_content_hash;
#[cfg(feature = "sticker-archives")]
pub use archive::{
    PackAnimation, PackAnimationRewrite, PackArchive, PackArchiveError, PackDisplay, PackMedia,
    PackStickerInfo, StickerDisplay, StickerMetadata, StickerTrait,
};
use serde::{Deserialize, Serialize};

/// Android EAR origin after fallback for an unknown code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PackOrigin {
    /// Distributed by the platform.
    FirstParty,
    /// Distributed by another publisher.
    ThirdParty,
    /// Created by a user.
    UserCreated,
}

/// Ordered pack entry. Sender labels are never filesystem paths.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackSticker {
    /// Sender file label.
    pub file_name: String,
    /// Sender animation flag.
    pub animated: bool,
    /// Emoji labels in wire order.
    pub emojis: Vec<String>,
    /// Sender accessibility text.
    pub accessibility_label: String,
    /// Sender Lottie flag.
    pub lottie: bool,
    /// Untrusted media type.
    pub mime_type: String,
}
impl PackSticker {
    /// Android FgC.invoke joins labels with a comma and space.
    pub fn emoji_label(&self) -> String {
        self.emojis.join(", ")
    }
}
impl std::fmt::Debug for PackSticker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PackSticker([redacted])")
    }
}

/// Dimensions supplied with a complete thumbnail descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackThumbnail {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// A received pack manifest without media keys or download locations.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StickerPack {
    /// Sender pack ID.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Claimed publisher.
    pub publisher: String,
    /// All entries before any configured display limit.
    pub stickers: Vec<PackSticker>,
    /// Optional archive length in bytes.
    pub file_length: Option<u64>,
    /// Wire caption.
    pub caption: Option<String>,
    /// Sender description.
    pub description: String,
    /// Sender key timestamp converted to milliseconds.
    pub key_timestamp_ms: Option<i64>,
    /// Untrusted tray icon label.
    pub tray_icon_file_name: String,
    /// Thumbnail dimensions if available.
    pub thumbnail: Option<PackThumbnail>,
    /// Image data hash label supplied by the sender.
    pub image_data_hash: String,
    /// Declared pack size, independent of file length.
    pub pack_size: u64,
    /// Interpreted origin.
    pub origin: PackOrigin,
    /// Raw value, including unknown values.
    pub origin_code: Option<i32>,
}
impl StickerPack {
    /// EIi.A00 and Ept.A00 apply a positive limit and otherwise keep every item.
    pub fn visible_stickers(&self, limit: i32) -> &[PackSticker] {
        if limit > 0 {
            &self.stickers[..self.stickers.len().min(limit as usize)]
        } else {
            &self.stickers
        }
    }
}
impl std::fmt::Debug for StickerPack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StickerPack([redacted])")
    }
}
