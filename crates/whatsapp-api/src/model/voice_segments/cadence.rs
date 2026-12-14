//! Offline voice status handler timing, Android 2.26.43.72.

use super::{
    Layout, Style,
    level::{Meter, Poll},
    missing::Status,
};

/// Work items posted by 8we.A01. Times are monotonic milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    /// Read the current short amplitude.
    Sample,
    /// Report elapsed time and check the recording limit.
    Countdown,
    /// Publish one averaged bar if there are valid readings.
    Average,
}

/// A single handler dispatch. The caller owns the player and UI thread.
#[derive(Debug, PartialEq)]
pub enum Event {
    /// Append the optional byte and dispatch any change via Status::update.
    Reading(Poll),
    /// Submit to Status::push at UI delivery time. None means no post.
    Bar(Option<f32>),
    /// Remaining seconds rounded up, with the text's current visibility.
    Time {
        /// Value for the localized timer.
        seconds: u64,
        /// False during the second half of a blinking second.
        visible: bool,
    },
    /// The limit was reached. The model has stopped scheduling callbacks.
    Limit,
}

/// One worker, with deadlines ordered by due time and then enqueue order.
#[derive(Debug)]
struct Worker {
    started: u64,
    period: u64,
    queue: [(u64, u64, Task); 3],
    serial: u64,
    sum: f32,
    samples: u32,
    meter: Meter,
}

impl Worker {
    fn new(now: u64, period: u64) -> Self {
        // 8we.A01 posts cases 47, 48, 41 in this order after startup.
        Self {
            started: now,
            period,
            queue: [
                (now.saturating_add(16), 0, Task::Sample),
                (now, 1, Task::Countdown),
                (now.saturating_add(period), 2, Task::Average),
            ],
            serial: 3,
            sum: 0.,
            samples: 0,
            meter: Meter::default(),
        }
    }

    fn first(&self) -> usize {
        let key = |i: usize| (self.queue[i].0, self.queue[i].1);
        let i = if key(0) < key(1) { 0 } else { 1 };
        if key(2) < key(i) { 2 } else { i }
    }
}

/// Voice status recording session with caller-driven time. Supply measured
/// dimensions before or after starting. A running worker retains its interval.
pub struct Cadence {
    limit_ms: u64,
    measured: Option<u64>,
    requested: bool,
    worker: Option<Worker>,
    last_ms: u64,
}

impl std::fmt::Debug for Cadence {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cadence")
            .field("limit_ms", &self.limit_ms)
            .field("measured", &self.measured)
            .field("requested", &self.requested)
            .finish_non_exhaustive()
    }
}

impl Cadence {
    /// AeJ.A00 reads positive seconds from 0x1abd, defaulting to 30.
    pub fn new(seconds: i32) -> Self {
        let seconds = if seconds > 0 { seconds as u64 } else { 30 };
        Self {
            limit_ms: seconds * 1000,
            measured: None,
            requested: false,
            worker: None,
            last_ms: 0,
        }
    }

    /// AeK.CFp recomputes the interval but only starts a missing worker.
    /// An unmeasured or zero-delay layout waits for a usable measurement.
    pub fn measure(&mut self, now: u64, layout: Layout, style: Style) -> Option<u64> {
        if now < self.last_ms {
            return None;
        }
        let slots = Status::slots(layout, style)?;
        self.last_ms = now;
        self.measured = self.limit_ms.checked_div(slots as u64).filter(|p| *p > 0);
        self.try_start(now);
        self.measured
    }

    fn try_start(&mut self, now: u64) {
        if self.requested
            && self.worker.is_none()
            && let Some(period) = self.measured
        {
            self.worker = Some(Worker::new(now, period));
        }
    }

    /// Begin a take, clearing status bars as in CP7. Returns false for a
    /// duplicate request or a clock regression.
    pub fn start(&mut self, now: u64, status: &mut Status) -> bool {
        if self.requested || now < self.last_ms {
            return false;
        }
        *status = Status::default();
        self.requested = true;
        self.last_ms = now;
        self.try_start(now);
        true
    }

    /// Drop queued work and any partial average while keeping the layout.
    pub fn stop(&mut self) {
        self.worker = None;
        self.requested = false;
    }

    /// Next deadline and action, or None when inactive or awaiting layout.
    pub fn next_due(&self) -> Option<(u64, Task)> {
        let worker = self.worker.as_ref()?;
        let (deadline, _, task) = worker.queue[worker.first()];
        Some((deadline, task))
    }

    /// Process one due callback. Supply a short for Sample only. Repeatedly
    /// dispatch at the same time for ties. Delayed callbacks reschedule from
    /// actual execution and never synthesize missed readings.
    pub fn dispatch(&mut self, now: u64, raw: Option<i16>) -> Option<Event> {
        let (due, task) = self.next_due()?;
        now.checked_add(self.limit_ms.max(150))?;
        if now < due || now < self.last_ms {
            return None;
        }
        self.last_ms = now;
        let worker = self.worker.as_mut()?;
        let index = worker.first();
        let (event, delay) = match task {
            // Ajk.run cases 47/42 ignore the unavailable sentinel, preserving zero.
            Task::Sample => {
                let (poll, level) = worker.meter.read(now, raw);
                if let Some(value) = level {
                    worker.sum += value;
                    worker.samples += 1;
                }
                (Event::Reading(poll), 16)
            }
            // Cases 41/43 reset the accumulator after each nonempty average.
            Task::Average => {
                let mean = (worker.samples > 0).then(|| worker.sum / worker.samples as f32);
                worker.sum = 0.;
                worker.samples = 0;
                (Event::Bar(mean), worker.period)
            }
            // Cases 48/45 post elapsed time to Ai8 case 4 and AeJ.A06.
            Task::Countdown => {
                let elapsed = now - worker.started;
                if elapsed >= self.limit_ms {
                    self.stop();
                    return Some(Event::Limit);
                }
                let seconds = (self.limit_ms - elapsed).div_ceil(1000);
                let blink = self.limit_ms > 3000 && elapsed >= self.limit_ms - 3000;
                (
                    Event::Time {
                        seconds,
                        visible: !blink || elapsed % 1000 <= 500,
                    },
                    150,
                )
            }
        };
        worker.queue[index] = (now.checked_add(delay)?, worker.serial, task);
        worker.serial += 1;
        Some(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const VIEW: Layout = Layout {
        width: 100,
        height: 80,
        padding: [0; 4],
        thumb_size: 8,
        track_width: 4,
        touch_slop: 3,
        maximum: 100,
        hide_bar: false,
        hide_at_start: false,
    };
    const STYLE: Style = Style {
        spacing: 10.,
        stroke: 4.,
        bubble: 0.,
        outline: 0.,
    };

    #[test]
    fn measure_after_start_and_resize() {
        let mut host = Cadence::new(0);
        let mut view = Status::default();
        assert!(host.start(10, &mut view));
        assert!(!host.start(11, &mut view));
        assert!(host.next_due().is_none());
        assert_eq!(host.measure(20, Layout { width: 0, ..VIEW }, STYLE), None);
        assert_eq!(host.measure(30, VIEW, STYLE), Some(3000));
        assert_eq!(host.next_due(), Some((30, Task::Countdown)));
        assert_eq!(
            host.measure(31, Layout { width: 200, ..VIEW }, STYLE),
            Some(1500)
        );
        assert_eq!(host.worker.as_ref().unwrap().period, 3000);
        host.stop();
        assert!(host.start(100, &mut view));
        assert_eq!(host.worker.as_ref().unwrap().period, 1500);
    }

    #[test]
    fn average_excludes_missing_and_keeps_silence() {
        let mut host = Cadence::new(1);
        let mut view = Status::default();
        host.measure(0, VIEW, STYLE);
        host.start(0, &mut view);
        assert_eq!(
            host.dispatch(0, None),
            Some(Event::Time {
                seconds: 1,
                visible: true
            })
        );
        assert_eq!(host.dispatch(15, Some(5)), None);
        for (i, raw) in [0, -1, 32767, -1, 0, 32767].into_iter().enumerate() {
            assert!(matches!(
                host.dispatch((i as u64 + 1) * 16, Some(raw)),
                Some(Event::Reading(_))
            ));
        }
        let Some(Event::Bar(Some(level))) = host.dispatch(100, None) else {
            panic!()
        };
        assert_eq!(level, 0.5);
        assert_eq!(view.push(100, level), Some(true));
        for now in 101..=199 {
            host.dispatch(now, Some(-1));
        }
        assert_eq!(host.dispatch(200, None), Some(Event::Bar(None)));
    }

    #[test]
    fn equal_deadlines_respect_enqueue_order() {
        let mut host = Cadence::new(4);
        host.measure(
            0,
            Layout {
                width: 2500,
                ..VIEW
            },
            STYLE,
        );
        host.start(0, &mut Status::default());
        host.dispatch(0, None);
        assert_eq!(host.next_due(), Some((16, Task::Sample)));
        host.dispatch(16, Some(0));
        assert_eq!(host.dispatch(16, None), Some(Event::Bar(Some(0.))));
        assert_eq!(host.next_due(), Some((32, Task::Sample)));
        host.dispatch(90, Some(1));
        host.dispatch(90, None);
        assert_eq!(host.next_due(), Some((106, Task::Sample)));
        assert_eq!(host.dispatch(89, None), None);
    }

    #[test]
    fn countdown_blinks_strictly_after_half_second() {
        for (limit, elapsed, seconds, visible) in [
            (30, 26999, 4, true),
            (30, 27500, 3, true),
            (30, 27501, 3, false),
            (30, 29000, 1, true),
            (3, 2999, 1, true),
        ] {
            let mut host = Cadence::new(limit);
            host.measure(0, VIEW, STYLE);
            host.start(0, &mut Status::default());
            assert_eq!(
                host.dispatch(elapsed, None),
                Some(Event::Time { seconds, visible })
            );
        }
    }

    #[test]
    fn stop_at_limit_drops_partial_window() {
        let mut host = Cadence::new(1);
        host.measure(0, VIEW, STYLE);
        host.start(0, &mut Status::default());
        host.dispatch(0, None);
        host.dispatch(16, Some(5000));
        host.dispatch(1000, None);
        host.dispatch(1000, None);
        assert_eq!(host.dispatch(1000, None), Some(Event::Limit));
        assert_eq!(host.next_due(), None);
    }
}
