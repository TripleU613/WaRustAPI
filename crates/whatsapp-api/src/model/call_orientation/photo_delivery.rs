//! Android 2.26.43.72 Spd, SuK and LiteCameraView.A04.
use super::{Event as Photo, native::info::Info};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Observed platform outcome. The trace carries no image bytes.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Compression {
    /// Bitmap.compress return and ByteArrayOutputStream length.
    Bytes(bool, u32),
    /// The out-of-memory handler ran.
    OutOfMemory,
    /// The generic error handler ran.
    Failed,
}

/// Select the LiteCameraView callback before the relevant handoff.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Select SuK without consuming pending work.
    Select,
    /// Dispatch the next main message. Flag 0x31e1 selects background work.
    Main(bool, Compression),
    /// Execute the next scheduled TB9 case 27.
    Worker(Compression),
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Message {
    Start,
    Original(u32),
    OriginalInfo(u32, Info),
    Ready(Option<usize>),
    Failure,
    Bytes(Option<usize>, u32),
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(in super::super) enum Event {
    Start,
    Original(u32),
    OriginalInfo(u32, Info),
    Send(u8),
    Schedule(Option<usize>),
    Jpeg(Option<usize>, u8),
    Compressed(bool, u32),
    Post,
    C87(Option<usize>, u32),
    CaptureError,
    OutOfMemory,
    Failed,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct State {
    main: VecDeque<Message>,
    worker: VecDeque<Option<usize>>,
}

impl State {
    pub(super) fn original(
        &mut self,
        n: u32,
        info: Info,
        main: bool,
        emit: &mut impl FnMut(Photo),
    ) {
        if main {
            emit(Photo::Delivery(Event::OriginalInfo(n, info)));
        } else {
            // Spd.handleMessage case 6 carries both the byte array and 9rB.
            emit(Photo::Delivery(Event::Send(6)));
            self.main.push_back(Message::OriginalInfo(n, info));
        }
    }
    pub(super) fn direct(&mut self, bytes: Option<u32>, main: bool, emit: &mut impl FnMut(Photo)) {
        if main {
            emit(Photo::Delivery(bytes.map_or(Event::Start, Event::Original)));
        } else {
            // Spd.A02 sends message 6 for JPEG, A04 sends 7 for BnZ.
            emit(Photo::Delivery(Event::Send(if bytes.is_some() {
                6
            } else {
                7
            })));
            self.main
                .push_back(bytes.map_or(Message::Start, Message::Original));
        }
    }
    pub(super) fn success(&mut self, id: Option<usize>, emit: &mut impl FnMut(Photo)) {
        // Spd.A01 schedules handleMessage case 5 from TAV's background thread.
        emit(Photo::Delivery(Event::Send(5)));
        self.main.push_back(Message::Ready(id));
    }
    pub(super) fn error(&mut self, main: bool, emit: &mut impl FnMut(Photo)) {
        if main {
            emit(Photo::Delivery(Event::CaptureError));
        } else {
            // Spd.A03 routes off-main failures through message 9.
            emit(Photo::Delivery(Event::Send(9)));
            self.main.push_back(Message::Failure);
        }
    }

    pub(super) fn apply(&mut self, action: Action, emit: &mut impl FnMut(Photo)) {
        let mut record = |e| emit(Photo::Delivery(e));
        match action {
            Action::Select => {}
            Action::Main(background, result) => match self.main.pop_front() {
                Some(Message::OriginalInfo(n, info)) => record(Event::OriginalInfo(n, info)),
                Some(Message::Start) => record(Event::Start),
                Some(Message::Original(n)) => record(Event::Original(n)),
                Some(Message::Ready(id)) if background => {
                    self.worker.push_back(id);
                    record(Event::Schedule(id));
                }
                Some(Message::Ready(id)) => self.encode(id, result, true, &mut record),
                Some(Message::Failure) => record(Event::CaptureError),
                Some(Message::Bytes(id, n)) => record(Event::C87(id, n)),
                None => {}
            },
            Action::Worker(result) => {
                if let Some(id) = self.worker.pop_front() {
                    self.encode(id, result, false, &mut record);
                }
            }
        }
    }

    fn encode(
        &mut self,
        id: Option<usize>,
        result: Compression,
        main: bool,
        record: &mut impl FnMut(Event),
    ) {
        // LiteCameraView.A04 uses JPEG quality 0x64 and ignores the boolean.
        record(Event::Jpeg(
            id,
            crate::model::call_orientation::photo_pixels::QUALITY,
        ));
        match result {
            Compression::Bytes(ok, n) => {
                record(Event::Compressed(ok, n));
                // SkA.A00 runs TAx case 24 inline on main or posts it.
                if main {
                    record(Event::C87(id, n));
                } else {
                    record(Event::Post);
                    self.main.push_back(Message::Bytes(id, n));
                }
            }
            Compression::OutOfMemory => record(Event::OutOfMemory),
            Compression::Failed => record(Event::Failed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Action::*,
        Compression::{Bytes, Failed},
        Event::{C87, CaptureError, Compressed, Jpeg, Post, Schedule, Send},
        Photo::Delivery,
        State,
    };

    #[test]
    fn worker_delivery_queues_behind_pending_error() {
        let mut d = State::default();
        let mut calls = Vec::new();
        let mut emit = |e| calls.push(e);
        d.success(Some(2), &mut emit);
        d.error(false, &mut emit);
        d.apply(Main(true, Failed), &mut emit);
        d.apply(Worker(Bytes(false, 0)), &mut emit);
        d.apply(Main(false, Failed), &mut emit);
        d.apply(Main(false, Failed), &mut emit);
        assert_eq!(
            calls,
            [
                Send(5),
                Send(9),
                Schedule(Some(2)),
                Jpeg(Some(2), 100),
                Compressed(false, 0),
                Post,
                CaptureError,
                C87(Some(2), 0)
            ]
            .map(Delivery)
        );
    }

    #[test]
    fn inline_success_and_worker_failure_do_not_post() {
        let mut d = State::default();
        let mut calls = Vec::new();
        let mut emit = |e| calls.push(e);
        d.success(None, &mut emit);
        d.apply(Main(false, Bytes(true, 21)), &mut emit);
        d.success(None, &mut emit);
        d.apply(Main(true, Failed), &mut emit);
        d.apply(Worker(super::Compression::OutOfMemory), &mut emit);
        assert!(d.main.is_empty());
        assert_eq!(
            calls,
            [
                Send(5),
                Jpeg(None, 100),
                Compressed(true, 21),
                C87(None, 21),
                Send(5),
                Schedule(None),
                Jpeg(None, 100),
                super::Event::OutOfMemory
            ]
            .map(Delivery)
        );
    }
}
