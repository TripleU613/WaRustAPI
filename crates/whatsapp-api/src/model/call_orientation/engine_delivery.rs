//! Android 2.26.43.72 TDU.invoke case 20 and 098 serial callback delivery.
use super::{super::egl_surface::Request, engine_callbacks::Event};
use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct Queue {
    initialized: bool,
    events: VecDeque<Event>,
}

impl Queue {
    pub(super) fn enqueue(&mut self, event: Event) {
        self.initialized = true;
        self.events.push_back(event);
    }
    pub(super) fn capture(&mut self, calls: &mut Vec<Request>, subscribed: bool) {
        // T11.A0L is read at emission, not at TAx.run delivery.
        calls.retain(|call| {
            let event = match *call {
                Request::EngineBound(_) => Event::Ready,
                Request::EngineSize(w, h) => Event::Resized(w, h),
                Request::EngineStarted => Event::Started,
                Request::EngineUnbound(_) => Event::Removed,
                _ => return true,
            };
            if subscribed {
                self.enqueue(event);
            }
            subscribed
        });
    }

    pub(super) fn pop(&mut self) -> Option<Event> {
        self.events.pop_front()
    }

    pub(super) fn pending(&self) -> Option<usize> {
        self.initialized.then_some(self.events.len())
    }

    pub(super) fn stop(&mut self) -> bool {
        // 098.execute polls the head into A01 immediately. A03 clears
        // waiting entries, leaving that runnable subject to T12.A0C.
        self.events.truncate(1);
        self.initialized
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Effect, Operation, engine_callbacks::Call, engine_switch, project};
    use super::*;
    fn bind() -> Vec<Operation> {
        serde_json::from_str(r#"[{"texture":{"bind":[1,"accepted",{"window":{"surface":true},"driver":"ready","size":[5,6]},null]}},{"texture":{"drain":false}}]"#).unwrap()
    }
    #[test]
    fn transfer_preserves_submitted_events_and_disconnects_future_ones() {
        let mut ops = bind();
        ops.push(Operation::Route(engine_switch::Event::Connect(4)));
        ops.extend([Operation::Deliver; 3]);
        let t = project(false, None, &ops);
        assert_eq!(
            t.effects[3..],
            [
                Effect::Port(vec![Call::Connected, Call::Available(true)]),
                Effect::Port(vec![Call::Size(5, 6)]),
                Effect::Skipped
            ]
        );
        let mut disconnected = vec![Operation::Route(engine_switch::Event::Connect(4))];
        disconnected.extend(bind());
        disconnected.push(Operation::Deliver);
        let t = project(false, None, &disconnected);
        assert_eq!(t.pending_callbacks, None);
        assert_eq!(t.effects.last(), Some(&Effect::Skipped));
    }
    #[test]
    fn release_clears_waiting_events_and_suppresses_scheduled_head() {
        let mut ops = bind();
        ops.push(Operation::Port(Event::Release(false, true)));
        let t = project(false, None, &ops);
        assert_eq!(t.pending_callbacks, Some(1));
        assert!(
            matches!(&t.effects[2],Effect::Port(calls) if calls.contains(&Call::StopCallbacks))
        );
        ops.extend([Operation::Deliver; 2]);
        let t = project(false, None, &ops);
        assert_eq!(t.effects[3..], [Effect::Port(vec![]), Effect::Skipped]);
        assert!(!t.port.unwrap().valid);
    }
}
