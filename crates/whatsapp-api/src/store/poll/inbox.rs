//! Generation-scoped local IDs for authenticated incoming poll proposals.
use super::PollCheckpoint;
use crate::{
    Result,
    model::ids::{AccountGeneration, ChatId, MessageId},
    store::{ProtocolStore, ReadTx, Table, to_json},
};

impl PollCheckpoint {
    pub(super) fn originals(parent: &crate::model::poll_results::AndroidPoll) -> Self {
        use super::Row;
        use crate::model::poll_results::PollOptionSource;
        use sha2::{Digest, Sha256};
        // Android 2.26.43.72 18c.A00 digests the untrimmed label.
        let rows = parent
            .options
            .iter()
            .enumerate()
            .map(|(i, o)| Row {
                id: i as i64 + 1,
                child: None,
                contributor: None,
                digest: Some(Sha256::digest(o.name.as_bytes()).into()),
                name: Some(o.name.clone()),
                hash: o.hash.clone(),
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
        use crate::{
            model::poll_results::PollOptionSource::{Added, Original},
            transport::polls::option_hash,
        };
        let key = Self::inbox_key(tx.store, tx.generation(), chat, creator, parent)?;
        let Some(saved) = tx.get_json::<Self>(Table::Checkpoints, &key, 1)? else {
            return Ok(());
        };
        if !saved
            .rows
            .iter()
            .filter(|r| r.source == Original)
            .map(|r| r.name.as_ref())
            .eq(names.iter().map(Some))
        {
            return Ok(());
        }
        // Android 2.26.43.72 16P.A02 stores option_sha256 separately from option_hash.
        for row in saved.rows {
            if matches!(row.source, Added(_))
                && let Some(child) = row.child
                && let Some(mode) = saved.modes.get(&child)
                && *mode != Some(100)
                && let Some(name) = row.name
                && row.digest == Some(option_hash(&name))
            {
                names.push(name);
            }
        }
        Ok(())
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
        if tx.get(Table::Checkpoints, &key, 1)?.is_none() {
            tx.put_json(Table::Checkpoints, &key, 1, &Self::originals(parent))?;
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
            input.apply_message(tx, None, m, |_| None)?
        {
            super::ballots::reconcile(tx, &m.key.chat, p, parent)?;
        }
        Ok(())
    }
}
