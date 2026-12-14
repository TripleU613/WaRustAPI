//! Local presentation instructions for Android 2.26.43.72 status reactions.
use super::{ReactionCache, ReactionCell, ReactionUpdate};

/// Resolved square dimensions for StatusReplyActivity.A5i.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReactionSizing {
    /// Width and height to assign to each ImageView. None preserves its layout.
    pub layout_px: Option<u32>,
    /// Width and height passed to A8T for an actual sticker.
    pub request_px: u32,
}

impl ReactionSizing {
    /// Apply setting 0x6ca0 and the APK's default dimension resources.
    /// Requires positive display density in dots per inch.
    pub fn from_dpi(dpi: u16, fixed: bool) -> Option<Self> {
        if dpi == 0 {
            return None;
        }
        // 1p2.A01 calls Math.round(72f * densityDpi / 160f).
        let px = |dp: u32| (dp * u32::from(dpi) + 80) / 160;
        if fixed {
            let side = px(72);
            Some(Self {
                layout_px: Some(side),
                request_px: side,
            })
        } else {
            // 0x7f070f91 and 0x7f070f8f are independent getDimensionPixelSize
            // reads. Positive nonzero dimensions have a one-pixel minimum.
            Some(Self::resources(px(64).max(1) as u16, px(24).max(1) as u16))
        }
    }

    /// Resource branch with caller-resolved pixel sizes for device overrides.
    pub fn resources(first_px: u16, second_px: u16) -> Self {
        // 8t1.A04 adds the two sizes, A5i at 02e0 doubles the result.
        Self {
            layout_px: None,
            request_px: 2 * (u32::from(first_px) + u32::from(second_px)),
        }
    }
}

/// One cell operation. Only Sticker cells submit an image request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReactionImage {
    /// ImageView resource identifier in the reference build.
    pub view_id: u32,
    /// Optional square layout update applied before checking the cell.
    pub layout_px: Option<u32>,
    /// Loading sets the indicator, Failed hides the cell, Sticker binds its index.
    pub cell: ReactionCell,
    /// Square image size supplied to the loader for this operation.
    pub request_px: Option<u32>,
}

impl ReactionImage {
    /// StatusReplyActivity.A5i 0340, drawable/sticker_loading_indicator.
    pub const LOADING_DRAWABLE: u32 = 0x7f08_0c78;
}

impl ReactionUpdate {
    /// Expand the enabled status reply grid into image operations in view order.
    /// Emoji fallback changes the container without binding images.
    pub fn images(&self, sizing: ReactionSizing) -> Option<[ReactionImage; 6]> {
        let Self::Bind { cells, .. } = self else {
            return None;
        };
        Some(std::array::from_fn(|i| ReactionImage {
            view_id: ReactionCache::VIEW_IDS[i],
            layout_px: sizing.layout_px,
            cell: cells[i],
            request_px: matches!(cells[i], ReactionCell::Sticker(_)).then_some(sizing.request_px),
        }))
    }
}

/// StickerView drawable categories needed for local playback decisions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StickerDrawable {
    /// Static Android BitmapDrawable.
    Bitmap,
    /// Other non-animatable image or placeholder.
    Static,
    /// 8wP with its existing A01 repeat limit.
    Frames(i32),
    /// Nj9 with a ValueAnimator.
    Animator,
    /// Other Android Animatable.
    OtherAnimation,
}

/// Scale type applied by StickerView.setImageDrawable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StickerScale {
    /// Use the drawable matrix.
    Matrix,
    /// Scale to fill and crop.
    CenterCrop,
    /// Fit within the view.
    FitCenter,
}

impl StickerDrawable {
    /// Only Nj9 and BitmapDrawable honor StickerView.A04.
    pub fn scale(self, center_crop: bool) -> StickerScale {
        match self {
            Self::Frames(_) => StickerScale::Matrix,
            Self::Bitmap | Self::Animator if center_crop => StickerScale::CenterCrop,
            _ => StickerScale::FitCenter,
        }
    }
}

/// Standalone StickerView state. A tray with a shared animation host is outside this model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StickerPlayback {
    /// CKB.A03, media animation setting.
    pub enabled: bool,
    /// StickerView.A07, prevents starting the animation.
    pub disabled: bool,
    /// StickerView.A05, allows automatic restart on attachment or visibility.
    pub auto_start: bool,
    /// StickerView.A03, updated by the reaction loader callback.
    pub indefinite: bool,
    /// StickerView.A00 from setMaxLoops.
    pub max_loops: i32,
}

/// Operations to apply to the current standalone drawable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackChange {
    /// Leave the current playback state alone.
    Keep,
    /// Stop a running frame or ordinary animatable drawable.
    Stop,
    /// Start an ordinary animatable.
    Start,
    /// Set ValueAnimator repeat count. Zero on hide finishes the current pass.
    Animator {
        /// Android -1 indicates indefinite looping.
        repeats: i32,
        /// Start only if idle.
        start: bool,
    },
    /// Update the frame drawable and optionally restart its loop counter.
    Frames {
        /// New A02 value.
        indefinite: bool,
        /// Effective A01 value.
        limit: i32,
        /// Reset A00 after increasing a running limit.
        reset: bool,
        /// Start only if idle.
        start: bool,
    },
}

impl StickerPlayback {
    /// Aes.CIz case 3 only sets the loop flag on success.
    pub fn loaded(&mut self, success: bool) {
        if success {
            self.indefinite = true;
        }
    }

    /// StickerView.A04 and setRepeatCount without a coalesced tray host.
    pub fn play(self, drawable: StickerDrawable, running: bool) -> PlaybackChange {
        if !self.enabled || self.disabled {
            return PlaybackChange::Keep;
        }
        match drawable {
            StickerDrawable::Frames(old) => PlaybackChange::Frames {
                indefinite: self.indefinite,
                limit: if running {
                    old.max(self.max_loops)
                } else {
                    self.max_loops
                },
                reset: running && old < self.max_loops,
                start: !running,
            },
            StickerDrawable::Animator => PlaybackChange::Animator {
                repeats: if self.indefinite { -1 } else { self.max_loops },
                start: !running,
            },
            StickerDrawable::OtherAnimation if !running => PlaybackChange::Start,
            _ => PlaybackChange::Keep,
        }
    }

    /// Attach and visible events pass true. Detach and non-visible events
    /// pass false. Android permits stopping even if the view is disabled.
    pub fn visibility(
        self,
        visible: bool,
        drawable: StickerDrawable,
        running: bool,
    ) -> PlaybackChange {
        if visible {
            if self.auto_start && self.indefinite {
                return self.play(drawable, running);
            }
            return PlaybackChange::Keep;
        }
        if !self.enabled || !running {
            return PlaybackChange::Keep;
        }
        // StickerView.A05 sets the animator count to zero without stopping it.
        match drawable {
            StickerDrawable::Animator => PlaybackChange::Animator {
                repeats: 0,
                start: false,
            },
            StickerDrawable::Frames(_) | StickerDrawable::OtherAnimation => PlaybackChange::Stop,
            _ => PlaybackChange::Keep,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playback() -> StickerPlayback {
        StickerPlayback {
            enabled: true,
            disabled: false,
            auto_start: true,
            indefinite: false,
            max_loops: 3,
        }
    }

    #[test]
    fn independent_resource_rounding_and_fixed_layout() {
        assert_eq!(ReactionSizing::from_dpi(0, true), None);
        assert_eq!(
            ReactionSizing::from_dpi(420, true),
            Some(ReactionSizing {
                layout_px: Some(189),
                request_px: 189
            })
        );
        // 161 dpi rounds each of 64.4 and 24.15 down before summing.
        assert_eq!(
            ReactionSizing::from_dpi(161, false),
            Some(ReactionSizing {
                layout_px: None,
                request_px: 176
            })
        );
        assert_eq!(ReactionSizing::resources(200, 35).request_px, 470);
        assert_eq!(ReactionSizing::from_dpi(1, false).unwrap().request_px, 4);
    }

    #[test]
    fn only_stickers_submit_requests_but_fixed_size_reaches_every_cell() {
        let mut cells = [ReactionCell::Failed; 6];
        cells[0] = ReactionCell::Loading;
        cells[2] = ReactionCell::Sticker(42);
        let sizing = ReactionSizing::from_dpi(240, true).unwrap();
        let images = ReactionUpdate::Bind { paged: true, cells }
            .images(sizing)
            .unwrap();
        for (i, image) in images.iter().enumerate() {
            assert_eq!(image.view_id, ReactionCache::VIEW_IDS[i]);
            assert_eq!(image.layout_px, Some(108));
            assert_eq!(image.cell, cells[i]);
            assert_eq!(image.request_px, (i == 2).then_some(108));
        }
        assert!(
            ReactionUpdate::Fallback {
                paged: false,
                select_emoji: true,
                notify_stickers: true
            }
            .images(sizing)
            .is_none()
        );
    }

    #[test]
    fn load_callback_only_enables_looping_and_visible_restart_requires_both_flags() {
        let mut p = playback();
        let d = StickerDrawable::Animator;
        assert_eq!(
            p.play(d, false),
            PlaybackChange::Animator {
                repeats: 3,
                start: true
            }
        );
        assert_eq!(p.visibility(true, d, false), PlaybackChange::Keep);
        p.loaded(true);
        p.loaded(false);
        assert_eq!(
            p.visibility(true, d, false),
            PlaybackChange::Animator {
                repeats: -1,
                start: true
            }
        );
        p.auto_start = false;
        assert_eq!(p.visibility(true, d, false), PlaybackChange::Keep);
        p.disabled = true;
        assert_eq!(p.play(d, false), PlaybackChange::Keep);
        assert_eq!(
            p.visibility(false, d, true),
            PlaybackChange::Animator {
                repeats: 0,
                start: false
            }
        );
        assert_eq!(
            p.visibility(false, StickerDrawable::Frames(1), true),
            PlaybackChange::Stop
        );
        p.enabled = false;
        assert_eq!(p.visibility(false, d, true), PlaybackChange::Keep);
    }

    #[test]
    fn running_frame_limits_only_increase() {
        for (running, old, limit, reset) in [
            (true, 1, 3, true),
            (true, 4, 4, false),
            (true, 3, 3, false),
            (false, 5, 3, false),
        ] {
            assert_eq!(
                playback().play(StickerDrawable::Frames(old), running),
                PlaybackChange::Frames {
                    indefinite: false,
                    limit,
                    reset,
                    start: !running
                }
            );
        }
        assert_eq!(StickerDrawable::Frames(0).scale(true), StickerScale::Matrix);
        assert_eq!(
            StickerDrawable::Bitmap.scale(true),
            StickerScale::CenterCrop
        );
        assert_eq!(
            StickerDrawable::Animator.scale(false),
            StickerScale::FitCenter
        );
        assert_eq!(
            StickerDrawable::OtherAnimation.scale(true),
            StickerScale::FitCenter
        );
    }
}
