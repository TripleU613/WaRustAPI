//! Offline shared sticker tray, Android 2.26.43.72.
use super::{PlaybackChange, StickerDrawable, StickerPlayback};

/// Local object identities for the holder and frame drawable in 9on.
/// Keep these distinct across recycled drawable instances.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrayBinding {
    /// Stable holder identity, independent of its adapter position.
    pub holder: usize,
    /// Identity of the drawable currently owned by this holder.
    pub drawable: usize,
}

/// Current inputs for one draw pass. Coordinates are relative to the tray.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrayFrame {
    /// Left and top after offsetDescendantRectToMyCoords.
    pub origin: [i32; 2],
    /// Measured sticker view width and height.
    pub size: [u32; 2],
    /// A28.A0A fallback bitmap width and height.
    pub fallback: [u32; 2],
    /// A28.A02 decoded frame width and height, when present.
    pub current: Option<[u32; 2]>,
    /// 8wP.A03.
    pub running: bool,
    /// 8wP.A09 enables aspect scaling for square fallback images too.
    pub scale_square: bool,
    /// 8wP.A0A requests fill when A09 is enabled.
    pub crop: bool,
}

/// One Android Canvas draw command, before any host canvas clipping.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrayDraw {
    /// Holder and drawable to paint.
    pub binding: TrayBinding,
    /// Use the current bitmap instead of the fallback.
    pub current: bool,
    /// Left, top, right and bottom in tray coordinates.
    pub destination: [f32; 4],
}

impl TrayFrame {
    fn draw(self, binding: TrayBinding) -> Option<TrayDraw> {
        // 92b.A03 skips unmeasured children. 8wP.draw selects the running
        // frame, but A00 tests squareness on the fallback independently.
        if self.size.contains(&0) || self.fallback.contains(&0) {
            return None;
        }
        let bitmap = self.current.filter(|_| self.running);
        let source = bitmap.unwrap_or(self.fallback);
        if source.contains(&0) {
            return None;
        }
        let [left, top] = self.origin.map(|v| v as f32);
        let [width, height] = self.size.map(|v| v as f32);
        let destination = if !self.scale_square && self.fallback[0] == self.fallback[1] {
            // 8wP.A00 00de uses the unscaled integer bounds directly.
            [
                left,
                top,
                self.origin[0].wrapping_add_unsigned(self.size[0]) as f32,
                self.origin[1].wrapping_add_unsigned(self.size[1]) as f32,
            ]
        } else {
            let [w, h] = source.map(|v| v as f32);
            let scale = if self.scale_square && self.crop {
                (width / w).max(height / h)
            } else {
                (width / w).min(height / h)
            };
            let x = left + (width - w * scale) / 2.0;
            let y = top + (height - h * scale) / 2.0;
            [x, y, x + w * scale, y + h * scale]
        };
        Some(TrayDraw {
            binding,
            current: bitmap.is_some(),
            destination,
        })
    }
}

/// Serialized model of one 9ur RecyclerView animation host. A true return
/// from frame_ready asks the caller to post a single animation callback.
#[derive(Debug, Default)]
pub struct StickerTray {
    bindings: Vec<TrayBinding>,
    pending: bool,
}

impl StickerTray {
    /// Register an eligible shared frame drawable, moving a recycled holder
    /// to the tail. Returns the previous binding to detach and the playback
    /// change. Disabled playback leaves existing registrations untouched.
    #[must_use]
    pub fn bind(
        &mut self,
        binding: TrayBinding,
        playback: StickerPlayback,
        previous_limit: i32,
        running: bool,
    ) -> (Option<TrayBinding>, PlaybackChange) {
        let change = playback.play(StickerDrawable::Frames(previous_limit), running);
        if change == PlaybackChange::Keep {
            return (None, change);
        }
        // StickerView.A04 0072..00aa registers before starting an idle drawable.
        let old = self.unbind(binding.holder);
        self.bindings.push(binding);
        (old, change)
    }

    /// Remove a holder on rebind or detach. The returned drawable loses its
    /// frame callback and the caller stops it if running (Holder.Cr0).
    /// Already posted callbacks still run against the latest list.
    pub fn unbind(&mut self, holder: usize) -> Option<TrayBinding> {
        let i = self.bindings.iter().position(|b| b.holder == holder)?;
        Some(self.bindings.remove(i))
    }

    /// 8wP.Byb and Ajn.run case 32. Ignore removed callbacks and combine
    /// all live frame notifications until the next animation tick.
    pub fn frame_ready(&mut self, binding: TrayBinding) -> bool {
        if self.pending || !self.bindings.contains(&binding) {
            return false;
        }
        self.pending = true;
        true
    }

    /// Ajn.run case 33 clears the pending flag before checking whether
    /// the RecyclerView should be invalidated.
    pub fn tick(&mut self) -> bool {
        std::mem::take(&mut self.pending) && !self.bindings.is_empty()
    }

    /// Draw in current registration order on any host redraw. Return None
    /// from the lookup when the holder no longer belongs to this tray.
    pub fn draw(&self, mut lookup: impl FnMut(TrayBinding) -> Option<TrayFrame>) -> Vec<TrayDraw> {
        self.bindings
            .iter()
            .filter_map(|&b| lookup(b)?.draw(b))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: TrayBinding = TrayBinding {
        holder: 1,
        drawable: 10,
    };
    const B: TrayBinding = TrayBinding {
        holder: 2,
        drawable: 20,
    };
    const C: TrayBinding = TrayBinding {
        holder: 1,
        drawable: 30,
    };
    const PLAY: StickerPlayback = StickerPlayback {
        enabled: true,
        disabled: false,
        auto_start: true,
        indefinite: true,
        max_loops: 4,
    };
    const FRAME: TrayFrame = TrayFrame {
        origin: [-5, 10],
        size: [100, 80],
        fallback: [80, 40],
        current: Some([10, 20]),
        running: true,
        scale_square: false,
        crop: true,
    };

    #[test]
    fn one_tick_across_holders_and_recycling() {
        let mut tray = StickerTray::default();
        assert_eq!(tray.bind(A, PLAY, 0, false).0, None);
        assert_eq!(tray.bind(B, PLAY, 0, false).0, None);
        assert!(tray.frame_ready(A));
        assert!(!tray.frame_ready(B));
        assert_eq!(
            tray.bind(C, PLAY, 6, true),
            (
                Some(A),
                PlaybackChange::Frames {
                    indefinite: true,
                    limit: 6,
                    reset: false,
                    start: false
                }
            )
        );
        assert!(tray.tick());
        assert!(!tray.tick());
        assert!(!tray.frame_ready(A));
        assert!(tray.frame_ready(C));
        let draws = tray.draw(|_| Some(FRAME));
        assert_eq!(draws.iter().map(|d| d.binding).collect::<Vec<_>>(), [B, C]);
        assert_eq!(tray.unbind(1), Some(C));
        assert_eq!(tray.unbind(2), Some(B));
        assert!(!tray.tick());
        assert!(tray.draw(|_| panic!()).is_empty());
    }

    #[test]
    fn tick_uses_live_list_even_after_empty_interval() {
        let mut tray = StickerTray::default();
        assert_eq!(tray.bind(A, PLAY, 0, false).0, None);
        assert!(tray.frame_ready(A));
        assert_eq!(tray.unbind(1), Some(A));
        assert_eq!(tray.bind(B, PLAY, 0, false).0, None);
        assert!(!tray.frame_ready(B));
        assert!(tray.tick());
        assert!(tray.frame_ready(B));
        assert_eq!(
            tray.bind(
                A,
                StickerPlayback {
                    disabled: true,
                    ..PLAY
                },
                0,
                false
            )
            .1,
            PlaybackChange::Keep
        );
        assert!(
            tray.draw(|b| {
                assert_eq!(b, B);
                None
            })
            .is_empty()
        );
        assert!(
            tray.draw(|_| Some(TrayFrame {
                size: [1, 0],
                ..FRAME
            }))
            .is_empty()
        );
    }

    #[test]
    fn geometry_uses_fallback_shape_and_current_frame_dimensions() {
        let fit = FRAME.draw(A).unwrap();
        assert!(fit.current);
        assert_eq!(fit.destination, [25., 10., 65., 90.]);
        let stopped = TrayFrame {
            running: false,
            ..FRAME
        }
        .draw(A)
        .unwrap();
        assert!(!stopped.current);
        assert_eq!(stopped.destination, [-5., 25., 95., 75.]);
        let square = TrayFrame {
            fallback: [20, 20],
            ..FRAME
        };
        assert_eq!(square.draw(A).unwrap().destination, [-5., 10., 95., 90.]);
        assert_eq!(
            TrayFrame {
                scale_square: true,
                ..square
            }
            .draw(A)
            .unwrap()
            .destination,
            [-5., -50., 95., 150.]
        );
        assert_eq!(
            TrayFrame {
                current: None,
                ..FRAME
            }
            .draw(A),
            Some(stopped)
        );
    }
}
