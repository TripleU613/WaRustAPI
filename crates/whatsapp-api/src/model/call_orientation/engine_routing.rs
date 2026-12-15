//! Android 2.26.43.72 T12.A00, CKg, onSurfaceSizeChanged and onSurfaceDestroyed.
use super::{
    Effect, Trace,
    delivery::Queue,
    engine_switch::{Call, Event as Route},
    engine_texture::{
        Action, Submission, Worker,
        bind::Attempt,
        unbind::{Draw, Mode},
    },
};
use serde::Deserialize;

/// Surface events including observations for any resulting primary worker calls.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// Window, bind observation and optional retry observation.
    Available(u32, Attempt, Option<Attempt>),
    /// Window, width, height and draw observation.
    Size(u32, i32, i32, Draw),
    /// Window and synchronous removal predicate.
    Destroy(u32, bool),
    /// Secondary engine ordinal.
    Connect(u32),
    /// Returning engine, primary bind, optional retry and resize observation.
    Disconnect(u32, Attempt, Option<Attempt>, Draw),
}

impl Event {
    fn route(self) -> Route {
        match self {
            Self::Available(id, ..) => Route::Available(id),
            Self::Size(id, w, h, _) => Route::Size(id, w, h),
            Self::Destroy(id, sync) => Route::Destroy(id, sync),
            Self::Connect(id) => Route::Connect(id),
            Self::Disconnect(id, ..) => Route::Disconnect(id),
        }
    }

    fn action(self, call: &Call) -> Option<Action> {
        match (self, call) {
            (
                Self::Available(_, a, retry) | Self::Disconnect(_, a, retry, _),
                Call::Attach(0, id),
            ) => Some(Action::Bind(*id, Submission::Accepted, a, retry)),
            (
                Self::Size(_, _, _, draw) | Self::Disconnect(_, _, _, draw),
                Call::Resize(0, id, size),
            ) => Some(Action::Resize(*id, *size, Submission::Accepted, draw)),
            (_, Call::Detach(0, id)) => Some(Action::Unbind(*id, Mode::Ready)),
            (_, Call::Destroy(0, id)) => Some(Action::Unbind(*id, Mode::Async)),
            _ => None,
        }
    }
}

impl Trace {
    pub(super) fn surface(
        &mut self,
        event: Event,
        worker: &mut Worker,
        queue: &mut Queue,
    ) -> Effect {
        let mut subscribed = self.route.is_none_or(|r| r.active == 0);
        let Effect::Engine(calls) = self.route_event(event.route()) else {
            return Effect::Skipped;
        };
        let released = self.port.as_ref().is_some_and(|p| p.released);
        let mut outcomes = Vec::new();
        if let Event::Available(_, attempt, _) = event {
            self.camera.window = Some(attempt.window);
        }
        for call in &calls {
            if !released {
                self.camera.apply(call, queue);
            }
            match call {
                // A00 disconnects Cfb before CuL drains any older primary jobs.
                Call::Callback(0, enabled) => subscribed = *enabled,
                Call::Apply(0, state) if !released => worker.submit_settings(*state),
                _ => {
                    if let Some(action) = event.action(call) {
                        let mut out = worker.step(action, released);
                        queue.capture(&mut out.calls, subscribed && !released);
                        outcomes.push(out);
                    }
                }
            }
        }
        Effect::Surface(calls, outcomes)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Operation, engine_callbacks::Call, project};
    use super::*;
    fn run(json: &str) -> Trace {
        let ops: Vec<Operation> = serde_json::from_str(json).unwrap();
        project(false, None, &ops)
    }
    #[test]
    fn transfer_disables_primary_before_synchronous_detach() {
        let trace = run(
            r#"[{"surface":{"available":[1,{"window":{"surface":true},"driver":"ready"},null]}},{"texture":{"drain":false}},{"surface":{"connect":7}},"deliver","deliver"]"#,
        );
        let Effect::Surface(_, out) = &trace.effects[2] else {
            panic!()
        };
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].calls.len(), 2);
        assert_eq!(
            trace.effects[3],
            Effect::Port(vec![Call::Connected, Call::Available(true)])
        );
        assert_eq!(trace.effects[4], Effect::Skipped);
    }
    #[test]
    fn stale_destroy_leaves_bind_pending_and_matching_destroy_invalidates_it() {
        let trace = run(
            r#"[{"surface":{"available":[1,{"window":{"surface":true},"driver":"ready"},null]}},{"surface":{"destroy":[2,true]}},{"surface":{"destroy":[1,true]}},"deliver"]"#,
        );
        assert_eq!(trace.effects[1], Effect::Skipped);
        let Effect::Surface(_, out) = &trace.effects[2] else {
            panic!()
        };
        assert!(out[0].calls.is_empty());
        assert_eq!(trace.effects[3], Effect::Skipped);
        assert_eq!(trace.route.unwrap().window, None);
    }
}
