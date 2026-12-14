//! Android 2.26.43.72 NiQ.doFrame driven by host display timestamps.
use super::TrayPlayback;

/// Action at a pass boundary while repeats remain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayRepeat {
    /// Return to the starting edge.
    Restart,
    /// Change the sign of the playback speed.
    Reverse,
}

/// Frame presented before any repeat or stop transition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrayTick {
    /// Absolute composition frame, optionally floored.
    pub frame: f32,
    /// A new pass starts after this sample.
    pub repeated: bool,
    /// No further callbacks are needed.
    pub finished: bool,
}

/// Playback limits in absolute composition frames or normalized progress.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrayRange {
    /// Restore the entire composition.
    Full,
    /// First and last frame, inclusive.
    Frames(i32, i32),
    /// Replace only the lower frame limit.
    First(i32),
    /// Replace only the inclusive upper frame limit.
    Last(i32),
    /// Set the lower limit by progress in 0..=1.
    MinProgress(f32),
    /// Set the upper limit by progress in 0..=1.
    MaxProgress(f32),
}

/// Independent display clock over a borrowed vector composition.
#[derive(Debug)]
pub struct TrayScheduler<'a> {
    player: &'a TrayPlayback,
    position: f32,
    bounds: (f32, f32),
    speed: f32,
    previous: Option<u64>,
    remaining: Option<u32>,
    mode: TrayRepeat,
    whole_frames: bool,
    sample: Option<TrayTick>,
}

impl TrayPlayback {
    /// Create a display clock. Negative speeds start at the end, zero holds.
    /// Repeats count additional passes. None means unlimited.
    /// Whole-frame mode floors the displayed frame only.
    pub fn scheduler(
        &self,
        speed: f32,
        repeats: Option<u32>,
        mode: TrayRepeat,
        whole_frames: bool,
    ) -> Option<TrayScheduler<'_>> {
        if !speed.is_finite() {
            return None;
        }
        let (start, end, rate) = self.timing();
        if speed != 0.0 && 1e9_f32 / rate / speed.abs() == 0.0 {
            return None;
        }
        Some(TrayScheduler {
            player: self,
            bounds: (start, end),
            position: if speed < 0.0 { end } else { start },
            speed,
            previous: None,
            remaining: repeats,
            mode,
            whole_frames,
            sample: None,
        })
    }
}

impl TrayScheduler<'_> {
    /// Current absolute playback limits, including the fractional upper edge.
    pub fn bounds(&self) -> (f32, f32) {
        self.bounds
    }

    /// Apply Android drawable range selection. Invalid requests leave the clock intact.
    /// A changed selection may seek to an integer frame and reset elapsed time.
    /// The repeat budget, direction and terminal state are retained.
    pub fn set_range(&mut self, range: TrayRange) -> Option<()> {
        let (origin, limit, _) = self.player.timing();
        let progress = |p: f32| {
            (0.0..=1.0)
                .contains(&p)
                .then_some(origin + (limit - origin) * p)
        };
        let (first, last) = self.bounds;
        // Nj9.A0G converts the existing maximum through an integer. A0C delegates
        // to A0G, whereas A0B sends the interpolated maximum directly to A08.
        let lower = |n: i32| (n as f32, last as i32 as f32);
        let (lo, hi) = match range {
            TrayRange::Full => (origin, limit),
            // Nj9.A0H and A0F add 0x3f7d70a4 before NiQ clamps the limits.
            TrayRange::Frames(a, b) if a <= b => (a as f32, b as f32 + 0.99),
            TrayRange::Frames(..) => return None,
            TrayRange::First(n) => lower(n),
            TrayRange::Last(n) => (first, n as f32 + 0.99),
            TrayRange::MinProgress(p) => lower(progress(p)? as i32),
            TrayRange::MaxProgress(p) => (first, progress(p)?),
        };
        if lo > hi {
            return None;
        }
        let bounds = (lo.clamp(origin, limit), hi.clamp(origin, limit));
        if self.bounds == bounds {
            return Some(());
        }
        self.bounds = bounds;
        // NiQ.A08 0050..0066 clamps the display value and truncates toward zero.
        // A07 compares before clamping again, resetting the timestamp on a seek.
        let target = self.display().clamp(bounds.0, bounds.1) as i32 as f32;
        if target != self.position {
            self.position = target.clamp(bounds.0, bounds.1);
            self.previous = None;
            self.sample = Some(TrayTick {
                frame: self.display(),
                repeated: false,
                finished: self.sample.is_some_and(|s| s.finished),
            });
        }
        Some(())
    }

    fn display(&self) -> f32 {
        if self.whole_frames {
            self.position.floor()
        } else {
            self.position
        }
    }

    /// Advance once per display callback. The first timestamp establishes the origin.
    /// Stale timestamps and callbacks after completion return None without mutation.
    pub fn tick(&mut self, timestamp_ns: u64) -> Option<TrayTick> {
        if self.sample.is_some_and(|s| s.finished) {
            return None;
        }
        let elapsed = timestamp_ns.checked_sub(self.previous.unwrap_or(timestamp_ns))?;
        let (start, end) = self.bounds;
        let rate = self.player.timing().2;
        // NiQ.doFrame 002a..0060 uses float nanoseconds per frame (0x4e6e6b28).
        let delta = elapsed as f32 / (1e9_f32 / rate / self.speed.abs());
        let next = self.position + delta.copysign(self.speed);
        let crossed = next < start || next > end;
        self.previous = Some(timestamp_ns);
        self.position = next.clamp(start, end);
        // A04 dispatches the clamped frame before the repeat branch at 00c0.
        let frame = self.display();
        let repeated = crossed && self.remaining != Some(0);
        if repeated {
            if let Some(left) = &mut self.remaining {
                *left -= 1;
            }
            // 0194..01dc selects mode 2 or restart and drops excess time.
            match self.mode {
                TrayRepeat::Reverse => self.speed = -self.speed,
                TrayRepeat::Restart => self.position = if self.speed < 0.0 { end } else { start },
            }
        }
        self.sample = Some(TrayTick {
            frame,
            repeated,
            finished: crossed && !repeated,
        });
        self.sample
    }

    /// Rasterize the last emitted sample, even after a restart or stop.
    pub fn png(&self) -> Option<Vec<u8>> {
        self.player.png_frame(self.sample?.frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::sticker_pack::PackAnimation, store::sticker_pack::PickerTray};
    fn player() -> TrayPlayback {
        PickerTray::Animation(PackAnimation{
            animation_json:r#"{"v":"5.7.6","w":64,"h":64,"fr":10,"ip":2,"op":6.01,"layers":[{"ty":4,"ind":1,"ip":2,"op":3,"ks":{"p":{"k":[0,0]}},"shapes":[{"ty":"rc","p":{"k":[32,32]},"s":{"k":[32,32]},"r":{"k":0}},{"ty":"fl","c":{"k":[1,0,0,1]},"o":{"k":100},"r":1}]}]}"#.into(),
            metadata:None,overridden:false
        }).playback().unwrap()
    }
    #[test]
    fn exact_edge_then_late_restart_preserves_displayed_frame() {
        let player = player();
        let mut clock = player
            .scheduler(1., Some(1), TrayRepeat::Restart, false)
            .unwrap();
        assert!(clock.png().is_none());
        assert_eq!(clock.tick(0).unwrap().frame, 2.);
        let first = clock.png().unwrap();
        assert_eq!(
            clock.tick(400_000_000).unwrap(),
            TrayTick {
                frame: 6.,
                finished: false,
                repeated: false
            }
        );
        let late = clock.tick(5_000_000_000).unwrap();
        assert!(late.repeated);
        assert_ne!(clock.png().unwrap(), first);
        assert_eq!(clock.tick(5_050_000_000).unwrap().frame, 2.5);
        assert_eq!(clock.png().unwrap(), first);
        assert!(clock.tick(6_000_000_000).unwrap().finished);
        assert!(clock.tick(7_000_000_000).is_none());
        assert_eq!(clock.png(), player.png_at(1.));
    }
    #[test]
    fn negative_speed_reverses_without_losing_fractional_time() {
        let player = player();
        let mut clock = player
            .scheduler(-2., None, TrayRepeat::Reverse, true)
            .unwrap();
        assert_eq!(clock.tick(10).unwrap().frame, 6.);
        assert_eq!(clock.tick(25_000_010).unwrap().frame, 5.);
        assert!(clock.tick(9).is_none());
        assert_eq!(clock.tick(50_000_010).unwrap().frame, 5.);
        assert!(clock.tick(250_000_010).unwrap().repeated);
        assert_eq!(clock.tick(300_000_010).unwrap().frame, 3.);
        assert!(clock.tick(550_000_010).unwrap().repeated);
        assert_eq!(clock.tick(600_000_010).unwrap().frame, 5.);
    }
    #[test]
    fn zero_speed_holds_and_invalid_speed_is_rejected() {
        let player = player();
        for speed in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                player
                    .scheduler(speed, None, TrayRepeat::Restart, false)
                    .is_none()
            );
        }
        let mut clock = player
            .scheduler(0., Some(0), TrayRepeat::Restart, false)
            .unwrap();
        assert_eq!(clock.tick(1), clock.tick(u64::MAX));
    }

    #[test]
    fn range_edits_seek_and_preserve_repeat_budget() {
        let player = player();
        let mut c = player
            .scheduler(1., Some(1), TrayRepeat::Restart, false)
            .unwrap();
        c.tick(0).unwrap();
        c.set_range(TrayRange::Frames(3, 4)).unwrap();
        assert_eq!(c.bounds(), (3., 4.99));
        assert_eq!(c.tick(500_000_000).unwrap().frame, 3.);
        assert!(c.tick(700_000_000).unwrap().repeated);
        c.set_range(TrayRange::Last(3)).unwrap();
        assert!(c.tick(800_000_000).unwrap().finished);
        c.set_range(TrayRange::Full).unwrap();
        assert!(c.tick(900_000_000).is_none());
    }

    #[test]
    fn normalized_limits_have_different_rounding() {
        let player = player();
        let mut c = player
            .scheduler(-1., None, TrayRepeat::Reverse, false)
            .unwrap();
        c.set_range(TrayRange::MaxProgress(0.875)).unwrap();
        assert_eq!(c.bounds(), (2., 5.5));
        assert_eq!(c.tick(1).unwrap().frame, 5.);
        c.set_range(TrayRange::MinProgress(0.49)).unwrap();
        assert_eq!(c.bounds(), (3., 5.));
        c.set_range(TrayRange::First(4)).unwrap();
        assert!(c.tick(110_000_001).unwrap().repeated);
        assert_eq!(c.tick(160_000_001).unwrap().frame, 4.5);
    }

    #[test]
    fn invalid_and_unchanged_limits_preserve_elapsed_time() {
        let player = player();
        let mut c = player
            .scheduler(1., None, TrayRepeat::Restart, false)
            .unwrap();
        c.tick(0).unwrap();
        c.tick(50_000_000).unwrap();
        for bad in [
            TrayRange::Frames(4, 3),
            TrayRange::MaxProgress(f32::NAN),
            TrayRange::First(9),
            TrayRange::Last(0),
        ] {
            assert!(c.set_range(bad).is_none());
        }
        c.set_range(TrayRange::Frames(-20, 40)).unwrap();
        assert_eq!(c.tick(100_000_000).unwrap().frame, 3.);
        c.set_range(TrayRange::Frames(9, 10)).unwrap();
        assert_eq!(c.bounds(), (6., 6.));
    }
}
