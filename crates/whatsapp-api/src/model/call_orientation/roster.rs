//! Android 2.26.43.72 DmR.A0B and A08 through offset 02fc.
use serde::{Deserialize, Serialize};

/// Snapshot of F0D.A0C values in map iteration order.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Roster {
    /// ParticipantInfo.state values. This snapshot may differ from A1t.
    pub states: Vec<i32>,
    /// Position of the self participant, if present.
    pub local: Option<usize>,
    /// F0D.A0F.
    pub state: State,
    /// DmR is Dl4.
    pub dl4: bool,
    /// Fg3 selector 22 result.
    pub accept_flag: bool,
    /// F0D.A05.
    pub kind: i32,
    /// F0D.A0T.
    pub t: bool,
    /// F0D.A0c.
    pub c: bool,
    /// F0D.A0e.
    pub e: bool,
    /// F0D.A0r.
    pub r: bool,
    /// F0D.A0a.
    pub a: bool,
    /// DBc.A1Q camera result.
    pub async_capture: bool,
    /// EN2.A04 flag.
    pub en2: bool,
    /// Optional DmR video predicates.
    pub filter: Option<VideoFilter>,
    /// Optional bitmap cache and video observations.
    pub frames: Option<super::frames::Snapshot>,
}

/// F0D raw state categories.
#[derive(Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// NONE.
    None,
    /// ACTIVE.
    Active,
    /// RECEIVED_CALL.
    ReceivedCall,
    /// REJOINING.
    Rejoining,
    /// ACCEPT_SENT.
    AcceptSent,
    /// Any remaining state.
    #[default]
    Other,
}

/// DmR.A08 026c..02fc. Omitted values default to false or empty.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct VideoFilter {
    /// DmR.A0W.
    pub w: bool,
    /// DmR.A0T.
    pub t: bool,
    /// DmR.A0V.
    pub v: bool,
    /// Indices where video is neither enabled nor paused.
    pub inactive: std::collections::BTreeSet<usize>,
    /// Position matching El0.A02.
    pub exempt: Option<usize>,
}

/// Intermediate candidate membership, not final tile order.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Selection {
    /// Whether A08 returned before building a candidate map.
    pub skipped: bool,
    /// Original positions before the small-call and video rules.
    pub initial: Vec<usize>,
    /// Original positions remaining at offset 02fc.
    pub remaining: Vec<usize>,
    /// Bitmap scheduling when the model reached the cache stage.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frames: Option<super::frames::Plan>,
}

impl Roster {
    /// Evaluate the initial map filters without exposing participant identifiers.
    pub fn select(&self) -> Selection {
        if self.t && !self.dl4 {
            return Selection {
                skipped: true,
                initial: vec![],
                remaining: vec![],
                frames: None,
            };
        }
        let local = |i: usize| self.local == Some(i);
        // ParticipantInfo.isConnected checks state 1.
        let connected = |i: usize| self.states[i] == 1;
        let indices = 0..self.states.len();
        let mut initial: Vec<usize> =
            if self.dl4 && matches!(self.state, State::ReceivedCall | State::Rejoining) {
                indices.filter(|&i| !local(i)).collect()
            } else if self.dl4 && self.state == State::AcceptSent && self.accept_flag {
                indices.filter(|&i| local(i) || connected(i)).collect()
            } else if self.dl4 && self.kind == 4 {
                indices.filter(|&i| local(i)).collect()
            } else {
                // A05 0020..0066. NONE with synchronous capture and EN2.A04 falls back to A0e.
                let allowed = self.t
                    || self.e
                    || (self.r && (self.state != State::None || self.async_capture || !self.en2));
                let peers = self.state == State::Active && !self.c;
                indices
                    .filter(|&i| allowed && (local(i) || (peers && connected(i))))
                    .collect()
            };
        // Only the non-self branch at 0156 reaches the connected fallback at 01ac.
        if self.dl4
            && matches!(self.state, State::ReceivedCall | State::Rejoining)
            && initial.iter().any(|&i| connected(i))
        {
            initial.retain(|&i| connected(i));
        }
        let mut remaining = initial.clone();
        if !self.a && !self.r && remaining.len() <= 2 && !self.t {
            remaining.retain(|&i| !local(i));
        }
        if let Some(f) = &self.filter
            && f.w
            && !f.t
            && self.r
            && !self.e
            && !f.v
            && remaining
                .iter()
                .any(|&i| !local(i) && f.inactive.contains(&i) && Some(i) != f.exempt)
        {
            remaining.clear();
        }
        Selection {
            skipped: false,
            initial,
            frames: self.frames.as_ref().map(|f| f.plan(self, &remaining)),
            remaining,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn incoming_prefers_connected_but_preserves_fallback() {
        let mut r = Roster {
            states: vec![1, 2, 3],
            local: Some(0),
            state: State::ReceivedCall,
            dl4: true,
            kind: 4,
            ..Roster::default()
        };
        assert_eq!(r.select().remaining, [1, 2]);
        r.states.push(1);
        assert_eq!(r.select().remaining, [3]);
        r.state = State::AcceptSent;
        assert_eq!(r.select().initial, [0]);
        r.accept_flag = true;
        assert_eq!(r.select().initial, [0, 3]);
        assert_eq!(r.select().remaining, [3]);
    }
    #[test]
    fn ordinary_video_clear_and_exemption() {
        let mut r = Roster {
            states: vec![1, 1, 3],
            local: Some(0),
            state: State::Active,
            r: true,
            filter: Some(VideoFilter {
                w: true,
                inactive: [1].into(),
                ..VideoFilter::default()
            }),
            ..Roster::default()
        };
        assert_eq!(r.select().initial, [0, 1]);
        assert!(r.select().remaining.is_empty());
        r.filter.as_mut().unwrap().exempt = Some(1);
        assert_eq!(r.select().remaining, [0, 1]);
        r.t = true;
        assert!(r.select().skipped);
    }
}
