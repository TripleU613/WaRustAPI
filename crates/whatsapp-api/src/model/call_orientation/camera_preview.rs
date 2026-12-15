//! Android 2.26.43.72 Rjh without an attached view. See call-log.md.
use serde::{Deserialize, Serialize};

/// Each action selects Rjh for subsequent camera delegate calls.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Select without registering a listener.
    Select,
    /// AA1 with a stable listener ordinal.
    Add(u32),
    /// CYI with a stable listener ordinal.
    Remove(u32),
    /// Request the current wrapper's Surface through MSu.A00.
    Resolve,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Source {
    Texture(u32),
    Surface(u32),
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Call {
    Attached(u32, Source),
    Detached(u32, Source),
    Size(u32, Source, [i32; 2]),
    Materialize(Source),
    ReleaseSurface(Source),
    Dispose(Source),
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct State {
    listeners: Vec<u32>,
    source: Option<Source>,
    size: [i32; 2],
    owns_surface: bool,
    calls: Vec<Call>,
}

impl State {
    pub(super) fn apply(&mut self, action: Action) {
        match action {
            Action::Add(id) if !self.listeners.contains(&id) => {
                // SfL.A02 appends once. AA1 gates only the replay of CA8.
                self.listeners.push(id);
                if let Some(src) = self.source {
                    self.calls.push(Call::Attached(id, src));
                    if self.size.iter().all(|n| *n > 0) {
                        self.calls.push(Call::Size(id, src, self.size));
                    }
                }
            }
            Action::Remove(id) => self.listeners.retain(|i| *i != id),
            Action::Resolve => self.resolve(),
            _ => {}
        }
    }

    fn resolve(&mut self) {
        if let Some(src @ Source::Texture(_)) = self.source
            && !self.owns_surface
        {
            self.calls.push(Call::Materialize(src));
            self.owns_surface = true;
        }
    }

    fn dispose(&mut self, notify: bool) {
        if let Some(old) = self.source.take() {
            self.size = [0; 2];
            if notify {
                self.calls
                    .extend(self.listeners.iter().map(|&id| Call::Detached(id, old)));
            }
            // MSu.A01 never releases either borrowed input.
            if std::mem::take(&mut self.owns_surface) {
                self.calls.push(Call::ReleaseSurface(old));
            }
            self.calls.push(Call::Dispose(old));
        }
    }

    pub(super) fn clear(&mut self) {
        // CXA evaluates A00 even when no listener has used the wrapper.
        self.resolve();
        self.dispose(true);
    }

    pub(super) fn resize(&mut self, src: Source, size: [i32; 2]) {
        let texture = matches!(src, Source::Texture(_));
        if !texture {
            // Cib compares against MSu.A00, unlike Cia's texture field.
            self.resolve();
        }
        if self.source != Some(src) {
            self.dispose(texture);
            self.source = Some(src);
            self.calls
                .extend(self.listeners.iter().map(|&id| Call::Attached(id, src)));
        }
        self.size = size;
        self.calls
            .extend(self.listeners.iter().map(|&id| Call::Size(id, src, size)));
    }
}

#[cfg(test)]
mod tests {
    use super::{Action::*, Call::*, Source::*, State};

    #[test]
    fn surface_replacement_resolves_texture_without_detach() {
        let mut p = State::default();
        let t = Texture(2);
        let s = Surface(2);
        p.apply(Add(9));
        p.resize(t, [0, 4]);
        p.apply(Add(3));
        p.apply(Add(9));
        p.resize(s, [3, 4]);
        p.apply(Remove(9));
        p.clear();
        assert_eq!(
            p.calls,
            [
                Attached(9, t),
                Size(9, t, [0, 4]),
                Attached(3, t),
                Materialize(t),
                ReleaseSurface(t),
                Dispose(t),
                Attached(9, s),
                Attached(3, s),
                Size(9, s, [3, 4]),
                Size(3, s, [3, 4]),
                Detached(3, s),
                Dispose(s)
            ]
        );
    }

    #[test]
    fn texture_reuse_replays_size_and_clear_resolves_once() {
        let mut p = State::default();
        let t = Texture(1);
        let u = Texture(2);
        p.resize(t, [1, 2]);
        p.apply(Add(5));
        p.resize(t, [1, 2]);
        p.resize(u, [2, 1]);
        p.clear();
        p.clear();
        assert_eq!(
            p.calls,
            [
                Attached(5, t),
                Size(5, t, [1, 2]),
                Size(5, t, [1, 2]),
                Detached(5, t),
                Dispose(t),
                Attached(5, u),
                Size(5, u, [2, 1]),
                Materialize(u),
                Detached(5, u),
                ReleaseSurface(u),
                Dispose(u)
            ]
        );
    }
}
