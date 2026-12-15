//! 2.26.43.72 SuL and TAV.run case 1, through the Spd handoff.
use super::{Call, bitmap};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
/// Main-thread LiteCameraView delivery.
#[path = "photo_delivery.rs"]
pub mod delivery;
/// Native capture callbacks.
#[path = "native_photo.rs"]
pub mod native;

/// Observations at SuL callback time.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Serialize)]
pub struct Config {
    /// Whether the Lite-Controller-Thread handler accepts posts.
    pub accepted: bool,
    /// RXK.A04 exists.
    pub logging: bool,
    /// Whether the callback is on the main looper.
    pub main: bool,
    /// SPI.A03 at capture time.
    pub mirror: Option<bool>,
}

/// Observed return from a native bitmap transformation.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Output {
    /// Original object.
    Same,
    /// A different object.
    New,
    /// Null result.
    Null,
}

/// Controller actions in callback order.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Input {
    /// Drive Swu capture callbacks after Configure.
    Native(native::Action),
    /// Select SuK and drive its callback queues.
    Delivery(delivery::Action),
    /// Select observations for subsequent callbacks.
    Configure(Config),
    /// SuL.BnP.
    Cancel,
    /// Execute the oldest accepted task with observed worker state.
    Run {
        /// Current thread is Android's main thread.
        main: bool,
        /// RXK.A00 in degrees.
        degrees: i32,
        /// RXI.A00.
        mode: i32,
        /// First bitmap creation result, ignored for zero rotation.
        rotated: Output,
        /// Second bitmap creation result, ignored without mirroring.
        mirrored: Output,
    },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Event {
    PreviewFlag(bool),
    BitmapInfo(native::info::Info),
    InvalidFacing(i32),
    Delivery(delivery::Event),
    Post(bool),
    Finished,
    CancelledLow,
    FailureMedium,
    Clear,
    Error(bool),
    WrongThread,
    Rotate(i32, Output),
    Mirror(Output),
    Recycle,
    Success(Option<usize>, [i32; 2]),
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct Task {
    copy: Option<usize>,
    size: [i32; 2],
    mirror: Option<bool>,
}

#[derive(Default, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Controller {
    #[serde(skip_serializing_if = "native::State::unused")]
    native: native::State,
    #[serde(skip_serializing_if = "Option::is_none")]
    delivery: Option<delivery::State>,
    config: Option<Config>,
    queue: VecDeque<Task>,
}

impl Controller {
    pub(super) fn unused(&self) -> bool {
        self.config.is_none() && self.delivery.is_none()
    }

    pub(super) fn receive(&mut self, event: bitmap::Event, calls: &mut Vec<Call>) {
        let Some(c) = self.config else { return };
        let mut emit = |e| calls.push(Call::Photo(e));
        match event {
            bitmap::Event::Delivered(copy, size) => {
                emit(Event::Post(c.accepted));
                if c.accepted {
                    self.queue.push_back(Task {
                        copy,
                        size,
                        mirror: c.mirror,
                    });
                }
                // SuL.A00 ignores Handler.post's return before logging.
                if c.logging {
                    emit(Event::Finished);
                }
            }
            bitmap::Event::Failed | bitmap::Event::Missing => {
                emit(Event::Clear);
                emit(Event::Error(c.main));
                if let Some(d) = &mut self.delivery {
                    d.error(c.main, &mut emit);
                }
                if c.logging {
                    emit(Event::FailureMedium);
                }
            }
            _ => {}
        }
    }

    pub(super) fn apply(&mut self, input: Input, calls: &mut Vec<Call>) {
        let mut emit = |e| calls.push(Call::Photo(e));
        match input {
            Input::Native(action) => {
                if let Some(config) = self.config {
                    self.native.apply(
                        action,
                        config,
                        self.delivery.get_or_insert_default(),
                        &mut emit,
                    );
                }
            }
            Input::Delivery(action) => self
                .delivery
                .get_or_insert_default()
                .apply(action, &mut emit),
            Input::Configure(c) => self.config = Some(c),
            Input::Cancel => {
                if self.config.is_some_and(|c| c.logging) {
                    emit(Event::CancelledLow);
                }
            }
            Input::Run {
                main,
                degrees,
                mode,
                rotated,
                mirrored,
            } => {
                let Some(task) = self.queue.pop_front() else {
                    return;
                };
                if main {
                    emit(Event::WrongThread);
                    return;
                }
                // TAV 0e86..0ea6 tests RXI mode 1 and Boolean.TRUE.
                let mirror =
                    crate::model::call_orientation::photo_pixels::mirror(mode, task.mirror);
                let mut failed = false;
                if degrees != 0 {
                    emit(Event::Rotate(degrees, rotated));
                    // S8k.A00 recycles the input whenever the result differs.
                    if rotated != Output::Same {
                        emit(Event::Recycle);
                    }
                    failed = rotated == Output::Null;
                }
                if !failed && mirror {
                    emit(Event::Mirror(mirrored));
                    if mirrored != Output::Same {
                        emit(Event::Recycle);
                    }
                    // TAV 0f06 explicitly recycles a distinct non-null
                    // mirror's input again. Null falls back to the first result.
                    if mirrored == Output::New {
                        emit(Event::Recycle);
                    }
                }
                emit(Event::Clear);
                emit(if failed {
                    Event::Error(false)
                } else {
                    Event::Success(task.copy, task.size)
                });
                if let Some(d) = &mut self.delivery {
                    if failed {
                        d.error(false, &mut emit);
                    } else {
                        d.success(task.copy, &mut emit);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Call::Photo;
    use super::{Config, Controller, Event::*, Input, Output, bitmap};

    #[test]
    fn cancelled_log_preserves_post_and_mirror_fallback() {
        let mut c = Controller::default();
        let mut calls = Vec::new();
        c.apply(
            Input::Configure(Config {
                accepted: true,
                logging: true,
                main: true,
                mirror: Some(true),
            }),
            &mut calls,
        );
        c.receive(bitmap::Event::Delivered(None, [2, 4]), &mut calls);
        c.apply(Input::Cancel, &mut calls);
        c.apply(
            Input::Run {
                main: false,
                degrees: 90,
                mode: 1,
                rotated: Output::New,
                mirrored: Output::Null,
            },
            &mut calls,
        );
        assert_eq!(
            calls,
            [
                Photo(Post(true)),
                Photo(Finished),
                Photo(CancelledLow),
                Photo(Rotate(90, Output::New)),
                Photo(Recycle),
                Photo(Mirror(Output::Null)),
                Photo(Recycle),
                Photo(Clear),
                Photo(Success(None, [2, 4]))
            ]
        );
    }

    #[test]
    fn failure_clears_before_direct_error_and_rejection_still_logs() {
        let mut c = Controller::default();
        let mut calls = Vec::new();
        c.apply(
            Input::Configure(Config {
                accepted: false,
                logging: true,
                main: true,
                mirror: None,
            }),
            &mut calls,
        );
        c.receive(bitmap::Event::Missing, &mut calls);
        c.receive(bitmap::Event::Delivered(Some(0), [1, 2]), &mut calls);
        assert!(c.queue.is_empty());
        assert_eq!(
            calls,
            [
                Photo(Clear),
                Photo(Error(true)),
                Photo(FailureMedium),
                Photo(Post(false)),
                Photo(Finished)
            ]
        );
    }
}
