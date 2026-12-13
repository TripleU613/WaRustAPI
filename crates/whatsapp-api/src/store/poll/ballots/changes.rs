//! Keep received ballot labels aligned with Android option row identity.
use super::{Ballot, Ballots, GroupPollTally, key};
use crate::{
    Error, Result,
    model::{
        ids::{ChatId, ContactId, DeviceAddress},
        jid::Jid,
        message::{Direction, MessageChange, MessageKey},
        poll_results::PollAddition,
    },
    store::{ConsumerId, META, StoreError, Table, WriteTx, journal_floor_in, to_json},
    sync::SyncEvent,
};
use std::collections::BTreeSet;

type Members = BTreeSet<ContactId>;
pub(super) fn members(scope: &[u8], label: &str) -> Result<Vec<u8>> {
    to_json(&("group-option-voters-v1", scope, label))
}
fn save(tx: &mut WriteTx<'_>, k: &[u8], set: &Members) -> Result<()> {
    if set.is_empty() {
        tx.delete(Table::Inbox, k)?;
    } else {
        tx.put_json(Table::Inbox, k, 1, set)?;
    }
    Ok(())
}

#[cfg(all(
    feature = "experimental-signal-crypto",
    feature = "experimental-noise",
    feature = "experimental-transport"
))]
pub(super) fn index(
    tx: &mut WriteTx<'_>,
    scope: &[u8],
    by: &ContactId,
    old: &BTreeSet<String>,
    next: &BTreeSet<String>,
) -> Result<()> {
    for label in old.symmetric_difference(next) {
        let k = members(scope, label)?;
        let mut voters = tx
            .get_json::<Members>(Table::Inbox, &k, 1)?
            .unwrap_or_default();
        if next.contains(label) {
            voters.insert(by.clone());
        } else {
            voters.remove(by);
        }
        save(tx, &k, &voters)?;
    }
    Ok(())
}

// Pre-index ballots have blinded keys. Use retained events only to discover
// candidate contacts and confirm each against its latest encrypted ballot.
fn recover(
    tx: &WriteTx<'_>,
    scope: &[u8],
    label: &str,
    expected: usize,
    voters: &mut Members,
) -> Result<()> {
    let meta = tx.tx.open_table(META).map_err(StoreError::from)?;
    let mut after = journal_floor_in(&meta)?;
    drop(meta);
    let consumer = ConsumerId::new("poll-voter-recovery")?;
    loop {
        let batch = tx.read_events(&consumer, after, 128)?;
        for entry in batch.events {
            if entry.account_generation == tx.generation()
                && let SyncEvent::MessageUpdated(update) = entry.event
                && let MessageChange::PollVote { by, .. } = update.change
                && GroupPollTally::scope(tx.generation(), &update.key)?.as_deref() == Some(scope)
                && !voters.contains(&by.contact)
            {
                let k = to_json(&("group-ballot-v1", scope, &by.contact))?;
                if tx
                    .get_json::<Ballot>(Table::Inbox, &k, 1)?
                    .is_some_and(|b| b.selected.contains(label))
                {
                    voters.insert(by.contact);
                    if voters.len() == expected {
                        return Ok(());
                    }
                }
            }
        }
        if !batch.has_more {
            return Ok(());
        }
        after = batch.ack_cursor;
    }
}

// 2.26.43.72 16P.A0E retains the existing row ID. 16P.A01 deletes
// selection references to a displaced option, leaving other choices intact.
fn change(ballot: &mut Ballot, old: &str, new: Option<&str>) -> bool {
    if !ballot.selected.remove(old) {
        return false;
    }
    if let Some(label) = new {
        ballot.selected.insert(label.to_owned());
    }
    true
}

pub(in crate::store::poll) fn change_option(
    tx: &mut WriteTx<'_>,
    chat: &ChatId,
    p: &PollAddition,
    old: &str,
    new: Option<&str>,
) -> Result<()> {
    if new == Some(old) {
        return Ok(());
    }
    if let ChatId::Direct(peer) = chat {
        // parent::creator resolves direct parents to the peer or our own
        // identity. An incoming proposal can belong to an outgoing poll.
        let direction = if &Jid::parse(&p.creator)?.to_non_ad() == peer.jid() {
            Direction::Incoming
        } else {
            Direction::Outgoing
        };
        let k = key(tx.generation(), chat, direction, &p.poll_id)?;
        if let Some(mut ballots) = tx.get_json::<Ballots>(Table::Inbox, &k, 1)? {
            for vote in [&mut ballots.peer, &mut ballots.own].into_iter().flatten() {
                change(vote, old, new);
            }
            tx.put_json(Table::Inbox, &k, 1, &ballots)?;
        }
        return Ok(());
    }
    let parent = MessageKey {
        chat: chat.clone(),
        direction: Direction::Incoming,
        id: p.poll_id.clone(),
        sender: Some(DeviceAddress::from_jid(&Jid::parse(&p.creator)?)?),
    };
    let Some(scope) = GroupPollTally::scope(tx.generation(), &parent)? else {
        return Ok(());
    };
    let Some(mut totals) = tx.get_json::<GroupPollTally>(Table::Inbox, &scope, 1)? else {
        return Ok(());
    };
    let Some(count) = totals.counts.get(old).copied() else {
        return Ok(());
    };
    let source = members(&scope, old)?;
    let mut voters = tx
        .get_json::<Members>(Table::Inbox, &source, 1)?
        .unwrap_or_default();
    if voters.len() < count {
        recover(tx, &scope, old, count, &mut voters)?;
    }
    let invalid = || Error::invalid("poll", "inconsistent group vote references");
    let mut renamed = Members::new();
    for voter in &voters {
        let k = to_json(&("group-ballot-v1", &scope, voter))?;
        let mut ballot = tx
            .get_json::<Ballot>(Table::Inbox, &k, 1)?
            .ok_or_else(invalid)?;
        let already = new.is_some_and(|name| ballot.selected.contains(name));
        if !change(&mut ballot, old, new) {
            return Err(invalid());
        }
        if ballot.selected.is_empty() {
            totals.voters = totals.voters.checked_sub(1).ok_or_else(invalid)?;
        }
        if new.is_some() && !already {
            renamed.insert(voter.clone());
        }
        tx.put_json(Table::Inbox, &k, 1, &ballot)?;
    }
    // Never subtract an unrecoverable legacy voter whose history was trimmed.
    let remaining = count.checked_sub(voters.len()).ok_or_else(invalid)?;
    if remaining == 0 {
        totals.counts.remove(old);
    } else {
        totals.counts.insert(old.to_owned(), remaining);
    }
    tx.delete(Table::Inbox, &source)?;
    if let Some(label) = new
        && !renamed.is_empty()
    {
        let k = members(&scope, label)?;
        let mut set = tx
            .get_json::<Members>(Table::Inbox, &k, 1)?
            .unwrap_or_default();
        let total = totals.counts.entry(label.to_owned()).or_default();
        *total = total.checked_add(renamed.len()).ok_or_else(invalid)?;
        set.extend(renamed);
        save(tx, &k, &set)?;
    }
    tx.put_json(Table::Inbox, &scope, 1, &totals)
}

#[cfg(all(
    feature = "experimental-signal-crypto",
    feature = "experimental-noise",
    feature = "experimental-transport"
))]
#[cfg(test)]
#[test]
fn recover_legacy_group_vote_uses_current_ballot_and_preserves_other_choices() {
    use crate::{
        model::{
            ids::{AccountId, MessageId},
            message::MessageUpdate,
        },
        store::{MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
    };
    let dir = tempfile::tempdir().unwrap();
    let db = ProtocolStore::open(OpenOptions {
        path: dir.path().join("legacy.redb"),
        account_id: AccountId::new("legacy").unwrap(),
        create: true,
        key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([11; 32]))),
    })
    .unwrap();
    let creator = Jid::parse("15555550101@s.whatsapp.net").unwrap();
    let by = DeviceAddress::from_jid(&Jid::parse("15555550102@s.whatsapp.net").unwrap()).unwrap();
    let parent = MessageKey {
        chat: ChatId::from_jid(&Jid::parse("120363000000000001@g.us").unwrap()).unwrap(),
        id: MessageId::new("POLL").unwrap(),
        sender: Some(DeviceAddress::from_jid(&creator).unwrap()),
        direction: Direction::Incoming,
    };
    let p = PollAddition {
        poll_id: parent.id.clone(),
        creator: creator.to_string(),
        name: "new".into(),
        hash: None,
        digest: [0; 32],
    };
    db.write(|tx| {
        let scope = GroupPollTally::scope(tx.generation(), &parent)?.unwrap();
        GroupPollTally::apply(tx, &parent, &by.contact, 8, &["old".into(), "keep".into()])?;
        tx.delete(Table::Inbox, &members(&scope, "old")?)?;
        // Stale journal content supplies the contact only.
        tx.append_event(SyncEvent::MessageUpdated(MessageUpdate {
            key: parent.clone(),
            change: MessageChange::PollVote {
                by: by.clone(),
                selected: vec!["obsolete".into()],
                unresolved: vec![],
            },
            server_timestamp: None,
        }))?;
        change_option(tx, &parent.chat, &p, "old", None)
    })
    .unwrap();
    let read = || {
        db.read(|tx| GroupPollTally::read(tx, &parent))
            .unwrap()
            .unwrap()
    };
    let result = read();
    assert_eq!(result.voters, 1);
    assert_eq!(result.counts.len(), 1);
    assert_eq!(result.counts["keep"], 1);
    db.write(|tx| GroupPollTally::apply(tx, &parent, &by.contact, 9, &[]))
        .unwrap();
    assert_eq!(read().voters, 0);
}

#[test]
fn direct_option_change_is_scoped_by_creation_direction() {
    use super::DirectPollTally;
    use crate::{
        model::ids::{AccountId, MessageId},
        store::{MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
    };
    let dir = tempfile::tempdir().unwrap();
    let db = ProtocolStore::open(OpenOptions {
        path: dir.path().join("direction.redb"),
        account_id: AccountId::new("directions").unwrap(),
        create: true,
        key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([8; 32]))),
    })
    .unwrap();
    let peer = Jid::parse("15555550101@s.whatsapp.net").unwrap();
    let chat = ChatId::from_jid(&peer).unwrap();
    let mut p = PollAddition {
        poll_id: MessageId::new("SAME").unwrap(),
        creator: "15555550102@s.whatsapp.net".into(),
        name: "choice".into(),
        hash: None,
        digest: [0; 32],
    };
    let ballot = || Ballot {
        time_ms: 10,
        selected: BTreeSet::from(["choice".into()]),
    };
    db.write(|tx| {
        for direction in [Direction::Outgoing, Direction::Incoming] {
            let k = key(tx.generation(), &chat, direction, &p.poll_id)?;
            tx.put_json(
                Table::Inbox,
                &k,
                1,
                &Ballots {
                    peer: Some(ballot()),
                    own: Some(ballot()),
                },
            )?;
        }
        change_option(tx, &chat, &p, "choice", Some(" choice "))
    })
    .unwrap();
    let read = |direction| {
        db.read(|tx| DirectPollTally::read(tx, &chat, direction, &p.poll_id))
            .unwrap()
            .unwrap()
    };
    assert_eq!(read(Direction::Outgoing).counts[" choice "], 2);
    assert_eq!(read(Direction::Incoming).counts["choice"], 2);
    p.creator = peer.to_string();
    db.write(|tx| change_option(tx, &chat, &p, "choice", None))
        .unwrap();
    assert_eq!(read(Direction::Outgoing).voters, 2);
    assert_eq!(read(Direction::Incoming).voters, 0);
}
