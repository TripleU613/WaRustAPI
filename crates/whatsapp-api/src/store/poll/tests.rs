use super::*;
use crate::model::{
    ids::{AccountId, MessageId},
    preview::{PreviewPointer, PreviewRow},
};
use crate::store::{MasterKey, OpenOptions, StaticKeySource, preview::ChatInsert};
use std::sync::Arc;

#[test]
fn poll_transaction_survives_reopen_and_rolls_back_both_records() {
    for (property, rejected) in [(1, false), (0, false), (0, true)] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("poll.redb");
        let open = |create| {
            ProtocolStore::open(OpenOptions {
                path: path.clone(),
                account_id: AccountId::new("poll").unwrap(),
                key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([17; 32]))),
                create,
            })
            .unwrap()
        };
        let store = open(true);
        let key = PreviewKey::Jid(842);
        let p = PollAddition {
            poll_id: MessageId::new("poll-secret-parent").unwrap(),
            creator: "secret-creator".into(),
            name: "secret-proposal".into(),
            hash: None,
            digest: [2; 32],
        };
        let mut state = PollOptionSnapshot {
            rows: vec![],
            selected: vec![1, 9, 1],
            delivered: vec![9, 1],
        };
        for (id, name, source) in [
            (1, "old", PollOptionSource::Added(200)),
            (2, "secret-proposal", PollOptionSource::Pending),
        ] {
            state.rows.push(PollStoredOption {
                id,
                child: Some(40 + id),
                contributor: Some(5),
                digest: Some([id as u8; 32]),
                option: PollOptionRow {
                    name: Some(name),
                    hash: None,
                    source,
                    stanza_id: Some(name),
                },
            });
        }
        let modes = || BTreeMap::from([(41, None), (42, None)]);
        let target = if rejected { 42 } else { 41 };
        let pointer = PreviewPointer {
            id: target,
            sort: 99,
        };
        let prior = ChatPreview {
            display: pointer,
            last: pointer,
            last_sticker_annotation_sort_id: 90,
            sort_timestamp: 999,
        };
        let create = ChatInsert {
            restricted: false,
            exempt_origin: false,
            phone: false,
            phone_exception: false,
            orphaned_bot: false,
            columns_ready: true,
        };
        store
            .write(|tx| {
                assert_eq!(
                    key.save(tx, None, prior, Some(create))?,
                    PreviewSave::Inserted
                );
                assert!(PollCheckpoint::seed(tx, key, &p, &state, modes())?);
                Ok(())
            })
            .unwrap();
        let rows = [
            PreviewRow {
                id: target,
                sort: 99,
                ..Default::default()
            },
            PreviewRow {
                id: 33,
                sort: 80,
                mode: Some(9),
                ..Default::default()
            },
            PreviewRow {
                id: 32,
                sort: 70,
                fallback_eligible: true,
                ..Default::default()
            },
        ];
        let input = || PollReconciliation {
            ack: PollOptionAck {
                from_me: true,
                parent_state: 0,
                status: 4,
                child: 42,
                time_ms: if rejected { 201 } else { 100 },
            },
            limit: 1,
            displacement_property: property,
            prior: Some(prior),
            query: PreviewQuery {
                rows: &rows,
                now: 0,
                extended: false,
                mode_nine_fallback: true,
            },
        };
        let load = |id| Some((id * 10, if id == 33 { Some(9) } else { None }));
        let stale = PollReconciliation {
            prior: None,
            ..input()
        };
        assert!(store.write(|tx| stale.apply(tx, key, &p, load)).is_err());
        let rollback: Result<()> = store.write(|tx| {
            input().apply(tx, key, &p, load)?;
            Err(Error::invalid("poll", "rollback fixture"))
        });
        assert!(rollback.is_err());
        drop(store);
        let store = open(false);
        assert_eq!(store.read(|tx| key.read(tx)).unwrap(), Some(prior));
        let read = |s: &ProtocolStore| {
            s.read(|tx| PollCheckpoint::read(tx, key, &p))
                .unwrap()
                .unwrap()
        };
        let before = read(&store);
        assert_eq!(before.modes, modes());
        assert_eq!(before.snapshot().rows.len(), 2);
        let (decision, effect) = store.write(|tx| input().apply(tx, key, &p, load)).unwrap();
        let split = property == 0 && !rejected;
        if rejected {
            assert_eq!(decision, PollAckResult::Capacity);
        } else {
            assert!(matches!(decision, PollAckResult::Accepted(_)));
        }
        assert_eq!(
            effect,
            if split {
                PollChildVisibility::LegacyDisplacement
            } else {
                PollChildVisibility::Hidden {
                    refresh_preview: true,
                }
            }
        );
        drop(store);
        let store = open(false);
        let saved = read(&store);
        let snap = saved.snapshot();
        assert_eq!(snap.rows.len(), 1);
        assert_eq!(
            snap.rows[0].option.source,
            PollOptionSource::Added(if rejected { 200 } else { 100 })
        );
        assert_eq!(
            snap.selected,
            if rejected { vec![1, 9, 1] } else { vec![9] }
        );
        assert_eq!(snap.delivered, if rejected { vec![9, 1] } else { vec![9] });
        assert_eq!(
            saved.modes.get(&target).copied(),
            if split { None } else { Some(Some(100)) }
        );
        let next = store.read(|tx| key.read(tx)).unwrap().unwrap();
        assert_eq!(next.last, PreviewPointer { id: 33, sort: 80 });
        assert_eq!(next.display.id, if split { 32 } else { 33 });
        assert_eq!(next.sort_timestamp, next.display.id * 10);
        assert_eq!(next.last_sticker_annotation_sort_id, 90);
        let mut other = p.clone();
        other.creator.push('X');
        assert!(
            store
                .read(|tx| PollCheckpoint::read(tx, key, &other))
                .unwrap()
                .is_none()
        );
        store
            .write(|tx| {
                assert!(!PollCheckpoint::seed(tx, key, &p, &state, modes())?);
                let replay = input().apply(tx, key, &p, |_| panic!())?;
                assert_eq!(
                    replay.0,
                    if rejected {
                        PollAckResult::Unresolved
                    } else {
                        PollAckResult::AlreadyResolved
                    }
                );
                Ok(())
            })
            .unwrap();
        drop(store);
        let bytes = std::fs::read(&path).unwrap();
        for marker in ["secret-proposal", "secret-creator", "poll-secret-parent"] {
            assert!(!bytes.windows(marker.len()).any(|w| w == marker.as_bytes()));
        }
    }
}
