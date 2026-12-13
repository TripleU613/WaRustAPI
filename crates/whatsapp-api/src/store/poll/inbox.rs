//! Generation-scoped local IDs for authenticated incoming poll proposals.
use super::PollCheckpoint;
use crate::{
    Result,
    model::ids::{AccountGeneration, ChatId, MessageId},
    store::{ProtocolStore, ReadTx, Table, to_json},
};

impl PollCheckpoint {
    pub(super) fn originals(parent: &crate::model::poll_results::AndroidPoll) -> Self {
        Self::original_labels(
            parent
                .options
                .iter()
                .map(|o| (o.name.as_str(), o.hash.clone())),
        )
    }

    fn original_labels<'a>(labels: impl Iterator<Item = (&'a str, Option<String>)>) -> Self {
        use super::Row;
        use crate::model::poll_results::PollOptionSource;
        use sha2::{Digest, Sha256};
        // Android 2.26.43.72 18c.A00 digests the untrimmed label.
        let rows = labels
            .enumerate()
            .map(|(i, (name, hash))| Row {
                id: i as i64 + 1,
                child: None,
                contributor: None,
                digest: Some(Sha256::digest(name.as_bytes()).into()),
                name: Some(name.to_owned()),
                hash,
                source: PollOptionSource::Original,
                stanza_id: None,
            })
            .collect();
        Self {
            rows,
            selected: vec![],
            delivered: vec![],
            modes: Default::default(),
        }
    }

    pub(super) fn ballot_rows(
        tx: &ReadTx<'_>,
        m: &crate::model::message::Message,
    ) -> Result<Option<Self>> {
        use super::edit::{Creator, creator_rows};
        use crate::model::message::MessageContent;
        match &m.content {
            MessageContent::Poll { options, .. } => Ok(Some(Self::original_labels(
                options.iter().map(|name| (name.as_str(), None)),
            ))),
            MessageContent::AndroidPoll { poll, .. }
                if poll.hide_participant_name != Some(true) =>
            {
                let checkpoint = if poll.allow_add_option == Some(true) {
                    let Creator::Known(_, current) = creator_rows(tx, &m.key)? else {
                        return Ok(None);
                    };
                    current.unwrap_or_else(|| Self::originals(poll))
                } else {
                    Self::originals(poll)
                };
                Ok(checkpoint.matches_originals(poll).then_some(checkpoint))
            }
            _ => Ok(None),
        }
    }

    pub(super) fn inbox_key(
        store: &ProtocolStore,
        generation: AccountGeneration,
        chat: &ChatId,
        creator: &str,
        parent: &MessageId,
    ) -> Result<Vec<u8>> {
        let mut key = b"poll-inbox:".to_vec();
        key.extend(store.blinded_index(
            Table::Checkpoints,
            &to_json(&("poll-inbox-v1", generation, chat, creator, parent))?,
        ));
        Ok(key)
    }

    /// Read the automatically populated incoming poll, separate from caller-seeded
    /// snapshots. Local option and child IDs are scoped to this account generation.
    pub fn read_inbox(
        tx: &ReadTx<'_>,
        chat: &ChatId,
        creator: &str,
        parent: &MessageId,
    ) -> Result<Option<Self>> {
        tx.get_json(
            Table::Checkpoints,
            &Self::inbox_key(tx.store, tx.generation(), chat, creator, parent)?,
            1,
        )
    }

    #[cfg(all(
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    ))]
    pub(crate) fn extend_vote_options(
        tx: &crate::store::WriteTx<'_>,
        chat: &ChatId,
        creator: &str,
        parent: &MessageId,
        names: &mut Vec<String>,
    ) -> Result<()> {
        let key = Self::inbox_key(tx.store, tx.generation(), chat, creator, parent)?;
        let Some(saved) = tx.get_json::<Self>(Table::Checkpoints, &key, 1)? else {
            return Ok(());
        };
        saved.extend_resolved(names);
        Ok(())
    }

    #[cfg(all(
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    ))]
    pub(crate) fn extend_resolved(self, names: &mut Vec<String>) -> Vec<i64> {
        use crate::{
            model::poll_results::PollOptionSource::{Added, Original},
            transport::polls::option_hash,
        };
        let mut ids = Vec::new();
        if !self
            .rows
            .iter()
            .filter(|r| r.source == Original)
            .map(|r| r.name.as_ref())
            .eq(names.iter().map(Some))
        {
            return ids;
        }
        // Android 2.26.43.72 16P.A02 stores option_sha256 separately from option_hash.
        for row in self.rows {
            if matches!(row.source, Added(_))
                && let Some(child) = row.child
                && let Some(mode) = self.modes.get(&child)
                && *mode != Some(100)
                && let Some(name) = row.name
                && row.digest == Some(option_hash(&name))
            {
                ids.push(row.id);
                names.push(name);
            }
        }
        ids
    }

    #[cfg(all(
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    ))]
    pub(crate) fn accept_inbox(
        tx: &mut crate::store::WriteTx<'_>,
        entry: &crate::sync::EventEnvelope,
        parent: &crate::model::poll_results::AndroidPoll,
        removed: &std::collections::BTreeSet<String>,
    ) -> Result<()> {
        use super::IncomingPollOption;
        use crate::{
            Error,
            model::{
                message::{Direction, MessageContent},
                preview::PreviewQuery,
            },
            sync::SyncEvent,
            transport::abprops::property_value_in_write,
        };
        let SyncEvent::NewMessage(m) = &entry.event else {
            return Ok(());
        };
        let MessageContent::PollOptionAdded(p) = &m.content else {
            return Ok(());
        };
        let Some(sender) = &m.key.sender else {
            return Ok(());
        };
        if m.key.direction != Direction::Incoming || m.server_timestamp.is_none_or(|t| t.0 < 0) {
            return Ok(());
        }
        // Local row numbering: reserve 1 for the Android empty message sentinel,
        // and 1..=12 for original options (Etx.A03). Journal positions never repeat.
        let position = i64::try_from(entry.cursor.0)
            .ok()
            .filter(|n| *n > 0 && *n <= i64::MAX - 12)
            .ok_or_else(|| Error::invalid("poll", "row space exhausted"))?;
        let key = Self::inbox_key(
            tx.store,
            tx.generation(),
            &m.key.chat,
            &p.creator,
            &p.poll_id,
        )?;
        match tx.get_json::<Self>(Table::Checkpoints, &key, 1)? {
            Some(saved) if !saved.matches_originals(parent) => return Ok(()),
            Some(_) => {}
            None => tx.put_json(Table::Checkpoints, &key, 1, &Self::originals(parent))?,
        }
        let identity = to_json(&("poll-contributor-v1", tx.generation(), &sender.contact))?;
        let contributor = match tx.get_json::<i64>(Table::Inbox, &identity, 1)? {
            Some(id) => id,
            None => {
                tx.put_json(Table::Inbox, &identity, 1, &position)?;
                position
            }
        };
        let input = IncomingPollOption {
            cursor: entry.cursor,
            child: position + 1,
            contributor,
            option: position + 12,
            mode: None,
            // Fg4.invoke case 48; 1xJ.A00, 08Y.A0Q 1248..125c defaults to zero.
            limit_property: property_value_in_write(tx, 0x580)?,
            displacement_property: property_value_in_write(tx, 0x9416)?.unwrap_or(0),
            // Inbox journal IDs have no corresponding Android chat preview rows.
            prior: None,
            query: PreviewQuery {
                rows: &[],
                now: 0,
                extended: false,
                mode_nine_fallback: false,
            },
        };
        use crate::model::poll_results::PollOptionDecision::{Displace, Insert, ReplaceDuplicate};
        if let Some((Insert | ReplaceDuplicate(_) | Displace(_), _)) =
            input.apply_message(tx, None, m, removed, |_| None)?
        {
            super::ballots::reconcile(tx, &m.key.chat, p, parent, removed)?;
        }
        Ok(())
    }
}
