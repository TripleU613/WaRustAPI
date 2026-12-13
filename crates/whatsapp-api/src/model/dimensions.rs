//! Android 2.26.43.72 dimension writes, independent of raw field presence.
use super::message::{MediaDisplay, MediaKind};

/// Inputs forwarded by FOs.CR7 and FOu.CR7. The two booleans are
/// combined by F2D.A06 before the projector is invoked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DimensionContext {
    /// F2D.A00, the integer mode passed to EwA.A03 and F1B.A05.
    pub mode: i32,
    /// Result of F2D.A06 (A0W or A0X).
    pub a06: bool,
    /// Android chat JID type, checked by 0Dn.A0a.
    pub chat_jid_type: i32,
}

/// Dimension assignments for a single projector call. None means no write
/// to that axis. A zero write is distinct from leaving a value unchanged.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DimensionWrites {
    /// Width in pixels.
    pub width: Option<u32>,
    /// Height in pixels.
    pub height: Option<u32>,
}

/// Remote preview metadata only. No path, digest or key is retained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RemoteThumbnail {
    /// Eel.A01 0220..02fc requires both digests and the parent key.
    Document {
        /// Only assigned when Di0.11 is present.
        key_timestamp_ms: Option<i64>,
    },
    /// EwA.A03 010c..0160 or F1B.A05 02f6..0352.
    BothDigests {
        /// Missing DiL.12 or DiM.14 defaults to zero.
        key_timestamp_ms: i64,
    },
    /// EwA.A03 02fa..033e or F1B.A05 0488..04d0. Only for JID type 21.
    PlainOnly,
}

impl MediaDisplay {
    /// Select the remote preview declaration for an admitted attachment.
    /// This does not verify the digests or attempt a download.
    pub fn thumbnail_write(&self, context: DimensionContext) -> Option<RemoteThumbnail> {
        if context.mode == 1 && !context.a06 {
            return None;
        }
        self.remote_thumbnail
            .filter(|v| *v != RemoteThumbnail::PlainOnly || context.chat_jid_type == 21)
    }

    /// Evaluate Android dimension assignments for an admitted attachment.
    /// Documents return thumbnail assignments. Image and video fields
    /// retain their original wire presence on the event.
    pub fn dimension_writes(&self, kind: MediaKind, context: DimensionContext) -> DimensionWrites {
        // EwA.A03 0018..004a, F1B.A05 0022..0054 and Eel.A01
        // 001a..003e exit before any dimension assignment in caption mode.
        if context.mode == 1 && !context.a06 {
            return DimensionWrites::default();
        }
        match kind {
            // Eel.A01 022c..0254 skips the entire preview object if incomplete.
            MediaKind::Document
                if !matches!(
                    self.thumbnail_write(context),
                    Some(RemoteThumbnail::Document { .. })
                ) =>
            {
                DimensionWrites::default()
            }
            // Eel.A01 02ce..02f6 checks each preview dimension separately.
            MediaKind::Document => DimensionWrites {
                width: self.thumbnail_width,
                height: self.thumbnail_height,
            },
            MediaKind::Image | MediaKind::Video => {
                // EwA.A03 0072..008c,04e8..0510 and F1B.A05
                // 0062..007a,0108..0130. 0Dn.A0a matches type 21.
                if (context.a06 || context.chat_jid_type == 21)
                    && (self.width.is_none() || self.height.is_none())
                {
                    return DimensionWrites::default();
                }
                DimensionWrites {
                    width: Some(self.width.unwrap_or_default()),
                    height: Some(self.height.unwrap_or_default()),
                }
            }
            MediaKind::Audio | MediaKind::Sticker => DimensionWrites::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn caption_path_precedes_type_check_and_pairing_preserves_explicit_zero() {
        let media = MediaDisplay {
            width: Some(0),
            height: Some(17),
            ..Default::default()
        };
        for kind in [MediaKind::Image, MediaKind::Video] {
            for chat_jid_type in [0, 21] {
                let ctx = DimensionContext {
                    mode: 1,
                    a06: false,
                    chat_jid_type,
                };
                assert_eq!(
                    media.dimension_writes(kind, ctx),
                    DimensionWrites::default()
                );
                let ctx = DimensionContext { a06: true, ..ctx };
                assert_eq!(
                    media.dimension_writes(kind, ctx),
                    DimensionWrites {
                        width: Some(0),
                        height: Some(17)
                    }
                );
            }
        }
    }
    #[test]
    fn document_caption_only_skips_even_present_thumbnail_dimensions() {
        let m = MediaDisplay {
            remote_thumbnail: Some(RemoteThumbnail::Document {
                key_timestamp_ms: None,
            }),
            thumbnail_width: Some(11),
            thumbnail_height: Some(12),
            ..Default::default()
        };
        let ctx = DimensionContext {
            mode: 1,
            a06: false,
            chat_jid_type: 21,
        };
        assert_eq!(
            m.dimension_writes(MediaKind::Document, ctx),
            DimensionWrites::default()
        );
        assert_eq!(
            m.dimension_writes(MediaKind::Document, DimensionContext { a06: true, ..ctx }),
            DimensionWrites {
                width: Some(11),
                height: Some(12)
            }
        );
    }

    #[test]
    fn empty_dimensions_write_zero_only_on_the_unconditional_branch() {
        let ctx = DimensionContext {
            mode: 0,
            a06: false,
            chat_jid_type: 0,
        };
        let media = MediaDisplay::default();
        assert_eq!(
            media.dimension_writes(MediaKind::Video, ctx),
            DimensionWrites {
                width: Some(0),
                height: Some(0)
            }
        );
        for kind in [MediaKind::Audio, MediaKind::Sticker, MediaKind::Document] {
            assert_eq!(
                media.dimension_writes(kind, ctx),
                DimensionWrites::default()
            );
        }
    }
}
