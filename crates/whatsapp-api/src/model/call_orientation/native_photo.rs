//! Android 2.26.43.72 Swu and TAh.run case zero.
use super::{Config, Event, delivery};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
/// Native photo metadata.
#[path = "photo_info.rs"]
pub mod info;
use info::Fields;

/// Swu flags and callback type for one capture.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
pub struct Capture {
    /// Tc3 gets the original JPEG. Otherwise model the SuK bitmap route.
    pub direct: bool,
    /// RXK.A03 exists and Swu.A03 permits CiU.
    pub toggle: bool,
    /// Swu.A05 permits CiU(true) at completion.
    pub restore: bool,
}

/// Native callback observations after photo configuration.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Swu.BnZ with the selected capture.
    Start(Capture),
    /// Swu.C86 with original byte length and observed bitmap success.
    Taken(u32, bool),
    /// Swu.C86 with explicit Sf5 metadata.
    WithInfo(u32, bool, Fields),
    /// Execute the next accepted TAh on a background thread.
    Run,
    /// Swu.BvT.
    Error,
    /// Swu.CLs, independent of image delivery.
    Finished,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct State {
    capture: Option<Capture>,
    pending: VecDeque<Pending>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
enum Pending {
    Plain(bool, bool),
    WithInfo(bool, bool, Fields),
}

impl State {
    pub(super) fn unused(&self) -> bool {
        self.capture.is_none() && self.pending.is_empty()
    }

    pub(super) fn apply(
        &mut self,
        action: Action,
        c: Config,
        d: &mut delivery::State,
        emit: &mut impl FnMut(Event),
    ) {
        match action {
            Action::Start(capture) => {
                self.capture = Some(capture);
                if capture.toggle {
                    emit(Event::PreviewFlag(false));
                }
                if capture.direct {
                    d.direct(None, c.main, emit);
                }
            }
            Action::Finished => {
                if c.logging {
                    emit(Event::Finished);
                }
            }
            Action::Run => {
                if let Some(task) = self.pending.pop_front() {
                    match task {
                        Pending::Plain(ok, restore) => Self::complete(ok, restore, None, d, emit),
                        Pending::WithInfo(ok, restore, fields) => {
                            Self::complete(ok, restore, Some(fields), d, emit)
                        }
                    }
                }
            }
            Action::Error | Action::Taken(..) | Action::WithInfo(..) => {
                let fields = if let Action::WithInfo(_, _, f) = action {
                    Some(f)
                } else {
                    None
                };
                let Some(capture) = self.capture.take() else {
                    return;
                };
                let restore = capture.toggle && capture.restore;
                if let Action::Taken(n, ok) | Action::WithInfo(n, ok, _) = action {
                    if !capture.direct {
                        // Swu.C86 posts only on main. TAh keeps both flags.
                        if c.main {
                            emit(Event::Post(c.accepted));
                            if c.accepted {
                                self.pending.push_back(
                                    fields.map_or(Pending::Plain(ok, restore), |f| {
                                        Pending::WithInfo(ok, restore, f)
                                    }),
                                );
                            }
                        } else {
                            Self::complete(ok, restore, fields, d, emit);
                        }
                        return;
                    }
                    emit(Event::Clear);
                    if let Some(f) = fields {
                        match f.convert() {
                            Ok(info) => d.original(n, info, c.main, emit),
                            Err(value) => {
                                emit(Event::InvalidFacing(value));
                                return;
                            }
                        }
                    } else {
                        d.direct(Some(n), c.main, emit);
                    }
                } else {
                    emit(Event::Clear);
                    d.error(c.main, emit);
                }
                if restore {
                    emit(Event::PreviewFlag(true));
                }
                if matches!(action, Action::Error) && c.logging {
                    emit(Event::FailureMedium);
                }
            }
        }
    }

    fn complete(
        ok: bool,
        restore: bool,
        fields: Option<Fields>,
        d: &mut delivery::State,
        emit: &mut impl FnMut(Event),
    ) {
        // TAh constructs the metadata only on success, before clearing.
        if ok && let Some(f) = fields {
            match f.convert() {
                Ok(info) => emit(Event::BitmapInfo(info)),
                Err(value) => {
                    emit(Event::InvalidFacing(value));
                    return;
                }
            }
        }
        // TAh 01b2..0206 clears before the Spd handoff on either branch.
        emit(Event::Clear);
        if ok {
            d.success(None, emit);
        } else {
            d.error(false, emit);
        }
        if restore {
            emit(Event::PreviewFlag(true));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Capture, Config, Event, State, delivery};
    const CAP: Capture = Capture {
        direct: true,
        toggle: true,
        restore: true,
    };
    const CONFIG: Config = Config {
        main: false,
        accepted: true,
        logging: false,
        mirror: None,
    };

    #[test]
    fn original_jpeg_posts_start_and_result_before_restore() {
        let mut state = State::default();
        let mut d = delivery::State::default();
        let mut calls = Vec::new();
        for a in [Action::Start(CAP), Action::Taken(77, false)] {
            state.apply(a, CONFIG, &mut d, &mut |e| calls.push(e));
        }
        assert_eq!(
            calls,
            [
                Event::PreviewFlag(false),
                Event::Delivery(delivery::Event::Send(7)),
                Event::Clear,
                Event::Delivery(delivery::Event::Send(6)),
                Event::PreviewFlag(true)
            ]
        );
    }

    #[test]
    fn failed_bitmap_waits_for_worker_then_posts_error() {
        let mut state = State::default();
        let mut d = delivery::State::default();
        let mut calls = Vec::new();
        for a in [
            Action::Start(Capture {
                direct: false,
                ..CAP
            }),
            Action::Taken(77, false),
            Action::Run,
            Action::Run,
        ] {
            state.apply(
                a,
                Config {
                    main: true,
                    ..CONFIG
                },
                &mut d,
                &mut |e| calls.push(e),
            );
        }
        assert_eq!(
            calls,
            [
                Event::PreviewFlag(false),
                Event::Post(true),
                Event::Clear,
                Event::Delivery(delivery::Event::Send(9)),
                Event::PreviewFlag(true)
            ]
        );
    }
}
