//! Android 2.26.43.72 T11.ABh, TD3.invoke case 21 and T11.A03.
use super::super::{Setting, State};
use super::{Request, Task, Worker};

impl Worker {
    pub(in super::super) fn submit_settings(&mut self, state: State) {
        self.tasks.push_back(Task::Settings(state));
    }

    pub(super) fn apply_settings(&mut self, state: State, calls: &mut Vec<Request>) {
        // TD3 stores A05 before checking A0I, including before the first bind.
        let old = self.settings.replace(state);
        if self.binding.initialized {
            changes(old.unwrap_or_default(), state, calls);
        }
    }

    pub(super) fn replay_settings(&self, calls: &mut Vec<Request>) {
        if let Some(state) = self.settings {
            // T11.A06 passes null as previous, so A03 selects SjQ.A07.
            changes(State::default(), state, calls);
        }
    }
}

// SWg.equals and SWf.equals use Float.compare, canonicalizing only NaNs.
fn same(a: u32, b: u32) -> bool {
    a == b || (f32::from_bits(a).is_nan() && f32::from_bits(b).is_nan())
}

fn changes(old: State, new: State, calls: &mut Vec<Request>) {
    if old.scale != new.scale {
        calls.push(Request::SetScaleType(new.scale));
    }
    // T11.A03 uses cmpg-float for radius. Signed zeros compare equal.
    if f32::from_bits(old.radius_bits) != f32::from_bits(new.radius_bits) {
        calls.push(Request::SetRadiusBits(new.radius_bits));
    }
    if old.lanczos != new.lanczos {
        calls.push(Request::Enhance(Setting::Lanczos(new.lanczos)));
    }
    if let Some((bits, on)) = new.video
        && !old.video.is_some_and(|(prev, enabled)| {
            enabled == on && prev.into_iter().zip(bits).all(|(a, b)| same(a, b))
        })
    {
        calls.push(Request::Enhance(Setting::Video(bits, on)));
    }
    if let Some((a, b, c, d, e)) = new.thresholds
        && !old
            .thresholds
            .is_some_and(|(x, y, i, j, k)| same(a, x) && same(b, y) && (i, j, k) == (c, d, e))
    {
        calls.push(Request::Enhance(Setting::Thresholds(a, b, c, d, e)));
    }
    if let Some((args, a, b)) = new.edges
        && new.edges != old.edges
    {
        calls.push(Request::Enhance(Setting::Edges(args, a, b)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn radius_and_nested_float_equality_differ() {
        let mut calls = Vec::new();
        let old = State {
            radius_bits: 0,
            video: Some(([0; 4], true)),
            thresholds: Some((0x7fc00001, 0, 2, true, 3)),
            ..State::default()
        };
        let bits = [0x80000000, 0, 0, 0];
        let new = State {
            radius_bits: 0x80000000,
            video: Some((bits, true)),
            thresholds: Some((0xffc00002, 0, 2, true, 3)),
            ..old
        };
        changes(old, new, &mut calls);
        assert_eq!(calls, [Request::Enhance(Setting::Video(bits, true))]);
        calls.clear();
        let nan = State {
            radius_bits: 0x7fc00001,
            ..new
        };
        changes(nan, nan, &mut calls);
        assert_eq!(calls, [Request::SetRadiusBits(nan.radius_bits)]);
    }

    #[test]
    fn prebind_snapshot_replays_in_renderer_order() {
        let mut w = Worker::default();
        let s = State {
            scale: 2,
            radius_bits: 1,
            lanczos: 3,
            black: true,
            video: Some(([4; 4], true)),
            thresholds: Some((5, 6, 7, true, 8)),
            edges: Some(([9; 6], false, true)),
        };
        let mut calls = Vec::new();
        w.apply_settings(s, &mut calls);
        assert!(calls.is_empty());
        w.replay_settings(&mut calls);
        assert_eq!(
            calls,
            [
                Request::SetScaleType(2),
                Request::SetRadiusBits(1),
                Request::Enhance(Setting::Lanczos(3)),
                Request::Enhance(Setting::Video([4; 4], true)),
                Request::Enhance(Setting::Thresholds(5, 6, 7, true, 8)),
                Request::Enhance(Setting::Edges([9; 6], false, true))
            ]
        );
        w.binding.initialized = true;
        calls.clear();
        w.apply_settings(State { black: false, ..s }, &mut calls);
        assert!(calls.is_empty());
    }
}
