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

/// Which playback limits a named marker replaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayMarker {
    /// Use the start and duration of the marker.
    Segment,
    /// Replace only the lower limit.
    Start,
    /// Replace only the upper limit.
    End,
}

// PRg.A01 uses Java equalsIgnoreCase, with no multi-character expansions.
fn marker_matches(stored: &str, query: &str) -> bool {
    fn fold(c: char) -> char {
        let mut upper = c.to_uppercase();
        let first = upper.next().unwrap_or(c);
        let simple = if upper.next().is_none() { first } else { c };
        simple.to_lowercase().next().unwrap_or(simple)
    }
    let same = |name: &str| name.chars().map(fold).eq(query.chars().map(fold));
    same(stored) || stored.strip_suffix('\r').is_some_and(same)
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

/// Host-visible state of a display clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayState {
    /// Ready for callbacks.
    Running,
    /// Suspended by the host.
    Paused,
    /// Explicitly stopped by the host.
    Stopped,
    /// Exhausted the configured passes.
    Finished,
}

// Nj9.A0N stores one pending action while the drawable is hidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Visibility {
    Visible,
    Hidden,
    StartOnShow,
    ResumeOnShow,
}

/// Independent display clock over a borrowed vector composition.
#[derive(Debug)]
pub struct TrayScheduler<'a> {
    player: &'a TrayPlayback,
    position: f32,
    bounds: (f32, f32),
    speed: f32,
    previous: Option<u64>,
    motion_enabled: bool,
    visibility: Visibility,
    state: TrayState,
    repeats: Option<u32>,
    remaining: Option<u32>,
    mode: TrayRepeat,
    whole_frames: bool,
    sample: Option<f32>,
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
            // Nj9.<init> sets A0b true and A0U false.
            motion_enabled: true,
            visibility: Visibility::Visible,
            state: TrayState::Running,
            repeats,
            remaining: repeats,
            mode,
            whole_frames,
            sample: None,
        })
    }
}

impl TrayScheduler<'_> {
    /// Current playback state, including the reason callbacks ended.
    pub fn state(&self) -> TrayState {
        self.state
    }

    /// Whether the host should schedule another display callback.
    pub fn is_running(&self) -> bool {
        self.state == TrayState::Running
    }

    /// Whether the host currently displays this drawable. Initially true.
    pub fn is_visible(&self) -> bool {
        self.visibility == Visibility::Visible
    }

    /// Hide or show the drawable. Returns true for a visibility change.
    /// Hiding running playback suspends it until shown. While hidden, the
    /// latest start or resume wins, and an explicit pause or stop cancels it.
    pub fn set_visible(&mut self, visible: bool) -> bool {
        // Nj9.setVisible 0054 preserves the pending command on a second hide.
        if self.is_visible() == visible {
            return false;
        }
        if visible {
            match std::mem::replace(&mut self.visibility, Visibility::Visible) {
                Visibility::StartOnShow => self.start(),
                Visibility::ResumeOnShow => self.resume(),
                Visibility::Hidden | Visibility::Visible => {}
            }
        } else if self.is_running() {
            self.pause();
            self.visibility = Visibility::ResumeOnShow;
        } else {
            self.visibility = Visibility::Hidden;
        }
        true
    }

    fn clear_pending(&mut self) {
        // Nj9.A04 clears hidden commands after explicit pause and stop.
        if !self.is_visible() {
            self.visibility = Visibility::Hidden;
        }
    }

    /// Set the effective motion preference for subsequent start and resume calls.
    /// Defaults to enabled. Changing the preference alone does not seek.
    pub fn set_motion_enabled(&mut self, enabled: bool) {
        self.motion_enabled = enabled;
    }

    // Nj9.A09 0064..00ae and A0A 00ee..0138 seek through A0E and then
    // stop even when hidden. The final frame depends on the current direction.
    fn finish_without_motion(&mut self) {
        let (lo, hi) = self.bounds;
        let edge = if self.speed < 0.0 { lo } else { hi };
        self.position = (edge as i32 as f32).clamp(lo, hi);
        self.previous = None;
        self.sample = Some(self.display());
        self.clear_pending();
        self.state = TrayState::Finished;
    }

    /// Start a new run in the current direction and restore the repeat budget.
    /// Android NiQ.A05 truncates the selected boundary before A07 clamps it.
    pub fn start(&mut self) {
        if !self.motion_enabled {
            self.finish_without_motion();
            return;
        }
        if !self.is_visible() {
            self.visibility = Visibility::StartOnShow;
            return;
        }
        let (lo, hi) = self.bounds;
        let edge = if self.speed < 0.0 { hi } else { lo };
        self.position = (edge as i32 as f32).clamp(lo, hi);
        self.remaining = self.repeats;
        self.state = TrayState::Running;
        self.previous = None;
        self.sample = Some(self.display());
    }

    /// Suspend callbacks while retaining position, direction and repeat count.
    pub fn pause(&mut self) {
        self.clear_pending();
        self.state = TrayState::Paused;
    }

    /// Resume with a fresh time origin. At the outgoing edge, wrap to the
    /// opposite edge as Nj9.A0A does, without consuming a repeat.
    pub fn resume(&mut self) {
        if !self.motion_enabled {
            self.finish_without_motion();
            return;
        }
        if !self.is_visible() {
            self.visibility = Visibility::ResumeOnShow;
            return;
        }
        let (lo, hi) = self.bounds;
        let (outgoing, incoming) = if self.speed < 0.0 { (lo, hi) } else { (hi, lo) };
        if self.display() == outgoing {
            self.position = incoming;
            self.sample = Some(self.display());
        }
        self.previous = None;
        self.state = TrayState::Running;
    }

    /// End callback delivery without seeking. The last image remains available.
    pub fn stop(&mut self) {
        self.clear_pending();
        self.state = TrayState::Stopped;
    }

    /// Select the first matching name, ignoring case and one optional trailing
    /// carriage return in the stored name. A missing or invalid marker leaves
    /// the scheduler unchanged.
    pub fn set_marker(&mut self, name: &str, selection: TrayMarker) -> Option<()> {
        let marker = self.player.markers().find(|item| {
            item["cm"]
                .as_str()
                .is_some_and(|stored| marker_matches(stored, name))
        })?;
        // PpQ.A03 00dc..0146 initializes both numeric values to zero.
        let number = |key: &str| -> Option<f32> {
            let Some(raw) = marker.get(key) else {
                return Some(0.0);
            };
            let n = raw.as_f64()? as f32;
            n.is_finite().then_some(n)
        };
        let start = number("tm")?;
        let duration = number("dr")?;
        // Nj9.A0K truncates independently, while A0J adds floats first.
        let range = match selection {
            TrayMarker::Segment => {
                let first = start as i32;
                TrayRange::Frames(first, first.checked_add(duration as i32)?)
            }
            TrayMarker::Start => TrayRange::First(start as i32),
            TrayMarker::End => TrayRange::Last((start + duration) as i32),
        };
        self.set_range(range)
    }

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
            self.sample = Some(self.display());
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
        if !self.is_running() {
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
        let finished = crossed && !repeated;
        if finished {
            self.state = TrayState::Finished;
        }
        self.sample = Some(frame);
        Some(TrayTick {
            frame,
            repeated,
            finished,
        })
    }

    /// Rasterize the last emitted sample, even after a restart or stop.
    pub fn png(&self) -> Option<Vec<u8>> {
        self.player.png_frame(self.sample?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::sticker_pack::PackAnimation, store::sticker_pack::PickerTray};
    fn player() -> TrayPlayback {
        marked("[]")
    }
    fn marked(markers: &str) -> TrayPlayback {
        PickerTray::Animation(PackAnimation{
            animation_json:r#"{"v":"5.7.6","w":64,"h":64,"fr":10,"ip":2,"op":6.01,"markers":MARKERS,"layers":[{"ty":4,"ind":1,"ip":2,"op":3,"ks":{"p":{"k":[0,0]}},"shapes":[{"ty":"rc","p":{"k":[32,32]},"s":{"k":[32,32]},"r":{"k":0}},{"ty":"fl","c":{"k":[1,0,0,1]},"o":{"k":100},"r":1}]}]}"#.replace("MARKERS",markers),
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

    #[test]
    fn marker_order_case_and_fractional_endpoints() {
        let player = marked(r#"[{"cm":"Écho\r","tm":3.75,"dr":1.5},{"cm":"écho","tm":2,"dr":3}]"#);
        assert_eq!(
            player.marker_names().collect::<Vec<_>>(),
            ["Écho\r", "écho"]
        );
        let mut clock = player
            .scheduler(1., None, TrayRepeat::Restart, false)
            .unwrap();
        clock.set_marker("ÉCHO", TrayMarker::Segment).unwrap();
        assert_eq!(clock.bounds(), (3., 4.99));
        clock.set_marker("éCho\r", TrayMarker::End).unwrap();
        assert_eq!(clock.bounds(), (3., 5.99));
        clock.set_marker("écho", TrayMarker::Start).unwrap();
        assert_eq!(clock.bounds(), (3., 5.));
        assert!(!marker_matches("a\r\r", "a"));
        assert!(!marker_matches("ß", "ss"));
    }

    #[test]
    fn missing_or_invalid_markers_leave_a_running_clock_intact() {
        let player = marked(
            r#"[{"cm":"hold","tm":3},{"cm":"bad","tm":"invalid"},{"cm":"back","tm":4,"dr":-1}]"#,
        );
        let mut clock = player
            .scheduler(1., Some(0), TrayRepeat::Restart, false)
            .unwrap();
        clock.tick(1).unwrap();
        for name in ["absent", "bad", "back", "hold "] {
            assert!(clock.set_marker(name, TrayMarker::Segment).is_none());
        }
        assert_eq!(clock.tick(50_000_001).unwrap().frame, 2.5);
        clock.set_marker("hold", TrayMarker::Segment).unwrap();
        assert_eq!(clock.bounds(), (3., 3.99));
        assert_eq!(clock.tick(100_000_001).unwrap().frame, 3.);
    }

    #[test]
    fn pause_excludes_wall_time_and_stop_retains_artwork() {
        let player = player();
        let mut c = player
            .scheduler(1., Some(0), TrayRepeat::Restart, false)
            .unwrap();
        assert!(c.is_running());
        c.tick(0).unwrap();
        assert_eq!(c.tick(50_000_000).unwrap().frame, 2.5);
        c.pause();
        assert_eq!(c.state(), TrayState::Paused);
        assert!(!c.is_running());
        assert!(c.tick(10_000_000_000).is_none());
        c.resume();
        assert_eq!(c.tick(20_000_000_000).unwrap().frame, 2.5);
        let image = c.png().unwrap();
        c.stop();
        assert_eq!(c.state(), TrayState::Stopped);
        assert!(!c.is_running());
        assert!(c.tick(21_000_000_000).is_none());
        assert_eq!(c.png().unwrap(), image);
        c.start();
        assert_eq!(c.tick(22_000_000_000).unwrap().frame, 2.);
    }

    #[test]
    fn resume_wraps_exact_edges_and_only_start_resets_repeats() {
        let player = player();
        for speed in [-1., 1.] {
            let mut c = player
                .scheduler(speed, Some(1), TrayRepeat::Reverse, false)
                .unwrap();
            let initial = c.tick(0).unwrap().frame;
            let edge = c.tick(500_000_000).unwrap();
            assert!(edge.repeated);
            c.pause();
            c.resume();
            assert_eq!(c.tick(600_000_000).unwrap().frame, edge.frame);
            assert!(c.tick(1_100_000_000).unwrap().finished);
            assert_eq!(c.state(), TrayState::Finished);
            c.resume();
            assert_eq!(c.tick(2_000_000_000).unwrap().frame, edge.frame);
            assert!(c.tick(2_500_000_000).unwrap().finished);
            c.start();
            assert_eq!(c.tick(3_000_000_000).unwrap().frame, edge.frame);
            let tick = c.tick(3_500_000_000).unwrap();
            assert!(tick.repeated);
            assert_eq!(tick.frame, initial);
        }
    }

    #[test]
    fn reverse_start_truncates_but_resume_keeps_fractional_limit() {
        let player = player();
        let mut c = player
            .scheduler(-1., Some(0), TrayRepeat::Restart, false)
            .unwrap();
        c.set_range(TrayRange::Frames(3, 4)).unwrap();
        c.start();
        assert_eq!(c.tick(1).unwrap().frame, 4.);
        assert!(c.tick(200_000_001).unwrap().finished);
        c.resume();
        assert_eq!(c.tick(300_000_001).unwrap().frame, 4.99);
    }

    #[test]
    fn hiding_retains_time_and_only_active_clocks_resume() {
        let player = player();
        let mut c = player
            .scheduler(1., Some(0), TrayRepeat::Restart, false)
            .unwrap();
        assert!(c.is_visible());
        c.tick(0).unwrap();
        let before = c.tick(50_000_000).unwrap();
        let png = c.png().unwrap();
        assert!(c.set_visible(false));
        assert!(!c.set_visible(false));
        assert!(!c.is_visible());
        assert_eq!(c.state(), TrayState::Paused);
        assert!(c.tick(9_000_000_000).is_none());
        assert_eq!(c.png().unwrap(), png);
        assert!(c.set_visible(true));
        assert_eq!(c.tick(10_000_000_000).unwrap(), before);
        assert!(!c.set_visible(true));
        assert_eq!(c.tick(10_050_000_000).unwrap().frame, 3.);
        assert!(c.tick(11_000_000_000).unwrap().finished);
        c.set_visible(false);
        c.set_visible(true);
        assert_eq!(c.state(), TrayState::Finished);
    }

    #[test]
    fn hidden_commands_replace_each_other_until_cancelled() {
        let player = player();
        let mut c = player
            .scheduler(1., None, TrayRepeat::Restart, false)
            .unwrap();
        c.tick(0).unwrap();
        c.tick(150_000_000).unwrap();
        c.set_visible(false);
        c.start();
        c.resume();
        assert!(!c.is_running());
        c.set_visible(true);
        assert_eq!(c.tick(1_000_000_000).unwrap().frame, 3.5);
        c.set_visible(false);
        c.start();
        c.set_visible(false);
        c.set_visible(true);
        assert_eq!(c.tick(2_000_000_000).unwrap().frame, 2.);
        c.set_visible(false);
        c.pause();
        c.set_visible(true);
        assert_eq!(c.state(), TrayState::Paused);
        c.set_visible(false);
        c.start();
        c.stop();
        c.set_visible(true);
        assert_eq!(c.state(), TrayState::Stopped);
    }

    #[test]
    fn disabled_motion_uses_integer_directional_edge_for_all_repeat_counts() {
        let player = player();
        for repeats in [Some(0), Some(2), None] {
            for (speed, edge) in [(-1., 3.), (0., 4.), (1., 4.)] {
                let mut c = player
                    .scheduler(speed, repeats, TrayRepeat::Reverse, false)
                    .unwrap();
                c.set_range(TrayRange::Frames(3, 4)).unwrap();
                c.set_motion_enabled(false);
                c.start();
                assert_eq!(c.state(), TrayState::Finished);
                assert_eq!(c.sample, Some(edge));
                assert_eq!(c.png().unwrap(), player.png_frame(edge).unwrap());
                assert!(c.tick(100).is_none());
                c.set_motion_enabled(true);
                c.start();
                assert!(c.tick(200).is_some());
            }
        }
    }

    #[test]
    fn disabled_hidden_commands_clear_pending_actions() {
        let player = player();
        for start in [true, false] {
            let mut c = player
                .scheduler(1., None, TrayRepeat::Restart, false)
                .unwrap();
            c.tick(0).unwrap();
            c.set_visible(false);
            c.start();
            c.set_motion_enabled(false);
            if start {
                c.start()
            } else {
                c.resume()
            }
            assert_eq!(c.state(), TrayState::Finished);
            assert_eq!(c.png().unwrap(), player.png_at(1.).unwrap());
            c.set_motion_enabled(true);
            c.set_visible(true);
            assert!(!c.is_running());
        }
    }

    #[test]
    fn visibility_resume_observes_motion_change_after_direction_flip() {
        let player = player();
        let mut c = player
            .scheduler(1., None, TrayRepeat::Reverse, false)
            .unwrap();
        c.tick(0).unwrap();
        assert!(c.tick(500_000_000).unwrap().repeated);
        c.set_motion_enabled(false);
        assert!(c.is_running());
        c.set_visible(false);
        c.set_visible(true);
        assert_eq!(c.state(), TrayState::Finished);
        assert_eq!(c.png().unwrap(), player.png_at(0.).unwrap());
    }
}
