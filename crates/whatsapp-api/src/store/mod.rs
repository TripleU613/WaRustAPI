//! Encrypted transactional protocol store on `redb` (docs/design/README.md section 11).
//!
//! One database per account holds everything whose consistency affects future
//! communication. Every secret-bearing record is sealed in an authenticated
//! envelope before it reaches the database; `meta` is the only plaintext
//! table and contains no secrets. A single process owns a database at a time.
//!
//! Persistence is blocking; async callers use [`ProtocolStore::run_blocking`],
//! which moves the closure to a blocking thread. The account actor decides
//! operation order; no database guard is ever held across an `await`.

pub mod call_history;
pub mod envelope;
pub mod keys;
pub mod poll;
pub mod preview;
pub mod revision;
#[cfg(all(
    feature = "experimental-signal-crypto",
    feature = "experimental-noise",
    feature = "experimental-transport"
))]
mod status_index;
pub mod sticker_pack;

use std::fmt;
use std::fs::{File, OpenOptions as FsOpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use redb::{
    Database, Durability, ReadableDatabase, ReadableTable, ReadableTableMetadata, TableDefinition,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use self::envelope::{RecordAad, Sealer};
pub use self::keys::MasterKey;
use self::keys::{DataKeys, Kek, KeySource};
use crate::error::{Error, Result};
use crate::model::ids::{AccountGeneration, AccountId, EventCursor, EventId};
use crate::model::time::Timestamp;
use crate::sync::{EventBatch, EventEnvelope, SyncEvent};

pub use self::keys::{EnvKeySource, StaticKeySource};

/// Current on-disk schema version.
pub const SCHEMA_VERSION: u32 = 1;

/// Store-level failures.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StoreError {
    /// The database engine reported an error.
    #[error("database error: {0}")]
    Database(String),
    /// Filesystem error.
    #[error("store i/o error: {0}")]
    Io(#[from] std::io::Error),
    /// The OS entropy source failed. Never substituted.
    #[error("entropy source failed: {0}")]
    Entropy(String),
    /// A cryptographic operation failed.
    #[error("crypto failure: {0}")]
    Crypto(&'static str),
    /// Envelope bytes are structurally invalid.
    #[error("malformed envelope: {0}")]
    MalformedEnvelope(&'static str),
    /// Envelope format version is not supported by this build.
    #[error("unsupported envelope version {0}")]
    UnsupportedEnvelopeVersion(u8),
    /// The envelope was sealed under a different key id.
    #[error("envelope key id mismatch (expected {expected}, found {found})")]
    KeyIdMismatch {
        /// Key id of the currently derived key.
        expected: u32,
        /// Key id found in the envelope.
        found: u32,
    },
    /// Authentication tag did not verify (wrong key, tampering or row substitution).
    #[error("envelope authentication failed")]
    AuthenticationFailed,
    /// The supplied master key does not open this database.
    #[error("wrong master key for this store")]
    WrongKey,
    /// Another process owns this database.
    #[error("store at {path} is owned by another process")]
    AlreadyOwned {
        /// Database path.
        path: PathBuf,
    },
    /// The database was written by an unsupported schema version.
    #[error("unsupported schema version {found} (this build supports {supported})")]
    SchemaVersion {
        /// Version found in `meta`.
        found: u32,
        /// Version this build supports.
        supported: u32,
    },
    /// A record or key exceeded the size bound.
    #[error("record too large")]
    RecordTooLarge,
    /// The requested cursor precedes the journal floor: events through the
    /// floor were trimmed (`trim_events` removes every cursor `<= floor`).
    #[error(
        "cursor expired: events through cursor {} were trimmed; reading resumes only after a cursor at or beyond it",
        .floor.0
    )]
    CursorExpired {
        /// Last trimmed cursor, the lowest cursor a read may start after; the
        /// first retained event is `floor + 1`.
        floor: EventCursor,
    },
    /// The acknowledged cursor is beyond the journal head.
    #[error("cursor {cursor:?} is beyond journal head {head:?}")]
    CursorAhead {
        /// Requested cursor.
        cursor: EventCursor,
        /// Current head.
        head: EventCursor,
    },
    /// Record (de)serialization failed.
    #[error("record serialization failed: {0}")]
    Serialization(String),
    /// The database belongs to a different account.
    #[error("store belongs to a different account")]
    AccountMismatch,
    /// Internal lock poisoned.
    #[error("internal lock poisoned")]
    Poisoned,
    /// The master-key rotation commit failed, so whether it took effect is
    /// unknown: a failed `fsync` can leave it committed (see
    /// [`ProtocolStore::write`]). Either key may be the one that opens the
    /// store, so neither may be discarded yet.
    #[error(
        "master key rotation outcome unknown ({0}): the store may now open only with the new key; keep both keys until one of them opens it"
    )]
    RotationOutcomeUnknown(String),
}

impl From<StoreError> for Error {
    fn from(e: StoreError) -> Self {
        match e {
            StoreError::WrongKey => Error::WrongStorageKey,
            other => Error::Storage(other),
        }
    }
}

macro_rules! redb_err {
    ($($t:ty),*) => {$(
        impl From<$t> for StoreError {
            fn from(e: $t) -> Self { StoreError::Database(e.to_string()) }
        }
    )*};
}
redb_err!(
    redb::DatabaseError,
    redb::TransactionError,
    redb::TableError,
    redb::StorageError,
    redb::CommitError,
    redb::SetDurabilityError
);

/// Identifier of an event consumer.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ConsumerId(String);

impl ConsumerId {
    /// Validate and wrap a consumer name.
    pub fn new(s: impl Into<String>) -> Result<Self> {
        let s = s.into();
        if s.is_empty() || s.len() > 64 || !s.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Error::invalid(
                "consumer_id",
                "1..=64 printable ASCII characters",
            ));
        }
        Ok(Self(s))
    }

    /// Borrow the name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ConsumerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ConsumerId({})", self.0)
    }
}

/// Logical tables (docs/design/README.md section 11.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Table {
    /// Our identities, Noise static material, registration state, credentials.
    Account,
    /// Durable registration attempt state.
    RegistrationAttempts,
    /// Prekeys keyed by `(kind, id)`.
    Prekeys,
    /// Peer identity material and trust decisions.
    PeerIdentities,
    /// Encrypted Signal session records.
    SignalSessions,
    /// Encrypted sender-key records.
    SenderKeys,
    /// Cached device lists.
    DeviceLists,
    /// Group metadata.
    Groups,
    /// Sender-key distribution state.
    SenderKeyDistribution,
    /// Inbound deduplication and processing state.
    Inbox,
    /// Durable send intents and attempts.
    Outbox,
    /// Client request id -> local message id.
    Idempotency,
    /// Observed catch-up cursors.
    Checkpoints,
    /// Media upload/download jobs.
    MediaJobs,
}

impl Table {
    const fn name(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::RegistrationAttempts => "registration_attempts",
            Self::Prekeys => "prekeys",
            Self::PeerIdentities => "peer_identities",
            Self::SignalSessions => "signal_sessions",
            Self::SenderKeys => "sender_keys",
            Self::DeviceLists => "device_lists",
            Self::Groups => "groups",
            Self::SenderKeyDistribution => "sender_key_distribution",
            Self::Inbox => "inbox",
            Self::Outbox => "outbox",
            Self::Idempotency => "idempotency",
            Self::Checkpoints => "checkpoints",
            Self::MediaJobs => "media_jobs",
        }
    }

    /// Tables whose lookup keys are sensitive identifiers (device addresses,
    /// contact identities, caller request ids) and are therefore blinded.
    const fn blinded_keys(self) -> bool {
        matches!(
            self,
            Self::PeerIdentities
                | Self::SignalSessions
                | Self::SenderKeys
                | Self::DeviceLists
                | Self::Groups
                | Self::SenderKeyDistribution
                | Self::Inbox
                | Self::Idempotency
                | Self::MediaJobs
        )
    }

    const fn def(self) -> TableDefinition<'static, &'static [u8], &'static [u8]> {
        TableDefinition::new(self.name())
    }

    /// Every table, for enumeration in tooling.
    pub const ALL: [Table; 14] = [
        Self::Account,
        Self::RegistrationAttempts,
        Self::Prekeys,
        Self::PeerIdentities,
        Self::SignalSessions,
        Self::SenderKeys,
        Self::DeviceLists,
        Self::Groups,
        Self::SenderKeyDistribution,
        Self::Inbox,
        Self::Outbox,
        Self::Idempotency,
        Self::Checkpoints,
        Self::MediaJobs,
    ];
}

const META: TableDefinition<&str, &[u8]> = TableDefinition::new("meta");
const EVENTS: TableDefinition<u64, &[u8]> = TableDefinition::new("events");
const CONSUMERS: TableDefinition<&str, &[u8]> = TableDefinition::new("consumers");

const META_SCHEMA: &str = "schema_version";
const META_SALT: &str = "salt";
const META_ACCOUNT: &str = "account_id";
const META_GENERATION: &str = "generation";
const META_WRAPPED_KEYS: &str = "wrapped_keys";
const META_JOURNAL_FLOOR: &str = "journal_floor";

/// Options for opening or creating a store. Cloning shares the key source, so
/// a long-lived caller can reopen the same store later.
#[derive(Debug, Clone)]
pub struct OpenOptions {
    /// Database file path.
    pub path: PathBuf,
    /// Account the database belongs to.
    pub account_id: AccountId,
    /// Master key source.
    pub key_source: Arc<dyn KeySource>,
    /// Create the database if it does not exist.
    pub create: bool,
}

#[derive(Serialize, Deserialize)]
struct EventRecord {
    event_id: EventId,
    generation: AccountGeneration,
    committed_at: Timestamp,
    kind: String,
    event: SyncEvent,
}

#[derive(Serialize, Deserialize, Default)]
struct ConsumerRecord {
    acked: EventCursor,
}

const RECORD_V1: u16 = 1;

/// Encrypted protocol store for one account.
pub struct ProtocolStore {
    clock_opened: (i64, Option<i64>),
    db: Database,
    _owner_lock: OwnerLock,
    path: PathBuf,
    account_id: AccountId,
    sealer: Sealer,
    index_key: [u8; 32],
    generation: RwLock<AccountGeneration>,
    #[cfg(all(
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    ))]
    status_index: status_index::Index,
}

impl fmt::Debug for ProtocolStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProtocolStore")
            .field("path", &self.path)
            .field("account_id", &self.account_id)
            .finish_non_exhaustive()
    }
}

impl ProtocolStore {
    /// Open (or create) the store and take single-writer ownership.
    pub fn open(opts: OpenOptions) -> Result<Self> {
        Self::open_with(opts, |path| Database::builder().create(path))
    }

    /// [`Self::open`] with the redb database built by `create` from the
    /// store path, after the owner lock and private file creation. Tests pass
    /// a storage backend that fails like a full disk.
    fn open_with(
        opts: OpenOptions,
        create: impl FnOnce(&Path) -> std::result::Result<Database, redb::DatabaseError>,
    ) -> Result<Self> {
        let master = opts.key_source.master_key()?;
        let exists = opts.path.exists();
        if !exists && !opts.create {
            return Err(StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "store does not exist",
            ))
            .into());
        }
        // An existing empty file is not a store. Without `create`, refuse it
        // before redb writes a header, rather than silently bootstrapping a
        // new store with fresh keys at a path the caller expected to hold one.
        if exists
            && !opts.create
            && std::fs::metadata(&opts.path).map_err(StoreError::Io)?.len() == 0
        {
            return Err(StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "store file is empty; initialize it with `store init` (a lab profile: `lab-signup begin --create-store`)",
            ))
            .into());
        }
        if let Some(parent) = opts.path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(StoreError::Io)?;
        }
        let owner_lock = take_owner_lock(&opts.path)?;
        // A new store file is private (0600), like every other file holding
        // account secrets; its records are encrypted, but the default umask
        // left it group/world-readable (registration safety audit,
        // 2026-10-13). Created after the owner lock, so a refused open leaves
        // no empty file behind; existing files keep their mode.
        #[cfg(unix)]
        if !exists {
            use std::os::unix::fs::OpenOptionsExt;
            match FsOpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&opts.path)
            {
                Ok(_) => {}
                // The path was absent a moment ago, so this is a dangling
                // symlink (redb would follow it and create the target with
                // the default mode) or a file another process created since.
                // Neither is a store this call created privately; refuse.
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    return Err(StoreError::Io(std::io::Error::new(
                        std::io::ErrorKind::AlreadyExists,
                        "store path appeared while opening, or is a dangling symlink; not creating through it",
                    ))
                    .into());
                }
                Err(e) => return Err(StoreError::Io(e).into()),
            }
        }
        let db = create(&opts.path).map_err(StoreError::from)?;

        // Bootstrap or validate meta, then unwrap (or create) the data keys.
        let (data_keys, generation) = {
            let tx = db.begin_write().map_err(StoreError::from)?;
            let result = {
                let mut meta = tx.open_table(META).map_err(StoreError::from)?;
                let schema = meta
                    .get(META_SCHEMA)
                    .map_err(StoreError::from)?
                    .map(|g| bytes_to_u32(g.value()));
                match schema {
                    // A database without our schema is only bootstrapped when
                    // the caller asked to create one; the write transaction
                    // is dropped uncommitted.
                    None if !opts.create => {
                        return Err(StoreError::Io(std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            "database has no store schema; initialize it with `store init`",
                        ))
                        .into());
                    }
                    None => {
                        let mut salt = [0u8; 32];
                        getrandom::fill(&mut salt)
                            .map_err(|e| StoreError::Entropy(e.to_string()))?;
                        let keys = DataKeys::generate()?;
                        let wrapped = wrap_keys(&master, &salt, &keys)?;
                        meta.insert(META_SCHEMA, SCHEMA_VERSION.to_be_bytes().as_slice())
                            .map_err(StoreError::from)?;
                        meta.insert(META_SALT, salt.as_slice())
                            .map_err(StoreError::from)?;
                        meta.insert(META_WRAPPED_KEYS, wrapped.as_slice())
                            .map_err(StoreError::from)?;
                        meta.insert(META_ACCOUNT, opts.account_id.as_str().as_bytes())
                            .map_err(StoreError::from)?;
                        meta.insert(META_GENERATION, 1u32.to_be_bytes().as_slice())
                            .map_err(StoreError::from)?;
                        meta.insert(META_JOURNAL_FLOOR, 0u64.to_be_bytes().as_slice())
                            .map_err(StoreError::from)?;
                        (keys, AccountGeneration(1))
                    }
                    Some(v) if v == SCHEMA_VERSION => {
                        let salt = read_salt(&meta)?;
                        let acct = meta
                            .get(META_ACCOUNT)
                            .map_err(StoreError::from)?
                            .map(|g| g.value().to_vec())
                            .unwrap_or_default();
                        if acct != opts.account_id.as_str().as_bytes() {
                            return Err(StoreError::AccountMismatch.into());
                        }
                        let generation = stored_generation(&meta)?;
                        let wrapped = meta
                            .get(META_WRAPPED_KEYS)
                            .map_err(StoreError::from)?
                            .map(|g| g.value().to_vec())
                            .ok_or(StoreError::MalformedEnvelope("meta.wrapped_keys missing"))?;
                        (unwrap_keys(&master, &salt, &wrapped)?, generation)
                    }
                    Some(found) => {
                        return Err(StoreError::SchemaVersion {
                            found,
                            supported: SCHEMA_VERSION,
                        }
                        .into());
                    }
                }
            };
            // Ensure all tables exist so read transactions never fail on a
            // missing table.
            for t in Table::ALL {
                tx.open_table(t.def()).map_err(StoreError::from)?;
            }
            tx.open_table(EVENTS).map_err(StoreError::from)?;
            tx.open_table(CONSUMERS).map_err(StoreError::from)?;
            tx.commit().map_err(StoreError::from)?;
            result
        };

        let sealer = Sealer::new(&data_keys.data_key, data_keys.key_id());
        let index_key = data_keys.index_key;

        let store = Self {
            db,
            _owner_lock: owner_lock,
            clock_opened: crate::transport::clock::opening_sample(),
            path: opts.path,
            account_id: opts.account_id,
            sealer,
            index_key,
            generation: RwLock::new(generation),
            #[cfg(all(
                feature = "experimental-signal-crypto",
                feature = "experimental-noise",
                feature = "experimental-transport"
            ))]
            status_index: Default::default(),
        };
        store.backfill_quote_markers()?;
        Ok(store)
    }

    // Migration progress belongs to storage metadata. Putting it in
    // Checkpoints changes protocol-visible rows merely by reopening a store.
    fn quote_progress(
        &self,
        meta: &impl ReadableTable<&'static str, &'static [u8]>,
        key: &str,
    ) -> Result<EventCursor> {
        let Some(raw) = meta.get(key).map_err(StoreError::from)? else {
            return Ok(EventCursor::START);
        };
        let bytes = self
            .sealer
            .open(&quote_progress_aad(self.generation(), key), raw.value())?;
        from_json(&bytes)
    }

    // The owner lock is held and the handle has not escaped yet. Read only
    // retained events beyond the last completed page. No consumer is created.
    fn backfill_quote_markers(&self) -> Result<()> {
        let key = format!("quote-backfill-v1:{}", self.generation().0);
        let (mut after, head) = self.read(|tx| {
            let meta = tx.tx.open_table(META).map_err(StoreError::from)?;
            let floor = journal_floor_in(&meta)?;
            let cursor = self.quote_progress(&meta, &key)?;
            Ok((cursor.max(floor), tx.journal_head()?))
        })?;
        if after > head {
            return Err(StoreError::CursorAhead {
                cursor: after,
                head,
            }
            .into());
        }
        let reader = ConsumerId::new("quote-backfill")?;
        while after < head {
            after = self.write(|tx| {
                let page = tx.read_events(&reader, after, 64)?;
                if page.ack_cursor <= after {
                    return Err(StoreError::MalformedEnvelope("missing quote journal page").into());
                }
                for item in page.events {
                    if item.account_generation != tx.generation() {
                        continue;
                    }
                    if let Some(parent) = invalidated_parent(&item.event) {
                        let marker = stale_quote_key(tx.generation(), parent)?;
                        if tx.get(Table::Checkpoints, marker.as_bytes(), 1)?.is_none() {
                            tx.put_json(Table::Checkpoints, marker.as_bytes(), 1, &true)?;
                        }
                    }
                }
                let sealed = self.sealer.seal(
                    &quote_progress_aad(tx.generation(), &key),
                    &to_json(&page.ack_cursor)?,
                )?;
                tx.tx
                    .open_table(META)
                    .map_err(StoreError::from)?
                    .insert(key.as_str(), sealed.as_slice())
                    .map_err(StoreError::from)?;
                Ok(page.ack_cursor)
            })?;
        }
        Ok(())
    }

    /// Rotate the master key: re-wrap the data keys under a KEK derived from
    /// `new_source` and a fresh salt, in one durable transaction. Records are
    /// untouched (the data key does not change), so the operation is O(1) and
    /// trivially restartable; after commit the old master key no longer opens
    /// the store. A failed commit returns
    /// [`StoreError::RotationOutcomeUnknown`]: either key may open the store.
    /// Re-encrypting records under a new *data* key is a separate,
    /// not yet implemented migration.
    pub fn rotate_master_key(&self, new_source: &dyn KeySource) -> Result<()> {
        let new_master = new_source.master_key()?;
        let mut salt = [0u8; 32];
        getrandom::fill(&mut salt).map_err(|e| StoreError::Entropy(e.to_string()))?;
        let keys = DataKeys {
            data_key: self.sealer.data_key(),
            index_key: self.index_key,
        };
        let wrapped = wrap_keys(&new_master, &salt, &keys)?;
        let mut tx = self.db.begin_write().map_err(StoreError::from)?;
        tx.set_durability(Durability::Immediate)
            .map_err(StoreError::from)?;
        {
            let mut meta = tx.open_table(META).map_err(StoreError::from)?;
            meta.insert(META_SALT, salt.as_slice())
                .map_err(StoreError::from)?;
            meta.insert(META_WRAPPED_KEYS, wrapped.as_slice())
                .map_err(StoreError::from)?;
        }
        // Everything above fails before the commit, leaving the old key in
        // force; a failed commit may still have landed.
        tx.commit()
            .map_err(|e| StoreError::RotationOutcomeUnknown(e.to_string()))?;
        Ok(())
    }

    /// Database path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Account this store belongs to.
    pub fn account_id(&self) -> &AccountId {
        &self.account_id
    }

    /// Current account generation.
    pub fn generation(&self) -> AccountGeneration {
        *self.generation.read().unwrap_or_else(|p| p.into_inner())
    }

    /// Seal an opaque media reference for this account generation and binding.
    /// The caller must persist the returned envelope for stable idempotency.
    pub fn seal_media_reference(&self, binding: &[u8], payload: &[u8]) -> Result<Vec<u8>> {
        if payload.len() > 65536 || binding.len() > 4096 {
            return Err(StoreError::RecordTooLarge.into());
        }
        let aad = RecordAad {
            generation: self.generation().0,
            table: "media-reference",
            key: binding,
            record_version: 1,
        };
        Ok(self.sealer.seal(&aad, payload)?)
    }

    /// Open an account/generation/binding-scoped media reference, never a raw
    /// Message protobuf supplied in place of a sealed envelope.
    pub fn open_media_reference(
        &self,
        binding: &[u8],
        sealed: &[u8],
    ) -> Result<zeroize::Zeroizing<Vec<u8>>> {
        if sealed.len() > 66000 || binding.len() > 4096 {
            return Err(StoreError::RecordTooLarge.into());
        }
        let aad = RecordAad {
            generation: self.generation().0,
            table: "media-reference",
            key: binding,
            record_version: 1,
        };
        Ok(zeroize::Zeroizing::new(self.sealer.open(&aad, sealed)?))
    }

    /// Run a blocking store operation on a blocking thread.
    pub async fn run_blocking<T, F>(self: &Arc<Self>, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&ProtocolStore) -> Result<T> + Send + 'static,
    {
        let store = Arc::clone(self);
        tokio::task::spawn_blocking(move || f(&store))
            .await
            .map_err(|_| Error::Cancelled)?
    }

    /// Run a read transaction.
    pub fn read<T>(&self, f: impl FnOnce(&ReadTx<'_>) -> Result<T>) -> Result<T> {
        f(&self.read_snapshot()?)
    }

    /// Open one consistent read snapshot for multi-pass inspection. Drop the
    /// snapshot when finished so redb can reclaim pages retained by later writes.
    pub fn read_snapshot(&self) -> Result<ReadTx<'_>> {
        let tx = self.db.begin_read().map_err(StoreError::from)?;
        let generation = stored_generation(&tx.open_table(META).map_err(StoreError::from)?)?;
        Ok(ReadTx {
            store: self,
            tx,
            generation,
        })
    }

    /// Run a write transaction with durable commit. If `f` fails, nothing is
    /// committed. If the commit itself fails (a full disk, a failed `fsync`),
    /// the outcome is unknown: the transaction may be visible after a reopen,
    /// so callers treat the error as "maybe committed", never as "not
    /// committed". redb then refuses every later write on this handle
    /// (`PreviousIo`) until the store is reopened. Both observed in
    /// `a_full_disk_commits_nothing_and_a_reopen_recovers_committed_state`
    /// and `a_failed_fsync_leaves_the_commit_unknown`.
    pub fn write<T>(&self, f: impl FnOnce(&mut WriteTx<'_>) -> Result<T>) -> Result<T> {
        let mut tx = self.db.begin_write().map_err(StoreError::from)?;
        tx.set_durability(Durability::Immediate)
            .map_err(StoreError::from)?;
        let generation = self.generation();
        let mut wtx = WriteTx {
            store: self,
            tx: &tx,
            generation,
            new_generation: None,
            #[cfg(all(
                feature = "experimental-signal-crypto",
                feature = "experimental-noise",
                feature = "experimental-transport"
            ))]
            send_dirty: false,
        };
        let out = f(&mut wtx)?;
        let new_generation = wtx.new_generation;
        tx.commit().map_err(StoreError::from)?;
        if let Some(g) = new_generation {
            *self.generation.write().unwrap_or_else(|p| p.into_inner()) = g;
        }
        Ok(out)
    }

    fn blind(&self, table: Table, key: &[u8]) -> Vec<u8> {
        if !table.blinded_keys() {
            return key.to_vec();
        }
        self.blinded_index(table, key)
    }

    fn blinded_index(&self, table: Table, key: &[u8]) -> Vec<u8> {
        let mut h = Sha256::new();
        h.update(b"whatsapp-api/index/v1");
        h.update(self.index_key);
        h.update((table.name().len() as u16).to_be_bytes());
        h.update(table.name().as_bytes());
        h.update((key.len() as u32).to_be_bytes());
        h.update(key);
        h.finalize().to_vec()
    }

    // --- journal conveniences used by SyncEngine -----------------------------

    /// Last contiguous acknowledged cursor of a consumer (`START` if unknown).
    pub fn consumer_cursor(&self, consumer: &ConsumerId) -> Result<EventCursor> {
        self.read(|tx| tx.consumer_cursor(consumer))
    }

    /// Read a bounded batch after `after`.
    pub fn read_events(
        &self,
        consumer: &ConsumerId,
        after: EventCursor,
        limit: u32,
    ) -> Result<EventBatch> {
        self.read(|tx| tx.read_events(consumer, after, limit))
    }

    /// Acknowledge contiguous progress.
    pub fn ack_events(&self, consumer: &ConsumerId, cursor: EventCursor) -> Result<()> {
        self.write(|tx| tx.ack_events(consumer, cursor))
    }

    /// Append one event in its own transaction.
    pub fn append_event(&self, event: SyncEvent) -> Result<EventEnvelope> {
        self.write(|tx| tx.append_event(event))
    }

    /// Current journal head (0 when empty).
    pub fn journal_head(&self) -> Result<EventCursor> {
        self.read(|tx| tx.journal_head())
    }
}

const WRAPPED_KEYS_AAD: RecordAad<'static> = RecordAad {
    generation: 0,
    table: "meta",
    key: META_WRAPPED_KEYS.as_bytes(),
    record_version: RECORD_V1,
};

fn wrap_keys(master: &MasterKey, salt: &[u8; 32], keys: &DataKeys) -> Result<Vec<u8>> {
    let kek = Kek::derive(master, salt);
    // The KEK wraps only this one record; its key id is fixed.
    let sealer = Sealer::new(&kek.0, 0);
    Ok(sealer.seal(&WRAPPED_KEYS_AAD, &*keys.to_bytes())?)
}

fn unwrap_keys(master: &MasterKey, salt: &[u8; 32], wrapped: &[u8]) -> Result<DataKeys> {
    let kek = Kek::derive(master, salt);
    let sealer = Sealer::new(&kek.0, 0);
    match sealer.open(&WRAPPED_KEYS_AAD, wrapped) {
        Ok(pt) => {
            let pt = zeroize::Zeroizing::new(pt);
            DataKeys::from_bytes(&pt)
                .ok_or_else(|| StoreError::MalformedEnvelope("wrapped keys length").into())
        }
        Err(StoreError::AuthenticationFailed) | Err(StoreError::KeyIdMismatch { .. }) => {
            Err(StoreError::WrongKey.into())
        }
        Err(e) => Err(e.into()),
    }
}

fn stored_generation<T: ReadableTable<&'static str, &'static [u8]>>(
    meta: &T,
) -> Result<AccountGeneration> {
    Ok(meta
        .get(META_GENERATION)
        .map_err(StoreError::from)?
        .map(|g| AccountGeneration(bytes_to_u32(g.value())))
        .unwrap_or(AccountGeneration(1)))
}

fn read_salt<T: ReadableTable<&'static str, &'static [u8]>>(meta: &T) -> Result<[u8; 32]> {
    let salt_v = meta
        .get(META_SALT)
        .map_err(StoreError::from)?
        .map(|g| g.value().to_vec())
        .ok_or(StoreError::MalformedEnvelope("meta.salt missing"))?;
    let mut salt = [0u8; 32];
    if salt_v.len() != 32 {
        return Err(StoreError::MalformedEnvelope("meta.salt length").into());
    }
    salt.copy_from_slice(&salt_v);
    Ok(salt)
}

// Database is dropped before this field. Explicit unlock ends ownership even
// while another process temporarily retains a fork-inherited descriptor.
// Closing one descriptor alone does not end a shared open-file-description lock.
struct OwnerLock(File);
impl Drop for OwnerLock {
    fn drop(&mut self) {
        // Drop cannot report errors; close remains the fallback on unlock failure.
        let _ = self.0.unlock();
    }
}

fn take_owner_lock(db_path: &Path) -> Result<OwnerLock> {
    let mut lock_path = db_path.as_os_str().to_owned();
    lock_path.push(".lock");
    let file = FsOpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lock_path)
        .map_err(StoreError::Io)?;
    match file.try_lock() {
        Ok(()) => Ok(OwnerLock(file)),
        Err(TryLockError::WouldBlock) => Err(StoreError::AlreadyOwned {
            path: db_path.to_path_buf(),
        }
        .into()),
        Err(TryLockError::Error(e)) => Err(StoreError::Io(e).into()),
    }
}

fn bytes_to_u32(b: &[u8]) -> u32 {
    let mut a = [0u8; 4];
    let n = b.len().min(4);
    a[4 - n..].copy_from_slice(&b[..n]);
    u32::from_be_bytes(a)
}

fn bytes_to_u64(b: &[u8]) -> u64 {
    let mut a = [0u8; 8];
    let n = b.len().min(8);
    a[8 - n..].copy_from_slice(&b[..n]);
    u64::from_be_bytes(a)
}

fn quote_progress_aad(generation: AccountGeneration, key: &str) -> RecordAad<'_> {
    RecordAad {
        generation: generation.0,
        table: "meta",
        key: key.as_bytes(),
        record_version: RECORD_V1,
    }
}

fn invalidated_parent(event: &SyncEvent) -> Option<&crate::model::message::MessageKey> {
    use crate::model::message::MessageChange;
    match event {
        SyncEvent::MessageDeleted(key) => Some(key),
        SyncEvent::MessageUpdated(update)
            if matches!(
                &update.change,
                MessageChange::Revoked { .. } | MessageChange::Edited(_)
            ) =>
        {
            Some(&update.key)
        }
        _ => None,
    }
}

// A journal update can invalidate the saved body without replacing its
// authenticated checkpoint. Keep a content-free marker across journal trims.
// Direct identifiers use the chat and direction. Incoming group IDs also
// require the participant, as in group_inbox::select.
pub(crate) fn stale_quote_key(
    generation: AccountGeneration,
    key: &crate::model::message::MessageKey,
) -> Result<String> {
    use crate::model::{jid::Server, message::Direction};
    let chat = key.chat.jid().to_non_ad();
    let author = if chat.server == Server::Group && key.direction == Direction::Incoming {
        key.sender
            .as_ref()
            .map(|sender| sender.to_jid().to_non_ad().to_string())
    } else {
        None
    };
    let data = to_json(&(
        generation.0,
        chat.to_string(),
        key.direction == Direction::Incoming,
        author,
        key.id.as_str(),
    ))?;
    Ok(format!("stale-quote:{}", hex::encode(Sha256::digest(data))))
}

fn to_json<T: Serialize>(v: &T) -> Result<Vec<u8>> {
    serde_json::to_vec(v).map_err(|e| StoreError::Serialization(e.to_string()).into())
}

fn from_json<T: for<'de> Deserialize<'de>>(b: &[u8]) -> Result<T> {
    serde_json::from_slice(b).map_err(|e| StoreError::Serialization(e.to_string()).into())
}

/// A read transaction.
pub struct ReadTx<'a> {
    store: &'a ProtocolStore,
    tx: redb::ReadTransaction,
    generation: AccountGeneration,
}

impl fmt::Debug for ReadTx<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReadTx")
            .field("generation", &self.generation)
            .finish_non_exhaustive()
    }
}

/// A write transaction.
pub struct WriteTx<'a> {
    store: &'a ProtocolStore,
    tx: &'a redb::WriteTransaction,
    generation: AccountGeneration,
    new_generation: Option<AccountGeneration>,
    #[cfg(all(
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    ))]
    send_dirty: bool,
}

impl fmt::Debug for WriteTx<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WriteTx")
            .field("generation", &self.generation)
            .finish_non_exhaustive()
    }
}

fn open_record(
    store: &ProtocolStore,
    generation: AccountGeneration,
    table: Table,
    blinded: &[u8],
    record_version: u16,
    value: &[u8],
) -> Result<Vec<u8>> {
    let aad = RecordAad {
        generation: generation.0,
        table: table.name(),
        key: blinded,
        record_version,
    };
    Ok(store.sealer.open(&aad, value)?)
}

#[cfg(all(
    feature = "experimental-signal-crypto",
    feature = "experimental-noise",
    feature = "experimental-transport"
))]
fn fold_checkpoint_prefix<T>(
    store: &ProtocolStore,
    generation: AccountGeneration,
    table: &impl ReadableTable<&'static [u8], &'static [u8]>,
    prefix: &[u8],
    mut state: T,
    mut fold: impl FnMut(T, &[u8], &[u8]) -> Result<T>,
) -> Result<T> {
    for entry in table.range::<&[u8]>(prefix..).map_err(StoreError::from)? {
        let (key, sealed) = entry.map_err(StoreError::from)?;
        let key = key.value();
        if !key.starts_with(prefix) {
            break;
        }
        let row = zeroize::Zeroizing::new(open_record(
            store,
            generation,
            Table::Checkpoints,
            key,
            RECORD_V1,
            sealed.value(),
        )?);
        state = fold(state, key, &row)?;
    }
    Ok(state)
}

fn read_events_in<T: ReadableTable<u64, &'static [u8]>>(
    store: &ProtocolStore,
    events: &T,
    floor: EventCursor,
    after: EventCursor,
    limit: u32,
) -> Result<EventBatch> {
    if after < floor {
        return Err(StoreError::CursorExpired { floor }.into());
    }
    let start = after.0.saturating_add(1);
    let mut out = Vec::new();
    let mut has_more = false;
    let range = events.range(start..).map_err(StoreError::from)?;
    for item in range {
        let (k, v) = item.map_err(StoreError::from)?;
        if out.len() as u32 >= limit {
            has_more = true;
            break;
        }
        let cursor = EventCursor(k.value());
        let aad_key = cursor.0.to_be_bytes();
        let aad = RecordAad {
            generation: 0,
            table: "events",
            key: &aad_key,
            record_version: RECORD_V1,
        };
        let pt = store.sealer.open(&aad, v.value())?;
        let rec: EventRecord = from_json(&pt)?;
        out.push(EventEnvelope {
            account_id: store.account_id.clone(),
            account_generation: rec.generation,
            event_id: rec.event_id,
            cursor,
            committed_at: rec.committed_at,
            event: rec.event,
        });
    }
    let ack_cursor = out.last().map(|e| e.cursor).unwrap_or(after);
    Ok(EventBatch {
        events: out,
        ack_cursor,
        has_more,
    })
}

fn consumer_cursor_in<T: ReadableTable<&'static str, &'static [u8]>>(
    store: &ProtocolStore,
    consumers: &T,
    consumer: &ConsumerId,
) -> Result<EventCursor> {
    let Some(v) = consumers.get(consumer.as_str()).map_err(StoreError::from)? else {
        return Ok(EventCursor::START);
    };
    let aad = RecordAad {
        generation: 0,
        table: "consumers",
        key: consumer.as_str().as_bytes(),
        record_version: RECORD_V1,
    };
    let pt = store.sealer.open(&aad, v.value())?;
    let rec: ConsumerRecord = from_json(&pt)?;
    Ok(rec.acked)
}

fn journal_floor_in<T: ReadableTable<&'static str, &'static [u8]>>(
    meta: &T,
) -> Result<EventCursor> {
    Ok(meta
        .get(META_JOURNAL_FLOOR)
        .map_err(StoreError::from)?
        .map(|g| EventCursor(bytes_to_u64(g.value())))
        .unwrap_or(EventCursor::START))
}

fn journal_head_in<T: ReadableTable<u64, &'static [u8]>>(events: &T) -> Result<EventCursor> {
    Ok(events
        .last()
        .map_err(StoreError::from)?
        .map(|(k, _)| EventCursor(k.value()))
        .unwrap_or(EventCursor::START))
}

impl ReadTx<'_> {
    pub(crate) fn clock_opened(&self) -> (i64, Option<i64>) {
        self.store.clock_opened
    }
    /// Check for maintenance work without decrypting or enumerating the full range.
    #[cfg(all(
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    ))]
    pub(crate) fn has_checkpoint_prefix(&self, prefix: &[u8]) -> Result<bool> {
        let table = self
            .tx
            .open_table(Table::Checkpoints.def())
            .map_err(StoreError::from)?;
        let first = table
            .range::<&[u8]>(prefix..)
            .map_err(StoreError::from)?
            .next()
            .transpose()
            .map_err(StoreError::from)?;
        Ok(first.is_some_and(|(key, _)| key.value().starts_with(prefix)))
    }

    /// Fold authenticated v1 checkpoint values in key order, within this transaction.
    #[cfg(all(
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    ))]
    pub(crate) fn fold_checkpoints<T>(
        &self,
        prefix: &[u8],
        initial: T,
        fold: impl FnMut(T, &[u8], &[u8]) -> Result<T>,
    ) -> Result<T> {
        let table = self
            .tx
            .open_table(Table::Checkpoints.def())
            .map_err(StoreError::from)?;
        fold_checkpoint_prefix(self.store, self.generation, &table, prefix, initial, fold)
    }

    /// Account generation the transaction reads under.
    pub fn generation(&self) -> AccountGeneration {
        self.generation
    }

    /// Get and decrypt a record.
    pub fn get(&self, table: Table, key: &[u8], record_version: u16) -> Result<Option<Vec<u8>>> {
        let t = self.tx.open_table(table.def()).map_err(StoreError::from)?;
        let blinded = self.store.blind(table, key);
        let Some(v) = t.get(blinded.as_slice()).map_err(StoreError::from)? else {
            return Ok(None);
        };
        open_record(
            self.store,
            self.generation,
            table,
            &blinded,
            record_version,
            v.value(),
        )
        .map(Some)
    }

    /// Get and deserialize a JSON record.
    pub fn get_json<T: for<'de> Deserialize<'de>>(
        &self,
        table: Table,
        key: &[u8],
        record_version: u16,
    ) -> Result<Option<T>> {
        match self.get(table, key, record_version)? {
            Some(b) => Ok(Some(from_json(&b)?)),
            None => Ok(None),
        }
    }

    /// Decrypt every record of a non-blinded table, in key order, up to `limit`.
    pub fn scan(
        &self,
        table: Table,
        record_version: u16,
        limit: usize,
    ) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        self.scan_after(table, record_version, None, limit)
    }

    /// Read a bounded page after an exclusive physical-key cursor. Keep pages
    /// within this read transaction for a consistent snapshot. Blinded-table
    /// cursors are opaque physical keys, not logical lookup keys.
    pub fn scan_after(
        &self,
        table: Table,
        record_version: u16,
        after: Option<&[u8]>,
        limit: usize,
    ) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        use std::ops::Bound::{Excluded, Unbounded};
        let t = self.tx.open_table(table.def()).map_err(StoreError::from)?;
        let mut out = Vec::new();
        let lower = after.map_or(Unbounded, Excluded);
        for item in t
            .range::<&[u8]>((lower, Unbounded))
            .map_err(StoreError::from)?
        {
            if out.len() >= limit {
                break;
            }
            let (k, v) = item.map_err(StoreError::from)?;
            let key = k.value().to_vec();
            let pt = open_record(
                self.store,
                self.generation,
                table,
                &key,
                record_version,
                v.value(),
            )?;
            out.push((key, pt));
        }
        Ok(out)
    }

    /// Visit the unblinded checkpoint keys in one prefix without opening their values.
    #[cfg(all(
        feature = "experimental-registration-https",
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    ))]
    pub fn visit_checkpoint_keys(
        &self,
        prefix: &[u8],
        mut visit: impl FnMut(&[u8]) -> Result<()>,
    ) -> Result<()> {
        let table = self
            .tx
            .open_table(Table::Checkpoints.def())
            .map_err(StoreError::from)?;
        for entry in table.range::<&[u8]>(prefix..).map_err(StoreError::from)? {
            let (key, _) = entry.map_err(StoreError::from)?;
            if !key.value().starts_with(prefix) {
                break;
            }
            visit(key.value())?;
        }
        Ok(())
    }

    /// Number of records in a table.
    pub fn count(&self, table: Table) -> Result<u64> {
        let t = self.tx.open_table(table.def()).map_err(StoreError::from)?;
        Ok(t.len().map_err(StoreError::from)?)
    }

    /// Consumer's acknowledged cursor.
    pub fn consumer_cursor(&self, consumer: &ConsumerId) -> Result<EventCursor> {
        let c = self.tx.open_table(CONSUMERS).map_err(StoreError::from)?;
        consumer_cursor_in(self.store, &c, consumer)
    }

    /// Journal head.
    pub fn journal_head(&self) -> Result<EventCursor> {
        let e = self.tx.open_table(EVENTS).map_err(StoreError::from)?;
        let head = journal_head_in(&e)?;
        if head != EventCursor::START {
            return Ok(head);
        }
        let meta = self.tx.open_table(META).map_err(StoreError::from)?;
        journal_floor_in(&meta)
    }

    /// Bounded batch of events after `after`.
    pub fn read_events(
        &self,
        _consumer: &ConsumerId,
        after: EventCursor,
        limit: u32,
    ) -> Result<EventBatch> {
        let meta = self.tx.open_table(META).map_err(StoreError::from)?;
        let floor = journal_floor_in(&meta)?;
        let e = self.tx.open_table(EVENTS).map_err(StoreError::from)?;
        read_events_in(self.store, &e, floor, after, limit)
    }
}

impl WriteTx<'_> {
    #[cfg(any(
        test,
        all(
            feature = "experimental-signal-crypto",
            feature = "experimental-noise",
            feature = "experimental-transport"
        )
    ))]
    pub(crate) fn clock_opened(&self) -> (i64, Option<i64>) {
        self.store.clock_opened
    }
    /// Fold authenticated v1 checkpoint values in key order, within this transaction.
    #[cfg(all(
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    ))]
    pub(crate) fn fold_checkpoints<T>(
        &self,
        prefix: &[u8],
        initial: T,
        fold: impl FnMut(T, &[u8], &[u8]) -> Result<T>,
    ) -> Result<T> {
        let table = self
            .tx
            .open_table(Table::Checkpoints.def())
            .map_err(StoreError::from)?;
        fold_checkpoint_prefix(self.store, self.generation, &table, prefix, initial, fold)
    }

    /// Page keys of one checkpoint namespace before mutating its rows. Release
    /// the range handle before opening values, which may change within a batch.
    #[cfg(all(
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    ))]
    pub(crate) fn checkpoint_keys_after(
        &self,
        prefix: &[u8],
        after: Option<&[u8]>,
        limit: usize,
    ) -> Result<Vec<Vec<u8>>> {
        use std::ops::Bound::{Excluded, Included, Unbounded};
        let table = self
            .tx
            .open_table(Table::Checkpoints.def())
            .map_err(StoreError::from)?;
        let lower = after
            .filter(|key| *key >= prefix)
            .map_or(Included(prefix), Excluded);
        let mut keys = Vec::new();
        for entry in table
            .range::<&[u8]>((lower, Unbounded))
            .map_err(StoreError::from)?
            .take(limit)
        {
            let (key, _) = entry.map_err(StoreError::from)?;
            if !key.value().starts_with(prefix) {
                break;
            }
            keys.push(key.value().to_vec());
        }
        Ok(keys)
    }

    /// Read a bounded page after an exclusive physical-key cursor within this
    /// write transaction. Includes this transaction's uncommitted changes.
    /// Blinded-table cursors are physical keys, not logical lookup keys.
    pub fn scan_after(
        &self,
        table: Table,
        record_version: u16,
        after: Option<&[u8]>,
        limit: usize,
    ) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        use std::ops::Bound::{Excluded, Unbounded};
        let t = self.tx.open_table(table.def()).map_err(StoreError::from)?;
        let mut out = Vec::new();
        let lower = after.map_or(Unbounded, Excluded);
        for item in t
            .range::<&[u8]>((lower, Unbounded))
            .map_err(StoreError::from)?
        {
            if out.len() >= limit {
                break;
            }
            let (k, v) = item.map_err(StoreError::from)?;
            let key = k.value().to_vec();
            let pt = open_record(
                self.store,
                self.generation,
                table,
                &key,
                record_version,
                v.value(),
            )?;
            out.push((key, pt));
        }
        Ok(out)
    }

    /// Seal a reference using this transaction's account generation, so an
    /// atomic inbox/event projection does not need a nested store transaction.
    #[cfg(all(
        feature = "experimental-registration-https",
        feature = "experimental-signal-crypto",
        feature = "experimental-noise",
        feature = "experimental-transport"
    ))]
    pub(crate) fn seal_media_reference(&self, binding: &[u8], payload: &[u8]) -> Result<Vec<u8>> {
        if payload.len() > 65536 || binding.len() > 4096 {
            return Err(StoreError::RecordTooLarge.into());
        }
        let aad = RecordAad {
            generation: self.generation.0,
            table: "media-reference",
            key: binding,
            record_version: 1,
        };
        Ok(self.store.sealer.seal(&aad, payload)?)
    }

    /// Account generation the transaction writes under.
    pub fn generation(&self) -> AccountGeneration {
        self.generation
    }

    /// Get and decrypt a record.
    pub fn get(&self, table: Table, key: &[u8], record_version: u16) -> Result<Option<Vec<u8>>> {
        let t = self.tx.open_table(table.def()).map_err(StoreError::from)?;
        let blinded = self.store.blind(table, key);
        let Some(v) = t.get(blinded.as_slice()).map_err(StoreError::from)? else {
            return Ok(None);
        };
        open_record(
            self.store,
            self.generation,
            table,
            &blinded,
            record_version,
            v.value(),
        )
        .map(Some)
    }

    /// Get and deserialize a JSON record.
    pub fn get_json<T: for<'de> Deserialize<'de>>(
        &self,
        table: Table,
        key: &[u8],
        record_version: u16,
    ) -> Result<Option<T>> {
        match self.get(table, key, record_version)? {
            Some(b) => Ok(Some(from_json(&b)?)),
            None => Ok(None),
        }
    }

    /// Seal and store a record.
    pub fn put(
        &mut self,
        table: Table,
        key: &[u8],
        record_version: u16,
        plaintext: &[u8],
    ) -> Result<()> {
        if key.len() > 4096 {
            return Err(StoreError::RecordTooLarge.into());
        }
        #[cfg(all(
            feature = "experimental-signal-crypto",
            feature = "experimental-noise",
            feature = "experimental-transport"
        ))]
        if table == Table::Checkpoints && status_index::is_send(key) {
            self.invalidate_status_index();
        }
        let blinded = self.store.blind(table, key);
        let aad = RecordAad {
            generation: self.generation.0,
            table: table.name(),
            key: &blinded,
            record_version,
        };
        let sealed = self.store.sealer.seal(&aad, plaintext)?;
        let mut t = self.tx.open_table(table.def()).map_err(StoreError::from)?;
        t.insert(blinded.as_slice(), sealed.as_slice())
            .map_err(StoreError::from)?;
        Ok(())
    }

    /// Serialize as JSON, seal and store.
    pub fn put_json<T: Serialize>(
        &mut self,
        table: Table,
        key: &[u8],
        record_version: u16,
        value: &T,
    ) -> Result<()> {
        let b = to_json(value)?;
        self.put(table, key, record_version, &b)
    }

    /// Delete a record. Returns whether it existed.
    pub fn delete(&mut self, table: Table, key: &[u8]) -> Result<bool> {
        #[cfg(all(
            feature = "experimental-signal-crypto",
            feature = "experimental-noise",
            feature = "experimental-transport"
        ))]
        if table == Table::Checkpoints && status_index::is_send(key) {
            self.invalidate_status_index();
        }
        let blinded = self.store.blind(table, key);
        let mut t = self.tx.open_table(table.def()).map_err(StoreError::from)?;
        Ok(t.remove(blinded.as_slice())
            .map_err(StoreError::from)?
            .is_some())
    }

    /// Decrypt every record of a non-blinded table, in key order, up to `limit`.
    pub fn scan(
        &self,
        table: Table,
        record_version: u16,
        limit: usize,
    ) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        self.scan_after(table, record_version, None, limit)
    }

    /// Number of records in a table.
    pub fn count(&self, table: Table) -> Result<u64> {
        let t = self.tx.open_table(table.def()).map_err(StoreError::from)?;
        Ok(t.len().map_err(StoreError::from)?)
    }

    /// Append a domain event to the journal. Committed atomically with the
    /// rest of this transaction.
    pub fn append_event(&mut self, event: SyncEvent) -> Result<EventEnvelope> {
        // A fully trimmed journal still owns all positions through its floor.
        let head = self.journal_head()?;
        let cursor = head.next();
        if cursor == head {
            return Err(Error::invalid("journal", "cursor exhausted"));
        }
        let mut events = self.tx.open_table(EVENTS).map_err(StoreError::from)?;
        let event_id = EventId::generate()?;
        let committed_at = Timestamp::now();
        let rec = EventRecord {
            event_id,
            generation: self.generation,
            committed_at,
            kind: event.kind().to_owned(),
            event,
        };
        let pt = to_json(&rec)?;
        let aad_key = cursor.0.to_be_bytes();
        let aad = RecordAad {
            generation: 0,
            table: "events",
            key: &aad_key,
            record_version: RECORD_V1,
        };
        let sealed = self.store.sealer.seal(&aad, &pt)?;
        events
            .insert(cursor.0, sealed.as_slice())
            .map_err(StoreError::from)?;
        drop(events);
        poll::index_proposal(self, &rec.event, cursor, event_id)?;
        if let Some(key) = invalidated_parent(&rec.event) {
            self.put_json(
                Table::Checkpoints,
                stale_quote_key(self.generation, key)?.as_bytes(),
                1,
                &true,
            )?;
        }
        Ok(EventEnvelope {
            account_id: self.store.account_id.clone(),
            account_generation: self.generation,
            event_id,
            cursor,
            committed_at,
            event: rec.event,
        })
    }

    /// Consumer's acknowledged cursor.
    pub fn consumer_cursor(&self, consumer: &ConsumerId) -> Result<EventCursor> {
        let c = self.tx.open_table(CONSUMERS).map_err(StoreError::from)?;
        consumer_cursor_in(self.store, &c, consumer)
    }

    /// Journal head.
    pub fn journal_head(&self) -> Result<EventCursor> {
        let e = self.tx.open_table(EVENTS).map_err(StoreError::from)?;
        let head = journal_head_in(&e)?;
        if head != EventCursor::START {
            return Ok(head);
        }
        let meta = self.tx.open_table(META).map_err(StoreError::from)?;
        journal_floor_in(&meta)
    }

    /// Bounded batch of events after `after`.
    pub fn read_events(
        &self,
        _consumer: &ConsumerId,
        after: EventCursor,
        limit: u32,
    ) -> Result<EventBatch> {
        let meta = self.tx.open_table(META).map_err(StoreError::from)?;
        let floor = journal_floor_in(&meta)?;
        let e = self.tx.open_table(EVENTS).map_err(StoreError::from)?;
        read_events_in(self.store, &e, floor, after, limit)
    }

    /// Acknowledge contiguous progress. Cursors never move backwards; a cursor
    /// beyond the head is rejected.
    pub fn ack_events(&mut self, consumer: &ConsumerId, cursor: EventCursor) -> Result<()> {
        let head = self.journal_head()?;
        if cursor > head {
            return Err(StoreError::CursorAhead { cursor, head }.into());
        }
        let current = self.consumer_cursor(consumer)?;
        if cursor <= current {
            return Ok(());
        }
        let rec = ConsumerRecord { acked: cursor };
        let pt = to_json(&rec)?;
        let aad = RecordAad {
            generation: 0,
            table: "consumers",
            key: consumer.as_str().as_bytes(),
            record_version: RECORD_V1,
        };
        let sealed = self.store.sealer.seal(&aad, &pt)?;
        let mut c = self.tx.open_table(CONSUMERS).map_err(StoreError::from)?;
        c.insert(consumer.as_str(), sealed.as_slice())
            .map_err(StoreError::from)?;
        Ok(())
    }

    /// Delete events at or below `up_to` **only** if every registered consumer
    /// has acknowledged past them. Later reads below the new floor return
    /// `CursorExpired`. Returns the number of events removed.
    pub fn trim_events(&mut self, up_to: EventCursor) -> Result<u64> {
        let consumers = self.tx.open_table(CONSUMERS).map_err(StoreError::from)?;
        let mut min_ack: Option<EventCursor> = None;
        for item in consumers.iter().map_err(StoreError::from)? {
            let (k, _) = item.map_err(StoreError::from)?;
            let id = ConsumerId::new(k.value())?;
            let acked = consumer_cursor_in(self.store, &consumers, &id)?;
            min_ack = Some(min_ack.map_or(acked, |m| m.min(acked)));
        }
        drop(consumers);
        let limit = match min_ack {
            Some(m) => up_to.min(m),
            None => up_to,
        };
        let limit = limit.min(self.journal_head()?);
        let meta = self.tx.open_table(META).map_err(StoreError::from)?;
        let floor = journal_floor_in(&meta)?;
        drop(meta);
        if limit <= floor {
            return Ok(0);
        }
        let mut events = self.tx.open_table(EVENTS).map_err(StoreError::from)?;
        let removed = events
            .extract_if(|k, _| k <= limit.0)
            .map_err(StoreError::from)?
            .count() as u64;
        drop(events);
        let mut meta = self.tx.open_table(META).map_err(StoreError::from)?;
        meta.insert(META_JOURNAL_FLOOR, limit.0.to_be_bytes().as_slice())
            .map_err(StoreError::from)?;
        Ok(removed)
    }

    /// Advance the account generation (restore/re-registration fencing).
    /// Takes effect for records written by later transactions.
    pub fn bump_generation(&mut self) -> Result<AccountGeneration> {
        let next = self.generation.next();
        let mut meta = self.tx.open_table(META).map_err(StoreError::from)?;
        meta.insert(META_GENERATION, next.0.to_be_bytes().as_slice())
            .map_err(StoreError::from)?;
        #[cfg(all(
            feature = "experimental-signal-crypto",
            feature = "experimental-noise",
            feature = "experimental-transport"
        ))]
        self.invalidate_status_index();
        self.new_generation = Some(next);
        Ok(next)
    }
}

/// Test storage that fails like a full disk (`StorageFull` on writes and
/// growth) or a failed `fsync`, for disk-full coverage in any module.
#[cfg(test)]
pub(crate) mod full_disk {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Faults shared between a test and its store's storage backend.
    #[derive(Debug, Default)]
    pub(crate) struct Faults {
        full: AtomicBool,
        sync_fails: AtomicBool,
        /// Arms `full` (or `sync_fails` when true) as soon as a page about to
        /// be written contains these bytes, so a fault hits exactly the
        /// commit that writes a given plaintext key (checkpoint keys are not
        /// blinded).
        arm_on: std::sync::Mutex<Option<(Vec<u8>, bool)>>,
    }

    impl Faults {
        pub(crate) fn new() -> Arc<Self> {
            Arc::default()
        }
        /// Writes and file growth fail with `StorageFull`.
        pub(crate) fn set_full(&self, on: bool) {
            self.full.store(on, Ordering::SeqCst);
        }
        /// `fsync` fails; writes still reach the file.
        pub(crate) fn set_sync_fails(&self, on: bool) {
            self.sync_fails.store(on, Ordering::SeqCst);
        }
        /// Fail the commit whose pages contain `marker`: as a full disk (the
        /// write is refused) or, with `fsync_only`, by its `fsync` after the
        /// pages were written. Used by the `connection` session tests, which
        /// need the transport features.
        #[cfg_attr(
            not(all(
                feature = "experimental-signal-crypto",
                feature = "experimental-noise",
                feature = "experimental-transport"
            )),
            allow(dead_code)
        )]
        pub(crate) fn arm_on(&self, marker: &[u8], fsync_only: bool) {
            *self.arm_on.lock().unwrap() = Some((marker.to_vec(), fsync_only));
        }
        fn trip(&self, data: &[u8]) {
            let mut arm = self.arm_on.lock().unwrap();
            let hit = arm.as_ref().is_some_and(|(marker, _)| {
                !marker.is_empty() && data.windows(marker.len()).any(|w| w == marker)
            });
            if hit && let Some((_, fsync_only)) = arm.take() {
                if fsync_only {
                    self.set_sync_fails(true);
                } else {
                    self.set_full(true);
                }
            }
        }
    }

    /// File storage that refuses writes and growth with `StorageFull` while
    /// the faults say the disk is full, and fails `fsync` while they say so;
    /// reads and shrinking pass through.
    #[derive(Debug)]
    struct FullDisk {
        inner: redb::backends::FileBackend,
        faults: Arc<Faults>,
    }

    impl FullDisk {
        fn refuse(&self) -> std::io::Result<()> {
            if self.faults.full.load(Ordering::SeqCst) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::StorageFull,
                    "simulated full disk",
                ));
            }
            Ok(())
        }
    }

    macro_rules! delegate_locks {
        ($($name:ident -> $out:ty),* $(,)?) => {$(
            fn $name(
                &self,
                start: std::ops::Bound<u64>,
                end: std::ops::Bound<u64>,
            ) -> std::result::Result<$out, redb::BackendError> {
                self.inner.$name(start, end)
            }
        )*};
    }

    impl redb::StorageBackend for FullDisk {
        fn len(&self) -> std::io::Result<u64> {
            self.inner.len()
        }
        fn read(&self, offset: u64, out: &mut [u8]) -> std::io::Result<()> {
            self.inner.read(offset, out)
        }
        fn set_len(&self, len: u64) -> std::io::Result<()> {
            if len > self.inner.len()? {
                self.refuse()?;
            }
            self.inner.set_len(len)
        }
        fn sync_data(&self) -> std::io::Result<()> {
            if self.faults.sync_fails.load(Ordering::SeqCst) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::StorageFull,
                    "simulated fsync failure",
                ));
            }
            self.inner.sync_data()
        }
        fn write(&self, offset: u64, data: &[u8]) -> std::io::Result<()> {
            self.faults.trip(data);
            self.refuse()?;
            self.inner.write(offset, data)
        }
        fn close(&self) -> std::io::Result<()> {
            self.inner.close()
        }
        delegate_locks!(
            try_lock_range -> bool,
            try_lock_shared_range -> bool,
            lock_range -> (),
            lock_shared_range -> (),
            unlock_range -> (),
            query_lock_range -> bool,
        );
    }

    /// Open (or create) a store at `path` whose storage obeys `faults`.
    pub(crate) fn open(
        path: &Path,
        account: &str,
        master: [u8; 32],
        faults: &Arc<Faults>,
    ) -> Result<ProtocolStore> {
        let faults = faults.clone();
        ProtocolStore::open_with(
            OpenOptions {
                path: path.to_path_buf(),
                account_id: AccountId::new(account)?,
                key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes(master))),
                create: true,
            },
            move |path| {
                let file = FsOpenOptions::new().read(true).write(true).open(path)?;
                Database::builder().create_with_backend(FullDisk {
                    inner: redb::backends::FileBackend::new(file)?,
                    faults,
                })
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ids::ChatId;
    use crate::model::jid::Jid;
    use crate::model::message::MessageKey;
    use crate::model::{Direction, MessageId};

    pub(super) fn temp_store(key: MasterKey) -> (tempfile::TempDir, Arc<ProtocolStore>) {
        let dir = tempfile::tempdir().unwrap();
        let store = ProtocolStore::open(OpenOptions {
            path: dir.path().join("protocol.redb"),
            account_id: AccountId::new("acct-1").unwrap(),
            key_source: Arc::new(StaticKeySource::new(key)),
            create: true,
        })
        .unwrap();
        (dir, Arc::new(store))
    }

    /// Disk full (the crash-coverage item's uncovered case, observed against
    /// redb 4.3 on 2026-10-13): a commit that cannot write fails and none of
    /// it is visible; reads on the same handle still work, but redb refuses
    /// every later write on that handle (`PreviousIo`) even after space
    /// returns; a reopen while still full fails; a reopen after space returns
    /// recovers exactly the state committed before the failure.
    #[test]
    fn a_full_disk_commits_nothing_and_a_reopen_recovers_committed_state() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("protocol.redb");
        let faults = full_disk::Faults::new();
        let store = full_disk::open(&path, "acct-1", [9u8; 32], &faults).unwrap();
        disk_put(&store, b"kept", 16).unwrap();
        faults.set_full(true);
        let failed = disk_put(&store, b"lost", 256 * 1024).unwrap_err();
        assert!(
            failed.to_string().contains("simulated full disk"),
            "{failed}"
        );
        assert!(disk_get(&store, b"kept"));
        faults.set_full(false);
        let later = disk_put(&store, b"later", 16).unwrap_err();
        assert!(later.to_string().contains("Previous I/O error"), "{later}");
        drop(store);
        faults.set_full(true);
        let still_full = full_disk::open(&path, "acct-1", [9u8; 32], &faults)
            .err()
            .unwrap();
        assert!(
            still_full.to_string().contains("simulated full disk"),
            "{still_full}"
        );
        faults.set_full(false);
        let store = full_disk::open(&path, "acct-1", [9u8; 32], &faults).unwrap();
        assert!(disk_get(&store, b"kept"));
        assert!(!disk_get(&store, b"lost"));
        assert!(!disk_get(&store, b"later"));
        disk_put(&store, b"after", 16).unwrap();
        assert!(disk_get(&store, b"after"));
    }

    /// An `fsync` that fails after the pages were written (some filesystems
    /// report a full disk only there): `write` returns the error, yet the
    /// transaction is visible after a reopen. A failed write is therefore
    /// "maybe committed", never "not committed" (see [`ProtocolStore::write`]).
    #[test]
    fn a_failed_fsync_leaves_the_commit_unknown() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("protocol.redb");
        let faults = full_disk::Faults::new();
        let store = full_disk::open(&path, "acct-1", [9u8; 32], &faults).unwrap();
        faults.set_sync_fails(true);
        let failed = disk_put(&store, b"unsynced", 16).unwrap_err();
        assert!(
            failed.to_string().contains("simulated fsync failure"),
            "{failed}"
        );
        assert!(
            disk_put(&store, b"next", 16)
                .unwrap_err()
                .to_string()
                .contains("Previous I/O error")
        );
        faults.set_sync_fails(false);
        drop(store);
        let store = full_disk::open(&path, "acct-1", [9u8; 32], &faults).unwrap();
        assert!(
            disk_get(&store, b"unsynced"),
            "the failed commit is visible"
        );
        assert!(!disk_get(&store, b"next"));
    }

    /// A master-key rotation whose commit fails reports an unknown outcome,
    /// and in both failure modes exactly one of the two keys opens the store
    /// afterwards: the old one when nothing was written, the new one when
    /// only `fsync` failed.
    #[test]
    fn a_failed_rotation_commit_reports_an_unknown_outcome() {
        let old = MasterKey::from_bytes([9u8; 32]);
        let new = MasterKey::from_bytes([10u8; 32]);
        let opens_with = |path: &Path, key: &MasterKey| {
            ProtocolStore::open(OpenOptions {
                path: path.to_path_buf(),
                account_id: AccountId::new("acct-1").unwrap(),
                key_source: Arc::new(StaticKeySource::new(key.clone())),
                create: false,
            })
            .is_ok()
        };
        for (fault, new_key_in_force) in [("full", false), ("fsync", true)] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("protocol.redb");
            let faults = full_disk::Faults::new();
            let store = full_disk::open(&path, "acct-1", [9u8; 32], &faults).unwrap();
            if fault == "full" {
                faults.set_full(true);
            } else {
                faults.set_sync_fails(true);
            }
            let error = store
                .rotate_master_key(&StaticKeySource::new(new.clone()))
                .unwrap_err();
            assert!(
                matches!(error, Error::Storage(StoreError::RotationOutcomeUnknown(_))),
                "{fault}: {error}"
            );
            assert!(error.to_string().contains("keep both keys"), "{error}");
            drop(store);
            assert_eq!(opens_with(&path, &new), new_key_in_force, "{fault}");
            assert_eq!(opens_with(&path, &old), !new_key_in_force, "{fault}");
        }
    }

    fn disk_put(store: &ProtocolStore, key: &[u8], bytes: usize) -> Result<()> {
        store.write(|tx| {
            tx.put_json(
                Table::Checkpoints,
                key,
                1,
                &serde_json::json!({ "fill": "x".repeat(bytes) }),
            )
        })
    }

    fn disk_get(store: &ProtocolStore, key: &[u8]) -> bool {
        store
            .read(|tx| tx.get(Table::Checkpoints, key, 1))
            .unwrap()
            .is_some()
    }

    fn sample_event(n: u64) -> SyncEvent {
        SyncEvent::MessageDeleted(MessageKey {
            chat: ChatId::from_jid(&Jid::parse("15550000000@s.whatsapp.net").unwrap()).unwrap(),
            sender: None,
            direction: Direction::Incoming,
            id: MessageId::new(format!("MSG{n}")).unwrap(),
        })
    }

    #[test]
    fn quote_backfill_distinguishes_reactions_from_revocations() {
        use crate::model::{
            ids::DeviceAddress,
            message::{MessageChange, MessageUpdate},
        };
        let (_dir, store) = temp_store(MasterKey::from_bytes([8; 32]));
        let SyncEvent::MessageDeleted(key) = sample_event(8) else {
            unreachable!()
        };
        let by = DeviceAddress::from_jid(key.chat.jid()).unwrap();
        let marker = stale_quote_key(store.generation(), &key).unwrap();
        let update = |change| {
            SyncEvent::MessageUpdated(MessageUpdate {
                key: key.clone(),
                change,
                server_timestamp: None,
            })
        };
        store
            .append_event(update(MessageChange::Reaction {
                by: by.clone(),
                emoji: None,
            }))
            .unwrap();
        store.backfill_quote_markers().unwrap();
        assert!(!disk_get(&store, marker.as_bytes()));
        store
            .append_event(update(MessageChange::Revoked { by }))
            .unwrap();
        assert!(disk_get(&store, marker.as_bytes()));
        store
            .write(|tx| tx.delete(Table::Checkpoints, marker.as_bytes()))
            .unwrap();
        store.backfill_quote_markers().unwrap();
        assert!(disk_get(&store, marker.as_bytes()));
    }

    #[test]
    fn quote_backfill_rolls_back_only_the_failed_page_and_resumes() {
        let (_dir, store) = temp_store(MasterKey::from_bytes([6; 32]));
        let marker = |n| {
            let SyncEvent::MessageDeleted(key) = sample_event(n) else {
                unreachable!()
            };
            stale_quote_key(store.generation(), &key).unwrap()
        };
        let key = format!("quote-backfill-v1:{}", store.generation().0);
        store
            .write(|tx| {
                for n in 1..=66 {
                    tx.append_event(sample_event(n))?;
                    tx.delete(Table::Checkpoints, marker(n).as_bytes())?;
                }
                // Simulate an unreadable marker at the end of the second page.
                tx.put_json(Table::Checkpoints, marker(66).as_bytes(), 2, &true)
            })
            .unwrap();
        let progress = || {
            store
                .read(|tx| {
                    let meta = tx.tx.open_table(META).map_err(StoreError::from)?;
                    store.quote_progress(&meta, &key)
                })
                .unwrap()
        };
        assert!(store.backfill_quote_markers().is_err());
        assert_eq!(progress(), EventCursor(64));
        assert!(!disk_get(&store, marker(65).as_bytes()));
        store
            .write(|tx| tx.delete(Table::Checkpoints, marker(66).as_bytes()))
            .unwrap();
        store.backfill_quote_markers().unwrap();
        assert_eq!(progress(), EventCursor(66));
        assert!(disk_get(&store, marker(65).as_bytes()));
        assert!(disk_get(&store, marker(66).as_bytes()));
    }

    #[test]
    fn legacy_quote_markers_rebuild_from_retained_pages_without_republishing() {
        let (dir, store) = temp_store(MasterKey::from_bytes([5; 32]));
        let reopen = || {
            ProtocolStore::open(OpenOptions {
                path: dir.path().join("protocol.redb"),
                account_id: AccountId::new("acct-1").unwrap(),
                key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([5; 32]))),
                create: false,
            })
            .unwrap()
        };
        let marker = |generation, n| {
            let SyncEvent::MessageDeleted(key) = sample_event(n) else {
                unreachable!()
            };
            stale_quote_key(generation, &key).unwrap()
        };
        let old = store.generation();
        for n in [1, 2, 0] {
            store.append_event(sample_event(n)).unwrap();
        }
        store.write(|tx| tx.bump_generation()).unwrap();
        let current = store.generation();
        store
            .write(|tx| {
                for n in 3..=135 {
                    tx.append_event(sample_event(n))?;
                    tx.delete(Table::Checkpoints, marker(current, n).as_bytes())?;
                }
                tx.trim_events(EventCursor(2))?;
                Ok(())
            })
            .unwrap();
        let head = store.journal_head().unwrap();
        drop(store);
        let store = reopen();
        assert_eq!(store.journal_head().unwrap(), head);
        assert_ne!(marker(current, 0), marker(old, 0));
        for n in [0, 1, 2, 3, 66, 135] {
            let found = store
                .read(|tx| tx.get(Table::Checkpoints, marker(current, n).as_bytes(), 1))
                .unwrap();
            assert_eq!(found.is_some(), n >= 3, "event {n}");
        }
        store.write(|tx| tx.trim_events(head)).unwrap();
        drop(store);
        let store = reopen();
        assert!(
            store
                .read(|tx| tx.get(Table::Checkpoints, marker(current, 135).as_bytes(), 1))
                .unwrap()
                .is_some()
        );
    }

    /// A newly created store file is private; an existing file's mode is
    /// left as the owner set it.
    #[cfg(unix)]
    #[test]
    fn a_new_store_file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, s) = temp_store(MasterKey::from_bytes([1u8; 32]));
        drop(s);
        let path = dir.path().join("protocol.redb");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{mode:o}");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
        drop(
            ProtocolStore::open(OpenOptions {
                path: path.clone(),
                account_id: AccountId::new("acct-1").unwrap(),
                key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([1u8; 32]))),
                create: true,
            })
            .unwrap(),
        );
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640, "existing mode kept: {mode:o}");
    }

    #[cfg(unix)]
    #[test]
    fn a_dangling_symlink_is_not_created_through() {
        // Codex review on PR #4: create_new's AlreadyExists was ignored, so
        // redb followed the link and created its target with the default mode.
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("elsewhere.redb");
        let path = dir.path().join("protocol.redb");
        std::os::unix::fs::symlink(&target, &path).unwrap();
        let Err(error) = ProtocolStore::open(OpenOptions {
            path: path.clone(),
            account_id: AccountId::new("acct-1").unwrap(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([1u8; 32]))),
            create: true,
        }) else {
            panic!("a dangling symlink was opened as a store");
        };
        assert!(error.to_string().contains("dangling symlink"), "{error}");
        assert!(!target.exists(), "the link target was not created");
    }

    #[test]
    fn records_roundtrip_and_are_encrypted() {
        let (_d, s) = temp_store(MasterKey::from_bytes([1u8; 32]));
        s.write(|tx| {
            tx.put(Table::Account, b"account", 1, b"top secret")?;
            tx.put(Table::SignalSessions, b"dev-1", 1, b"session bytes")?;
            Ok(())
        })
        .unwrap();
        let v = s
            .read(|tx| tx.get(Table::Account, b"account", 1))
            .unwrap()
            .unwrap();
        assert_eq!(v, b"top secret");
        let v2 = s
            .read(|tx| tx.get(Table::SignalSessions, b"dev-1", 1))
            .unwrap()
            .unwrap();
        assert_eq!(v2, b"session bytes");
        // Raw database bytes must not contain the plaintext or the blinded
        // table's original key.
        let raw = std::fs::read(s.path()).unwrap();
        assert!(!raw.windows(10).any(|w| w == b"top secret"));
        assert!(!raw.windows(5).any(|w| w == b"dev-1"));
        assert!(
            raw.windows(7).any(|w| w == b"account"),
            "non-blinded key visible"
        );
    }

    #[test]
    fn paged_scan_uses_exclusive_physical_keys_including_blinded_tables() {
        let (_d, s) = temp_store(MasterKey::from_bytes([1u8; 32]));
        for table in [Table::Checkpoints, Table::SignalSessions] {
            s.write(|tx| {
                for i in 0..5_u8 {
                    tx.put(table, &[i], 1, &[i])?;
                }
                Ok(())
            })
            .unwrap();
            s.read(|tx| {
                let all = tx.scan(table, 1, 10)?;
                let mut paged = Vec::new();
                let mut cursor = None;
                loop {
                    let page = tx.scan_after(table, 1, cursor.as_deref(), 2)?;
                    if page.is_empty() {
                        break;
                    }
                    cursor = page.last().map(|(key, _)| key.clone());
                    paged.extend(page);
                }
                assert_eq!(paged, all);
                assert_eq!(paged.len(), 5);
                assert!(tx.scan_after(table, 1, None, 0)?.is_empty());
                assert!(tx.scan_after(table, 1, Some(&[255; 64]), 2)?.is_empty());
                Ok(())
            })
            .unwrap();
        }
    }

    #[test]
    fn write_paged_scan_sees_uncommitted_rows_without_committing_them() {
        let (_d, s) = temp_store(MasterKey::from_bytes([1u8; 32]));
        for table in [Table::Checkpoints, Table::SignalSessions] {
            let rolled_back: Result<()> = s.write(|tx| {
                for i in 0..5_u8 {
                    tx.put(table, &[i], 1, &[i])?;
                }
                let all = tx.scan(table, 1, 10)?;
                let mut paged = Vec::new();
                let mut cursor = None;
                loop {
                    let page = tx.scan_after(table, 1, cursor.as_deref(), 2)?;
                    if page.is_empty() {
                        break;
                    }
                    cursor = page.last().map(|(key, _)| key.clone());
                    paged.extend(page);
                }
                assert_eq!(paged, all);
                assert_eq!(paged.len(), 5);
                assert!(tx.scan_after(table, 1, None, 0)?.is_empty());
                assert!(tx.scan_after(table, 1, Some(&[255; 64]), 2)?.is_empty());
                Err(Error::Cancelled)
            });
            assert!(matches!(rolled_back, Err(Error::Cancelled)));
            assert_eq!(s.read(|tx| tx.count(table)).unwrap(), 0);
        }
    }

    #[test]
    fn wrong_key_is_typed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.redb");
        let acct = AccountId::new("a").unwrap();
        {
            let s = ProtocolStore::open(OpenOptions {
                path: path.clone(),
                account_id: acct.clone(),
                key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([1u8; 32]))),
                create: true,
            })
            .unwrap();
            s.write(|tx| tx.put(Table::Account, b"x", 1, b"y")).unwrap();
        }
        let err = ProtocolStore::open(OpenOptions {
            path: path.clone(),
            account_id: acct.clone(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([2u8; 32]))),
            create: false,
        })
        .err()
        .unwrap();
        assert!(matches!(err, Error::WrongStorageKey), "{err:?}");
        // Right key still works after the failed attempt (no key was regenerated).
        let s = ProtocolStore::open(OpenOptions {
            path,
            account_id: acct,
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([1u8; 32]))),
            create: false,
        })
        .unwrap();
        assert_eq!(
            s.read(|tx| tx.get(Table::Account, b"x", 1))
                .unwrap()
                .unwrap(),
            b"y"
        );
    }

    #[test]
    fn opening_without_create_never_bootstraps_an_empty_or_foreign_file() {
        let dir = tempfile::tempdir().unwrap();
        let options = |path: &Path, create| OpenOptions {
            path: path.to_owned(),
            account_id: AccountId::new("acct").unwrap(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([4; 32]))),
            create,
        };
        // A wrong path that happens to be an empty file stays untouched.
        let empty = dir.path().join("empty.redb");
        std::fs::write(&empty, b"").unwrap();
        let error = ProtocolStore::open(options(&empty, false)).err().unwrap();
        assert!(error.to_string().contains("empty"), "{error}");
        assert_eq!(std::fs::metadata(&empty).unwrap().len(), 0);
        // A database without our schema is refused and not given one.
        let foreign = dir.path().join("foreign.redb");
        drop(Database::create(&foreign).unwrap());
        let error = ProtocolStore::open(options(&foreign, false)).err().unwrap();
        assert!(error.to_string().contains("no store schema"), "{error}");
        let error = ProtocolStore::open(options(&foreign, false)).err().unwrap();
        assert!(error.to_string().contains("no store schema"), "{error}");
        // Creating explicitly still works on both.
        drop(ProtocolStore::open(options(&empty, true)).unwrap());
        drop(ProtocolStore::open(options(&foreign, true)).unwrap());
        drop(ProtocolStore::open(options(&foreign, false)).unwrap());
    }

    #[test]
    fn dropped_owner_releases_lock_with_a_shared_descriptor_still_open() {
        let (dir, store) = temp_store(MasterKey::from_bytes([1; 32]));
        let path = store.path().to_path_buf();
        let account_id = store.account_id().clone();
        // try_clone shares the same OS lock description, as fork inheritance does.
        let inherited = store._owner_lock.0.try_clone().unwrap();
        let options = || OpenOptions {
            path: path.clone(),
            account_id: account_id.clone(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([1; 32]))),
            create: false,
        };
        assert!(matches!(
            ProtocolStore::open(options()),
            Err(Error::Storage(StoreError::AlreadyOwned { .. }))
        ));
        drop(store);
        let reopened = ProtocolStore::open(options()).unwrap();
        assert!(matches!(
            ProtocolStore::open(options()),
            Err(Error::Storage(StoreError::AlreadyOwned { .. }))
        ));
        drop(reopened);
        drop(inherited);
        drop(dir);
    }

    #[test]
    fn second_owner_is_rejected() {
        let (_d, s) = temp_store(MasterKey::from_bytes([1u8; 32]));
        let err = ProtocolStore::open(OpenOptions {
            path: s.path().to_path_buf(),
            account_id: s.account_id().clone(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([1u8; 32]))),
            create: false,
        })
        .err()
        .unwrap();
        assert!(
            matches!(err, Error::Storage(StoreError::AlreadyOwned { .. })),
            "{err:?}"
        );
    }

    #[test]
    fn account_mismatch_and_missing_store() {
        let (_d, s) = temp_store(MasterKey::from_bytes([1u8; 32]));
        let path = s.path().to_path_buf();
        drop(s);
        let err = ProtocolStore::open(OpenOptions {
            path,
            account_id: AccountId::new("other").unwrap(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([1u8; 32]))),
            create: false,
        })
        .err()
        .unwrap();
        assert!(matches!(err, Error::Storage(StoreError::AccountMismatch)));
        let err = ProtocolStore::open(OpenOptions {
            path: PathBuf::from("/nonexistent/dir/x.redb"),
            account_id: AccountId::new("a").unwrap(),
            key_source: Arc::new(StaticKeySource::new(MasterKey::from_bytes([1u8; 32]))),
            create: false,
        })
        .err()
        .unwrap();
        assert!(matches!(err, Error::Storage(StoreError::Io(_))));
    }

    #[test]
    fn journal_is_ordered_replayable_and_acknowledged() {
        let (_d, s) = temp_store(MasterKey::from_bytes([3u8; 32]));
        let consumer = ConsumerId::new("bridge").unwrap();
        for i in 1..=5 {
            let env = s.append_event(sample_event(i)).unwrap();
            assert_eq!(env.cursor, EventCursor(i));
        }
        let b = s.read_events(&consumer, EventCursor::START, 2).unwrap();
        assert_eq!(b.events.len(), 2);
        assert!(b.has_more);
        assert_eq!(b.ack_cursor, EventCursor(2));
        // Replay without ack returns the same events.
        let b2 = s.read_events(&consumer, EventCursor::START, 2).unwrap();
        assert_eq!(b.events, b2.events);
        s.ack_events(&consumer, EventCursor(2)).unwrap();
        assert_eq!(s.consumer_cursor(&consumer).unwrap(), EventCursor(2));
        // Ack never regresses, never exceeds head.
        s.ack_events(&consumer, EventCursor(1)).unwrap();
        assert_eq!(s.consumer_cursor(&consumer).unwrap(), EventCursor(2));
        assert!(matches!(
            s.ack_events(&consumer, EventCursor(99)),
            Err(Error::Storage(StoreError::CursorAhead { .. }))
        ));
        let rest = s.read_events(&consumer, EventCursor(2), 10).unwrap();
        assert_eq!(rest.events.len(), 3);
        assert!(!rest.has_more);
        assert_eq!(rest.ack_cursor, EventCursor(5));
        let ids: std::collections::HashSet<_> = rest.events.iter().map(|e| e.event_id).collect();
        assert_eq!(ids.len(), 3, "event ids are unique");
    }

    #[test]
    fn trim_respects_slowest_consumer_and_expires_cursors() {
        let (_d, s) = temp_store(MasterKey::from_bytes([4u8; 32]));
        let fast = ConsumerId::new("fast").unwrap();
        let slow = ConsumerId::new("slow").unwrap();
        for i in 1..=6 {
            s.append_event(sample_event(i)).unwrap();
        }
        s.ack_events(&fast, EventCursor(6)).unwrap();
        s.ack_events(&slow, EventCursor(2)).unwrap();
        let removed = s.write(|tx| tx.trim_events(EventCursor(5))).unwrap();
        assert_eq!(removed, 2, "only events <= slowest ack are removed");
        let err = s.read_events(&slow, EventCursor::START, 10).err().unwrap();
        assert!(matches!(
            err,
            Error::Storage(StoreError::CursorExpired {
                floor: EventCursor(2)
            })
        ));
        let ok = s.read_events(&slow, EventCursor(2), 10).unwrap();
        assert_eq!(ok.events.len(), 4);
    }

    #[test]
    fn failed_transaction_commits_nothing() {
        let (_d, s) = temp_store(MasterKey::from_bytes([5u8; 32]));
        let r: Result<()> = s.write(|tx| {
            tx.put(Table::Outbox, b"m1", 1, b"intent")?;
            tx.append_event(sample_event(1))?;
            Err(Error::Cancelled)
        });
        assert!(r.is_err());
        assert_eq!(s.read(|tx| tx.get(Table::Outbox, b"m1", 1)).unwrap(), None);
        assert_eq!(s.journal_head().unwrap(), EventCursor::START);
    }

    #[test]
    fn generation_bump_fences_old_records() {
        let (_d, s) = temp_store(MasterKey::from_bytes([6u8; 32]));
        s.write(|tx| tx.put(Table::Account, b"k", 1, b"gen1"))
            .unwrap();
        let g = s.write(|tx| tx.bump_generation()).unwrap();
        assert_eq!(g, AccountGeneration(2));
        assert_eq!(s.generation(), AccountGeneration(2));
        // The old record was authenticated under generation 1 and must not
        // open under generation 2.
        let err = s.read(|tx| tx.get(Table::Account, b"k", 1)).err().unwrap();
        assert!(matches!(
            err,
            Error::Storage(StoreError::AuthenticationFailed)
        ));
    }

    #[test]
    fn master_key_rotation_rewraps_without_touching_records() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.redb");
        let acct = AccountId::new("a").unwrap();
        let old = MasterKey::from_bytes([1u8; 32]);
        let new = MasterKey::from_bytes([2u8; 32]);
        let (raw_before, head) = {
            let s = ProtocolStore::open(OpenOptions {
                path: path.clone(),
                account_id: acct.clone(),
                key_source: Arc::new(StaticKeySource::new(old.clone())),
                create: true,
            })
            .unwrap();
            s.write(|tx| tx.put(Table::SignalSessions, b"dev", 1, b"ratchet"))
                .unwrap();
            s.append_event(sample_event(1)).unwrap();
            let raw_before = s
                .read(|tx| tx.get(Table::SignalSessions, b"dev", 1))
                .unwrap();
            s.rotate_master_key(&StaticKeySource::new(new.clone()))
                .unwrap();
            // Still usable in-process after rotation.
            assert_eq!(
                s.read(|tx| tx.get(Table::SignalSessions, b"dev", 1))
                    .unwrap(),
                raw_before
            );
            (raw_before, s.journal_head().unwrap())
        };
        let err = ProtocolStore::open(OpenOptions {
            path: path.clone(),
            account_id: acct.clone(),
            key_source: Arc::new(StaticKeySource::new(old)),
            create: false,
        })
        .err()
        .unwrap();
        assert!(matches!(err, Error::WrongStorageKey));
        let s = ProtocolStore::open(OpenOptions {
            path,
            account_id: acct,
            key_source: Arc::new(StaticKeySource::new(new)),
            create: false,
        })
        .unwrap();
        assert_eq!(
            s.read(|tx| tx.get(Table::SignalSessions, b"dev", 1))
                .unwrap(),
            raw_before
        );
        assert_eq!(s.journal_head().unwrap(), head);
    }

    #[tokio::test]
    async fn run_blocking_works() {
        let (_d, s) = temp_store(MasterKey::from_bytes([7u8; 32]));
        let head = s.run_blocking(|st| st.journal_head()).await.unwrap();
        assert_eq!(head, EventCursor::START);
    }
}
