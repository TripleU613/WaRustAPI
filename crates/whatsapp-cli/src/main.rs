//! Operator tool and standalone proof harness for `whatsapp-api` (docs/design/README.md
//! section 20).
//!
//! Secrets never travel on the command line: the master key is read from an
//! environment variable and challenge answers are read from stdin.

// A command-line tool talks to its operator through stdout/stderr.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::io::Read;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use clap::{Parser, Subcommand, ValueEnum};
use whatsapp_api::model::ids::{AccountId, ChatId, ClientRequestId, EventCursor, LocalMessageId};
use whatsapp_api::model::jid::Jid;
use whatsapp_api::model::message::MessageContent;
use whatsapp_api::model::phone::PhoneNumber;
use whatsapp_api::model::send::SendRequest;
use whatsapp_api::registration::{ChallengeMethod, RegistrationStep, RequiredAction};
use whatsapp_api::store::{ConsumerId, EnvKeySource, MasterKey};
use whatsapp_api::{Error, ProtocolProfile, WhatsAppClient};
use zeroize::Zeroizing;

use std::os::unix::fs::PermissionsExt;

mod attempt_json;
mod calendar_preview;
mod cli_reference;
mod fingerprint;
mod http;
#[cfg(feature = "experimental-transport")]
mod media;
#[cfg(feature = "experimental-transport")]
mod outbox_send;
#[cfg(feature = "experimental-transport")]
mod peer_verification;
mod poll_display;
mod profiles;
#[cfg(feature = "experimental-signup")]
mod signup;
mod status_call_counts;
mod status_engagement;
mod store_report;
mod token;
#[cfg(feature = "experimental-transport")]
mod transport;
#[cfg(feature = "experimental-transport")]
mod transport_group_send;
#[cfg(feature = "experimental-transport")]
mod transport_receive;
#[cfg(feature = "experimental-transport")]
mod transport_send;

#[derive(Parser)]
#[command(
    name = "whatsapp-cli",
    version,
    about = "whatsapp-api operator tool (experimental, offline gates only)"
)]
struct Cli {
    /// Path of the account protocol database.
    #[arg(
        long,
        global = true,
        default_value = "protocol.redb",
        env = "WHATSAPP_API_STORE"
    )]
    store: PathBuf,
    /// Local account identifier.
    #[arg(
        long,
        global = true,
        default_value = "default",
        env = "WHATSAPP_API_ACCOUNT"
    )]
    account: String,
    /// Name of the environment variable holding the hex master key.
    #[arg(long, global = true, default_value = "WHATSAPP_API_MASTER_KEY")]
    key_env: String,
    /// Named account profile (`<profiles-dir>/<NAME>.json`) supplying the
    /// store, account, key variable and config defaults; explicit flags win.
    #[arg(long, global = true, env = "WHATSAPP_API_PROFILE")]
    profile: Option<String>,
    /// Directory holding account profiles.
    #[arg(
        long,
        global = true,
        default_value = "lab/profiles",
        env = "WHATSAPP_API_PROFILES_DIR"
    )]
    profiles_dir: PathBuf,
    /// Machine-readable JSON output where available.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Cmd,
    #[arg(skip)]
    loaded_profile: Option<profiles::Profile>,
}

impl Cli {
    /// Apply `--profile`: fill every global the operator left at its default.
    fn apply_profile(&mut self, matches: &clap::ArgMatches) -> Result<(), Error> {
        let Some(name) = self.profile.clone() else {
            return Ok(());
        };
        let profile = profiles::load(&self.profiles_dir, &name)?;
        let defaulted =
            |arg: &str| matches.value_source(arg) != Some(clap::parser::ValueSource::CommandLine);
        if defaulted("store") {
            self.store = profile.store.clone();
        }
        if defaulted("account") {
            self.account = profile.account.clone();
        }
        if defaulted("key_env") {
            self.key_env = profile.key_env.clone();
        }
        self.loaded_profile = Some(profile);
        Ok(())
    }

    /// The private config for a command: the explicit `--config`, else the
    /// profile's, else `fallback` when one exists for that command.
    #[cfg_attr(not(feature = "experimental-transport"), allow(dead_code))]
    fn config_path(
        &self,
        given: Option<&PathBuf>,
        fallback: Option<&str>,
    ) -> Result<PathBuf, Error> {
        if let Some(path) = given {
            return Ok(path.clone());
        }
        if let Some(path) = self.loaded_profile.as_ref().and_then(|p| p.config.clone()) {
            return Ok(path);
        }
        match fallback {
            Some(path) => Ok(PathBuf::from(path)),
            None => Err(Error::invalid(
                "config",
                "pass --config or select a --profile that names one",
            )),
        }
    }

    /// A copy of these globals bound to another named profile (for commands
    /// that drive two accounts at once).
    #[cfg_attr(not(feature = "experimental-transport"), allow(dead_code))]
    fn for_profile(&self, name: &str) -> Result<Cli, Error> {
        let profile = profiles::load(&self.profiles_dir, name)?;
        Ok(Cli {
            store: profile.store.clone(),
            account: profile.account.clone(),
            key_env: profile.key_env.clone(),
            profile: Some(name.to_owned()),
            profiles_dir: self.profiles_dir.clone(),
            json: self.json,
            cmd: Cmd::Capabilities,
            loaded_profile: Some(profile),
        })
    }
}

#[derive(Subcommand)]
enum Cmd {
    /// Preview ordinary poll or quiz rows offline from supplied counts.
    PollDisplay(poll_display::Preview),
    /// Check calendar summaries, text limits, start alarms, reminders or invitation display status from JSON on stdin, offline.
    CalendarPreview,
    /// Aggregate status engagement from daily numeric rows on stdin, offline.
    StatusEngagement,
    /// Preview status signal refresh decisions and stale engagement windows from offline JSON.
    StatusRefresh,
    /// Encode pending status cache values from offline JSON with optional call_log rows.
    StatusWindowCache,
    /// Read status cache blobs offline, rebuild misses, merge today’s activity and optionally use stored_participants, source.call_log, chat_context, post_history, include_rates, feature_selection, activity with optional stories, chat_lists, channels and contact_ranks (resolved lists or a timestamped contact cache with optional offline refresh), viewer for categorical features and forest for offline scores from arrays or proto_hex with optional compact storage, model-specific weight_config and boost_config rules. Use logistic instead of forest for fallback scoring. Supply order_keys for presentation positions and score_cache to reuse previous predictions or force a refresh.
    StatusCacheRead,
    /// Preview status ranking call counts from numeric JSON on stdin. No store or network access.
    StatusCallCounts {
        /// Build the pre-midnight cache from raw calls. Omit supplied cache entries.
        #[arg(long)]
        build_cache: bool,
    },
    /// Compute native fingerprint displays from explicit private inputs (offline; no verification).
    FingerprintDisplay {
        /// Private JSON with normalized display identifiers and raw public key inventories.
        #[arg(long)]
        config: PathBuf,
        /// Export native V3/V4 comparison protobuf version 0 (keys) or 1 (digest).
        #[arg(long, requires = "qr_output", value_parser = clap::value_parser!(u8).range(0..=1))]
        qr_version: Option<u8>,
        /// Create a new private binary QR payload file; existing files are refused.
        #[arg(long, requires = "qr_version")]
        qr_output: Option<PathBuf>,
        /// Explicit export algorithm (default native-v4); requires QR export.
        #[arg(long, value_enum, requires = "qr_version")]
        qr_scheme: Option<fingerprint::ComparisonScheme>,
    },
    /// Compare a private native V3/V4 binary payload against explicit private inputs (offline).
    FingerprintCompare {
        /// Private JSON with local/remote known inputs, same format as fingerprint-display.
        #[arg(long)]
        config: PathBuf,
        /// Private binary comparison protobuf; no image decoding or account lookup.
        #[arg(long)]
        scanned: PathBuf,
        /// Explicit native algorithm; current APK feature selection is not inferred.
        #[arg(long, value_enum, default_value = "native-v4")]
        scheme: fingerprint::ComparisonScheme,
        /// Include V3 hosted-state checks (APK options 3 instead of 1).
        #[arg(long)]
        v3_hosted: bool,
    },
    /// Send one private-JSON text, image or voice note through the comparison outbox.
    #[cfg(feature = "experimental-transport")]
    OutboxSend {
        /// Private request configuration; defaults to the profile's.
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        message: PathBuf,
        #[arg(long)]
        allow_live_request: bool,
    },
    /// List ordinary incoming attachments by opaque selector, with content
    /// redacted (`--json` for an array of id, kind and bytes).
    #[cfg(feature = "experimental-transport")]
    MediaList,
    /// Download/authenticate an ordinary image, audio file, voice note, WebP sticker or MP4 video/video note and open it locally.
    #[cfg(feature = "experimental-transport")]
    MediaOpen {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        id: String,
        #[arg(long)]
        allow_live_request: bool,
    },
    /// Authenticate an ordinary attachment and save to a new private file.
    #[cfg(feature = "experimental-transport")]
    MediaSave {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        id: String,
        /// Explicit destination; sender filename is never used as a path.
        #[arg(long)]
        output: PathBuf,
        #[arg(long)]
        allow_live_request: bool,
    },
    /// Maintain an authenticated comparison connection and process incoming messages.
    #[cfg(feature = "experimental-transport")]
    Listen {
        /// Private request configuration; defaults to the profile's.
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        allow_live_request: bool,
        /// Stop after this many seconds; zero waits for Ctrl-C.
        #[arg(long, default_value_t = 0)]
        seconds: u64,
        /// Also transmit every eligible queued outbox intent, from any
        /// namespace, during this session. Inspect `outbox-pending` first.
        #[arg(long)]
        send_outbox: bool,
        /// Enable periodic UDP status clock synchronization with this NTP hostname or IP.
        #[arg(long)]
        ntp_server: Option<String>,
    },
    /// List queued outbox intents that `listen --send-outbox` would transmit (offline).
    #[cfg(feature = "experimental-transport")]
    OutboxPending,
    /// Inspect original send-time primary versions (offline, redacted; no resend).
    #[cfg(feature = "experimental-transport")]
    OutboxVersions {
        /// Original local message id (32 hex chars) from the saved ticket.
        #[arg(long)]
        local_id: String,
    },
    /// Inspect queued sends suspended by directory replies (offline, redacted).
    #[cfg(feature = "experimental-transport")]
    OutboxSuspended,
    /// Inspect saved normal group-send preparation without replaying queries (offline, redacted).
    #[cfg(feature = "experimental-transport")]
    OutboxGroupPreparations,
    /// Show one-time prekey counts and upload batches (offline, redacted).
    #[cfg(feature = "experimental-transport")]
    Prekeys {
        /// Inspect a saved inbound digest reply offline; never applies recovery.
        #[arg(long)]
        digest_capture: Option<String>,
    },
    /// Show queued read, played and retry receipts and their outcomes (offline, redacted).
    #[cfg(feature = "experimental-transport")]
    Receipts,
    /// List received frames the transport could not decode, re-checked with the
    /// current decoder (offline, redacted: digest, error class, size).
    #[cfg(feature = "experimental-transport")]
    Undecodable {
        /// Settle unambiguous IQ replies bound to a pending action at first capture (offline).
        #[arg(long)]
        settle_replies: bool,
    },
    /// Inspect saved peer identity conflicts (offline; unauthenticated observations).
    #[cfg(feature = "experimental-transport")]
    IdentityConflicts,
    /// Inspect saved PN/LID pins, session agreement and retained-device key coverage (offline, redacted).
    #[cfg(feature = "experimental-transport")]
    PeerIdentity {
        /// Primary phone-number chat JID; never printed in the result.
        #[arg(long)]
        chat: String,
    },
    /// Record an explicit local human verification decision (offline; no scan or sync).
    #[cfg(feature = "experimental-transport")]
    PeerVerification {
        /// Private JSON with peer, expected_fingerprint, expected_action_sequence, verified.
        #[arg(long)]
        config: PathBuf,
    },
    /// Queue or inspect one peer directory key query (offline; a session transmits it).
    #[cfg(feature = "experimental-transport")]
    PeerKeys {
        /// Preview the identity-change request offline without opening a store.
        #[arg(long, conflicts_with_all = ["show", "refresh", "preview_pq_upgrade"])]
        preview_identity_change: bool,
        /// Preview the PQ session-upgrade request (pqsupport + reason=pq)
        /// offline without opening a store or sending.
        #[arg(long, conflicts_with_all = ["show", "refresh", "preview_identity_change"])]
        preview_pq_upgrade: bool,
        /// Primary phone-number chat JID, never printed in output.
        #[arg(long)]
        chat: String,
        /// Inspect the latest saved response and pin matches without queueing.
        #[arg(long, conflicts_with = "refresh")]
        show: bool,
        /// Queue one fresh query only after a verified successful prior bundle.
        #[arg(long)]
        refresh: bool,
    },
    /// Queue or inspect one primary identity-only directory read (offline; no key adoption).
    #[cfg(feature = "experimental-transport")]
    PeerIdentityQuery {
        /// Primary PN or LID chat JID, never printed in output.
        #[arg(long)]
        chat: String,
        /// Inspect saved evidence without queueing or changing pins.
        #[arg(long)]
        show: bool,
    },
    /// Queue or inspect one initial AB-property read (offline; values are not applied).
    #[cfg(feature = "experimental-transport")]
    AbpropsQuery {
        /// Inspect the saved response without queueing a read.
        #[arg(long)]
        show: bool,
    },
    /// Inspect saved clock source and resolution (offline; no timestamps or replay).
    #[cfg(feature = "experimental-transport")]
    ClockInspect,
    /// Query an NTP server over UDP and save the status clock offset.
    #[cfg(feature = "experimental-transport")]
    ClockSync {
        /// NTP hostname or IP address on UDP port 123.
        #[arg(long, default_value = "2.android.pool.ntp.org")]
        server: String,
    },
    /// Inspect or queue the native PQ prekey deletion (PQ disabled, rows kept).
    #[cfg(feature = "experimental-transport")]
    PqDelete {
        /// Inspect the saved delete lifecycle and automatic trigger without queueing.
        #[arg(long)]
        show: bool,
        /// Queue the native delete request; `listen` transmits it.
        #[arg(
            long,
            conflicts_with = "show",
            requires_all = ["confirm", "allow_live_request"]
        )]
        queue: bool,
        /// Acknowledge deleting this account's server-side PQ prekeys.
        #[arg(long, requires = "queue")]
        confirm: bool,
        /// Allow the queued deletion to be transmitted by `listen`.
        #[arg(long, requires = "queue")]
        allow_live_request: bool,
    },
    /// Queue one explicit classic privacy setting set; `listen` transmits it.
    #[cfg(feature = "experimental-transport")]
    AccountPrivacySet {
        /// Native category value: all, contacts, none, known, off, on_standard.
        #[arg(long)]
        value: String,
        /// Acknowledge that this changes the server account's read-receipt setting.
        #[arg(long, requires = "allow_live_request")]
        confirm: bool,
        /// Allow the queued setting change to be transmitted by `listen`.
        #[arg(long, requires = "confirm")]
        allow_live_request: bool,
    },
    /// Inspect the saved server read-receipt preference (offline; no policy change).
    #[cfg(feature = "experimental-transport")]
    AccountPrivacyInspect {
        /// Queue one classic privacy fetch for `listen` to transmit; repeats
        /// reuse the original action. Refuses when property 23463 selects the
        /// unimplemented MEX or shadow path.
        #[arg(long)]
        fetch: bool,
    },
    /// Inspect validated app-state versions and logical-index provenance (offline).
    #[cfg(feature = "experimental-transport")]
    AppStateInspect {
        /// Reconstruct missing index metadata from an authenticated same-version local snapshot.
        #[arg(long, requires = "collection")]
        reconstruct_snapshot: Option<PathBuf>,
        /// Existing held collection to reconstruct; no version advancement.
        #[arg(long, requires = "reconstruct_snapshot")]
        collection: Option<String>,
    },
    /// Recover known media-route waits and report ambiguity (offline; no query or retry).
    #[cfg(feature = "experimental-transport")]
    MediaRouteRecover,
    /// Classify a saved app-state result structurally (offline; no integrity verification).
    #[cfg(feature = "experimental-transport")]
    AppStateResponseInspect {
        /// Original app-state action ID with a preserved result reply.
        action_id: String,
    },
    /// Show queued one-shot actions (block list, reports, lookups) and their outcomes (offline, redacted).
    #[cfg(feature = "experimental-transport")]
    Actions {
        /// Print the request and reply stanzas of one action (numbers masked).
        #[arg(long)]
        show: Option<String>,
        /// Derive and discard a supported primary or authenticated companion session from --show (offline).
        #[arg(long, requires = "show")]
        preview_session: bool,
    },
    /// Group management over the durable action queue (offline; a session transmits).
    #[cfg(feature = "experimental-transport")]
    Group {
        #[command(subcommand)]
        cmd: GroupCmd,
    },
    /// Manage named account profiles (offline): list, add, show, new, status.
    Accounts {
        #[command(subcommand)]
        cmd: AccountsCmd,
    },
    /// Token derivation and verification.
    Token {
        #[command(subcommand)]
        cmd: token::TokenCmd,
    },
    /// Two-account lab check: send a text from one profile and confirm the
    /// other profile receives it, running both sessions at once.
    #[cfg(feature = "experimental-transport")]
    LabPair {
        /// Sending profile name.
        #[arg(long)]
        from: String,
        /// Receiving profile name.
        #[arg(long)]
        to: String,
        /// Text to send.
        #[arg(long, default_value = "pair check")]
        text: String,
        /// Session length for both accounts.
        #[arg(long, default_value_t = 45)]
        seconds: u64,
        #[arg(long)]
        allow_live_request: bool,
    },
    /// Durably queue a block of a contact (offline; `listen --send-outbox` transmits it).
    #[cfg(feature = "experimental-transport")]
    Block {
        /// Contact JID, e.g. 15551234567@s.whatsapp.net.
        #[arg(long)]
        chat: String,
    },
    /// Durably queue an unblock of a contact (offline; `listen --send-outbox` transmits it).
    #[cfg(feature = "experimental-transport")]
    Unblock {
        /// Contact JID, e.g. 15551234567@s.whatsapp.net.
        #[arg(long)]
        chat: String,
    },
    /// Show the saved block list (offline, numbers masked), optionally queuing a fetch.
    #[cfg(feature = "experimental-transport")]
    Blocklist {
        /// Also durably queue a blocklist fetch (`listen --send-outbox` transmits it).
        #[arg(long)]
        refresh: bool,
        /// Forget the saved list hash first so the fetch returns the full list.
        #[arg(long)]
        full: bool,
    },
    /// Durably queue a spam report against a contact (offline; not live-verified).
    #[cfg(feature = "experimental-transport")]
    Report {
        /// Contact JID, e.g. 15551234567@s.whatsapp.net.
        #[arg(long)]
        chat: String,
        /// Entry-point vocabulary string; defaults to "chat".
        #[arg(long)]
        flow: Option<String>,
        /// Whether this was a known chat before reporting.
        #[arg(long)]
        known_chat: Option<bool>,
    },
    /// Durably enqueue a reaction to a message; `listen --send-outbox` transmits it.
    React {
        /// Chat JID, e.g. 15551234567@s.whatsapp.net.
        #[arg(long)]
        chat: String,
        /// Wire id of the message being reacted to (as shown by `events`).
        #[arg(long)]
        id: String,
        /// Reaction text (an emoji). Omit with --remove to clear a reaction.
        #[arg(long)]
        emoji: Option<String>,
        /// Remove this account's reaction instead of setting one.
        #[arg(long)]
        remove: bool,
        /// The target message was sent by this account (default: by the contact).
        #[arg(long)]
        ours: bool,
        /// Original sender PN/LID JID; required for an incoming group target.
        #[arg(long, conflicts_with = "ours")]
        participant: Option<String>,
        /// Caller idempotency key; defaults to `react-<id>-<emoji-hex or remove>`.
        #[arg(long)]
        request_id: Option<String>,
        /// Only report which identity the reaction key would use; enqueue nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Durably enqueue "delete for everyone" of one of our own direct or group
    /// messages (stanza edit=7); `listen --send-outbox` transmits it.
    Revoke {
        /// Chat JID the message was sent to (person or group).
        #[arg(long)]
        chat: String,
        /// Wire id of our message (as shown by `status` or `events`).
        #[arg(long)]
        id: String,
        /// Caller idempotency key; defaults to `revoke-<id>`.
        #[arg(long)]
        request_id: Option<String>,
    },
    /// Durably enqueue an edit of one of our own direct or group text messages
    /// (stanza edit=1); `listen --send-outbox` transmits it.
    EditMessage {
        /// Chat JID the message was sent to (person or group).
        #[arg(long)]
        chat: String,
        /// Wire id of our message.
        #[arg(long)]
        id: String,
        /// Replacement text.
        #[arg(long)]
        text: String,
        /// Caller idempotency key; defaults to `edit-<id>-<sha256 prefix of text>`.
        #[arg(long)]
        request_id: Option<String>,
    },
    /// Durably enqueue a poll; `listen --send-outbox` transmits it.
    Poll {
        /// Chat JID.
        #[arg(long)]
        chat: String,
        /// Poll question.
        #[arg(long)]
        name: String,
        /// Options, two to twelve.
        #[arg(long = "option", required = true)]
        options: Vec<String>,
        /// Options a voter may select; 0 (default) means any number.
        #[arg(long, default_value_t = 0)]
        selectable: u32,
        /// Caller idempotency key; defaults to a content digest.
        #[arg(long)]
        request_id: Option<String>,
    },
    /// Durably enqueue a vote on a poll; `listen --send-outbox` transmits it.
    Vote {
        /// Chat JID.
        #[arg(long)]
        chat: String,
        /// Wire id of the poll message.
        #[arg(long)]
        id: String,
        /// Selected option names; none retracts the vote.
        #[arg(long = "option")]
        options: Vec<String>,
        /// The poll was created by this account (default: by the contact).
        #[arg(long)]
        ours: bool,
        /// Caller idempotency key; defaults to a content digest.
        #[arg(long)]
        request_id: Option<String>,
    },
    /// Durably enqueue a per-chat disappearing-message timer change (E2E
    /// protocolMessage); `listen --send-outbox` transmits it.
    Disappearing {
        /// Chat JID.
        #[arg(long)]
        chat: String,
        /// New timer in seconds, 0..2147483647 (0 = off; UI: 86400, 604800, 7776000).
        #[arg(long)]
        seconds: u32,
        /// Caller idempotency key; defaults to a chat/timer digest (no phone number).
        #[arg(long)]
        request_id: Option<String>,
    },
    /// Durably enqueue keeping, or un-keeping, a message despite the chat's
    /// disappearing timer; `listen --send-outbox` transmits it.
    Keep {
        /// Chat JID.
        #[arg(long)]
        chat: String,
        /// Wire id of the message to keep/un-keep.
        #[arg(long)]
        id: String,
        /// The target message was sent by this account (default: by the contact).
        #[arg(long)]
        ours: bool,
        /// Original sender PN/LID JID; required for an incoming group target.
        #[arg(long, conflicts_with = "ours")]
        participant: Option<String>,
        /// Undo a previous keep instead of setting one.
        #[arg(long)]
        undo: bool,
        /// Caller idempotency key; defaults to a content digest.
        #[arg(long)]
        request_id: Option<String>,
        /// Validate the target locally without enqueueing or transmitting it.
        #[arg(long)]
        dry_run: bool,
    },
    /// Durably enqueue an advanced chat privacy ("limit sharing") change;
    /// `listen --send-outbox` transmits it.
    ChatPrivacy {
        /// Chat JID.
        #[arg(long)]
        chat: String,
        /// Turn limit sharing on.
        #[arg(long)]
        on: bool,
        /// Turn limit sharing off.
        #[arg(long)]
        off: bool,
        /// Caller idempotency key; defaults to a chat/state digest (no phone number).
        #[arg(long)]
        request_id: Option<String>,
    },
    /// Queue the account-wide default disappearing timer for new chats
    /// (`xmlns=disappearing_mode` IQ); a live session transmits it.
    #[cfg(feature = "experimental-transport")]
    DisappearingDefault {
        /// New default timer in seconds.
        #[arg(long)]
        seconds: u32,
    },
    /// Queue a quoted text reply to a message in a direct chat or group.
    Reply {
        /// Chat JID.
        #[arg(long)]
        chat: String,
        /// Wire id of the message being replied to (as shown by `events`).
        #[arg(long)]
        id: String,
        /// Reply text.
        #[arg(long)]
        text: String,
        /// The quoted message was sent by this account (default: by the contact).
        #[arg(long)]
        ours: bool,
        /// Original sender PN/LID JID; required for an incoming group target.
        #[arg(long, conflicts_with = "ours")]
        participant: Option<String>,
        /// Caller idempotency key; defaults to a content digest.
        #[arg(long)]
        request_id: Option<String>,
    },
    /// Re-project authenticated incoming records into events with current parsers (offline).
    #[cfg(feature = "experimental-transport")]
    Reproject,
    /// Show a contact's saved device list, or queue a device sync for the next session.
    #[cfg(feature = "experimental-transport")]
    Devices {
        /// Contact JID, e.g. 15551234567@s.whatsapp.net.
        #[arg(long)]
        chat: String,
        /// Record the contact for the next `usync devices` query (offline).
        #[arg(long)]
        request: bool,
    },
    /// Inspect one saved device query offline; counts only, never reserves or resets.
    #[cfg(feature = "experimental-transport")]
    DeviceQuery {
        /// Existing query ID from the send-preparation log.
        #[arg(long)]
        id: String,
    },
    /// Manage the local address book and its WhatsApp-existence checks (offline).
    #[cfg(feature = "experimental-transport")]
    Contacts {
        #[command(subcommand)]
        action: ContactsCmd,
    },
    /// Clear a direct or group chat's locally decrypted message bodies (offline, local-only:
    /// see docs/protocol/chat-actions.md section 6 for the deferred companion sync).
    #[cfg(feature = "experimental-transport")]
    ClearChat {
        /// Chat JID, e.g. 15551234567@s.whatsapp.net.
        #[arg(long)]
        chat: String,
    },
    /// Queue explicit read receipts for authenticated incoming messages (offline;
    /// the next `listen` session sends them once).
    #[cfg(feature = "experimental-transport")]
    MarkRead {
        /// Private request configuration; defaults to the profile's.
        #[arg(long)]
        config: Option<PathBuf>,
        /// The chat: the sender's JID for a direct message (e.g.
        /// 15551234567@s.whatsapp.net), or the group JID (`…@g.us`) for a
        /// group message, whose receipt names the sender itself.
        #[arg(long)]
        chat: String,
        /// Original group sender PN/LID; required when an ID has multiple participants.
        #[arg(long)]
        participant: Option<String>,
        /// One or more incoming message ids as shown by `events`.
        #[arg(long = "id", required = true)]
        ids: Vec<String>,
    },
    /// Display one downloaded view-once picture locally for 30 seconds, consuming it.
    #[cfg(feature = "experimental-transport")]
    LabOpenViewOnce {
        /// List unopened image selectors and advertised sizes locally.
        #[arg(long, conflicts_with = "id")]
        list: bool,
        /// Opaque image selector from --list. Required when multiple images qualify.
        #[arg(long)]
        id: Option<String>,
    },
    /// Download one authenticated view-once image as private ciphertext.
    #[cfg(feature = "experimental-transport")]
    LabDownloadViewOnce {
        /// Opaque image selector from lab-open-view-once --list.
        #[arg(long)]
        id: Option<String>,
        /// Private request configuration; defaults to the profile's.
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        allow_live_request: bool,
    },
    /// Decrypt captured direct replies locally, without network I/O.
    #[cfg(feature = "experimental-transport")]
    LabInbox {
        /// Inspect saved plaintext protobuf structure without advancing sessions.
        /// Validates supported history-notice metadata and reports redacted counts;
        /// history remains unapplied.
        #[arg(long)]
        inspect: bool,
        /// Re-run preserved incoming message captures through the normal receive
        /// path, offline. The server delivers a queued stanza once, so a stanza
        /// refused by a since-fixed guard is only recoverable from its capture.
        /// Already-committed messages dedupe; nothing is sent and no receipt goes out.
        #[arg(long)]
        replay_captures: bool,
        /// Permit authenticated remote prekey identity changes offline, preserving
        /// prior pins/sessions and emitting IdentityChanged. Not human verification.
        #[arg(long, requires = "replay_captures", conflicts_with = "inspect")]
        accept_authenticated_identity_changes: bool,
    },
    /// One comparison-server connection; optional bounded primary login.
    #[cfg(feature = "experimental-transport")]
    LabTransport {
        /// Existing private registration JSON, used to bind the saved account.
        /// Private request configuration; defaults to the profile's.
        #[arg(long)]
        config: Option<PathBuf>,
        /// Authorize a single connection; there are no automatic retries.
        #[arg(long)]
        allow_live_request: bool,
        /// Send one primary login after certificate verification.
        #[arg(long)]
        login: bool,
        /// Authorize exactly one further login after a saved `failure`, to tell
        /// a temporary limit from a permanent refusal. Refuses an ambiguous
        /// saved outcome, refuses to carry a message, and preserves the earlier
        /// refusal rather than overwriting it.
        #[arg(long, requires = "login", conflicts_with = "message")]
        recheck_refusal: bool,
        /// Private JSON: request_id plus exactly one target — `to` (direct),
        /// `group` (`…@g.us` sender-key fan-out) or `status` (a status post
        /// with its own audience, font and colours). Text and image statuses accept
        /// ranking_version and list_metadata (name and emoji, property 19074).
        #[arg(long, requires = "login")]
        message: Option<PathBuf>,
        /// Preserve incoming stanzas for up to 30 seconds without sending a chat.
        #[arg(long, requires = "login", conflicts_with = "message")]
        receive: bool,
        /// Obtain and privately preserve one current media-upload route response.
        #[arg(long, requires = "login", conflicts_with_all = ["message", "receive"])]
        media_route: bool,
        /// Set the display name others see beside this number: one
        /// `<presence name=… type="available"/>` after login. Fire-and-forget;
        /// the server does not acknowledge it.
        #[arg(long, requires = "login", conflicts_with = "recheck_refusal")]
        push_name: Option<String>,
        /// Show a typing indicator in this chat (E.164 digits, a phone/LID JID
        /// or a `…@g.us` group), hold it, then send `paused`.
        #[arg(long, requires = "login", conflicts_with = "recheck_refusal")]
        typing: Option<String>,
        /// During `--receive`, subscribe to this person's availability and
        /// typing (repeatable, at most 16), as opening their chat does. Each
        /// carries their trusted-contact token when one is saved.
        #[arg(long, requires = "receive")]
        subscribe: Vec<String>,
        /// `composing` (typing), `recording` (voice note) or `paused`.
        #[arg(long, requires = "typing", default_value = "composing")]
        typing_state: String,
        /// How long to hold `composing`/`recording` before `paused`, 1–25 s.
        #[arg(long, requires = "typing", default_value_t = 5)]
        typing_seconds: u64,
    },
    /// Submit a ban appeal for the active account via ACS GraphQL.
    #[cfg(feature = "experimental-signup")]
    BanAppeal {
        /// Private request configuration; defaults to the profile's.
        #[arg(long)]
        config: Option<PathBuf>,
        /// Authorize this single invocation to contact acs.whatsapp.com.
        #[arg(long)]
        allow_live_request: bool,
        /// Persistent query doc_id for SubmitAnAppealForIP (APK-derived candidate).
        #[arg(long)]
        doc_id: Option<u64>,
        /// Optional appeal reason text included in the request.
        #[arg(long)]
        message: Option<String>,
        /// Use this appeal token instead of the one saved from the failure node.
        #[arg(long)]
        appeal_token: Option<String>,
        /// Offline: recover the appeal token from preserved failure captures and
        /// save it, without contacting anything or submitting an appeal.
        #[arg(long, conflicts_with = "allow_live_request")]
        recover_token: bool,
    },
    /// Explicit comparison-build signup experiment; may affect an existing account.
    #[cfg(feature = "experimental-signup")]
    LabSignup {
        /// Private JSON LabRegistrationConfig file; keep under ignored lab/.
        /// Defaults to the profile's config, else lab/requests.json.
        #[arg(long)]
        config: Option<PathBuf>,
        /// Authorize this single invocation to contact WhatsApp.
        #[arg(long)]
        allow_live_request: bool,
        #[command(subcommand)]
        action: signup::Action,
    },
    /// Print a freshly generated master key (hex) to stdout. Store it in a
    /// secret manager and export it through the key environment variable.
    Keygen,
    /// Inspect the protocol profile and its evidence labels.
    Profile,
    /// Print the capability matrix.
    Capabilities,
    /// Serve the local HTTP control plane.
    Serve {
        /// Address to listen on. Non-loopback addresses require an explicit
        /// opt-in because the base control-plane routes are unauthenticated.
        #[arg(long, default_value = "127.0.0.1:8787", env = "WHATSAPP_API_BIND")]
        bind: SocketAddr,
        /// Permit listening on a non-loopback address.
        #[arg(long)]
        allow_non_loopback: bool,
        /// Also serve read-only, redacted store inspections (`/v1/store`,
        /// `/v1/signup/status`, `/v1/receipts`, `/v1/prekeys`,
        /// `/v1/outbox/suspended`, `/v1/actions`,
        /// `/v1/identity-conflicts`, `/v1/outbox/group-preparations`,
        /// `/v1/outbox/{local_id}/versions`, `/v1/diagnostics/own-lid`,
        /// `/v1/inbox/undecodable`, and
        /// with one ID query parameter `/v1/groups/receipts`,
        /// `/v1/groups/key-queries`, `/v1/groups/refresh-status`) for the
        /// selected account. Loopback-only; requires a bearer token (see
        /// --token-file). The store is opened per request, so a running
        /// `listen` makes them answer 503.
        #[arg(long, requires = "token_file")]
        store_routes: bool,
        /// New file to receive the per-start bearer token (mode 0600 on unix,
        /// never overwritten, removed on Ctrl-C, SIGTERM or SIGHUP).
        #[arg(long, requires = "store_routes")]
        token_file: Option<PathBuf>,
    },
    /// Store operations.
    Store {
        #[command(subcommand)]
        cmd: StoreCmd,
    },
    /// Primary registration steps.
    Registration {
        #[command(subcommand)]
        cmd: RegCmd,
    },
    /// Attempt an authenticated connection (fails with a typed reason).
    Connect {
        /// Timeout in seconds.
        #[arg(long, default_value_t = 30)]
        timeout: u64,
    },
    /// Durably enqueue a direct text message and print its ticket.
    Send {
        /// Destination JID, e.g. 15551234567@s.whatsapp.net.
        #[arg(long)]
        to: String,
        /// Message text.
        #[arg(long)]
        text: String,
        /// Caller idempotency key.
        #[arg(long)]
        request_id: String,
    },
    /// Show the status of a queued message.
    Status {
        /// Local message id (32 hex chars) from the ticket.
        #[arg(long)]
        local_id: String,
    },
    /// Cancel a queued message before transmission (offline; never a revocation).
    Cancel {
        /// Local message id (32 hex chars) from the ticket.
        #[arg(long)]
        local_id: String,
    },
    /// Set, change or turn off two-step verification (offline; a session
    /// transmits it). The PIN is read from redirected stdin, never an argument.
    #[cfg(feature = "experimental-transport")]
    TwoFactor {
        /// Read a six-digit PIN from stdin and set it.
        #[arg(long)]
        set_pin: bool,
        /// Turn two-step verification off. Sends an empty code.
        #[arg(long, conflicts_with = "set_pin")]
        disable: bool,
        /// Recovery email address to store alongside the PIN.
        #[arg(long)]
        email: Option<String>,
    },
    /// Queue the display name as the `pushNameSetting` app-state record, so
    /// this account's other devices show it (offline; a session such as
    /// `listen` transmits it). Other people see the name through
    /// `lab-transport --push-name`, which is a separate stanza.
    #[cfg(feature = "experimental-transport")]
    PushName {
        /// The display name.
        name: String,
    },
    /// Queue the profile "About" text (offline; a session such as `listen`
    /// transmits it). An empty text clears it, sent as a single space the way
    /// the official app does.
    #[cfg(feature = "experimental-transport")]
    About {
        /// The About text; `""` clears it.
        text: String,
    },
    /// Queue setting our profile photo from a JPEG file, or a lookup of
    /// someone's photo URL (offline; a session such as `listen` sends it).
    #[cfg(feature = "experimental-transport")]
    ProfilePicture {
        #[command(subcommand)]
        cmd: ProfilePictureCmd,
    },
    /// List who has received, viewed, played or liked the statuses we posted
    /// (offline).
    #[cfg(feature = "experimental-transport")]
    StatusViewers {
        /// Only this status, by its wire id.
        #[arg(long)]
        status: Option<String>,
    },
    /// Read durable events for a consumer.
    Events {
        /// Count image poll options, matched slots and distinct attachments without reading media or acknowledging events.
        #[arg(long, value_parser = clap::value_parser!(u64).range(1..), conflicts_with_all = ["album_at","revision_at","summary","ack","consumer","limit","call_history","matched_calls","quoted_calls","recent_statuses"])]
        poll_images_at: Option<u64>,
        /// Count visible images, videos, edited captions and revoked members at an album header cursor. Requires complete journal history. No content or acknowledgement.
        #[arg(long, value_parser = clap::value_parser!(u64).range(1..), conflicts_with_all = ["revision_at","summary","ack","consumer","limit","call_history","matched_calls","quoted_calls","recent_statuses"])]
        album_at: Option<u64>,
        /// Inspect accepted text, caption or poll question edits from a retained NewMessage cursor through the journal head. No message content or acknowledgement.
        #[arg(long, value_parser = clap::value_parser!(u64).range(1..), conflicts_with_all = ["summary","ack","consumer","limit","call_history","matched_calls","quoted_calls","recent_statuses"])]
        revision_at: Option<u64>,
        /// Inspect private Android call history candidates in the next batch without acknowledging it.
        #[arg(long, conflicts_with_all = ["summary", "ack"])]
        call_history: bool,
        /// Count reports matching saved local calls. --json includes display type, participant result counts, group and missed call checks without identifiers or acknowledgement.
        #[arg(long, conflicts_with_all = ["summary","ack","call_history","quoted_calls","recent_statuses"])]
        matched_calls: bool,
        /// Inspect private call snapshots embedded in text or media replies without acknowledging events.
        #[arg(long, conflicts_with_all = ["summary", "ack", "call_history"])]
        quoted_calls: bool,
        /// Count incoming status broadcasts in the next batch within 24 hours.
        /// --json emits private messages. Does not acknowledge events.
        #[arg(long, conflicts_with_all = ["summary","ack","call_history","quoted_calls"])]
        recent_statuses: bool,
        /// Print event kinds only, without message content or identifiers.
        /// With `--json`, one object with the cursors and the kinds.
        #[arg(long)]
        summary: bool,
        /// Consumer name.
        #[arg(long, default_value = "cli")]
        consumer: String,
        /// Maximum events.
        #[arg(long, default_value_t = EVENTS_LIMIT)]
        limit: u32,
        /// Acknowledge the batch after printing it.
        #[arg(long)]
        ack: bool,
    },
}

/// Local address book actions (offline; `Check` also queues a `usync` action).
#[derive(Subcommand)]
#[cfg(feature = "experimental-transport")]
enum ContactsCmd {
    /// List saved contacts.
    List,
    /// Add a new contact.
    Add {
        /// Phone number, `+E.164` or bare digits, 6-15 digits.
        #[arg(long)]
        phone: String,
        /// Display name.
        #[arg(long)]
        name: String,
        /// Optional given name.
        #[arg(long)]
        first_name: Option<String>,
    },
    /// Edit an existing contact's name.
    Edit {
        #[arg(long)]
        phone: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        first_name: Option<String>,
    },
    /// Remove a saved contact.
    Remove {
        #[arg(long)]
        phone: String,
    },
    /// Repair a missing LID from one uniquely attributable saved contact reply (offline).
    RepairLid {
        #[arg(long)]
        id: String,
    },
    /// Inspect a saved contact-check status offline without queuing another query.
    Status {
        #[arg(long)]
        phone: String,
    },
    /// Queue a `usync` WhatsApp-existence check for a number and show any
    /// already-saved status; a session transmits the queued action.
    Check {
        #[arg(long)]
        phone: String,
    },
    /// Queue a full `usync` sync of every saved contact, registering this
    /// account's address book with the server (offline; a session transmits it).
    /// Unlike `check`, which is a one-number existence query, this uses the
    /// APK's `full`/`interactive` mode pair.
    Sync,
    /// Queue a patch-free app-state fetch (offline; a session transmits it).
    /// Defaults to all version-zero snapshots; successful data application remains incomplete.
    FetchAppState {
        /// Freeze existing validated held versions with reservation-time baseline checks.
        #[arg(long)]
        held: bool,
        /// Held-mode collection (repeatable); defaults to all, each requiring an existing checkpoint.
        #[arg(long = "collection", requires = "held", value_parser = ["regular", "regular_low", "regular_high", "critical_block", "critical_unblock_low"])]
        collections: Vec<String>,
    },
    /// Queue an app-state `contactAction` patch publishing every saved contact,
    /// so companion devices receive this address book (offline; a session
    /// transmits it). Mints this device's app-state key if it has none.
    PublishAppState,
}

#[derive(Subcommand)]
#[cfg(feature = "experimental-transport")]
enum ProfilePictureCmd {
    /// Set our profile photo from a JPEG file.
    Set {
        /// Path to the JPEG file.
        path: PathBuf,
    },
    /// Look up a user's or group's photo URL; `actions --show` reports it.
    Get {
        /// Phone-number, LID or group JID.
        jid: String,
    },
}

#[derive(Subcommand)]
#[cfg(feature = "experimental-transport")]
enum GroupCmd {
    /// Inspect saved community links offline. JSON includes group JIDs.
    Communities,

    /// Count saved group suggestions offline. JSON includes private metadata.
    Suggestions {
        /// Show Android cache order, change detection and banner state.
        #[arg(long)]
        cache: bool,
        /// Project the cache after Android database reload.
        #[arg(long, conflicts_with = "cache")]
        reloaded: bool,
        /// Count distinct groups and new suggestions after database replacement.
        #[arg(long, conflicts_with_all=["cache","reloaded"])]
        counts: bool,
        /// Inspect role-filtered existing and proposed groups without marking viewed.
        #[arg(long, conflicts_with_all=["counts","cache","reloaded","mark_viewed"])]
        management: bool,
        /// Preview a bulk decision from JSON on stdin, without sending.
        #[arg(long, conflicts_with_all=["counts","cache","reloaded","mark_viewed","management"])]
        bulk_preview: bool,
        /// Record a local management view without sending a receipt.
        #[arg(long, conflicts_with_all=["counts","cache","reloaded"])]
        mark_viewed: bool,
        /// Override saved view seconds for --counts without writing.
        #[arg(long, requires = "counts", allow_negative_numbers = true)]
        view_time_seconds: Option<i64>,
        /// Parent community group JID.
        parent: String,
    },

    /// Inspect whether our saved own LID is known (offline, redacted).
    OwnLid,

    /// Inspect saved frozen directory-key batch outcomes (offline, redacted).
    KeyQueries {
        /// Existing private message JSON request_id; never queries or resends.
        #[arg(long)]
        request_id: String,
    },
    /// Inspect per-device receipts for one saved comparison group send (offline, redacted).
    Receipts {
        /// Existing private message JSON request_id; never creates or resends a message.
        #[arg(long)]
        request_id: String,
    },

    /// Inspect saved group fan-out counts offline; does not query or queue.
    FanoutInspect {
        #[arg(long)]
        chat: String,
        /// Own primary identity in the group's PN/LID form.
        #[arg(long)]
        own: String,
        /// Explicitly reveal the private candidate participant hash.
        #[arg(long)]
        hash: bool,
    },
    /// Queue a group creation with the given subject and participants.
    Create {
        #[arg(long)]
        subject: String,
        /// Participant JIDs (phone-number or LID form).
        #[arg(long = "participant", required = true)]
        participants: Vec<String>,
    },
    /// Queue an interactive group info query.
    Info {
        #[arg(long)]
        chat: String,
    },
    /// Queue one classic batch refresh of the selected groups.
    Refresh {
        /// Concrete group JIDs; repeat --chat for each group (local maximum 256).
        #[arg(long = "chat", required = true)]
        chats: Vec<String>,
        /// Allow at most two further rounds after supported truncated results.
        #[arg(long)]
        follow_up: bool,
    },
    /// Inspect one saved batch projection outcome (offline, counts only).
    RefreshStatus {
        /// Existing batch action ID; does not queue another query.
        #[arg(long)]
        id: String,
    },
    /// Queue a subject change.
    Subject {
        #[arg(long)]
        chat: String,
        #[arg(long)]
        text: String,
    },
    /// Queue a description change (empty text deletes).
    Description {
        #[arg(long)]
        chat: String,
        #[arg(long, default_value = "")]
        text: String,
        /// The current description id when replacing one.
        #[arg(long)]
        prev: Option<String>,
    },
    /// Queue adding participants.
    Add {
        #[arg(long)]
        chat: String,
        #[arg(long = "participant", required = true)]
        participants: Vec<String>,
    },
    /// Queue removing participants.
    Remove {
        #[arg(long)]
        chat: String,
        #[arg(long = "participant", required = true)]
        participants: Vec<String>,
    },
    /// Queue promoting participants to admin.
    Promote {
        #[arg(long)]
        chat: String,
        #[arg(long = "participant", required = true)]
        participants: Vec<String>,
    },
    /// Queue demoting admins.
    Demote {
        #[arg(long)]
        chat: String,
        #[arg(long = "participant", required = true)]
        participants: Vec<String>,
    },
    /// Queue leaving a group.
    Leave {
        #[arg(long)]
        chat: String,
    },
    /// Queue fetching (or, with --revoke, resetting) the invite link.
    Invite {
        #[arg(long)]
        chat: String,
        #[arg(long)]
        revoke: bool,
    },
    /// Apply settled replies and list the stored group snapshots (numbers masked;
    /// masked ids are not valid input, the global `--json` prints full JIDs).
    List,
}

#[derive(Subcommand)]
enum AccountsCmd {
    /// List the profiles in the profiles directory.
    List,
    /// Add a profile (refuses to overwrite).
    Add {
        #[arg(long)]
        name: String,
        /// Protocol database path for this account.
        #[arg(long)]
        store: PathBuf,
        /// Local account id inside that store.
        #[arg(long)]
        account: String,
        /// Private request configuration path.
        #[arg(long)]
        config: Option<PathBuf>,
        /// Environment variable holding this account's master key.
        #[arg(long)]
        key_env: String,
    },
    /// Show one profile.
    Show {
        #[arg(long)]
        name: String,
    },
    /// Create a new account with config, master key and profile.
    New {
        /// Account name.
        #[arg(long)]
        name: String,
        /// Country calling code.
        #[arg(long)]
        country_code: u16,
        /// National phone number digits.
        #[arg(long)]
        national_number: String,
        /// Path to APK or material archive.
        #[arg(long, env = "WHATSAPP_API_TOKEN_MATERIAL")]
        material: PathBuf,
        /// Override the template User-Agent; must match the material's APK
        /// build. The default remains the 2.26.37.70 recipe.
        #[arg(long)]
        user_agent: Option<String>,
        /// Account directory (defaults to `lab/accounts/<NAME>`).
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Verification delivery method.
        #[arg(long, value_enum, default_value = "sms")]
        method: Method,
    },
    /// Show account status (registration, credentials, queues).
    Status {
        /// Account name (all accounts if omitted).
        #[arg(long)]
        name: Option<String>,
    },
}

#[derive(Subcommand)]
enum StoreCmd {
    /// Create the store (idempotent) and verify the master key opens it.
    Init,
    /// Print table counts, journal head, generation and registration status.
    Inspect,
    /// Rotate the master key: re-wrap the data keys under the key found in
    /// the given environment variable. The old key stops working immediately.
    RotateKey {
        /// Environment variable holding the new hex master key.
        #[arg(long)]
        new_key_env: String,
    },
}

#[derive(Debug, Subcommand)]
enum RegCmd {
    /// Start or resume a registration attempt.
    Begin {
        /// Country calling code.
        #[arg(long)]
        country: u16,
        /// Phone number in E.164 form (`+<cc><national>`).
        #[arg(long)]
        phone: String,
        /// Challenge method.
        #[arg(long, value_enum, default_value_t = Method::Sms)]
        method: Method,
    },
    /// Show the current attempt.
    Status,
    /// Reconcile an attempt whose request outcome was lost.
    Reconcile,
    /// Discard a completed or blocked attempt (local only).
    Reset,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Method {
    Sms,
    Voice,
}

/// Only `registration begin` may create its store. `status`, `reconcile` and
/// `reset` on a missing store used to create an empty one, which a later
/// command could take for a real store (registration safety audit review M4,
/// 2026-10-13); now they fail with "store does not exist".
fn registration_creates_store(cmd: &RegCmd) -> bool {
    matches!(cmd, RegCmd::Begin { .. })
}

async fn open_client(cli: &Cli, create: bool) -> Result<WhatsAppClient, Error> {
    WhatsAppClient::builder()
        .store_path(cli.store.clone())
        .account_id(AccountId::new(cli.account.clone())?)
        .key_source(Arc::new(EnvKeySource::new(cli.key_env.clone())))
        .create_store(create)
        .build()
        .await
}

/// Apply an explicit User-Agent to the template before material validation.
/// The version in `WhatsApp/<version> ...` must name the same build as the
/// material. The fixed lab profile id is a local selector (the config
/// validator rejects any other value), so only the User-Agent changes.
fn apply_user_agent(config: &mut serde_json::Value, user_agent: &str) -> Result<(), Error> {
    user_agent
        .trim()
        .strip_prefix("WhatsApp/")
        .and_then(|rest| rest.split_whitespace().next())
        .filter(|version| version.split('.').count() == 4)
        .ok_or_else(|| {
            Error::invalid(
                "accounts",
                "user agent must start with WhatsApp/<4-part version>",
            )
        })?;
    config["client"]["user_agent"] = serde_json::json!(user_agent.trim());
    Ok(())
}

#[allow(clippy::too_many_arguments)] // mirrors the CLI flags one-for-one
fn accounts_new(
    cli: &Cli,
    name: &str,
    country_code: u16,
    national_number: &str,
    material_path: &std::path::Path,
    user_agent: Option<&str>,
    dir: Option<&PathBuf>,
    method: &Method,
) -> Result<(), Error> {
    let account_dir = match dir {
        Some(d) => d.clone(),
        None => PathBuf::from(format!("lab/accounts/{}", name)),
    };

    if account_dir.exists() {
        return Err(Error::invalid(
            "accounts",
            format!("{} already exists", account_dir.display()),
        ));
    }
    // Validated and canonicalised before anything is written.
    let phone = PhoneNumber::new(country_code, national_number)?;
    // One number, one store: a second profile for a configured number would
    // start a fresh identity beside a store that may be cooling down or hold an
    // uncertain outcome (registration safety audit, 2026-10-13).
    if let Some(existing) = number_configured_by(&cli.profiles_dir, &account_dir, &phone)? {
        return Err(Error::invalid(
            "accounts",
            format!(
                "{existing} already configures this number; reuse it, a number keeps one store"
            ),
        ));
    }

    // Validate the material and derive the token before writing anything: a
    // failure here used to leave a half-made account (directory plus
    // master.key) that made every corrected retry refuse "already exists".
    let material = whatsapp_api::registration::token_material::TokenMaterial::open(material_path)?;
    let mut config: serde_json::Value =
        serde_json::from_str(whatsapp_api::registration::request::TEMPLATE_JSON)
            .map_err(|e| Error::invalid("accounts", format!("template JSON parse failed: {e}")))?;
    if let Some(user_agent) = user_agent {
        apply_user_agent(&mut config, user_agent)?;
    }
    material.validate_user_agent(config["client"]["user_agent"].as_str())?;
    let token = material.derive(&phone)?;

    // A fresh install generates its own per-install identifiers once and keeps
    // them (APK `X.1mm.AzD` phone id, `X.1JX.A04` perf device id). They are
    // written into the private config here so they never rotate per request.
    if config["client"]["device"].is_null() {
        config["client"]["device"] = serde_json::json!({});
    }
    config["client"]["device"]["phone_id"] =
        serde_json::json!(whatsapp_api::registration::prerequisites::random_canonical_uuid_v4()?);
    config["client"]["device"]["perf_device_id"] =
        serde_json::json!(whatsapp_api::registration::prerequisites::random_canonical_uuid_v4()?);

    std::fs::create_dir_all(&account_dir).map_err(|e| {
        Error::invalid(
            "accounts",
            format!("cannot create {}: {e}", account_dir.display()),
        )
    })?;
    std::fs::set_permissions(&account_dir, std::fs::Permissions::from_mode(0o700)).map_err(
        |e| {
            Error::invalid(
                "accounts",
                format!("cannot chmod {}: {e}", account_dir.display()),
            )
        },
    )?;

    let mut key_bytes = [0u8; 32];
    getrandom::fill(&mut key_bytes)
        .map_err(|e| Error::invalid("accounts", format!("entropy source failed: {e}")))?;
    let key_hex = hex::encode(key_bytes);

    let key_path = account_dir.join("master.key");
    std::fs::write(&key_path, &key_hex).map_err(|e| {
        Error::invalid(
            "accounts",
            format!("cannot write {}: {e}", key_path.display()),
        )
    })?;
    std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600)).map_err(|e| {
        Error::invalid(
            "accounts",
            format!("cannot chmod {}: {e}", key_path.display()),
        )
    })?;

    config["phone"]["country_code"] = serde_json::json!(phone.country_code());
    config["phone"]["national_number"] = serde_json::json!(phone.national_number());
    config["token"] = serde_json::json!(token.as_str());

    let mut reg_id_bytes = [0u8; 4];
    getrandom::fill(&mut reg_id_bytes)
        .map_err(|e| Error::invalid("accounts", format!("entropy source failed: {e}")))?;
    let reg_id = u32::from_le_bytes(reg_id_bytes) % 16380 + 1;
    config["registration_id"] = serde_json::json!(reg_id);
    config["signed_pre_key_id"] = serde_json::json!(1);
    config["method"] = serde_json::json!(match method {
        Method::Sms => "sms",
        Method::Voice => "voice",
    });

    let config_path = account_dir.join("request.json");
    let config_json = serde_json::to_string_pretty(&config)
        .map_err(|e| Error::invalid("accounts", format!("config JSON serialize failed: {e}")))?;
    std::fs::write(&config_path, config_json).map_err(|e| {
        Error::invalid(
            "accounts",
            format!("cannot write {}: {e}", config_path.display()),
        )
    })?;
    std::fs::set_permissions(&config_path, std::fs::Permissions::from_mode(0o600)).map_err(
        |e| {
            Error::invalid(
                "accounts",
                format!("cannot chmod {}: {e}", config_path.display()),
            )
        },
    )?;

    let store_path = account_dir.join("signup.redb");
    // Create the profile's store now, claimed for this number, so `lab-signup
    // begin` never has to create one and refuses any other number there.
    let store = whatsapp_api::store::ProtocolStore::open(whatsapp_api::store::OpenOptions {
        path: store_path.clone(),
        account_id: AccountId::new(format!("signup-{name}"))?,
        key_source: Arc::new(whatsapp_api::store::StaticKeySource::new(
            MasterKey::from_bytes(key_bytes),
        )),
        create: true,
    })?;
    whatsapp_api::registration::claim_store(&store, &phone)?;
    drop(store);
    let profile_name = name;
    let key_env = format!(
        "WHATSAPP_API_MASTER_KEY_{}",
        name.to_uppercase()
            .replace('-', "_")
            .replace(|c: char| !c.is_alphanumeric() && c != '_', "_")
    );

    let profile = profiles::Profile {
        store: store_path.clone(),
        account: format!("signup-{}", name),
        config: Some(config_path.clone()),
        key_env: key_env.clone(),
    };

    let profile_path = profiles::save(&cli.profiles_dir, profile_name, &profile)?;

    println!("accounts new: created {}", account_dir.display());
    println!("  master.key (mode 0600): {}", key_path.display());
    println!("  request.json (mode 0600): {}", config_path.display());
    println!("  profile: {}", profile_path.display());
    println!();
    println!("export {}=$(cat {})", key_env, key_path.display());
    println!(
        "whatsapp-cli --profile {} lab-signup --allow-live-request begin",
        profile_name
    );

    Ok(())
}

/// Which saved profile, or which private config near the new account
/// directory, already configures `phone`, compared canonically (separators
/// ignored). Besides the profiles it reads every `*.json` file in the account
/// directory's siblings and in the `signup-json-*` directories beside its
/// parent, so `lab/accounts/*` and `lab/signup-json-*` configs used only with
/// `--config` are seen whatever their file name (`request.json`,
/// `request-corrected.json`, `signup.json`; registration review L7). A config
/// anywhere else is not seen. Each file is read on its own, so one malformed
/// or unreadable file does not hide the others; only regular files are read,
/// each at most the config size limit. More files than the scan bound is
/// refused rather than answered "not configured". Nothing about the number is
/// printed.
fn number_configured_by(
    profiles_dir: &std::path::Path,
    account_dir: &std::path::Path,
    phone: &PhoneNumber,
) -> Result<Option<String>, Error> {
    use std::io::Read as _;
    const MAX_SCANNED: usize = 4096;
    let limit = whatsapp_api::registration::request::MAX_CONFIG_BYTES;
    let configures = |path: &std::path::Path| -> Option<()> {
        if !std::fs::metadata(path).ok()?.is_file() {
            return None;
        }
        let mut text = String::new();
        std::fs::File::open(path)
            .ok()?
            .take(limit.saturating_add(1))
            .read_to_string(&mut text)
            .ok()?;
        if text.len() as u64 > limit {
            return None;
        }
        let config: serde_json::Value = serde_json::from_str(&text).ok()?;
        let cc = u16::try_from(config["phone"]["country_code"].as_u64()?).ok()?;
        let saved = PhoneNumber::new(cc, config["phone"]["national_number"].as_str()?).ok()?;
        (&saved == phone).then_some(())
    };
    let mut seen = 0usize;
    let mut entries = |dir: &std::path::Path| -> Result<Vec<PathBuf>, Error> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            seen += 1;
            if seen > MAX_SCANNED {
                return Err(Error::invalid(
                    "accounts",
                    format!(
                        "more than {MAX_SCANNED} files near the account directory; cannot check that this number has no other store, so nothing is created (use a less crowded directory)"
                    ),
                ));
            }
            out.push(entry.path());
        }
        Ok(out)
    };
    let is_json = |path: &std::path::Path| path.extension().is_some_and(|ext| ext == "json");
    for path in entries(profiles_dir)? {
        if !is_json(&path) || !path.is_file() {
            continue;
        }
        let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if let Ok(profile) = profiles::load(profiles_dir, name)
            && let Some(config) = profile.config.as_deref()
            && configures(config).is_some()
        {
            return Ok(Some(format!("profile `{name}`")));
        }
    }
    // Configs used with --config but not referenced by any profile: the
    // account directory's siblings, and the lab's `signup-json-*` directories
    // beside its parent (never the whole grandparent, which may be $HOME).
    let parent = account_dir.parent();
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(parent) = parent {
        dirs.extend(entries(parent)?.into_iter().filter(|dir| dir.is_dir()));
        if let Some(grandparent) = parent.parent() {
            dirs.extend(entries(grandparent)?.into_iter().filter(|dir| {
                dir.is_dir()
                    && dir
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.starts_with("signup-json"))
            }));
        }
    }
    for dir in dirs {
        for file in entries(&dir)? {
            if is_json(&file) && configures(&file).is_some() {
                return Ok(Some(file.display().to_string()));
            }
        }
    }
    Ok(None)
}

#[cfg(feature = "experimental-transport")]
fn account_access(login_status: Option<&str>, login_code: Option<i64>) -> &'static str {
    match (login_status, login_code) {
        (Some("refused"), Some(403)) => "restricted",
        (Some("refused"), Some(405)) => "client_version_retired",
        (Some("refused"), _) => "refused_unknown",
        _ => "unknown",
    }
}

fn accounts_status(cli: &Cli, name: Option<&str>) -> Result<(), Error> {
    use whatsapp_api::store::OpenOptions;

    fn mask_phone(_cc: u16, nn: &str) -> String {
        let digits: String = nn.chars().filter(char::is_ascii_digit).collect();
        if digits.len() <= 3 {
            return "*".repeat(digits.len());
        }
        format!(
            "{}{}",
            "*".repeat(digits.len() - 3),
            &digits[digits.len() - 3..]
        )
    }

    let mut results = Vec::new();

    let profiles_to_check: Vec<(String, profiles::Profile)> = if let Some(name) = name {
        vec![(name.to_owned(), profiles::load(&cli.profiles_dir, name)?)]
    } else {
        profiles::list(&cli.profiles_dir)?
    };

    for (profile_name, profile) in profiles_to_check {
        let mut entry = serde_json::json!({
            "name": profile_name,
            "store": profile.store.display().to_string(),
            "key_env": &profile.key_env,
        });

        let key_value = std::env::var(&profile.key_env).ok();
        if key_value.is_none() {
            entry["locked"] = serde_json::json!(format!("{} not set", profile.key_env));
            results.push(entry);
            continue;
        }

        let account_id = AccountId::new(profile.account)?;
        let key_source = Arc::new(EnvKeySource::new(profile.key_env.clone()));
        let opts = OpenOptions {
            path: profile.store.clone(),
            account_id,
            key_source,
            create: false,
        };

        match whatsapp_api::store::ProtocolStore::open(opts) {
            Ok(store) => {
                let status_result = store.read(|tx| {
                    use whatsapp_api::session::AccountRecord;

                    let account = AccountRecord::load(tx)?;

                    let registered = account.as_ref().map(|a| a.is_registered()).unwrap_or(false);
                    let last_authenticated = account
                        .as_ref()
                        .and_then(|a| a.last_authenticated_at)
                        .map(|t| t.as_unix_seconds().to_string())
                        .unwrap_or_else(|| "never".to_string());
                    let phone = account
                        .as_ref()
                        .and_then(|a| a.phone.as_ref())
                        .map(|p| mask_phone(p.country_code(), p.national_number()));

                    let appeal_token_saved = account
                        .as_ref()
                        .map(|a| a.credentials.iter().any(|c| c.name == "noise_appeal_token"))
                        .unwrap_or(false);

                    // Historical rows are retained for uncertain/completed sends;
                    // count the same progress states as pending work, not all rows.
                    let outbox_pending = whatsapp_api::outbox::Outbox::new(
                        "account-status",
                        whatsapp_api::profile::Limits::default(),
                    )
                    .pending_count(tx)?;

                    Ok((
                        registered,
                        last_authenticated,
                        phone,
                        appeal_token_saved,
                        outbox_pending,
                    ))
                });

                match status_result {
                    Ok((registered, last_auth, phone_opt, appeal, outbox)) => {
                        entry["locked"] = serde_json::json!(false);
                        if let Some(phone) = phone_opt {
                            entry["phone"] = serde_json::json!(phone);
                        }
                        // The saved attempt's state, so the pre-send state check
                        // is visible here; "none" only when there is no attempt.
                        entry["registration_state"] = serde_json::json!(
                            match whatsapp_api::registration::current_state_name(&store) {
                                Ok(Some(state)) => state,
                                Ok(None) => "none",
                                Err(_) => "unreadable",
                            }
                        );
                        entry["registered"] = serde_json::json!(registered);
                        entry["last_authenticated_at"] = serde_json::json!(last_auth);
                        entry["appeal_token_saved"] =
                            serde_json::json!(if appeal { "yes" } else { "no" });
                        entry["outbox_pending"] = serde_json::json!(outbox);
                        entry["actions_queued"] = serde_json::json!(0);
                        entry["login_checkpoint"] = serde_json::json!("none");
                        entry["login_failure_code"] = serde_json::json!(null);
                        entry["account_access"] = serde_json::json!("unknown");

                        #[cfg(feature = "experimental-transport")]
                        {
                            use whatsapp_api::transport::connection;
                            let login_status = connection::last_login_status(&store).ok().flatten();
                            let login_code =
                                connection::last_login_failure_code(&store).ok().flatten();
                            entry["login_checkpoint"] = serde_json::json!(
                                login_status.clone().unwrap_or_else(|| "none".to_string())
                            );
                            entry["login_failure_code"] = serde_json::json!(login_code);
                            entry["account_access"] = serde_json::json!(account_access(
                                login_status.as_deref(),
                                login_code,
                            ));
                            if let Ok(actions) = whatsapp_api::transport::actions::outcomes(&store)
                            {
                                // Only actions still waiting for a write, not
                                // every recorded outcome.
                                entry["actions_queued"] = serde_json::json!(
                                    actions
                                        .iter()
                                        .filter(|action| matches!(
                                            action.status,
                                            whatsapp_api::transport::actions::ActionStatus::Queued
                                        ))
                                        .count()
                                );
                            }
                        }

                        results.push(entry);
                    }
                    Err(e) => {
                        entry["error"] = serde_json::json!(e.to_string());
                        results.push(entry);
                    }
                }
            }
            Err(e) => {
                entry["error"] = serde_json::json!(e.to_string());
                results.push(entry);
            }
        }
    }

    if cli.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&results)
                .map_err(|e| Error::invalid("accounts", e.to_string()))?
        );
    } else {
        for entry in results {
            let name = entry["name"].as_str().unwrap_or("?");
            if let Some(locked_msg) = entry.get("locked").and_then(|v| v.as_str()) {
                println!("{name}: locked ({locked_msg})");
            } else {
                let store = entry["store"].as_str().unwrap_or("?");
                let phone = entry
                    .get("phone")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown");
                let registered = entry["registered"].as_bool().unwrap_or(false);
                let last_auth = entry["last_authenticated_at"].as_str().unwrap_or("?");
                let appeal = entry["appeal_token_saved"].as_str().unwrap_or("no");
                let outbox = entry["outbox_pending"].as_u64().unwrap_or(0);
                let actions = entry["actions_queued"].as_u64().unwrap_or(0);
                let registration_state = entry["registration_state"].as_str().unwrap_or("?");
                let login_checkpoint = entry["login_checkpoint"].as_str().unwrap_or("?");
                let account_access = entry["account_access"].as_str().unwrap_or("unknown");
                let login_code = entry["login_failure_code"]
                    .as_i64()
                    .map(|code| format!(" code={code}"))
                    .unwrap_or_default();

                println!(
                    "{name}: store={store} phone={phone} registered={registered} registration_state={registration_state} last_authenticated_at={last_auth} login_checkpoint={login_checkpoint}{login_code} account_access={account_access} appeal_token_saved={appeal} outbox_pending={outbox} actions_queued={actions}"
                );
            }
        }
    }

    Ok(())
}

fn accounts(cli: &Cli, cmd: &AccountsCmd) -> Result<(), Error> {
    let describe = |name: &str, p: &profiles::Profile| {
        format!(
            "{name}: store={} account={} key_env={} config={} store_exists={}",
            p.store.display(),
            p.account,
            p.key_env,
            p.config
                .as_ref()
                .map(|c| c.display().to_string())
                .unwrap_or_else(|| "-".into()),
            p.store.exists()
        )
    };
    match cmd {
        AccountsCmd::List => {
            let all = profiles::list(&cli.profiles_dir)?;
            if cli.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&all)
                        .map_err(|e| Error::invalid("accounts", e.to_string()))?
                );
                return Ok(());
            }
            println!(
                "accounts: {} profile(s) in {}",
                all.len(),
                cli.profiles_dir.display()
            );
            for (name, p) in &all {
                println!("  {}", describe(name, p));
            }
            Ok(())
        }
        AccountsCmd::Add {
            name,
            store,
            account,
            config,
            key_env,
        } => {
            let path = profiles::save(
                &cli.profiles_dir,
                name,
                &profiles::Profile {
                    store: store.clone(),
                    account: account.clone(),
                    config: config.clone(),
                    key_env: key_env.clone(),
                },
            )?;
            println!("accounts: wrote {}", path.display());
            Ok(())
        }
        AccountsCmd::Show { name } => {
            let p = profiles::load(&cli.profiles_dir, name)?;
            if cli.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&p)
                        .map_err(|e| Error::invalid("accounts", e.to_string()))?
                );
            } else {
                println!("{}", describe(name, &p));
            }
            Ok(())
        }
        AccountsCmd::New {
            name,
            country_code,
            national_number,
            material,
            user_agent,
            dir,
            method,
        } => accounts_new(
            cli,
            name,
            *country_code,
            national_number,
            material,
            user_agent.as_deref(),
            dir.as_ref(),
            method,
        ),
        AccountsCmd::Status { name } => accounts_status(cli, name.as_deref()),
    }
}

fn print_step(step: &RegistrationStep, json: bool) {
    let pin_deadline = match step {
        RegistrationStep::Action(RequiredAction::EnterPin(handle)) => {
            handle.answer_not_before.max(handle.retry_after)
        }
        _ => None,
    };
    let block = match step {
        RegistrationStep::Blocked(reason) => attempt_json::registration_block(reason),
        _ => None,
    };
    if json {
        let mut summary = serde_json::json!({ "step": format!("{step:?}") });
        if let Some(until) = pin_deadline {
            summary["answer_not_before_unix_ms"] = serde_json::json!(until.as_millis());
        }
        if let Some(block) = block {
            summary["registration_block"] = serde_json::json!(block);
        }
        println!("{summary}");
        return;
    }
    match step {
        RegistrationStep::Completed => println!("registration: completed"),
        RegistrationStep::Action(RequiredAction::EnterCode(h)) => {
            println!(
                "registration: enter the code delivered via {:?}",
                h.method()
            )
        }
        RegistrationStep::Action(RequiredAction::EnterPin(_)) => {
            if let Some(until) =
                pin_deadline.filter(|at| *at > whatsapp_api::model::time::Timestamp::now())
            {
                println!(
                    "registration: PIN entry waits until unix {}",
                    until.as_unix_seconds()
                );
            } else {
                println!("registration: enter the account PIN");
            }
        }
        RegistrationStep::Action(RequiredAction::RequestEmailCode(_)) => {
            println!(
                "registration: the server requires the account's email second factor; run `lab-signup --allow-live-request request-email-code` (the server emails the address on file; no address is sent)"
            )
        }
        RegistrationStep::Action(RequiredAction::EnterEmailCode(_)) => {
            println!(
                "registration: enter the code delivered to the account's email (`verify-email-code` on redirected stdin)"
            )
        }
        RegistrationStep::Action(RequiredAction::WaitForCooldown { until }) => {
            println!(
                "registration: cooling down until unix {}",
                until.as_unix_seconds()
            )
        }
        RegistrationStep::Blocked(_) if block.is_some() => {
            println!("registration: WhatsApp blocked the registration request");
            if let Some(status) = block.as_ref().and_then(|value| value.http_status) {
                println!("registration: HTTP {status}, reason blocked");
            }
            if let Some(until) = block.as_ref().and_then(|value| value.not_before_unix_ms) {
                println!("registration: earliest saved retry time {until} (Unix milliseconds)");
            } else {
                println!("registration: no retry time recorded");
            }
        }
        RegistrationStep::Blocked(reason) => println!("registration: BLOCKED — {reason:?}"),
        RegistrationStep::OutcomeUnknown => {
            println!("registration: outcome unknown; reconcile before retrying")
        }
        other => println!("registration: {other:?}"),
    }
}

async fn run(cli: Cli) -> Result<(), Error> {
    match &cli.cmd {
        Cmd::PollDisplay(preview) => preview.run(cli.json),
        Cmd::CalendarPreview => calendar_preview::run(cli.json),
        Cmd::StatusEngagement => status_engagement::run(cli.json),
        Cmd::StatusRefresh => status_engagement::refresh(cli.json),
        Cmd::StatusWindowCache => status_engagement::cache(cli.json),
        Cmd::StatusCacheRead => status_engagement::cache_read(cli.json),
        Cmd::StatusCallCounts { build_cache } => status_call_counts::run(cli.json, *build_cache),
        Cmd::FingerprintDisplay {
            config,
            qr_version,
            qr_output,
            qr_scheme,
        } => fingerprint::run(config, *qr_version, qr_output.as_deref(), *qr_scheme),
        Cmd::FingerprintCompare {
            config,
            scanned,
            scheme,
            v3_hosted,
        } => fingerprint::compare(config, scanned, *scheme, *v3_hosted),
        #[cfg(feature = "experimental-transport")]
        Cmd::OutboxSend {
            config,
            message,
            allow_live_request,
        } => {
            let config = cli.config_path(config.as_ref(), None)?;
            outbox_send::run(&cli, &config, message, *allow_live_request).await
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::MediaSave {
            config,
            id,
            output,
            allow_live_request,
        } => media::save(&cli, config, id, output, *allow_live_request).await,
        #[cfg(feature = "experimental-transport")]
        Cmd::MediaList => media::list(&cli),
        #[cfg(feature = "experimental-transport")]
        Cmd::MediaOpen {
            config,
            id,
            allow_live_request,
        } => media::open(&cli, config, id, *allow_live_request).await,
        #[cfg(feature = "experimental-transport")]
        Cmd::Listen {
            config,
            allow_live_request,
            seconds,
            send_outbox,
            ntp_server,
        } => {
            let config = cli.config_path(config.as_ref(), None)?;
            transport_receive::listen(
                &cli,
                &config,
                *allow_live_request,
                *seconds,
                *send_outbox,
                ntp_server.as_deref(),
            )
            .await
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::OutboxPending => transport_receive::outbox_pending(&cli),
        #[cfg(feature = "experimental-transport")]
        Cmd::OutboxVersions { local_id } => transport_receive::outbox_versions(&cli, local_id),
        #[cfg(feature = "experimental-transport")]
        Cmd::OutboxSuspended => transport_receive::outbox_suspended(&cli),
        #[cfg(feature = "experimental-transport")]
        Cmd::OutboxGroupPreparations => transport_receive::outbox_group_preparations(&cli),
        #[cfg(feature = "experimental-transport")]
        Cmd::Prekeys { digest_capture } => {
            transport_receive::prekeys_status(&cli, digest_capture.as_deref())
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::Receipts => transport_receive::receipts_status(&cli),
        #[cfg(feature = "experimental-transport")]
        Cmd::Undecodable { settle_replies } => {
            transport_receive::undecodable_status(&cli, *settle_replies)
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::IdentityConflicts => transport_receive::identity_conflicts(&cli),
        #[cfg(feature = "experimental-transport")]
        Cmd::PeerIdentity { chat } => transport_receive::peer_identity(&cli, chat),
        #[cfg(feature = "experimental-transport")]
        Cmd::PeerVerification { config } => peer_verification::run(&cli, config),
        #[cfg(feature = "experimental-transport")]
        Cmd::PeerKeys {
            chat,
            show,
            refresh,
            preview_identity_change,
            preview_pq_upgrade,
        } => transport_receive::peer_keys(
            &cli,
            chat,
            *show,
            *refresh,
            *preview_identity_change,
            *preview_pq_upgrade,
        ),
        #[cfg(feature = "experimental-transport")]
        Cmd::PeerIdentityQuery { chat, show } => {
            transport_receive::peer_identity_query(&cli, chat, *show)
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::AbpropsQuery { show } => transport_receive::abprops_query(&cli, *show),
        #[cfg(feature = "experimental-transport")]
        Cmd::PqDelete {
            show,
            queue,
            confirm,
            allow_live_request,
        } => {
            if !show && !(*queue && *confirm && *allow_live_request) {
                return Err(Error::invalid(
                    "pq_delete",
                    "choose --show, or --queue with --confirm and --allow-live-request",
                ));
            }
            transport_receive::pq_delete(&cli, *show)
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::AccountPrivacySet {
            value,
            confirm,
            allow_live_request,
        } => {
            if !confirm || !allow_live_request {
                return Err(Error::invalid(
                    "privacy_set",
                    "a server setting change requires --confirm and --allow-live-request",
                ));
            }
            transport_receive::account_privacy_set(&cli, value)
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::AccountPrivacyInspect { fetch } => {
            transport_receive::account_privacy_inspect(&cli, *fetch)
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::AppStateInspect {
            reconstruct_snapshot,
            collection,
        } => transport_receive::app_state_inspect(
            &cli,
            reconstruct_snapshot.as_deref(),
            collection.as_deref(),
        ),
        #[cfg(feature = "experimental-transport")]
        Cmd::AppStateResponseInspect { action_id } => {
            transport_receive::app_state_response_inspect(&cli, action_id)
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::MediaRouteRecover => transport_receive::media_route_recover(&cli),
        #[cfg(feature = "experimental-transport")]
        Cmd::ClockSync { server } => transport_receive::clock_sync(&cli, server).await,
        #[cfg(feature = "experimental-transport")]
        Cmd::ClockInspect => transport_receive::clock_inspect(&cli),
        #[cfg(feature = "experimental-transport")]
        Cmd::Actions {
            show,
            preview_session,
        } => transport_receive::actions_status(&cli, show.as_deref(), *preview_session).await,
        #[cfg(feature = "experimental-transport")]
        Cmd::Group { cmd } => transport_receive::group(&cli, cmd),
        Cmd::Accounts { cmd } => accounts(&cli, cmd),
        Cmd::Token { cmd } => token::run(cmd),
        #[cfg(feature = "experimental-transport")]
        Cmd::LabPair {
            from,
            to,
            text,
            seconds,
            allow_live_request,
        } => transport_receive::lab_pair(&cli, from, to, text, *seconds, *allow_live_request).await,
        #[cfg(feature = "experimental-transport")]
        Cmd::Block { chat } => transport_receive::block(&cli, chat),
        #[cfg(feature = "experimental-transport")]
        Cmd::Unblock { chat } => transport_receive::unblock(&cli, chat),
        #[cfg(feature = "experimental-transport")]
        Cmd::Blocklist { refresh, full } => {
            transport_receive::blocklist_status(&cli, *refresh, *full)
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::Report {
            chat,
            flow,
            known_chat,
        } => transport_receive::report(&cli, chat, flow.as_deref(), *known_chat),
        #[cfg(feature = "experimental-transport")]
        Cmd::Devices { chat, request } => transport_receive::devices(&cli, chat, *request),
        #[cfg(feature = "experimental-transport")]
        Cmd::DeviceQuery { id } => transport_receive::device_query(&cli, id),
        #[cfg(feature = "experimental-transport")]
        Cmd::Contacts { action } => transport_receive::contacts(&cli, action),
        #[cfg(feature = "experimental-transport")]
        Cmd::ClearChat { chat } => transport_receive::clear_chat(&cli, chat),
        #[cfg(feature = "experimental-transport")]
        Cmd::MarkRead {
            config,
            chat,
            ids,
            participant,
        } => {
            let config = cli.config_path(config.as_ref(), None)?;
            transport_receive::mark_read(&cli, &config, chat, ids, participant.as_deref()).await
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::LabOpenViewOnce { list, id } => {
            transport_receive::open_view_once(&cli, *list, id.as_deref())
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::LabDownloadViewOnce {
            config,
            id,
            allow_live_request,
        } => {
            let config = cli.config_path(config.as_ref(), None)?;
            transport_receive::download_view_once(&cli, &config, *allow_live_request, id.as_deref())
                .await
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::LabInbox {
            inspect,
            replay_captures,
            accept_authenticated_identity_changes,
        } => {
            transport_receive::run(
                &cli,
                *inspect,
                *replay_captures,
                *accept_authenticated_identity_changes,
            )
            .await
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::LabTransport {
            config,
            allow_live_request,
            login,
            recheck_refusal,
            message,
            receive,
            media_route,
            push_name,
            typing,
            typing_state,
            typing_seconds,
            subscribe,
        } => {
            let config = cli.config_path(config.as_ref(), None)?;
            // Validated before connecting: a bad input must not cost a login.
            let typing = typing
                .as_deref()
                .map(|chat| -> Result<_, Error> {
                    if !(1..=25).contains(typing_seconds) {
                        return Err(Error::invalid("typing", "--typing-seconds is 1 to 25"));
                    }
                    Ok(transport::Typing {
                        chat: whatsapp_api::transport::presence::chat_target(chat)?,
                        state: whatsapp_api::transport::presence::ChatState::parse(typing_state)?,
                        hold: Duration::from_secs(*typing_seconds),
                    })
                })
                .transpose()?;
            if let Some(name) = push_name {
                whatsapp_api::transport::presence::push_name(name)?;
            }
            if subscribe.len() > 16 {
                return Err(Error::invalid(
                    "subscribe",
                    "at most 16 subscriptions per session",
                ));
            }
            let subscribe = subscribe
                .iter()
                .map(|raw| {
                    let jid = whatsapp_api::transport::presence::chat_target(raw)?;
                    if jid.is_group() {
                        return Err(Error::invalid(
                            "subscribe",
                            "subscribe to people; group typing arrives without one",
                        ));
                    }
                    Ok(jid)
                })
                .collect::<Result<Vec<_>, Error>>()?;
            transport::run(
                &cli,
                &config,
                transport::Session {
                    allow_live: *allow_live_request,
                    login: *login,
                    recheck_refusal: *recheck_refusal,
                    message: message.as_deref(),
                    receive: *receive,
                    media_route: *media_route,
                    push_name: push_name.as_deref(),
                    typing,
                    subscribe,
                },
            )
            .await
        }
        #[cfg(feature = "experimental-signup")]
        Cmd::BanAppeal {
            config,
            allow_live_request,
            doc_id,
            message,
            appeal_token,
            recover_token,
        } => {
            use whatsapp_api::transport::ban_appeal::{
                BanAppealInput, read_stored_appeal_token, recover_appeal_token_from_captures,
                submit_ban_appeal,
            };
            use zeroize::Zeroizing;
            if *recover_token {
                // A refusal cannot be replayed to fetch its token again, so
                // recovering one from saved state must not require authorizing
                // a live request. Nothing is sent and no appeal is submitted.
                let c = open_client(&cli, false).await?;
                let found = recover_appeal_token_from_captures(c.store())?;
                println!(
                    "ban-appeal: appeal token {}; no request was sent",
                    if found.is_some() {
                        "recovered from a preserved failure and saved"
                    } else {
                        "not found in preserved captures"
                    }
                );
                return Ok(());
            }
            if !allow_live_request {
                return Err(Error::invalid(
                    "ban_appeal",
                    "pass --allow-live-request to contact acs.whatsapp.com",
                ));
            }
            let config_path = cli.config_path(config.as_ref(), Some("lab/requests.json"))?;
            let lab_config = signup::config(&config_path)?;
            let c = open_client(&cli, false).await?;
            let store = c.store().clone();
            let token = if let Some(t) = appeal_token {
                Zeroizing::new(t.clone())
            } else {
                match read_stored_appeal_token(&store).await? {
                    Some(t) => t,
                    None => {
                        c.shutdown().await;
                        return Err(Error::invalid(
                            "ban_appeal",
                            "no appeal_token in account credentials; provide --appeal-token or run `listen` to capture the failure node",
                        ));
                    }
                }
            };
            let input = BanAppealInput {
                appeal_token: token,
                message: message.clone(),
                doc_id: *doc_id,
            };
            let result = submit_ban_appeal(&store, &lab_config, input).await?;
            c.shutdown().await;
            println!(
                "{}",
                serde_json::to_string_pretty(&result.summary)
                    .map_err(|e| Error::invalid("ban_appeal", e.to_string()))?
            );
            Ok(())
        }
        #[cfg(feature = "experimental-signup")]
        Cmd::LabSignup {
            config,
            allow_live_request,
            action,
        } => {
            let config = cli.config_path(config.as_ref(), Some("lab/requests.json"))?;
            signup::run(&cli, &config, *allow_live_request, action).await
        }
        Cmd::Keygen => {
            let key = MasterKey::generate()?;
            // Expose the hex once; the value is zeroized when dropped.
            let hex = master_key_bytes(&key);
            println!("{}", String::from_utf8_lossy(&hex));
            Ok(())
        }
        Cmd::Profile => {
            let p = ProtocolProfile::android_reference()?;
            if cli.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&p)
                        .map_err(|e| Error::invalid("profile", e.to_string()))?
                );
            } else {
                println!("profile: {}", p.id);
                println!(
                    "reference: {} {} (code {})",
                    p.reference.package, p.reference.version_name, p.reference.version_code
                );
                println!("apk sha256: {}", p.reference.apk_sha256);
                println!("production grade: {}", p.is_production_grade());
                println!("missing for connect: {:?}", p.missing_for_connect());
                println!(
                    "missing for registration: {:?}",
                    p.missing_for_registration()
                );
                println!(
                    "framing prefix: {:?} [{:?}]",
                    p.framing.length_prefix_bytes.value, p.framing.length_prefix_bytes.label
                );
                println!(
                    "noise pattern: {:?} [{:?}]",
                    p.noise.pattern.value, p.noise.pattern.label
                );
                println!(
                    "token dictionary: v{} [{:?}] {}",
                    p.tokens.version, p.tokens.label, p.tokens.sha256
                );
            }
            Ok(())
        }
        Cmd::Capabilities => {
            let p = ProtocolProfile::android_reference()?;
            let m = whatsapp_api::capabilities::CapabilityMatrix::current(p.id);
            if cli.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&m)
                        .map_err(|e| Error::invalid("capabilities", e.to_string()))?
                );
            } else {
                println!(
                    "{:<20} {:<13} {:<14} note",
                    "capability", "level", "evidence"
                );
                for e in &m.entries {
                    println!(
                        "{:<20} {:<13} {:<14} {}",
                        format!("{:?}", e.capability),
                        format!("{:?}", e.level),
                        format!("{:?}", e.evidence),
                        e.note
                    );
                }
            }
            Ok(())
        }
        Cmd::Serve {
            bind,
            allow_non_loopback,
            store_routes,
            token_file,
        } => {
            let store = match (store_routes, token_file) {
                (true, Some(token_file)) => Some(http::StoreServe {
                    options: whatsapp_api::store::OpenOptions {
                        path: cli.store.clone(),
                        account_id: AccountId::new(cli.account.clone())?,
                        key_source: Arc::new(EnvKeySource::new(cli.key_env.clone())),
                        create: false,
                    },
                    token_file: token_file.clone(),
                }),
                _ => None,
            };
            http::serve(*bind, *allow_non_loopback, store).await
        }
        Cmd::Store { cmd } => match cmd {
            StoreCmd::Init => {
                let c = open_client(&cli, true).await?;
                println!(
                    "store ready at {} (generation {})",
                    c.store().path().display(),
                    c.store().generation().0
                );
                c.shutdown().await;
                Ok(())
            }
            StoreCmd::Inspect => {
                let c = open_client(&cli, false).await?;
                let store = c.store().clone();
                let report = store.run_blocking(store_report::report).await?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report)
                        .map_err(|e| Error::invalid("report", e.to_string()))?
                );
                c.shutdown().await;
                Ok(())
            }
            StoreCmd::RotateKey { new_key_env } => {
                let c = open_client(&cli, false).await?;
                let store = c.store().clone();
                let source = EnvKeySource::new(new_key_env.clone());
                store
                    .run_blocking(move |s| s.rotate_master_key(&source))
                    .await?;
                println!("master key rotated; the previous key no longer opens this store");
                c.shutdown().await;
                Ok(())
            }
        },
        Cmd::Registration { cmd } => {
            let c = open_client(&cli, registration_creates_store(cmd)).await?;
            let result = match cmd {
                RegCmd::Begin {
                    country,
                    phone,
                    method,
                } => {
                    let phone = PhoneNumber::from_e164_with_country(*country, phone)?;
                    let method = match method {
                        Method::Sms => ChallengeMethod::Sms,
                        Method::Voice => ChallengeMethod::Voice,
                    };
                    let step = c.registration().begin(phone, method).await?;
                    print_step(&step, cli.json);
                    if let RegistrationStep::Action(RequiredAction::EnterCode(handle)) = step {
                        eprint!("enter code (stdin): ");
                        let mut code = Zeroizing::new(String::new());
                        std::io::stdin().read_to_string(&mut code)?;
                        let trimmed = Zeroizing::new(code.trim().to_owned());
                        let next = c.verify_otp(handle, trimmed).await?;
                        print_step(&next, cli.json);
                    }
                    Ok(())
                }
                RegCmd::Status => {
                    match c.registration().current().await? {
                        // Same redacted JSON as `lab-signup status --json`;
                        // `--json` used to be ignored here.
                        Some(a) if cli.json => println!(
                            "{}",
                            serde_json::to_string_pretty(&attempt_json::redacted(&a)?)
                                .map_err(|e| Error::invalid("registration", e.to_string()))?
                        ),
                        Some(a) => println!("{a:?}"),
                        None if cli.json => println!("null"),
                        None => println!("no registration attempt"),
                    }
                    Ok(())
                }
                RegCmd::Reconcile => {
                    let step = c.registration().reconcile().await?;
                    print_step(&step, cli.json);
                    Ok(())
                }
                RegCmd::Reset => c.registration().reset().await,
            };
            c.shutdown().await;
            result
        }
        Cmd::Connect { timeout } => {
            let c = open_client(&cli, false).await?;
            let r = c.connect(Duration::from_secs(*timeout)).await;
            let status = c.connection_state().borrow().clone();
            println!(
                "connection state: {:?} (epoch {})",
                status.state, status.epoch.0
            );
            c.shutdown().await;
            r
        }
        Cmd::Send {
            to,
            text,
            request_id,
        } => {
            let c = open_client(&cli, false).await?;
            let req = SendRequest {
                client_request_id: ClientRequestId::new(request_id.clone())?,
                chat: ChatId::from_jid(&Jid::parse(to)?)?,
                content: MessageContent::Text {
                    body: text.clone(),
                    quoted: None,
                    style: Default::default(),
                },
            };
            let ticket = c.send_message(req).await?;
            println!(
                "{}",
                serde_json::to_string_pretty(&ticket)
                    .map_err(|e| Error::invalid("ticket", e.to_string()))?
            );
            eprintln!(
                "note: durably queued; an outbox-enabled comparison session (`listen --send-outbox`) transmits it"
            );
            c.shutdown().await;
            Ok(())
        }
        Cmd::Revoke {
            chat,
            id,
            request_id,
        } => {
            let peer = Jid::parse(chat)?;
            let target = message_reference(&peer, id, true, None)?;
            let c = open_client(&cli, false).await?;
            let ticket = c
                .send_message(SendRequest {
                    client_request_id: ClientRequestId::new(
                        request_id.clone().unwrap_or_else(|| format!("revoke-{id}")),
                    )?,
                    chat: ChatId::from_jid(&peer)?,
                    content: MessageContent::Revoke { target },
                })
                .await?;
            println!(
                "{}",
                serde_json::to_string_pretty(&ticket)
                    .map_err(|e| Error::invalid("ticket", e.to_string()))?
            );
            eprintln!(
                "note: revoke durably queued; `listen --send-outbox` transmits it (own direct messages sent by this outbox within three days)"
            );
            c.shutdown().await;
            Ok(())
        }
        Cmd::EditMessage {
            chat,
            id,
            text,
            request_id,
        } => {
            use sha2::Digest;
            let peer = Jid::parse(chat)?;
            let target = message_reference(&peer, id, true, None)?;
            let c = open_client(&cli, false).await?;
            let default_id = format!(
                "edit-{id}-{}",
                &hex::encode(sha2::Sha256::digest(text.as_bytes()))[..12]
            );
            let ticket = c
                .send_message(SendRequest {
                    client_request_id: ClientRequestId::new(
                        request_id.clone().unwrap_or(default_id),
                    )?,
                    chat: ChatId::from_jid(&peer)?,
                    content: MessageContent::Edit {
                        target,
                        replacement: Box::new(MessageContent::Text {
                            body: text.clone(),
                            quoted: None,
                            style: Default::default(),
                        }),
                    },
                })
                .await?;
            println!(
                "{}",
                serde_json::to_string_pretty(&ticket)
                    .map_err(|e| Error::invalid("ticket", e.to_string()))?
            );
            eprintln!("note: edit durably queued; `listen --send-outbox` transmits it");
            c.shutdown().await;
            Ok(())
        }
        Cmd::React {
            chat,
            id,
            emoji,
            remove,
            ours,
            participant,
            request_id,
            dry_run,
        } => {
            if emoji.is_some() == *remove {
                return Err(Error::invalid("emoji", "pass --emoji <text> or --remove"));
            }
            let peer = Jid::parse(chat)?;
            let chat_id = ChatId::from_jid(&peer)?;
            let target = message_reference(&peer, id, *ours, participant.as_deref())?;
            let request_id = request_id.clone().unwrap_or_else(|| {
                format!(
                    "react-{}-{}",
                    id,
                    emoji
                        .as_deref()
                        .map(|e| hex::encode(e.as_bytes()))
                        .unwrap_or_else(|| "remove".into())
                )
            });
            let c = open_client(&cli, false).await?;
            #[cfg(feature = "experimental-transport")]
            if peer.server == whatsapp_api::model::jid::Server::Group {
                whatsapp_api::transport::group_references::validate(
                    c.store(),
                    &peer,
                    &MessageContent::Reaction {
                        target: target.clone(),
                        emoji: emoji.clone(),
                    },
                )?;
            }
            #[cfg(feature = "experimental-transport")]
            if *dry_run {
                if peer.server == whatsapp_api::model::jid::Server::Group {
                    whatsapp_api::transport::group_references::validate(
                        c.store(),
                        &peer,
                        &MessageContent::Reaction {
                            target: target.clone(),
                            emoji: emoji.clone(),
                        },
                    )?;
                    println!(
                        "react: dry run; group key retains chat and original participant; no enqueue"
                    );
                    c.shutdown().await;
                    return Ok(());
                }
                let lid = whatsapp_api::transport::inbox::lid_for(c.store(), &peer)?;
                println!(
                    "react: dry run; key remoteJid would use the contact's {}",
                    if lid.is_some() {
                        "LID (seen on their incoming messages)"
                    } else {
                        "phone-number JID (no LID seen)"
                    }
                );
                c.shutdown().await;
                return Ok(());
            }
            #[cfg(not(feature = "experimental-transport"))]
            let _ = dry_run;
            let ticket = c
                .send_message(SendRequest {
                    client_request_id: ClientRequestId::new(request_id)?,
                    chat: chat_id,
                    content: MessageContent::Reaction {
                        target,
                        emoji: emoji.clone(),
                    },
                })
                .await?;
            println!(
                "{}",
                serde_json::to_string_pretty(&ticket)
                    .map_err(|e| Error::invalid("ticket", e.to_string()))?
            );
            #[cfg(feature = "experimental-transport")]
            if peer.server != whatsapp_api::model::jid::Server::Group {
                let lid = whatsapp_api::transport::inbox::lid_for(c.store(), &peer)?;
                eprintln!(
                    "note: reaction key remoteJid will use the contact's {}",
                    if lid.is_some() {
                        "LID (seen on their incoming messages)"
                    } else {
                        "phone-number JID (no LID seen)"
                    }
                );
            }
            eprintln!("note: reaction durably queued; `listen --send-outbox` transmits it");
            c.shutdown().await;
            Ok(())
        }
        Cmd::Poll {
            chat,
            name,
            options,
            selectable,
            request_id,
        } => {
            use sha2::Digest;
            let peer = Jid::parse(chat)?;
            let digest = sha2::Sha256::digest(format!("{name}\n{}", options.join("\n")).as_bytes());
            let request_id = request_id
                .clone()
                .unwrap_or_else(|| format!("poll-{}", hex::encode(&digest[..8])));
            let c = open_client(&cli, false).await?;
            let ticket = c
                .send_message(SendRequest {
                    client_request_id: ClientRequestId::new(request_id)?,
                    chat: ChatId::from_jid(&peer)?,
                    content: MessageContent::Poll {
                        name: name.clone(),
                        options: options.clone(),
                        selectable_count: *selectable,
                    },
                })
                .await?;
            println!(
                "{}",
                serde_json::to_string_pretty(&ticket)
                    .map_err(|e| Error::invalid("ticket", e.to_string()))?
            );
            eprintln!("note: poll durably queued; `listen --send-outbox` transmits it");
            c.shutdown().await;
            Ok(())
        }
        Cmd::Reply {
            chat,
            id,
            text,
            ours,
            participant,
            request_id,
        } => {
            use sha2::Digest;
            let peer = Jid::parse(chat)?;
            let chat_id = ChatId::from_jid(&peer)?;
            let quoted = message_reference(&peer, id, *ours, participant.as_deref())?;
            let digest = sha2::Sha256::digest(text.as_bytes());
            let request_id = request_id
                .clone()
                .unwrap_or_else(|| format!("reply-{id}-{}", hex::encode(&digest[..8])));
            let c = open_client(&cli, false).await?;
            #[cfg(feature = "experimental-transport")]
            if peer.server == whatsapp_api::model::jid::Server::Group {
                whatsapp_api::transport::group_references::validate(
                    c.store(),
                    &peer,
                    &MessageContent::Text {
                        body: text.clone(),
                        quoted: Some(quoted.clone()),
                        style: Default::default(),
                    },
                )?;
            }
            let ticket = c
                .send_message(SendRequest {
                    client_request_id: ClientRequestId::new(request_id)?,
                    chat: chat_id,
                    content: MessageContent::Text {
                        body: text.clone(),
                        quoted: Some(quoted),
                        style: Default::default(),
                    },
                })
                .await?;
            println!(
                "{}",
                serde_json::to_string_pretty(&ticket)
                    .map_err(|e| Error::invalid("ticket", e.to_string()))?
            );
            eprintln!(
                "note: durably queued; an outbox-enabled comparison session (`listen --send-outbox`) transmits it"
            );
            c.shutdown().await;
            Ok(())
        }
        Cmd::Vote {
            chat,
            id,
            options,
            ours,
            request_id,
        } => {
            use sha2::Digest;
            use whatsapp_api::model::{
                ids::{DeviceAddress, MessageId},
                message::{Direction, MessageKey, MessageRef},
            };
            let peer = Jid::parse(chat)?;
            let chat_id = ChatId::from_jid(&peer)?;
            let digest = sha2::Sha256::digest(options.join("\n").as_bytes());
            let request_id = request_id
                .clone()
                .unwrap_or_else(|| format!("vote-{id}-{}", hex::encode(&digest[..8])));
            let target = MessageRef {
                key: MessageKey {
                    chat: chat_id.clone(),
                    sender: if *ours {
                        None
                    } else {
                        Some(DeviceAddress::from_jid(&peer)?)
                    },
                    direction: if *ours {
                        Direction::Outgoing
                    } else {
                        Direction::Incoming
                    },
                    id: MessageId::new(id.clone())?,
                },
            };
            let c = open_client(&cli, false).await?;
            let ticket = c
                .send_message(SendRequest {
                    client_request_id: ClientRequestId::new(request_id)?,
                    chat: chat_id,
                    content: MessageContent::PollVote {
                        target,
                        selected: options.clone(),
                    },
                })
                .await?;
            println!(
                "{}",
                serde_json::to_string_pretty(&ticket)
                    .map_err(|e| Error::invalid("ticket", e.to_string()))?
            );
            eprintln!("note: vote durably queued; `listen --send-outbox` transmits it");
            c.shutdown().await;
            Ok(())
        }
        Cmd::Disappearing {
            chat,
            seconds,
            request_id,
        } => {
            use sha2::Digest;
            let peer = Jid::parse(chat)?;
            let chat_id = ChatId::from_jid(&peer)?;
            let digest = sha2::Sha256::digest(peer.to_non_ad().to_string().as_bytes());
            let request_id = request_id
                .clone()
                .unwrap_or_else(|| format!("disappearing-{}-{seconds}", hex::encode(&digest[..8])));
            let c = open_client(&cli, false).await?;
            let ticket = c
                .send_message(SendRequest {
                    client_request_id: ClientRequestId::new(request_id)?,
                    chat: chat_id,
                    content: MessageContent::DisappearingTimer { seconds: *seconds },
                })
                .await?;
            println!(
                "{}",
                serde_json::to_string_pretty(&ticket)
                    .map_err(|e| Error::invalid("ticket", e.to_string()))?
            );
            eprintln!(
                "note: disappearing-timer change durably queued; `listen --send-outbox` transmits it"
            );
            c.shutdown().await;
            Ok(())
        }
        Cmd::Keep {
            chat,
            id,
            ours,
            participant,
            undo,
            request_id,
            dry_run,
        } => {
            use sha2::Digest;
            let peer = Jid::parse(chat)?;
            let chat_id = ChatId::from_jid(&peer)?;
            let target = message_reference(&peer, id, *ours, participant.as_deref())?;
            let content = MessageContent::KeepInChat {
                target,
                keep: !*undo,
            };
            #[cfg(not(feature = "experimental-transport"))]
            if *dry_run {
                return Err(Error::invalid(
                    "dry_run",
                    "keep inspection requires the experimental-transport feature",
                ));
            }
            let digest = sha2::Sha256::digest(format!("{id}\n{undo}").as_bytes());
            let request_id = request_id
                .clone()
                .unwrap_or_else(|| format!("keep-{id}-{}", hex::encode(&digest[..8])));
            let c = open_client(&cli, false).await?;
            #[cfg(feature = "experimental-transport")]
            {
                if peer.server == whatsapp_api::model::jid::Server::Group {
                    whatsapp_api::transport::group_references::validate(
                        c.store(),
                        &peer,
                        &content,
                    )?;
                }
                if *dry_run {
                    println!(
                        "keep: dry run; reference checked locally; no enqueue or transmission (send preparation not performed)"
                    );
                    c.shutdown().await;
                    return Ok(());
                }
            }
            let ticket = c
                .send_message(SendRequest {
                    client_request_id: ClientRequestId::new(request_id)?,
                    chat: chat_id,
                    content,
                })
                .await?;
            println!(
                "{}",
                serde_json::to_string_pretty(&ticket)
                    .map_err(|e| Error::invalid("ticket", e.to_string()))?
            );
            eprintln!(
                "note: keep-in-chat change durably queued; `listen --send-outbox` transmits it"
            );
            c.shutdown().await;
            Ok(())
        }
        Cmd::ChatPrivacy {
            chat,
            on,
            off,
            request_id,
        } => {
            use sha2::Digest;
            if *on == *off {
                return Err(Error::invalid(
                    "chat-privacy",
                    "pass exactly one of --on or --off",
                ));
            }
            let peer = Jid::parse(chat)?;
            let chat_id = ChatId::from_jid(&peer)?;
            let limited = *on;
            let digest =
                sha2::Sha256::digest(format!("{}\n{limited}", peer.to_non_ad()).as_bytes());
            let request_id = request_id
                .clone()
                .unwrap_or_else(|| format!("chat-privacy-{}", hex::encode(&digest[..8])));
            let c = open_client(&cli, false).await?;
            let ticket = c
                .send_message(SendRequest {
                    client_request_id: ClientRequestId::new(request_id)?,
                    chat: chat_id,
                    content: MessageContent::ChatPrivacy { limited },
                })
                .await?;
            println!(
                "{}",
                serde_json::to_string_pretty(&ticket)
                    .map_err(|e| Error::invalid("ticket", e.to_string()))?
            );
            eprintln!(
                "note: advanced chat privacy change durably queued; `listen --send-outbox` transmits it"
            );
            c.shutdown().await;
            Ok(())
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::DisappearingDefault { seconds } => {
            let c = open_client(&cli, false).await?;
            let id =
                whatsapp_api::transport::chat_settings::queue_default_timer(c.store(), *seconds)?;
            println!("{id}");
            eprintln!("note: queued; a session transmits it; inspect with `actions`");
            c.shutdown().await;
            Ok(())
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::Reproject => transport_receive::reproject(&cli),
        Cmd::Status { local_id } => {
            let c = open_client(&cli, false).await?;
            let ticket = whatsapp_api::model::send::SendTicket {
                local_id: local_id.parse::<LocalMessageId>()?,
                client_request_id: ClientRequestId::new("lookup")?,
                wire_id: None,
                accepted_at: Default::default(),
            };
            let st = c.message_status(&ticket).await?;
            println!(
                "{}",
                serde_json::to_string_pretty(&st)
                    .map_err(|e| Error::invalid("status", e.to_string()))?
            );
            c.shutdown().await;
            Ok(())
        }
        Cmd::Cancel { local_id } => {
            let c = open_client(&cli, false).await?;
            let id = local_id.parse::<LocalMessageId>()?;
            let result = c.cancel_send(id).await;
            c.shutdown().await;
            if result? {
                println!("cancelled: {id} (queued intent will not be transmitted)");
                Ok(())
            } else {
                Err(Error::invalid("local_id", "unknown local message id"))
            }
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::TwoFactor {
            set_pin,
            disable,
            email,
        } => {
            use whatsapp_api::transport::two_factor::{TwoFactorChange, queue_set};
            let c = open_client(&cli, false).await?;
            // Read the PIN the way the registration path reads an OTP: from
            // redirected stdin, never a command-line argument, never echoed.
            let pin = if *set_pin {
                use std::io::Read;
                let mut typed = Zeroizing::new(String::new());
                std::io::stdin()
                    .take(64)
                    .read_to_string(&mut typed)
                    .map_err(|_| Error::invalid("two_factor", "cannot read the PIN from stdin"))?;
                Some(Zeroizing::new(typed.trim().to_owned()))
            } else if *disable {
                Some(Zeroizing::new(String::new()))
            } else {
                None
            };
            if pin.is_none() && email.is_none() {
                return Err(Error::invalid(
                    "two_factor",
                    "pass --set-pin, --disable or --email",
                ));
            }
            let id = queue_set(
                c.store(),
                &TwoFactorChange {
                    code: pin.as_deref().map(|p| p.as_str()),
                    email: email.as_deref(),
                },
            )?;
            println!(
                "two-factor: {} queued (action {id}); a session transmits it",
                if *disable {
                    "removal"
                } else if *set_pin {
                    "new PIN"
                } else {
                    "recovery address"
                }
            );
            Ok(())
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::PushName { name } => {
            let c = open_client(&cli, false).await?;
            let store = c.store();
            let own = whatsapp_api::transport::inbox::own_identities(store)?;
            let device_index = own.0.as_ref().map_or(0, |j| j.device);
            let registered: std::collections::BTreeSet<u32> =
                [u32::from(device_index)].into_iter().collect();
            let id = whatsapp_api::transport::app_state_sync::queue_push_name_patch(
                store,
                device_index,
                0,
                &registered,
                whatsapp_api::model::time::Timestamp::now().0,
                name,
            )?;
            whatsapp_api::transport::presence::queue_push_name(store, name)?;
            println!(
                "push-name: pushNameSetting patch queued in critical_block (action {id}) and the name presence queued; a session such as `listen` transmits both"
            );
            Ok(())
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::About { text } => {
            let c = open_client(&cli, false).await?;
            let id = whatsapp_api::transport::about::queue_set(c.store(), text)?;
            println!("about: change queued (action {id}); a session transmits it");
            Ok(())
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::ProfilePicture { cmd } => {
            let c = open_client(&cli, false).await?;
            use whatsapp_api::transport::profile_picture;
            let id = match cmd {
                ProfilePictureCmd::Set { path } => {
                    let bytes = std::fs::read(path).map_err(|e| {
                        Error::invalid("profile_picture", format!("{}: {e}", path.display()))
                    })?;
                    profile_picture::queue_set(c.store(), bytes)?
                }
                ProfilePictureCmd::Get { jid } => {
                    profile_picture::queue_get(c.store(), &Jid::parse(jid)?)?
                }
            };
            println!("profile-picture: queued (action {id}); a session transmits it");
            Ok(())
        }
        #[cfg(feature = "experimental-transport")]
        Cmd::StatusViewers { status } => {
            let c = open_client(&cli, false).await?;
            let rows =
                whatsapp_api::transport::status_receipts::list(c.store(), status.as_deref())?;
            let likes =
                whatsapp_api::transport::status_receipts::list_likes(c.store(), status.as_deref())?;
            // Last nine characters, the same masking `group list` uses.
            fn tail(jid: &Jid) -> String {
                jid.to_string()
                    .chars()
                    .rev()
                    .take(9)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect()
            }
            if cli.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({ "receipts": rows, "likes": likes })
                    )
                    .map_err(|_| Error::invalid("status_viewers", "cannot render JSON"))?
                );
            } else {
                println!(
                    "status viewers: {} receipt(s), {} like(s)",
                    rows.len(),
                    likes.len()
                );
                for row in &rows {
                    println!("  {} …{} {:?}", row.status_id, tail(&row.viewer), row.kind);
                }
                for like in &likes {
                    println!(
                        "  {} …{} liked {}",
                        like.status_id,
                        tail(&like.by),
                        like.emoji.as_deref().unwrap_or("(removed)")
                    );
                }
            }
            Ok(())
        }
        Cmd::Events {
            poll_images_at,
            album_at,
            revision_at,
            call_history,
            matched_calls,
            quoted_calls,
            recent_statuses,
            summary,
            consumer,
            limit,
            ack,
        } => {
            let consumer = ConsumerId::new(consumer.clone())?;
            let c = open_client(&cli, false).await?;
            if let Some(cursor) = *poll_images_at {
                use whatsapp_api::store::revision::PollImageSummary;
                let result = c
                    .store()
                    .run_blocking(move |s| {
                        s.read(|tx| PollImageSummary::read(tx, EventCursor(cursor)))
                    })
                    .await?;
                if cli.json {
                    println!(
                        "{}",
                        serde_json::to_string(&result)
                            .map_err(|_| Error::invalid("poll", "cannot encode image summary"))?
                    );
                } else if let Some(summary) = result {
                    println!(
                        "{} of {} options matched across {} attachments",
                        summary.matched, summary.options, summary.attachments
                    );
                } else {
                    println!("No displayable image poll");
                }
                return Ok(());
            }
            if let Some(cursor) = *album_at {
                use whatsapp_api::store::revision::AlbumSummary;
                let result = c
                    .store()
                    .run_blocking(move |s| s.read(|tx| AlbumSummary::read(tx, EventCursor(cursor))))
                    .await?;
                if cli.json {
                    println!(
                        "{}",
                        serde_json::to_string(&result)
                            .map_err(|_| Error::invalid("album", "cannot encode summary"))?
                    );
                } else if let Some(summary) = result {
                    println!(
                        "{} images, {} videos, {} edited captions, {} revoked",
                        summary.images, summary.videos, summary.edited_captions, summary.revoked
                    );
                } else {
                    println!("No displayable album");
                }
                return Ok(());
            }
            if let Some(cursor) = *revision_at {
                use whatsapp_api::store::revision::MessageRevision;
                let result = c
                    .store()
                    .run_blocking(move |s| {
                        s.read(|tx| {
                            Ok(MessageRevision::read(tx, EventCursor(cursor))?.map(|row| {
                                serde_json::json!({
                                    "kind": if row.poll_question { "poll_question" } else if row.media.is_some() { "caption" } else { "text" },
                                    "edits": row.edits,
                                    "revision_cursor": row.cursor.0
                                })
                            }))
                        })
                    })
                    .await?;
                if cli.json {
                    println!("{}", result.unwrap_or(serde_json::Value::Null));
                } else if let Some(summary) = result {
                    println!(
                        "{} accepted edits through revision cursor {}",
                        summary["edits"], summary["revision_cursor"]
                    );
                } else {
                    println!("No displayable revision");
                }
                return Ok(());
            }
            let engine = c.events(consumer.clone());
            let after: EventCursor = engine.acknowledged_cursor().await?;
            if *matched_calls {
                use whatsapp_api::store::call_history::MatchedCallSummary;
                let limit = *limit;
                let rows = c
                    .store()
                    .run_blocking(move |s| {
                        s.read(|tx| MatchedCallSummary::read(tx, &consumer, after, limit))
                    })
                    .await?;
                if cli.json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&rows)
                            .map_err(|_| Error::invalid("event", "cannot encode matched calls"))?
                    );
                } else {
                    println!("Matched local calls: {}", rows.len());
                }
                return Ok(());
            }
            if *call_history || *quoted_calls {
                use whatsapp_api::store::call_history::CallHistoryView;
                let view = if *quoted_calls {
                    CallHistoryView::Quotes
                } else {
                    CallHistoryView::Candidates
                };
                let limit = *limit;
                let rows = c
                    .store()
                    .run_blocking(move |s| s.read(|tx| view.read(tx, &consumer, after, limit)))
                    .await?;
                if cli.json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&rows)
                            .map_err(|_| Error::invalid("event", "cannot encode call history"))?
                    );
                } else if *quoted_calls {
                    println!("Quoted call snapshots: {}", rows.len());
                } else {
                    println!("Call history candidates: {}", rows.len());
                }
                return Ok(());
            }
            if *recent_statuses {
                use whatsapp_api::model::time::Timestamp;
                let limit = *limit;
                let page = c
                    .store()
                    .run_blocking(move |s| {
                        s.read(|tx| {
                            let now = Timestamp(whatsapp_api::transport::clock::status_now(
                                tx,
                                Timestamp::now().0,
                            )?);
                            whatsapp_api::transport::status_receipts::recent_status_page(
                                tx, &consumer, after, limit, now,
                            )
                        })
                    })
                    .await?;
                let rows = page.messages;
                if cli.json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&rows).map_err(|_| Error::invalid(
                            "event",
                            "cannot encode status messages"
                        ))?
                    );
                } else {
                    println!("Recent status broadcasts: {}", rows.len());
                }
                eprintln!(
                    "{} events after cursor {}; has_more={}",
                    page.scanned, after.0, page.has_more
                );
                drop(engine);
                c.shutdown().await;
                return Ok(());
            }
            let batch = engine.next_batch(after, *limit).await?;
            if *summary && cli.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&events_summary(&consumer, after, &batch))
                        .map_err(|err| Error::invalid("event", err.to_string()))?
                );
            } else {
                for e in &batch.events {
                    if *summary {
                        println!("event: {}", e.event.kind());
                        continue;
                    }
                    println!(
                        "{}",
                        serde_json::to_string(e)
                            .map_err(|err| Error::invalid("event", err.to_string()))?
                    );
                }
            }
            eprintln!(
                "{} events after cursor {}; has_more={}",
                batch.events.len(),
                after.0,
                batch.has_more
            );
            if *ack && !batch.events.is_empty() {
                engine.ack(batch.ack_cursor).await?;
                eprintln!("acknowledged through {}", batch.ack_cursor.0);
            }
            drop(engine);
            c.shutdown().await;
            Ok(())
        }
    }
}

/// Default `events --limit`; `GET /v1/events/summary` always uses it.
const EVENTS_LIMIT: u32 = 50;

/// `events --summary --json` and the `GET /v1/events/summary` body: the kinds
/// after the consumer's acknowledged cursor, in journal order. No message
/// content, chat, sender or message ID.
fn events_summary(
    consumer: &ConsumerId,
    after: EventCursor,
    batch: &whatsapp_api::sync::EventBatch,
) -> serde_json::Value {
    serde_json::json!({
        "consumer": consumer.as_str(),
        "after_cursor": after.0,
        "ack_cursor": batch.ack_cursor.0,
        "has_more": batch.has_more,
        "kinds": batch.events.iter().map(|e| e.event.kind()).collect::<Vec<_>>(),
    })
}

fn master_key_bytes(key: &MasterKey) -> Zeroizing<Vec<u8>> {
    // `MasterKey` only exposes hex through the CLI; keep the copy zeroized.
    Zeroizing::new(key.to_hex_bytes())
}

fn message_reference(
    peer: &Jid,
    id: &str,
    ours: bool,
    participant: Option<&str>,
) -> Result<whatsapp_api::model::message::MessageRef, Error> {
    use whatsapp_api::model::{
        ids::{DeviceAddress, MessageId},
        message::{Direction, MessageKey, MessageRef},
    };
    let sender = if peer.server == whatsapp_api::model::jid::Server::Group {
        if ours {
            if participant.is_some() {
                return Err(Error::invalid(
                    "participant",
                    "--ours derives the frozen own group identity",
                ));
            }
            None
        } else {
            let sender = Jid::parse(participant.ok_or_else(|| {
                Error::invalid(
                    "participant",
                    "incoming group target requires --participant <PN-or-LID-JID>",
                )
            })?)?;
            if !sender.is_user_like() || sender.agent != 0 {
                return Err(Error::invalid(
                    "participant",
                    "must be a user PN/LID identity without an agent component",
                ));
            }
            Some(DeviceAddress::from_jid(&sender)?)
        }
    } else {
        if participant.is_some() {
            return Err(Error::invalid(
                "participant",
                "only incoming group targets take --participant",
            ));
        }
        if ours {
            None
        } else {
            Some(DeviceAddress::from_jid(peer)?)
        }
    };
    Ok(MessageRef {
        key: MessageKey {
            chat: ChatId::from_jid(peer)?,
            sender,
            direction: if ours {
                Direction::Outgoing
            } else {
                Direction::Incoming
            },
            id: MessageId::new(id)?,
        },
    })
}

#[tokio::main]
async fn main() -> ExitCode {
    let matches = <Cli as clap::CommandFactory>::command().get_matches();
    let mut cli = match <Cli as clap::FromArgMatches>::from_arg_matches(&matches) {
        Ok(cli) => cli,
        Err(e) => e.exit(),
    };
    if let Err(e) = cli.apply_profile(&matches) {
        eprintln!("error: {e}");
        return ExitCode::from(2);
    }
    // Without RUST_LOG, show warnings and the one-line-per-stanza `incoming`
    // report. The empty default used to hide both, so a session that received
    // nothing looked exactly like one that received and dropped something.
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                tracing_subscriber::EnvFilter::new("warn,whatsapp_api::incoming=info")
            }),
        )
        .with_writer(std::io::stderr)
        .init();
    match run(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            match e {
                Error::Unsupported { .. } | Error::ProfileIncomplete { .. } => ExitCode::from(3),
                Error::NotRegistered | Error::RegistrationActionRequired(_) => ExitCode::from(4),
                Error::WrongStorageKey => ExitCode::from(5),
                _ => ExitCode::FAILURE,
            }
        }
    }
}

#[cfg(test)]
mod accounts_tests {
    use super::*;

    #[test]
    fn user_agent_override_must_name_a_build() {
        let mut config = serde_json::json!({
            "client": {"user_agent": "WhatsApp/2.26.37.70 x", "profile_id": "fixed-lab-id"}
        });
        apply_user_agent(
            &mut config,
            "WhatsApp/2.26.43.72 Android/unknown Device/unknown-unknown",
        )
        .unwrap();
        assert_eq!(
            config["client"]["user_agent"],
            "WhatsApp/2.26.43.72 Android/unknown Device/unknown-unknown"
        );
        // The lab profile id is a fixed local selector, not a build name.
        assert_eq!(config["client"]["profile_id"], "fixed-lab-id");
        assert!(apply_user_agent(&mut config, "WhatsApp/2.26.43").is_err());
        assert!(apply_user_agent(&mut config, "curl/8").is_err());
    }

    #[test]
    fn only_registration_begin_creates_a_store() {
        assert!(registration_creates_store(&RegCmd::Begin {
            country: 1,
            phone: "5550100001".into(),
            method: Method::Sms,
        }));
        for cmd in [RegCmd::Status, RegCmd::Reconcile, RegCmd::Reset] {
            assert!(!registration_creates_store(&cmd));
        }
    }

    /// A number already configured by a saved profile is refused before any
    /// key, config or store is written: one number keeps one store.
    #[test]
    fn accounts_new_refuses_a_number_another_profile_configures() {
        let temp_dir = tempfile::TempDir::new().unwrap();
        let profiles_dir = temp_dir.path().join("profiles");
        std::fs::create_dir_all(&profiles_dir).unwrap();
        let config = temp_dir.path().join("existing-request.json");
        std::fs::write(
            &config,
            r#"{"phone":{"country_code":1,"national_number":"5551234567"}}"#,
        )
        .unwrap();
        profiles::save(
            &profiles_dir,
            "existing",
            &profiles::Profile {
                store: temp_dir.path().join("existing.redb"),
                account: "signup-existing".into(),
                config: Some(config),
                key_env: "WHATSAPP_API_MASTER_KEY_EXISTING".into(),
            },
        )
        .unwrap();
        // A malformed profile beside it must not hide it.
        std::fs::write(profiles_dir.join("broken.json"), b"{not json").unwrap();
        let accounts = temp_dir.path().join("accounts");
        let configured = PhoneNumber::new(1, "555-123-4567").unwrap();
        assert_eq!(
            number_configured_by(&profiles_dir, &accounts.join("new"), &configured)
                .unwrap()
                .as_deref(),
            Some("profile `existing`")
        );
        let other = PhoneNumber::new(1, "5557654321").unwrap();
        assert_eq!(
            number_configured_by(&profiles_dir, &accounts.join("new"), &other).unwrap(),
            None
        );
        // A config used only with --config, in a sibling account directory.
        std::fs::create_dir_all(accounts.join("old")).unwrap();
        std::fs::write(
            accounts.join("old/request.json"),
            r#"{"phone":{"country_code":1,"national_number":"5557654321"}}"#,
        )
        .unwrap();
        assert!(
            number_configured_by(&profiles_dir, &accounts.join("new"), &other)
                .unwrap()
                .is_some_and(|by| by.ends_with("request.json"))
        );
        // Any file name, and a lab directory beside `accounts` (review L7).
        let third = PhoneNumber::new(1, "5550100003").unwrap();
        assert_eq!(
            number_configured_by(&profiles_dir, &accounts.join("new"), &third).unwrap(),
            None
        );
        std::fs::create_dir_all(temp_dir.path().join("signup-json-x")).unwrap();
        std::fs::write(
            temp_dir.path().join("signup-json-x/request-corrected.json"),
            r#"{"phone":{"country_code":1,"national_number":"5550100003"}}"#,
        )
        .unwrap();
        assert!(
            number_configured_by(&profiles_dir, &accounts.join("new"), &third)
                .unwrap()
                .is_some_and(|by| by.ends_with("request-corrected.json"))
        );
        let cli = Cli {
            store: temp_dir.path().join("test.redb"),
            account: "test".into(),
            key_env: "TEST_KEY".into(),
            profile: None,
            profiles_dir: profiles_dir.clone(),
            json: false,
            cmd: Cmd::Accounts {
                cmd: AccountsCmd::List,
            },
            loaded_profile: None,
        };
        let account_dir = temp_dir.path().join("second");
        let error = accounts_new(
            &cli,
            "second",
            1,
            "5551234567",
            &temp_dir.path().join("unused.zip"),
            None,
            Some(&account_dir),
            &Method::Sms,
        )
        .unwrap_err();
        assert!(error.to_string().contains("already configures"), "{error}");
        assert!(!account_dir.exists(), "nothing written");
    }

    #[test]
    fn accounts_new_creates_files_and_refuses_twice() {
        let temp_dir = tempfile::TempDir::new().unwrap();
        let account_dir = temp_dir.path().join("test_account");
        let profiles_dir = temp_dir.path().join("profiles");
        std::fs::create_dir_all(&profiles_dir).unwrap();

        let cli = Cli {
            store: temp_dir.path().join("test.redb"),
            account: "test".into(),
            key_env: "TEST_KEY".into(),
            profile: None,
            profiles_dir: profiles_dir.clone(),
            json: false,
            cmd: Cmd::Accounts {
                cmd: AccountsCmd::List,
            },
            loaded_profile: None,
        };

        let material_path = temp_dir.path().join("fake.zip");
        std::fs::write(&material_path, b"fake zip").unwrap();

        let result1 = accounts_new(
            &cli,
            "test_profile",
            1,
            "5551234567",
            &material_path,
            None,
            Some(&account_dir),
            &Method::Sms,
        );
        assert!(result1.is_err());
        // Bad material fails before anything is written, so a corrected
        // retry is not refused as "already exists".
        assert!(!account_dir.exists());

        let result2 = accounts_new(
            &cli,
            "test_profile",
            1,
            "5551234567",
            &material_path,
            None,
            None,
            &Method::Sms,
        );
        assert!(result2.is_err());
        // The default directory (relative to the working directory, the
        // crate source tree under `cargo test`) must not be created either.
        assert!(!std::path::Path::new("lab/accounts/test_profile").exists());
    }

    #[test]
    #[cfg(feature = "experimental-transport")]
    fn account_access_distinguishes_restriction_from_retired_client() {
        assert_eq!(account_access(Some("refused"), Some(403)), "restricted");
        assert_eq!(
            account_access(Some("refused"), Some(405)),
            "client_version_retired"
        );
        assert_eq!(
            account_access(Some("refused"), Some(500)),
            "refused_unknown"
        );
        assert_eq!(account_access(Some("refused"), None), "refused_unknown");
        assert_eq!(account_access(Some("success"), Some(403)), "unknown");
        assert_eq!(account_access(None, Some(403)), "unknown");
    }

    #[test]
    fn accounts_status_shows_locked_for_unset_env() {
        let temp_dir = tempfile::TempDir::new().unwrap();
        let profiles_dir = temp_dir.path().join("profiles");
        std::fs::create_dir_all(&profiles_dir).unwrap();

        let profile_path = profiles_dir.join("test.json");
        let profile = profiles::Profile {
            store: temp_dir.path().join("test.redb"),
            account: "test".into(),
            config: None,
            key_env: "UNDEFINED_ENV_VAR_12345".into(),
        };
        std::fs::write(&profile_path, serde_json::to_string(&profile).unwrap()).unwrap();

        let cli = Cli {
            store: temp_dir.path().join("test.redb"),
            account: "test".into(),
            key_env: "TEST_KEY".into(),
            profile: None,
            profiles_dir: profiles_dir.clone(),
            json: false,
            cmd: Cmd::Accounts {
                cmd: AccountsCmd::Status { name: None },
            },
            loaded_profile: None,
        };

        let result = accounts_status(&cli, Some("test"));
        assert!(result.is_ok());
    }
}

#[cfg(test)]
mod openapi_coverage {
    use clap::CommandFactory;
    use serde_json::Value;
    use std::collections::HashSet;

    use super::Cli;

    fn collect_cli_commands(cmd: &clap::Command, prefix: Vec<String>) -> Vec<String> {
        let mut commands = Vec::new();
        let subcommands: Vec<_> = cmd.get_subcommands().collect();

        if subcommands.is_empty() {
            let mut path = vec!["whatsapp-cli".to_string()];
            path.extend(prefix);
            commands.push(path.join(" "));
        } else {
            for subcmd in subcommands {
                if subcmd.get_name() != "help" {
                    let mut new_prefix = prefix.clone();
                    new_prefix.push(subcmd.get_name().to_string());
                    commands.extend(collect_cli_commands(subcmd, new_prefix));
                }
            }
        }

        commands
    }

    #[test]
    fn every_cli_command_is_documented_in_openapi() {
        let cmd = Cli::command();
        let cli_commands = collect_cli_commands(&cmd, vec![]);
        let cli_set: HashSet<_> = cli_commands.iter().cloned().collect();

        let doc: Value = serde_json::from_str(include_str!("../../../docs/api/openapi.json"))
            .expect("docs/api/openapi.json is valid JSON");

        let mut documented = HashSet::new();
        if let Some(paths) = doc["paths"].as_object() {
            for path_item in paths.values() {
                if let Some(path_obj) = path_item.as_object() {
                    for op in path_obj.values() {
                        if let Some(x_cli) = op.get("x-cli").and_then(|v| v.as_str()) {
                            documented.insert(x_cli.to_string());
                        }
                    }
                }
            }
        }

        let mut missing: Vec<_> = cli_set
            .iter()
            .filter(|cmd| !documented.contains(*cmd))
            .collect();
        missing.sort();

        if !missing.is_empty() {
            let mut msg = String::from("undocumented CLI commands:\n");
            for cmd in missing {
                msg.push_str(&format!("  {cmd}\n"));
            }
            msg.push_str("add the operation to docs/api/openapi.json (see docs/api/README.md)");
            panic!("{}", msg);
        }
    }

    #[test]
    #[cfg(feature = "experimental-transport")]
    fn every_documented_command_exists() {
        let cmd = Cli::command();
        let cli_commands = collect_cli_commands(&cmd, vec![]);
        let cli_set: HashSet<_> = cli_commands.iter().cloned().collect();

        assert!(!cli_set.is_empty(), "leaf command count must be > 0");

        let doc: Value = serde_json::from_str(include_str!("../../../docs/api/openapi.json"))
            .expect("docs/api/openapi.json is valid JSON");

        let mut documented = HashSet::new();
        if let Some(paths) = doc["paths"].as_object() {
            for path_item in paths.values() {
                if let Some(path_obj) = path_item.as_object() {
                    for op in path_obj.values() {
                        if let Some(x_cli) = op.get("x-cli").and_then(|v| v.as_str()) {
                            documented.insert(x_cli.to_string());
                        }
                    }
                }
            }
        }

        let mut undeclared: Vec<_> = documented
            .iter()
            .filter(|cmd| !cli_set.contains(*cmd))
            .collect();
        undeclared.sort();

        if !undeclared.is_empty() {
            let mut msg = String::from("documented commands that do not exist:\n");
            for cmd in undeclared {
                msg.push_str(&format!("  {cmd}\n"));
            }
            panic!("{}", msg);
        }
    }
}

#[cfg(test)]
mod group_reference_cli_tests {
    use super::*;
    #[test]
    fn recent_statuses_is_a_read_only_batch_filter() {
        assert!(
            Cli::try_parse_from(["whatsapp-cli", "events", "--recent-statuses", "--json"]).is_ok()
        );
        for flag in ["--ack", "--summary", "--call-history", "--quoted-calls"] {
            assert!(
                Cli::try_parse_from(["whatsapp-cli", "events", "--recent-statuses", flag]).is_err()
            );
        }
    }
    #[test]
    fn revision_inspection_is_exclusive_and_read_only() {
        let poll = ["whatsapp-cli", "events", "--poll-images-at", "1"];
        assert!(Cli::try_parse_from(poll.into_iter().chain(["--json"])).is_ok());
        for flag in ["--album-at=1", "--revision-at=1"] {
            assert!(Cli::try_parse_from(poll.into_iter().chain([flag])).is_err());
        }
        let album = ["whatsapp-cli", "events", "--album-at", "1"];
        assert!(Cli::try_parse_from(album.into_iter().chain(["--json"])).is_ok());
        assert!(Cli::try_parse_from(["whatsapp-cli", "events", "--album-at", "0"]).is_err());
        assert!(Cli::try_parse_from(album.into_iter().chain(["--revision-at=1"])).is_err());
        let args = ["whatsapp-cli", "events", "--revision-at", "1"];
        assert!(Cli::try_parse_from(args.into_iter().chain(["--json"])).is_ok());
        assert!(Cli::try_parse_from(["whatsapp-cli", "events", "--revision-at", "0"]).is_err());
        for flag in [
            "--ack",
            "--summary",
            "--matched-calls",
            "--call-history",
            "--quoted-calls",
            "--recent-statuses",
            "--limit=1",
            "--consumer=other",
        ] {
            assert!(Cli::try_parse_from(args.into_iter().chain([flag])).is_err());
            assert!(Cli::try_parse_from(album.into_iter().chain([flag])).is_err());
            assert!(Cli::try_parse_from(poll.into_iter().chain([flag])).is_err());
        }
    }
    #[test]
    fn matched_call_inspection_is_exclusive_and_read_only() {
        assert!(
            Cli::try_parse_from(["whatsapp-cli", "events", "--matched-calls", "--json"]).is_ok()
        );
        for flag in [
            "--ack",
            "--summary",
            "--call-history",
            "--quoted-calls",
            "--recent-statuses",
        ] {
            assert!(
                Cli::try_parse_from(["whatsapp-cli", "events", "--matched-calls", flag]).is_err()
            );
        }
    }

    #[test]
    fn call_history_inspection_never_acknowledges_or_overrides_summary() {
        assert!(
            Cli::try_parse_from(["whatsapp-cli", "events", "--quoted-calls", "--json"]).is_ok()
        );
        for flag in ["--ack", "--summary", "--call-history"] {
            assert!(
                Cli::try_parse_from(["whatsapp-cli", "events", "--quoted-calls", flag]).is_err()
            );
        }
        assert!(
            Cli::try_parse_from(["whatsapp-cli", "events", "--call-history", "--json"]).is_ok()
        );
        for flag in ["--ack", "--summary"] {
            assert!(
                Cli::try_parse_from(["whatsapp-cli", "events", "--call-history", flag]).is_err()
            );
        }
    }

    #[test]
    fn keep_participant_and_preview_flags_do_not_conflict_with_target_direction() {
        let cli = Cli::try_parse_from([
            "whatsapp-cli",
            "keep",
            "--chat",
            "123@g.us",
            "--id",
            "M1",
            "--participant",
            "222@lid",
            "--undo",
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(
            cli.cmd,
            Cmd::Keep {
                participant: Some(_),
                ours: false,
                undo: true,
                dry_run: true,
                ..
            }
        ));
        assert!(
            Cli::try_parse_from([
                "whatsapp-cli",
                "keep",
                "--chat",
                "123@g.us",
                "--id",
                "M1",
                "--participant",
                "222@lid",
                "--ours",
            ])
            .is_err()
        );
    }
    #[test]
    fn group_references_require_the_participant_and_keep_ours_distinct() {
        let chat = Jid::parse("120363000000000001@g.us").unwrap();
        assert!(message_reference(&chat, "M1", false, None).is_err());
        let key = message_reference(&chat, "M1", false, Some("222222222222222:3@lid")).unwrap();
        assert_eq!(
            key.key.sender.unwrap().to_jid(),
            Jid::parse("222222222222222:3@lid").unwrap()
        );
        let ours = message_reference(&chat, "M1", true, None).unwrap();
        assert!(ours.key.sender.is_none());
        assert!(message_reference(&chat, "M1", true, Some("222222222222222@lid")).is_err());
        assert!(message_reference(&chat, "M1", false, Some("123@g.us")).is_err());
        let agent = Jid::new_ad(
            "222222222222222".to_owned(),
            1,
            3,
            whatsapp_api::model::jid::Server::Lid,
        )
        .unwrap();
        assert!(message_reference(&chat, "M1", false, Some(&agent.to_string())).is_err());
        let direct = Jid::parse("15555550100@s.whatsapp.net").unwrap();
        assert!(message_reference(&direct, "M1", false, Some("222222222222222@lid")).is_err());
        assert!(message_reference(&direct, "M1", false, None).is_ok());
        assert!(
            Cli::try_parse_from([
                "whatsapp-cli",
                "reply",
                "--chat",
                "123@g.us",
                "--id",
                "M1",
                "--text",
                "reply",
                "--ours",
                "--participant",
                "222@lid"
            ])
            .is_err()
        );
    }
}

#[cfg(all(test, feature = "experimental-transport"))]
mod privacy_set_cli_tests {
    use super::*;
    #[test]
    fn account_privacy_set_requires_confirmation_and_live_permission() {
        // Neither flag: parsed, but the handler rejects it before touching a store.
        let cli = Cli::try_parse_from(["whatsapp-cli", "account-privacy-set", "--value", "none"])
            .unwrap();
        assert!(matches!(
            cli.cmd,
            Cmd::AccountPrivacySet {
                confirm: false,
                allow_live_request: false,
                ..
            }
        ));
        // One flag without the other is a clap error, so permission cannot be
        // granted implicitly.
        assert!(
            Cli::try_parse_from([
                "whatsapp-cli",
                "account-privacy-set",
                "--value",
                "none",
                "--confirm",
            ])
            .is_err()
        );
        assert!(
            Cli::try_parse_from([
                "whatsapp-cli",
                "account-privacy-set",
                "--value",
                "none",
                "--allow-live-request",
            ])
            .is_err()
        );
        let cli = Cli::try_parse_from([
            "whatsapp-cli",
            "account-privacy-set",
            "--value",
            "on_standard",
            "--confirm",
            "--allow-live-request",
        ])
        .unwrap();
        assert!(matches!(
            cli.cmd,
            Cmd::AccountPrivacySet {
                confirm: true,
                allow_live_request: true,
                ..
            }
        ));
    }
    #[test]
    fn pq_delete_needs_show_or_a_confirmed_queue() {
        // --queue alone, or without either acknowledgement, is a clap error.
        assert!(Cli::try_parse_from(["whatsapp-cli", "pq-delete", "--queue"]).is_err());
        assert!(
            Cli::try_parse_from(["whatsapp-cli", "pq-delete", "--queue", "--confirm"]).is_err()
        );
        assert!(
            Cli::try_parse_from([
                "whatsapp-cli",
                "pq-delete",
                "--confirm",
                "--allow-live-request"
            ])
            .is_err()
        );
        // show is read-only and conflicts with queueing.
        let cli = Cli::try_parse_from(["whatsapp-cli", "pq-delete", "--show"]).unwrap();
        assert!(matches!(cli.cmd, Cmd::PqDelete { show: true, .. }));
        assert!(
            Cli::try_parse_from([
                "whatsapp-cli",
                "pq-delete",
                "--show",
                "--queue",
                "--confirm",
                "--allow-live-request",
            ])
            .is_err()
        );
        let cli = Cli::try_parse_from([
            "whatsapp-cli",
            "pq-delete",
            "--queue",
            "--confirm",
            "--allow-live-request",
        ])
        .unwrap();
        assert!(matches!(
            cli.cmd,
            Cmd::PqDelete {
                queue: true,
                confirm: true,
                allow_live_request: true,
                ..
            }
        ));
    }
}

#[cfg(all(test, feature = "experimental-transport"))]
mod identity_change_preview_cli_tests {
    use super::*;
    #[test]
    fn session_preview_requires_selected_action() {
        assert!(Cli::try_parse_from(["whatsapp-cli", "actions", "--preview-session"]).is_err());
        let cli = Cli::try_parse_from([
            "whatsapp-cli",
            "actions",
            "--show",
            "fixture",
            "--preview-session",
        ])
        .unwrap();
        assert!(matches!(
            cli.cmd,
            Cmd::Actions {
                preview_session: true,
                show: Some(_)
            }
        ));
    }
    #[test]
    fn identity_change_preview_conflicts_with_saved_action_modes() {
        let args = [
            "whatsapp-cli",
            "peer-keys",
            "--chat",
            "15555550100@s.whatsapp.net",
            "--preview-identity-change",
        ];
        let parsed = Cli::try_parse_from(args).unwrap();
        assert!(matches!(
            parsed.cmd,
            Cmd::PeerKeys {
                preview_identity_change: true,
                ..
            }
        ));
        for conflict in ["--refresh", "--show"] {
            let mut conflicting = args.to_vec();
            conflicting.push(conflict);
            assert!(Cli::try_parse_from(conflicting).is_err());
        }
    }

    #[test]
    fn suggestion_modes_are_exclusive_and_cutoff_requires_counts() {
        let parse = |opts: &[&str]| {
            Cli::try_parse_from(
                ["whatsapp-cli", "group", "suggestions", "901@g.us"]
                    .into_iter()
                    .chain(opts.iter().copied()),
            )
        };
        assert!(parse(&["--counts", "--view-time-seconds", "-1"]).is_ok());
        assert!(parse(&["--reloaded"]).is_ok());
        assert!(parse(&["--bulk-preview"]).is_ok());
        assert!(parse(&["--bulk-preview", "--mark-viewed"]).is_err());
        assert!(parse(&["--management"]).is_ok());
        assert!(parse(&["--management", "--mark-viewed"]).is_err());
        assert!(parse(&["--mark-viewed"]).is_ok());
        for mode in ["--counts", "--cache", "--reloaded"] {
            assert!(parse(&["--mark-viewed", mode]).is_err());
        }
        assert!(parse(&["--view-time-seconds", "0"]).is_err());
        for pair in [
            ["--counts", "--cache"],
            ["--counts", "--reloaded"],
            ["--cache", "--reloaded"],
        ] {
            assert!(parse(&pair).is_err());
        }
    }
}
