use whatsapp_api::{
    model::{
        Timestamp,
        ids::{AccountId, ChatId, MessageId},
        jid::Jid,
        message::{Direction, Message, MessageChange, MessageContent, MessageKey, MessageUpdate},
    },
    store::{ConsumerId, MasterKey, OpenOptions, ProtocolStore, StaticKeySource},
    sync::SyncEvent,
};
fn text(value: &str) -> MessageContent {
    MessageContent::Text {
        body: value.into(),
        quoted: None,
        style: Default::default(),
    }
}

fn parent() -> Message {
    Message {
        key: MessageKey {
            chat: ChatId::from_jid(&Jid::parse("15550000000@s.whatsapp.net").unwrap()).unwrap(),
            sender: None,
            direction: Direction::Incoming,
            id: MessageId::new("TEST").unwrap(),
        },
        content: text("original"),
        observed_at: Timestamp(101),
        server_timestamp: Some(Timestamp(100)),
        pending_album: None,
        media_display: None,
        sticker_display: None,
        status_context: None,
        status_preview: None,
        selected_text: None,
        feature_eligibilities: None,
        forwarding: None,
        quoted_question: None,
        quoted_call: None,
        quoted_status: None,
        ephemerality: Default::default(),
    }
}

fn edit(key: &MessageKey, content: MessageContent, time: i64) -> SyncEvent {
    SyncEvent::MessageUpdated(MessageUpdate {
        key: key.clone(),
        server_timestamp: Some(Timestamp(time)),
        change: MessageChange::Edited(Box::new(content)),
    })
}

#[test]
fn revision_cli_redacts_content_and_never_acknowledges_or_restores_a_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("revision.redb");
    let open = |create| {
        ProtocolStore::open(OpenOptions {
            path: path.clone(),
            create,
            account_id: AccountId::new("fixture").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([23; 32]))),
        })
        .unwrap()
    };
    let s = open(true);
    let m = parent();
    let key = m.key.clone();
    let start = s.append_event(SyncEvent::NewMessage(m)).unwrap().cursor;
    let latest = s
        .append_event(edit(&key, text("fixture-private-text"), 222))
        .unwrap()
        .cursor;
    drop(s);
    let inspect = |cursor: u64| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_whatsapp-cli"))
            .env_remove("WHATSAPP_API_PROFILE")
            .args([
                "--store",
                path.to_str().unwrap(),
                "--account",
                "fixture",
                "--key-env",
                "WA_REVISION_TEST",
                "events",
                "--revision-at",
                &cursor.to_string(),
                "--json",
            ])
            .env("WA_REVISION_TEST", hex::encode([23; 32]))
            .output()
            .unwrap();
        assert!(out.status.success());
        let stderr = String::from_utf8_lossy(&out.stderr);
        for private in [
            "fixture-private-text",
            "original",
            "15550000000",
            "private-question",
            "private-choice",
        ] {
            assert!(!stderr.contains(private));
        }
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    assert_eq!(
        inspect(start.0),
        serde_json::json!({"kind":"text","edits":1,"revision_cursor":latest.0})
    );
    let deleted = open(false)
        .append_event(SyncEvent::MessageDeleted(key))
        .unwrap()
        .cursor;
    assert_eq!(inspect(start.0), serde_json::Value::Null);
    let s = open(false);
    assert_eq!(
        s.consumer_cursor(&ConsumerId::new("cli").unwrap())
            .unwrap()
            .0,
        0
    );
    assert_eq!(s.journal_head().unwrap(), deleted);

    let mut poll = parent();
    poll.key.id = MessageId::new("QUESTION").unwrap();
    let question = |name: &str| MessageContent::Poll {
        name: name.into(),
        options: vec!["private-choice".into(), "B".into()],
        selectable_count: 1,
    };
    poll.content = question("before");
    let poll_key = poll.key.clone();
    let at = s.append_event(SyncEvent::NewMessage(poll)).unwrap().cursor;
    let updated = s
        .append_event(edit(&poll_key, question("private-question"), 300))
        .unwrap()
        .cursor;
    drop(s);
    assert_eq!(
        inspect(at.0),
        serde_json::json!({"kind":"poll_question","edits":1,"revision_cursor":updated.0})
    );
    #[cfg(feature = "experimental-transport")]
    {
        use whatsapp_api::store::Table;
        let chat = poll_key.chat.jid().to_string();
        let incoming = format!("received:{chat}:QUESTION");
        open(false)
            .write(|tx| {
                tx.put_json(
                    Table::Checkpoints,
                    incoming.as_bytes(),
                    1,
                    &serde_json::json!({"status":"decrypted","protobuf":[1,2,3]}),
                )?;
                tx.put_json(
                    Table::Checkpoints,
                    b"poll-secret:QUESTION",
                    1,
                    &serde_json::json!({"chat":chat}),
                )
            })
            .unwrap();
        for count in [1, 0] {
            let output = std::process::Command::new(env!("CARGO_BIN_EXE_whatsapp-cli"))
                .env_remove("WHATSAPP_API_PROFILE")
                .args([
                    "--store",
                    path.to_str().unwrap(),
                    "--account",
                    "fixture",
                    "--key-env",
                    "WA_REVISION_TEST",
                    "clear-chat",
                    "--chat",
                    &chat,
                    "--json",
                ])
                .env("WA_REVISION_TEST", hex::encode([23; 32]))
                .output()
                .unwrap();
            assert!(output.status.success());
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap(),
                serde_json::json!({"cleared_messages":count,"cleared_poll_secrets":count})
            );
            assert_eq!(inspect(at.0), serde_json::Value::Null);
        }
    }
    #[cfg(not(feature = "experimental-transport"))]
    open(false)
        .append_event(SyncEvent::ChatCleared {
            chat: poll_key.chat.clone(),
            cleared_at: Timestamp(310),
        })
        .unwrap();
    let s = open(false);
    s.append_event(edit(&poll_key, question("later"), 320))
        .unwrap();
    drop(s);
    assert_eq!(inspect(at.0), serde_json::Value::Null);
}

#[test]
fn recent_status_cli_keeps_the_original_page_boundary_after_clear() {
    use whatsapp_api::model::ids::{DeviceAddress, EventCursor};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("recent.redb");
    let open = |create| {
        ProtocolStore::open(OpenOptions {
            path: path.clone(),
            create,
            account_id: AccountId::new("fixture").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([46; 32]))),
        })
        .unwrap()
    };
    let store = open(true);
    let mut post = parent();
    post.key.sender = Some(DeviceAddress::from_jid(post.key.chat.jid()).unwrap());
    post.key.chat = ChatId::from_jid(&Jid::parse("status@broadcast").unwrap()).unwrap();
    post.server_timestamp = Some(Timestamp::now());
    store
        .append_event(SyncEvent::NewMessage(post.clone()))
        .unwrap();
    store
        .append_event(SyncEvent::ChatCleared {
            chat: post.key.chat.clone(),
            cleared_at: Timestamp::now(),
        })
        .unwrap();
    post.key.id = MessageId::new("AFTER").unwrap();
    post.content = text("after clear");
    let head = store
        .append_event(SyncEvent::NewMessage(post.clone()))
        .unwrap()
        .cursor;
    drop(store);
    let read = |limit: &str| {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_whatsapp-cli"))
            .env_remove("WHATSAPP_API_PROFILE")
            .args([
                "--store",
                path.to_str().unwrap(),
                "--account",
                "fixture",
                "--key-env",
                "WA_STATUS_VIEW_TEST",
                "events",
                "--recent-statuses",
                "--limit",
                limit,
                "--json",
            ])
            .env("WA_STATUS_VIEW_TEST", hex::encode([46; 32]))
            .output()
            .unwrap();
        assert!(output.status.success());
        let diagnostics = String::from_utf8(output.stderr).unwrap();
        assert!(!diagnostics.contains("after clear"));
        (
            serde_json::from_slice::<Vec<Message>>(&output.stdout).unwrap(),
            diagnostics,
        )
    };
    let (empty, info) = read("1");
    assert!(empty.is_empty());
    assert!(info.contains("1 events after cursor 0; has_more=true"));
    let (visible, info) = read("3");
    assert_eq!(visible, [post]);
    assert!(info.contains("3 events after cursor 0; has_more=false"));
    let store = open(false);
    assert_eq!(store.journal_head().unwrap(), head);
    assert_eq!(
        store
            .consumer_cursor(&ConsumerId::new("cli").unwrap())
            .unwrap(),
        EventCursor::START
    );
}

#[test]
fn album_cli_counts_late_and_edited_members_across_pages_without_content() {
    use whatsapp_api::model::{
        album::PendingAlbum,
        message::{Album, AlbumLink, MediaKind, MediaReference},
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("album.redb");
    let open = |create| {
        ProtocolStore::open(OpenOptions {
            path: path.clone(),
            create,
            account_id: AccountId::new("fixture").unwrap(),
            key_source: std::sync::Arc::new(StaticKeySource::new(MasterKey::from_bytes([23; 32]))),
        })
        .unwrap()
    };
    let db = open(true);
    let mut header = parent();
    header.content = MessageContent::Album {
        album: Box::new(Album {
            caption: Some("private-header".into()),
            expected_images: Some(25),
            expected_videos: None,
        }),
        quoted: None,
    };
    let id = header.key.id.clone();
    let media = |kind, linked: bool, caption: &str| MessageContent::Media {
        reference: MediaReference {
            kind,
            spoiler: false,
            album: linked.then(|| {
                Box::new(AlbumLink {
                    parent_id: id.clone(),
                    message_index: None,
                })
            }),
            sealed: Default::default(),
            mime_type: "fixture".into(),
            length: None,
        },
        caption: Some(caption.into()),
        file_name: Some("private-file".into()),
        quoted: None,
    };
    let mut early = parent();
    early.key.id = MessageId::new("EARLY").unwrap();
    early.pending_album = Some(Box::new(PendingAlbum {
        parent_id: id.clone(),
        message_index: None,
    }));
    early.content = media(MediaKind::Image, false, "private-image");
    db.append_event(SyncEvent::NewMessage(early.clone()))
        .unwrap();
    let start = db
        .append_event(SyncEvent::NewMessage(header.clone()))
        .unwrap()
        .cursor;
    let mut movie = parent();
    movie.key.id = MessageId::new("MOVIE").unwrap();
    movie.content = media(MediaKind::Video, true, "private-video");
    db.append_event(SyncEvent::NewMessage(movie.clone()))
        .unwrap();
    for i in 0..65 {
        let mut other = parent();
        other.key.id = MessageId::new(format!("other{i}")).unwrap();
        db.append_event(SyncEvent::NewMessage(other)).unwrap();
    }
    db.append_event(edit(
        &early.key,
        media(MediaKind::Image, false, "private-revision"),
        200,
    ))
    .unwrap();
    drop(db);
    let inspect = || {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_whatsapp-cli"))
            .env_remove("WHATSAPP_API_PROFILE")
            .args([
                "--store",
                path.to_str().unwrap(),
                "--account",
                "fixture",
                "--key-env",
                "WA_ALBUM_TEST",
                "events",
                "--album-at",
                &start.0.to_string(),
                "--json",
            ])
            .env("WA_ALBUM_TEST", hex::encode([23; 32]))
            .output()
            .unwrap();
        assert!(out.status.success());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!stderr.contains("private-") && !stderr.contains("15550000000"));
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    assert_eq!(
        inspect(),
        serde_json::json!({"images":1,"videos":1,"edited_captions":1})
    );
    open(false)
        .append_event(SyncEvent::MessageDeleted(movie.key))
        .unwrap();
    assert_eq!(
        inspect(),
        serde_json::json!({"images":1,"videos":0,"edited_captions":1})
    );
    let end = open(false)
        .append_event(SyncEvent::ChatCleared {
            chat: header.key.chat.clone(),
            cleared_at: Timestamp(300),
        })
        .unwrap()
        .cursor;
    assert_eq!(inspect(), serde_json::Value::Null);
    let db = open(false);
    assert_eq!(db.journal_head().unwrap(), end);
    assert_eq!(
        db.consumer_cursor(&ConsumerId::new("cli").unwrap())
            .unwrap()
            .0,
        0
    );
    use whatsapp_api::{
        Error,
        model::EventCursor,
        store::{StoreError, revision::AlbumSummary},
    };
    let fresh = db
        .append_event(SyncEvent::NewMessage(header.clone()))
        .unwrap()
        .cursor;
    assert_eq!(
        db.read(|tx| AlbumSummary::read(tx, fresh)).unwrap(),
        Some(AlbumSummary::default())
    );
    db.append_event(SyncEvent::NewMessage(header)).unwrap();
    assert!(
        db.read(|tx| AlbumSummary::read(tx, fresh))
            .unwrap()
            .is_none()
    );
    assert_eq!(db.write(|tx| tx.trim_events(EventCursor(1))).unwrap(), 1);
    assert!(matches!(
        db.read(|tx| AlbumSummary::read(tx, start)),
        Err(Error::Storage(StoreError::CursorExpired {
            floor: EventCursor(1)
        }))
    ));
}
