# Messaging transport

The opt-in `experimental-transport` CLI feature now supports a comparison-build
connection, primary login and one durable direct text send. A live test received
server acknowledgement and operator-confirmed handset receipt. The operator
reported replying; two inbound messages have now been authenticated/decrypted.
Offline classification identified one extended-text reply and one protocol
`EPHEMERAL_SYNC_RESPONSE`, not two user replies.
Protocol delivery/read receipt handling remains unverified. Default
CLI `connect`/`send` and the ordinary outbox actor remain unconnected to this lab path.

## Implemented

- Canonical comparison-APK raw/direct endpoints, with bounded DNS/TCP connection
  establishment and no application retry or fallback loop.
- One `WA 06 03` header per connection, then three-byte big-endian frame lengths.
- Bounded fragmented/coalesced frame reads and complete frame writes.
- Connection epochs, operation deadlines, redacted I/O errors and socket closure
  after EOF, transport errors or canceled I/O. A partially written record is
  never retried on the same socket. Local oversize rejection performs no I/O.
- Certificate-verified classical handshake, primary login from the saved numeric
  registration login and Noise identity, and comparison-token stanza encoding.
- Recipient signed-prekey verification, pinned peer identity, upstream Signal
  encryption, atomic session/send-intent commit before I/O, and matching message
  acknowledgement persistence. No retries of refused or uncertain sends.

Wire choices come from the **2.26.37.70 comparison** mapping in
`transport/comparison.rs`; they do not change the pinned 2.26.36.75 profile's
evidence status. The default 65,535-byte body limit and 15/30-second deadlines
are configurable local limits, not claims about server requirements.
TLS-edge and pseudo-HTTP port-80 endpoints are explicitly rejected until their
wrappers are implemented, never silently downgraded.

Tests exercise exact wire bytes, a real loopback TCP round trip, coalesced
maximum-size frames, malformed/truncated input, stale epochs, cancellation,
deadlines and local validation. Additional tests cover real-signature certificate
checks, withheld login for an untrusted root, encrypted records, primary login
construction and a local Signal encrypt/decrypt round trip with APK padding.

## Explicit lab usage

Build `cargo build --locked -p whatsapp-cli --features experimental-transport`.
Use the same encrypted store, account, private registration JSON and master-key
environment as the completed registration. The optional message file is separate
from frozen registration inputs; it contains `to` (E.164 digits), `text`, and a
stable `request_id` (1–64 ASCII letters/digits/hyphens). Keep it private, mode 600.

```sh
whatsapp-cli --store <saved.redb> --account <account> lab-transport \
  --config <private-registration.json> --allow-live-request --login \
  --message <private-message.json>
```

Without `--login`, this checks only the server certificate. Without `--message`,
login sends no chat. Reusing an acknowledged message's request ID reports the
saved outcome without a connection; changing its recipient/text is rejected.
An uncertain/refused send is preserved and blocked, not re-encrypted or replayed.
The lab checkpoints retain encrypted key replies, pending stanzas, ciphertext,
intent and acknowledgement. Do not remove them to retry.

## Evidence and observed results (2026-09-18)

All APK offsets below are method-relative, for comparison **2.26.37.70**:

- `LX/1N7` constructor/A03/A04: protobuf handshake envelope, `WA 06 03`
  prologue, remote key/certificate verification and encrypted client finish.
  `LX/Aw1.<clinit>` provides the committed `WhatsAppLongTerm1` root.
- `LX/1NZ.A06` at 0x000e–0x001c hashes the first ephemeral only. There is no
  empty payload hash after ClientHello. Standard `snow::HandshakeState` adds
  that hash; its first live attempt failed decryption. `transport/classic.rs`
  reproduces APK sequencing using existing X25519/AES-GCM primitives from snow's
  resolver, SHA-256 and HKDF. No certificate check was relaxed.
- `LX/1LC.AAU` 0x003e–0x0068 supplies numeric identity; `LX/1Ed.AAU`
  0x0032–0x0150 and 0x03fa–0x0478 supply Android/version/locale. `LX/1IC.AAU`
  supplies passive/short-connect/reason. Unknown hardware fields are omitted,
  not fabricated. This minimal 34-byte login received `success` live.
- `LX/0y0.A00` 0x1786–0x193a constructs `iq/get`, `xmlns=encrypt`,
  `key/user/jid`. One live result supplied identity, signed key and one-time key.
- `LX/0jc.A0Q` calls `LX/Cb1.A00` before encryption; the latter appends 1–16
  copies of a random padding-count byte. `LX/C6f.A00` parses `enc`, `v=2`,
  `type=pkmsg/msg`. The comparison token dictionary comes from the committed
  APK bundle, separately packaged as a library fixture.
- The first direct encrypted text received matching `ack`, `class=message`,
  with no `error`. The same request was then replay-tested locally: no network
  connection and no second send. Recipient and keys are intentionally omitted.

Wire message IDs currently use random 128-bit uppercase hex: a locally chosen
opaque identifier whose acceptance was observed, not a recovered APK ID recipe.

## Remaining work

The initial path targets the specified recipient's primary phone JID only.
Companion-device discovery/fanout, general LID routing, robust session
reconciliation and post-quantum (Kyber) prekeys remain incomplete; continuous
inbound processing, delivery/read receipts, legacy prekey replenishment and the
ordinary outbox/runtime integration are implemented and documented below. The classic
branch worked in this experiment; this does not prove hybrid modes unnecessary.

The low-level frame API is for encoded handshake/encrypted records, not plaintext
chat or raw credentials. It serializes operations through one mutable connection;
a long-lived concurrent reader/writer actor remains future integration work.

## Bounded inbound capture and offline decryption

Using the same saved account/store/key environment:

```sh
whatsapp-cli --store <saved.redb> --account <account> lab-transport \
  --config <private-registration.json> --allow-live-request --login --receive
whatsapp-cli --store <saved.redb> --account <account> lab-inbox
```

Receive mode conflicts with sending a message. After login it sends one
`iq/set xmlns=passive` with an `active` child (comparison `LX/Avw.A00`,
called with true by primary ConnectionThread `LX/0iS.A0e`). It correlates the
result while persisting every incoming frame, including frames before the result
and on timeout. It captures at most 64 stanzas within a 30-second window.
Primary direct messages already authenticated and committed by `lab-inbox`
receive delivery receipts on redelivery. Supported incoming delivery/read
receipts receive `ack/class=receipt` (comparison `LX/Cns.A00/A05`). These are
not our read/opened receipts. Raw captures alone never qualify for message
delivery receipts; unsupported routing and notification handling stay untouched.
Each confirmation is reserved before writing, with no automatic retry. A written
confirmation is not proof the server processed it. The client then disconnects.
`lab-inbox` makes no network requests. It decrypts `enc/v=2/type=msg` only with an
existing pinned session; unsupported envelopes remain captured without guessing.
The two live messages arrived from primary LID senders with explicit `sender_pn`
attributes. Comparison `LX/CmF.A01` at 0x0096–00c6 parses this attribute as a
`PhoneUserJid`. We use that mapping only to select an existing pinned PN session;
successful Signal authentication is still required. No global LID map is inferred.

Decrypted protobuf and updated ratchet are committed in one transaction, with a
session comparison guard and sender/message-ID deduplication. Plaintext is not
printed. Live processing decrypted two messages (47 and 73 protobuf bytes), and
a second offline invocation skipped both. Tests cover reply authentication,
tampering, changed identity, duplicate ciphertext, invalid padding, routing and
mutually exclusive CLI modes. Inbox text rendering, new inbound prekey sessions,
general multi-device/LID routing and immediate delivery after decryption remain
future work. The bounded receive path can now confirm previously committed
primary direct messages as described above.

### Saved-payload inspection

`lab-inbox --inspect` inspects already decrypted checkpoints locally without
advancing ratchets or printing text/identifiers. The observed 73-byte payload has
Message fields 6 and 35; nested extended-text fields are 1, 10, 17 and 29. The
47-byte payload has Message field 12 and ProtocolMessage type 4. Comparison
`LX/BXF.dynamicMethod` 0x0578 supplies the Message schema (extended text=6,
protocol=12); `LX/BXE.dynamicMethod` 0x01c4 supplies the protocol schema (type=2).
`LX/C1B.<clinit>` 0x0028–003c maps 4 to `EPHEMERAL_SYNC_RESPONSE`. Inspection
reports unknown fields numerically rather than inventing their meaning. The
protocol payload is not a second user-authored reply.

## Image sending (comparison lab)

### View-once image extension

Set `view_once: true` alongside `image` in the private message JSON. Text and
voice-note combinations are currently rejected. The flag is bound into the
saved intent fingerprint, so toggling it cannot repurpose an existing send ID.
Comparison `LX/BWp.dynamicMethod` maps `viewOnce` to image field 25;
`LX/D7s.AD8` 0x007a–00d8 sets it and constructs the V2 wrapper in its wrapped
branch. `LX/BXF` maps that wrapper to field 55 and `LX/BM5` embeds Message at
field 1. Tests include an independent byte fixture and flag/intent separation.

One live test image with these markers received a matching server acknowledgement.
The operator subsequently confirmed viewing it once and being blocked on a
second opening. The two receive
windows for the operator's reported view-once image contained only previously
captured messages. Redacted inspection recognizes wrappers 37/55/59 and image
flag 25 with a nesting bound, without downloading or opening attachments.
There is now a bounded local viewer (below), but no server opened receipt;
do not treat descriptor decryption or inspection as a successful first/second open.

`lab-download-view-once --config <private-registration.json> --allow-live-request`
uses the same global store/account/key settings. Pass an ID from the local list to select a saved authenticated view-once
image. Omitting the ID requires exactly one qualifying image. It makes one bounded HTTPS GET without redirects/retries, verifies
encrypted length, SHA-256 and truncated HMAC, and keeps only ciphertext in
encrypted `downloaded_unopened` storage. There is no plaintext export or opened
receipt. Repeat calls reuse that state; uncertain/refused/consumed states block.
This is prefetch, not an implementation of viewing or expiry. Live invocation
found no qualifying descriptor and made no GET. After the receive activation and
confirmation correction above, four additional authenticated payloads arrived.
One direct ImageMessage carried flag 25. A single live GET downloaded 91,562
encrypted bytes with valid size/SHA-256/MAC, saved as `downloaded_unopened`.
No attachment plaintext was exported or viewed, and no opened receipt was sent.

`lab-open-view-once` subsequently adds local one-use display of the selected
downloaded image. It verifies encrypted and plaintext hashes, MAC, padding and
length, then atomically replaces the downloaded ciphertext and key-bearing
inbox protobuf with consumed markers **before** returning plaintext. The CLI
pipes it to mpv, without a plaintext file, for 30 seconds. mpv configuration,
scripts, default keybindings and playback history are disabled. This is not OS
screenshot prevention. Closing/failing after consumption never restores the
image; database-page secure erasure and cross-device consumption sync are not
claimed. No server opened receipt is currently sent. Offline tests verify the
consumed transition, removal of accessible content and rejection of reopening.
`Message.associatedChildMessage` (91, `LX/BXF`) embeds `LX/BM5.message` (1);
inspection now identifies the formerly unclassified payload as an ordinary-image
child, with no view-once flag.

### Selecting an unopened image

**Confirmed in Rust, offline.** `lab-open-view-once --list` prints one line per
qualifying image with its opaque selector and advertised size in bytes. Listing
reads the inbox without starting the viewer, fetching media or consuming an image.
A cached and an unfetched image can both appear. Use the same selector in both commands.

```sh
whatsapp-cli lab-open-view-once --list
whatsapp-cli lab-download-view-once --id "$image_id" --config "$config" --allow-live-request
whatsapp-cli lab-open-view-once --id "$image_id"
```

The selector is the SHA-256 of the existing inbox key, also used for the download
checkpoint and consumption ticket. The lookup scans only received-message keys.
A missing, consumed or malformed explicit ID fails locally. Without an ID,
multiple qualifying images still require a choice. The prior lookup refused
both operations at 10,000 total checkpoints, including unrelated records.

**Regression evidence.** A reopened store with 10,000 unrelated checkpoints
and two cached images lists both IDs. Selecting the second returns its own
authenticated bytes and ticket. After another restart, its ID refuses a repeat
open or prefetch, and the first image remains independently usable. The APK
2.26.43.72 `DiL.dynamicMethod` descriptor confirms the image view-once field
at tag 25. The selector and history lookup are local Rust behavior. [APK fields](apk/2.26.43.72-media-image-ingress/image-fields.txt)

### Offline inbox recovery in large stores

**Confirmed in Rust, offline.** `lab-inbox`, `--inspect` and
`--replay-captures` previously failed as soon as the store held 10,000
checkpoints. They now select inbox, capture and inspection keys in one
database snapshot and read each value as needed. Historical login results and
frames preserved while sending remain eligible. The scan also keeps previously
consumed or cleared payloads out of diagnostic content, as before.

Explicit replay used to save the frame bytes in the recovered record's
`capture` field. Consumers use that field as a database key. Newly recovered
records now carry the original capture key, just as they do after live
receive. Existing committed records retain their original bytes. When replay
commits a message, an earlier unresolved capture can receive one further
offline attempt in case the commit installed a needed key. The summary counts
each resolved capture once. Explicit replay reports a malformed capture as an
error after trying the other decodable frames. No receipt or network operation
runs here.

The command-line regression reopens a store containing 10,000 unrelated
checkpoints, a preserved encrypted group message and an installed sender key.
Inspection finds the capture without advancing the journal. Replay decrypts
the expected text, stores the original capture key and appends one event. A
second replay and a subsequent default invocation preserve the inbox record,
sender-key state and journal position. This checks local recovery and storage.
The encrypted fixture uses the ordinary group `skmsg` child. A fresh export of
APK 2.26.43.72 `EuN.A01` matched the retained parser byte for byte. The selected
parser assigns this child to the group ciphertext slot. [APK parser and field evidence](media-network-outcomes.md#last-group-ciphertext-descriptor-and-consistent-routing-2026-11-07)

### Voice-note extension

Private message JSON also accepts `voice_note` with an absolute mono Ogg/Opus
file path instead of `text` or `image`; exactly one is allowed. It uses the same
`--message` command, saved upload reservation and atomic Signal send. The file
hash is media-type-bound, preventing a request ID from changing image to audio.
Duration is derived from the final Ogg granule minus Opus pre-skip, rounded up
to whole seconds. The local parser checks bounded page layout, one stream,
sequence, mono Opus header and EOS; it is not a decoder or CRC validator. Local
limits are 8 MiB and ten minutes. Waveform and streaming sidecar are omitted.

Comparison APK `LX/1qB.<clinit>` 0x000e–0028 establishes `WhatsApp Audio Keys`;
0x01d8–01f2 maps PTT to `ptt` and that key domain. `LX/BWZ.dynamicMethod`
0x00b6 defines AudioMessage: URL=1, MIME=2, SHA256=3, length=4, seconds=5,
PTT=6, media key=7, encrypted SHA256=8, direct path=9, key timestamp=10.
`LX/BXF` selects audio at Message field 8. Upload uses `/mms/ptt/`; the encrypted
stanza uses `type=media` and `enc/mediatype=ptt`. This is comparison-only evidence.

Live test: a generated two-second beep (mono Ogg/Opus, 8,721 bytes) uploaded and
received a matching server message acknowledgement. Repeating the same private
request returned locally without networking. The operator subsequently confirmed
handset receipt; playback was not separately confirmed.

Incoming-image follow-up: inbox processing also includes `message:*:pending:*`
and `message:*:send-response:*` captures, with the same sender/message-ID
deduplication. `--inspect` labels Message field 3 as an image and lists nested
field numbers without exposing keys, URLs or content. After the operator corrected
the destination, a new bounded receive and offline decryption identified one
ImageMessage (Message fields 3/35, 1,227 protobuf bytes). A second new payload has
fields 35/91 (1,296 bytes), not yet classified; it is not counted as another image.
The image descriptor includes URL, MIME, hashes, length, dimensions, media key,
direct path and thumbnail fields. Media downloading remains unimplemented, so
this verifies the authenticated image message, not attachment decryption/display.

`signal::image` implements bounded file encryption using existing crypto
primitives, without uploading or exposing the key in diagnostics. Comparison
`LX/1qB.<clinit>` 0x0028–003e supplies `WhatsApp Image Keys`;
`LX/LG2.AKp` 0x0010–0028 derives 80 bytes; `LX/Kr5.A01` splits them into
16-byte IV, 32-byte AES key and 32-byte MAC key. `LX/Kr5.A02/A03` and
`LX/Jq3.read(ILII)` implement CBC/PKCS padding, MAC over IV plus ciphertext,
and a ten-byte MAC suffix. Tests verify a local roundtrip, MAC coverage,
redaction, fresh per-file keys and local size limits; this is not live media
interoperability evidence. The 8 MiB limit is local, not a server limit.

Upload construction: `LX/0ip.A07` builds `iq/set`, namespace `w:m`, with a
`media_conn` child. `LX/1q4.C8h` reads auth and route lifetimes from its response.
`LX/BWp.dynamicMethod` 0x0186 describes the image protobuf; Message field 3
selects it. `LX/IS4.A01` builds the HTTPS `/mms/image/<encrypted-hash>` URL;
`LX/Gzi.A00` hashes the persisted 32-byte upload seed concatenated with the
encrypted file hash for its token. `LX/AvM.A14/A12` and `StringUtils.A0B` establish
SHA-256 and padded URL-safe Base64 (padding is retained). `LX/I1K.A03/A05`
adds server auth to the URL; `A06` has a single-file MMS4 raw-body branch.
`LX/GzU.A04` sets the User-Agent, identity encoding and length. `LX/9QH`
includes `enc/mediatype=image`; the outer stanza uses `type=media`.

Keep a private JSON with `to`, a stable `request_id`, and `image` containing an
absolute PNG path instead of `text`. Use the same `--message` command as text.
If there is no current route, fetch one first:

```sh
whatsapp-cli --store <saved.redb> --account <account> lab-transport \
  --config <private-registration.json> --allow-live-request --login --media-route
whatsapp-cli --store <saved.redb> --account <account> lab-transport \
  --config <private-registration.json> --allow-live-request --login \
  --message <private-image-message.json>
```

The uploader checks route expiry, uses one authenticated HTTPS host, verifies
TLS, disables redirects/retries/proxies, bounds the response, and stores its
reservation/key/body before POST. Success is reused; refused/ambiguous uploads
are not replayed. Exact source hash and recipient bind the request ID. Signal
ratchet and send intent commit atomically with a session-change guard before
the message write. The local PNG header/dimension checks are not a full decoder.
Only PNG is currently supported; thumbnail generation, other media types,
automatic route refresh and general outbox integration remain future work.

Live result (2026-09-18): a 1024×576 PNG (195,430 original bytes, 195,450 encrypted
bytes) uploaded with HTTP 200 and returned validated media URL/direct path.
One encrypted image received a matching `ack/class=message` without error.
An identical invocation returned the saved acknowledgement without networking.
The operator subsequently confirmed receiving the image on the handset, verifying
this image-send path end to end. The handset confirmation is operator-reported;
receipt fact handling added later is described below.

## Persistent receiving and ordinary incoming media

Build the CLI with `--all-features`. Reuse the encrypted account and private
registration JSON; supply its master key through the existing local environment.
Never put keys, real phone numbers or OTPs in tracked files.

```sh
whatsapp-cli --store <saved.redb> --account <account> listen \
  --config <private-registration.json> --allow-live-request --seconds 75
whatsapp-cli --store <saved.redb> --account <account> media-list
whatsapp-cli --store <saved.redb> --account <account> media-open \
  --config <private-registration.json> --id <opaque-media-id> --allow-live-request
```

`listen` without `--seconds` runs until Ctrl-C or connection failure. It verifies
the certificate, authenticates, activates, sends bounded keepalives, captures
incoming frames, decrypts supported direct messages and commits ratchet/inbox
state before delivery confirmation. After a classified recoverable loss (peer
close at a frame boundary, unanswered keepalive, socket I/O or deadline) the
runtime waits with capped jittered backoff and reconnects with a fresh epoch and
full handshake, bounded by the private JSON `transport.reconnect` settings
(`max_attempts`, default 5; `base_delay_ms`, default 2000; `max_delay_ms`,
default 60000; `max_attempts: 0` disables). The attempt count resets only after
an activated connection stayed up for `max_delay_ms` (see
[reconnect budget stability](#reconnect-budget-stability-2026-10-13)). Refusals, `stream:error`/`failure`,
revocation, missing registration, certificate failures, worker panics and an
uncertain saved login outcome never reconnect automatically. Reconnecting never
replays a reserved send or receipt: durable reservations survive every epoch,
and a genuine server redelivery is handled as a duplicate. `listen` keeps
running through `Connecting`/`Backoff` and ends only on a terminal state.
It does not drain chat sends unless `--send-outbox` is given. That flag turns
the listener into the normal account runtime: every eligible queued intent from
any idempotency namespace (for example one enqueued with `send`) is transmitted
through the normal outbox, unsupported content fails locally, and receipts flow
back into `status`. Before connecting it prints each intent it may send.
Inspect the same list offline with `outbox-pending` and remove anything
unwanted with `cancel --local-id <id>` first; both never touch the network. Receipt facts and supported trusted-contact tokens
are persisted; unknown notifications remain captured, not falsely applied.

`media-list` is offline and shows opaque selectors, kinds and lengths, not
message content. `media-open` authenticates one ordinary attachment and pipes it
to mpv. Verified ciphertext is cached encrypted at rest. No plaintext file is
created. Ordinary access rejects view-once content; use the explicit one-use
viewer for that. Ordinary URL-bearing WebP stickers also use this path and the
image-key domain. [Lottie export](wrapped-media.md) is tested offline. DirectPath-only retrieval remains unsupported.
[Sticker schema and evidence](stickers.md). Ordinary MP4 video/video notes
also use this downloader with the distinct video-key domain and audio/video
playback enabled. [Video schema and limits](video-media.md). Voice notes require Ogg/Opus; incoming playback still needs a
live sample. Successful one-use viewing queues `played` for the next connection;
download alone does not. Uncertain receipt writes are not replayed.

The public API uses `.comparison_transport(config)` on `WhatsAppClient::builder()`
with the `comparison-client` feature. Building is offline; `connect` opens the
connection. `.comparison_outbox(true)` additionally enables queued primary direct
texts and uploaded image/voice-note references, including previously queued eligible
intents. Leave it off for a receive-only session. Groups, quotes, captions and
unsupported media fail locally. (Superseded: groups go through the normal group
outbox, and quoted text and quoted image/voice-note replies are sent
([quoted media](quoted-media.md#sending-2026-10-13)); captions and other media
kinds still fail locally.) Queries and sends are reserved
durably before network writes, without automatic retries. Delivery/read/played
facts reach normal `message_status` and the durable event journal.
`client.send_receipt(receipt)` with `ReceiptKind::Read` durably queues one
`read` receipt per authenticated incoming direct message (up to sixteen IDs,
all-or-nothing, idempotent); the next active connection sends each once and
settles it by matching server acknowledgement. Unknown, unauthenticated, group
or device-addressed messages are refused before any write, and nothing is sent
without an explicit request (`ReceiptPolicy::ExplicitOnly`). The CLI wrapper is
`mark-read --config <json> --chat <jid> --id <msgid>...` (offline queueing; the
next `listen` session transmits; `receipts` lists outcomes). The first live read receipt was server-acknowledged on 2026-09-19.

Server clock: each authenticated incoming `message`/`receipt` stanza with a
plausible whole-second `t` refreshes one saved (server, local) sample; older
server times never regress it. `client.resolve_chat_mute(&chat, mentions)`
converts a saved mute deadline with the APK's `server + local_now - server_now`
rule against that sample and returns `None` without a mute or a sample. The
APK's offset *source* was not traced; sampling stanza `t` is our documented
local inference, not a claim about the official client. This outbox
adapter now has one live direct-text server acknowledgement through the public
client/runtime; handset receipt remains unconfirmed.

To send only one private-JSON intent, without draining unrelated queued work:

```sh
whatsapp-cli --store <saved.redb> --account <account> outbox-send \
  --config <private-request.json> --message <private-message.json> \
  --allow-live-request
```

This uses `.comparison_outbox_ticket(id)`. Keep the JSON `request_id` stable:
acknowledged repeats return the saved result without connecting, and reserved or
uncertain outcomes refuse replay. A request ID previously used by a lab send is
rejected, not retransmitted through a different path. It accepts direct text,
PNG images (including the existing view-once wrapper), and Ogg/Opus voice notes.
For media it reuses the one-shot upload module and requires an unexpired saved
media route; no hidden route refresh or uncertain upload retry is added. Successful
uploads become stable sealed references bound to this account generation, request
ID and recipient. The normal outbox resolves them only against the matching saved
upload, then uses the existing Signal reservation/ACK path. Public `upload_media`
and `download_media` convenience methods remain unsupported; this integration is
the private-JSON command and already-uploaded reference path. A normal-outbox PNG
test now has its own matching live server ACK. The initial local attempt stopped
at an expired media route before upload; one explicit route refresh enabled the
same saved test intent. Repeating its JSON returned locally with no upload or
connection. A bounded receive-only session subsequently saved recipient delivery
for the image (no read/played). A new two-second synthetic Ogg/Opus voice note also
received a matching ACK through this outbox; repeating its JSON returned locally.
A second 35-second receive-only session saved voice-note delivery (no read/played).
Handset display/playback remains unverified; earlier lab ACKs are not counted as
this adapter's results.

Send-path ownership is now symmetric and durable: the lab command also rejects
normal-outbox IDs, including historical entries from other outbox namespaces.
Claims happen before upload/connect/query work and do not authorize retries.
The saved normal-text test was checked through both commands: the original path
returned its ACK locally; the lab path failed before connection. No retransmission
occurred. Do not change IDs to get around this protection.

The pinned default profile and its capability matrix have not been promoted by
these comparison-only experiments. See the [completion checklist](../messaging-completion.md)
for the exact live checks and remaining cross-device work.

Incoming direct text is now projected into the normal durable event journal in
the same transaction as its ratchet/inbox commit. `lab-inbox` also projects
historical authenticated records from their original captures, without repeating
decryption. Consumed view-once records are excluded. `events --summary` prints
only event kinds; omit `--ack` to inspect without moving the consumer cursor.
Unsupported/media payloads produce opaque references, not key-bearing journal
copies. Extended-text context follows comparison `LX/BWx.dynamicMethod`:
stanza ID field 1, quoted message field 3, expiry field 25. Quotes stay unsupported;
text expiry is preserved and already-expired history is not exposed as fresh text.
Event consumers must honor expiry; automatic journal expiry is not implemented.

### Additional comparison APK evidence

All references below concern **2.26.37.70**, APK SHA-256
`b2090b0207e9b97449a5b48e98eb4d1649ae8e5e738e9b7431d6242717fee732`.

- `LX/EIY.<init>(VLI)` branch 15, `006a..009e`: keepalive `iq/get`,
  `xmlns=w:p`, server JID and ID; there is no `ping` child.
- `SendPlayedReceiptJobV2.A0G`, `0042..006e` and `019a`: policy chooses
  `played` versus `played-self`; `LX/0y0` `0c1e..0c9e` invokes `LX/Cns.A09`.
  Its direct receipt contains to/id/type and optional participant, no timestamp.
  `LX/15A.A07` accepts played status for PTT or view-once. The client queues only
  explicitly requested successful viewing, not background downloads.
- `LX/Cns.A09`, `0000..0044`: client receipt builder with `to`, `id`, `type`
  and optional `participant`/`category`, no timestamp or children. `LX/CcH.<clinit>`
  `0000..0036` lists `read`, `read-self`, `played`, `played-self` as the client
  status-receipt vocabulary; `LX/ClU.A00` `004e..0062` maps `read` to its own
  status code. Our explicit read receipt uses that builder with `type=read`.
  **Build attribution:** the `LX/Cns` and `LX/CcH` class names above hold for
  2.26.37.70 only; both were re-checked against the 2.26.37.71 APK on disk on
  2026-09-22. `LX/Cns` **does not exist** in 37.71 — its outbound `<receipt>`
  builder is `LX/Cp2->A00(LLLLLLLLLIJ)` (element name `"receipt"` at `00fe`,
  confirmed), and the ack-to-an-incoming-receipt counterpart is `LX/Cp2->A05`,
  which echoes `participant`/`recipient` through from the incoming stanza and
  omits `type` when that stanza is `class="receipt"` with `type="delivery"`.
  `LX/CcH` in 37.71 is a media-database cursor mapper (`_id`, `local_path`,
  `encryption_iv` → `LX/CLd`), not a receipt vocabulary class. Re-anchor by
  string constant before reusing any class name in this section against 37.71.

  `LX/Cp2->A00` emits, all **confirmed**: `to` and `id` always; `type` only when
  non-null; `participant` only when non-null **and different from `to`**;
  `recipient` only when non-null; `sts` only when its long argument is positive;
  plus an optional `<meta mode="<int>"/>` child gated on a flag and on the `type`
  value being a member of the `LX/CBs->A00` set. The `participant != to` rule is
  why a direct receipt never carries the attribute and a group receipt does.
  The [37.71 read-job trace](read-receipt-job.md) now confirms its use of
  Cp2 and extra-ID list construction. Rust still sends one ID per receipt;
  full native settings/read-self selection and specialized routing are unported.
- `LX/11P.A09`, `001a..00ee`: notification `tokens/token`, `trusted_contact`,
  from/sender_lid, token bytes and timestamp (token `t` defaults to envelope `t`).
  `LX/0q2.A0P`, `00b2..012a`: update only for a strictly newer timestamp.
  `LX/0yO.A01` processes before acknowledgement; `LX/Cns.A05` serializes ACK
  id/to/class/type. This is narrow trusted-contact handling, not app-state sync.
- `LX/BWZ.dynamicMethod`: AudioMessage field 21 is view-once; audio uses its
  separate `WhatsApp Audio Keys` HKDF domain. Ordinary access rejects this flag.

### Prekey replenishment (comparison 2.26.37.71)

Traced from a second comparison build, **2.26.37.71**, APK SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`, same
signing certificate as 2.26.37.70. Its obfuscated class names differ from the
2.26.37.70 references elsewhere in this document; do not mix them.

- `LX/0ko.A06` `0008..0056`: with fewer than 812 (`0x32c`) unsent keys,
  generate `min(812 - unsent, 50)` (`0x32`) new ones; ids are
  `((next_prekey_id + i) % 0xFFFFFE) + 1` (`00c0..00da`).
- `LX/0kf.A01`: unsent batch query `sent_to_server = 0 AND direct_distribution
  = 0 LIMIT 812` (`LX/0jc.A1D` passes `0x32c`).
- `LX/0y0.A00` case 85 (`12d0..1690`): `iq id/xmlns=encrypt/type=set/to=server`
  with `identity` (raw 32 bytes), `registration` (4-byte big endian,
  `LX/1Lz.A03`), `type` (`[0x05]`), `list` of `key{id,value}` where `id` is a
  3-byte big-endian id (`LX/1Lz.A04`) and `value` the raw public key without
  its type byte (`LX/0km.A02` `0070..0082`), then `skey{id,value,signature}`.
  `pq_list`/`pq_last_resort_key` follow only when Kyber material exists;
  `LX/13c.A03` `00d6..00e4` logs "skipping kyber prekeys upload" otherwise. A
  conditional `op` element (`13f0..1474`, flag `0x5bf2`, coexistence reason and
  token) is not reproduced. This client sends neither.
- `LX/14z.A09` `001a..008a`: first-child `count` selects legacy work
  independently of its optional signed value; sibling PQ is strict/defaulted.
  `LX/14z.A02` `0154..01d4` generates when nothing is unsent and uploads
  legacy keys (`LX/13c.A0U`), then acknowledges (`023a..0244`). PQ-only
  takes no legacy action (`01a0`). Rust keeps its local ACK-before-upload
  order. [Count parsing evidence](prekey-count-notifications.md) records the
  corrected first-child/value distinctions. The separate first `identity`
  branch remains unported; its [worker trace](identity-notifications.md)
  checks a stored identity before scheduling reason-8 bulk prekey fetching.
- `LX/DNq.run` `011a..0160`: at start, existing unsent keys are uploaded and a
  store without any generates. `LX/Bor.A03`: the result's `list/@count_low`
  ("true") schedules another upload (`LX/1Dz.A0c`, `needsMoreLegacyPrekeys`);
  errors enter `LX/13c.A02` backoff.

Implementation (`transport::prekeys`): keys and per-key upload state live in
the encrypted store; a batch is reserved durably before its socket write and
keys in an uncertain batch are never re-sent. `iq type=result` marks the batch
acknowledged and keys uploaded; `count_low` triggers a bounded follow-up (20 per
session); an `iq type=error` records the sanitized code and returns the keys to
unsent without automatic retry. Local deviations, stated: a fresh store
generates and uploads in the same session (the APK does these on separate
runs), and no backoff/retry is implemented. `whatsapp-cli prekeys` prints
redacted counts offline. The first live upload (50 keys) was server-acknowledged on 2026-09-19.

### Reactions (comparison 2.26.37.71)

Protobuf-lite descriptors: `LX/BWI.dynamicMethod` (ReactionMessage: `key`=1
message, `text`=2 string, `groupingKey`=3 string, `senderTimestampMs`=4 int64)
and `LX/BZa.dynamicMethod` (MessageKey: `remoteJid`=1, `fromMe`=2 bool, `id`=3,
`participant`=4). The stanza kind `reaction` is in the message-kind table of
`LX/0zO.A01` (`2bec`) and was observed live: an incoming reaction arrived as
`message type=reaction` with `enc` and `meta` children, and its authenticated
payload carried only `Message.reactionMessage` (field 46). `fromMe` is relative
to the reacting sender, so an incoming `fromMe=false` targets one of our
messages and `fromMe=true` one of theirs; an empty `text` removes a reaction.

Implementation (`transport::reactions`): incoming reactions project into
`SyncEvent::MessageUpdated` with `MessageChange::Reaction { by, emoji }` on the
target key (never a new message); `whatsapp-cli reproject` re-runs projection
over saved authenticated captures so earlier opaque placeholders upgrade.
Outgoing `MessageContent::Reaction` goes through the normal outbox as an
encrypted `reactionMessage` payload in a `message type=reaction` envelope with
a `meta content_type="add_on"` child (observed on the official client's live
reaction; `LX/9QF.<init>(VLI)` carries the `add_on` constant for add-on
message kinds). A first reaction sent without that child was server-accepted
but not shown on the handset; a second with the child but a phone-number
`remoteJid` was also not shown. The official client's own reaction key carried a
`@lid` remoteJid, so when a contact's messages arrive LID-addressed
(`from=<lid>` with `sender_pn`), our reaction key now uses that LID
(`inbox::lid_for`); the receiving client stores reactions as add-ons under a
parent message and drops them when the parent is not found
(`reaction_no_parent`). The LID-keyed 👍 was displayed on the handset on 2026-09-20, confirming the cause;
`whatsapp-cli react --chat <jid> --id <msgid> --emoji <text> [--ours]` enqueues
it (`--remove` clears). Live on 2026-09-19: a contact's 👍 on our test text was
decrypted and projected, and our 👍 on their message was server-accepted.
Group and companion-addressed reactions were not implemented then (2026-10-13:
normal group reactions now exist, see [normal group outbox](normal-group-outbox.md);
they still do not render on the handset).

Current reaction-key validation, historical target stability and corrected
status-singleton scope: [2026-10-09 evidence and limits](reactions.md).

### Polls (comparison 2.26.37.71)

2026-10-11 follow-up: [own-device ordinary poll creation](own-device-poll.md)
connects synchronized creations to events. Its current BYa descriptor also has
endTime=9, hideParticipantName=10 and allowAddOption=11, omitted by the historical
eight-field list below. Special poll lifecycles and synchronized vote lookup
remain unfinished.

Descriptors: `LX/BYa` (PollCreationMessage: encKey=1, name=2, options=3 of
`LX/BSo` optionName=1/optionHash=2, selectableOptionsCount=4, contextInfo=5,
pollContentType=6, pollType=7, correctAnswer=8), `LX/BWH` (PollUpdateMessage:
pollCreationMessageKey=1, vote=2 PollEncValue encPayload=1/encIv=2, metadata=3,
senderTimestampMs=4), `LX/BOq` (PollVoteMessage: selectedOptions=1 repeated
bytes), `LX/BQ2` (messageContextInfo.messageSecret=3). A live poll arrived as
`message type=poll` with `meta polltype=creation`, payload fields 35 and 64
(`pollCreationMessageV3`); `Message.pollUpdateMessage` is 50 (public WA6
numbering, consistent with the observed 46 and 64). `polltype` values in the
APK: creation, vote, add_option, result_snapshot, quiz_creation.

Vote encryption: `LX/0ZG.A01` requires a 32-byte secret and 12-byte IV, builds
the AAD `pollId || 0x00 || voterJid`, and passes secret, ciphertext, IV, poll
id, creator JID, voter JID and the label "Poll Vote" through `LX/C9s.A00` →
`LX/CmM.A02` into the native `JniBridge`. The derivation is therefore not
visible in DEX; the implementation uses the publicly documented recipe with the
same inputs (`HKDF-SHA256(secret, info = pollId || creatorJid || voterJid ||
"Poll Vote")`, AES-256-GCM, option hashes = SHA-256 of option names) and is
confirmed or refuted live. Identities follow the chat's addressing: the
contact's LID and our LID from the login `success` reply (`pn`/`lid`, now saved
as `login-identity`) when known, else phone-number JIDs.

Implementation (`transport::polls`): incoming creations project as
`MessageContent::Poll`; incoming votes project as `MessageChange::PollVote`
when the store holds the poll secret (our own polls keep it in
`poll-secret:<id>`; a sender's own poll carries it in the authenticated
plaintext), otherwise they stay opaque. `whatsapp-cli poll` and `vote` enqueue
creations and votes through the normal outbox in `message type=poll` envelopes
with `meta polltype=creation` for polls and `meta polltype=vote content_type=add_on`
plus `enc decrypt-fail=hide` for votes, which also carry an empty
`PollUpdateMessageMetadata` (all observed on the official client's live vote
stanzas; a vote sent without them was server-accepted but never delivered).
Live on 2026-09-20: the contact's poll
(two options, unlimited selection) decoded; our vote for both options was
server-accepted and our own poll was delivered; the contact's vote on their own
poll and three vote updates on ours decrypted and projected, confirming the
derivation and identity choice on the receive side.

### Quoted replies (comparison 2.26.37.71)

Descriptors: `LX/BVL` (Message: conversation=1, extendedTextMessage=6,
messageContextInfo=35), `LX/BVK` (stanzaId=1, participant=2, quotedMessage=3)
and `LX/BWx` (ContextInfo: stanzaId=1, quotedMessage=3, expiration=25);
`ExtendedTextMessage.contextInfo` is 17 as already used for disappearing-timer
context. A live reply from the handset to one of our messages arrived as an
ordinary `message type=text` whose payload had fields 6 and 35: text plus a
`contextInfo` with `stanzaId` = our message's wire id, `participant` = our LID
(not our phone number) and `quotedMessage` = the referenced message (fields
`[3]`, the quoted image). The chat's disappearing timer (field 25) was carried
as before.

Implementation (`transport::quotes`): incoming `conversation` and
`extendedTextMessage` payloads decode through one parser; a `stanzaId` projects
`MessageContent::Text { quoted: Some(MessageRef) }` whose direction is
`Outgoing` when `participant` is one of our identities (`login-identity`
phone-number or LID) and `Incoming` from the sender otherwise; a quote without a
`stanzaId` stays opaque. `reproject` upgraded the earlier opaque placeholder.
Outgoing `Text { quoted: Some(..) }` is validated (same chat), encoded as
`extendedTextMessage{text, contextInfo{stanzaId, participant, quotedMessage}}`
with `participant` = the contact's LID (or phone number when no LID was seen)
for their messages and our LID for ours, and `quotedMessage` = the referenced
message when the store holds it (the authenticated incoming payload with
`messageContextInfo` stripped so a quoted poll never re-sends its secret, or our
own text intent found by wire id), else an empty `conversation`. It travels in
the plain text envelope. `whatsapp-cli reply --chat --id --text [--ours]`
enqueues one. Live on 2026-09-20: our quoted reply to the handset's reply was
server-accepted, delivered and read.

### Saved audio quote snapshots

**Confirmed, Android 2.26.43.72.** [FQr.C9P](apk/2.26.43.72-audio-display-writer/copy.txt)
0018..0058 checks setting 0x63e4 and quotedMessage presence. At 0556..0692
the audio branch creates a fresh Dhn and copies present MIME, seconds,
PTT, waveform, color, view-once, accessibility label and context. Keys,
hashes, URLs and direct paths have no setter in this branch. Presence
allows explicit defaults, unlike the [display setters](media-network-outcomes.md#audio-display-writer).
[DWL.A00](apk/2.26.43.72-audio-quote-context/context.txt) copies the
context and calls [A01](apk/2.26.43.72-audio-quote-context/clear.txt)
to clear mediaDomainInfo. The [DiB descriptor](apk/2.26.43.72-audio-quote-context/fields.txt)
and [names helper](apk/2.26.43.72-audio-quote-context/names.txt) resolve
that field to 74. [DWL.A09](apk/2.26.43.72-audio-quote-context/attach.txt)
sets the new quoted message at FQr.C9P 0206.

**Local policy, offline.** Direct replies to saved incoming ordinary audio
use this reduced snapshot regardless of rollout. Ambiguous audio roots,
view-once markers and malformed outer framing fall back to an empty
conversation. Outer context 35 is stripped across media types. Previously
a malformed suffix could return the entire original buffer, including a
poll secret. Tests put synthetic secret markers before malformed suffixes
and in audio transport fields and verify they do not enter the reply.

**Unknown.** Android rollout default, live rendering and acceptance. Other media branches are covered below.

### Saved image, video and document quotes

**Confirmed, Android 2.26.43.72.** [FQr.C9P](apk/2.26.43.72-audio-display-writer/copy.txt)
00f2..01f2 builds a fresh [DiL](apk/2.26.43.72-media-quote-fields/image.txt)
with present MIME, caption, dimensions, thumbnail, view-once, accessibility
label and cleaned context. At 0220..0376 [DiM](apk/2.26.43.72-media-quote-fields/video.txt)
also carries seconds, GIF playback and attribution. At 02ea..0304
[EBG.forNumber](apk/2.26.43.72-media-quote-fields/gif.txt) recognizes
0 through 3 and falls back to [A03, NONE](apk/2.26.43.72-media-quote-fields/values.txt)
for a present unrecognized attribution. At 038c..0556 the
[Di0 document](apk/2.26.43.72-media-quote-fields/document.txt) branch
retains MIME, title, page count, file name, vCard flag, thumbnail and
its dimensions, caption, accessibility label and cleaned context.

**Local policy, offline.** Use these reduced forms for ordinary saved
direct replies regardless of the rollout. Reject ambiguous roots,
duplicate retained fields and any image or video view-once marker by
quoting empty content. The encrypted-store test builds replies from four
saved media types, checks exact nested bytes and verifies each unchanged
source record. Wrapped media and handset rendering remain unverified.

### Nested quote cleanup

**Confirmed, Android 2.26.43.72.** [F3w.A0A](apk/2.26.43.72-nested-quote-cleanup/recursive.txt)
0088..00dc checks the [media domain](apk/2.26.43.72-nested-quote-cleanup/domain.txt)
and 0118..017c recursively processes a quoted message, replacing a
changed child with DWL.A09. [F3w.A03](apk/2.26.43.72-nested-quote-cleanup/prepare.txt)
004c..0068 clears the embedded media key. If a child cannot be retained,
[F3w.A08](apk/2.26.43.72-nested-quote-cleanup/clear.txt) 0094..00de
has a flag-controlled branch clearing quotedMessage and stanzaId along
with [participant](apk/2.26.43.72-nested-quote-cleanup/author.txt)
and [remoteJid](apk/2.26.43.72-nested-quote-cleanup/chat.txt).

**Local policy, offline.** Saved extended text and ordinary media quotes
apply the display-only snapshot rules recursively to supported children.
Rust removes the entire media domain and clears the four target fields
on malformed, unsupported or concealed children. A local limit of eight
nested levels bounds recursion. Tests check preserved parent content,
cleaned inner images, stable repeated projection and deep-chain truncation.
The Android runtime flags, native depth limits and live presentation remain
unknown.

### Quoted link previews

**Confirmed, APK 2.26.43.72.** [F3w.A0A](apk/2.26.43.72-nested-quote-cleanup/recursive.txt)
00f8..0104 can delegate to [F3d.A0B](apk/2.26.43.72-quote-preview-cleanup/clean.txt).
At 0084..01e0 the extended text branch clears the path, encrypted hash,
key and timestamp for the thumbnail (Di6 fields 19, 21, 22, 23) and
favicon (DgQ fields 1, 3, 4, 5). See [remote image descriptors](status-previews.md#remote-image-metadata).
At 0204..029c Di6.34 contains [Dgy.8](apk/2.26.43.72-quote-preview-cleanup/metadata.txt).
[F3d.A00](apk/2.26.43.72-quote-preview-cleanup/artwork.txt) clears
[9AJ](apk/2.26.43.72-quote-preview-cleanup/music.txt) artwork path,
encrypted hash and media key (5, 7, 11).

**Local policy, offline.** Apply cleanup to saved extended text even
when nested. Apply the artwork rule to Di6.38 as well. APK field
references identify LX/F44.A0U reading Di6.musicMetadata_ as LX/9AJ
at dex offset 0x6d873e. F3d.A0B itself only showed the nested Dgy
path. Tests retain plaintext hashes, dimensions and titles and check
that synthetic key markers are absent. Ambiguous nested metadata and
view-once text fall back to empty content. Live rendering is unknown.

### Wrapped media quotes

**Confirmed in Android 2.26.43.72.** [F3d.A0B](apk/2.26.43.72-quote-preview-cleanup/clean.txt)
001c..0058 copies the [DiW.66](apk/2.26.43.72-quote-wrapper-cleanup/message.txt)
video note through [A09](apk/2.26.43.72-quote-wrapper-cleanup/video.txt).
This clears video URL, path, key, timestamp, encrypted hash, thumbnail
path and encrypted thumbnail hash and cleans context. See the
[DiM fields](apk/2.26.43.72-media-quote-fields/video.txt).
At 0526..09ee the wrapper branches call
[A01](apk/2.26.43.72-quote-wrapper-cleanup/delegate.txt), which delegates
to [A02](apk/2.26.43.72-quote-wrapper-cleanup/copy.txt). A02 reads
[DXv.1](apk/2.26.43.72-quote-wrapper-cleanup/wrapper.txt), calls A0B on
the child and [replaces it](apk/2.26.43.72-quote-wrapper-cleanup/attach.txt)
before building the wrapper.

**Local policy, offline.** Saved replies preserve a single supported
child and share the eight-level limit with nested quotes. Video notes
use a display allowlist that also drops external metadata URLs and
unrecognized extensions. Marked view-once, ephemeral and spoiler
wrappers are withheld entirely. Unsupported descendants, including
wrapped polls, fall back to empty content. Tests check
captioned documents, cover images, poll option images, question and
reply media, child messages and explicit video-note hash retention.
Runtime branch selection and handset rendering remain unknown.

### Private fields in saved reply context

**Confirmed in Android 2.26.43.72.** The [DiB descriptor](apk/2.26.43.72-audio-quote-context/fields.txt)
identifies expiration (25), ephemeralSharedSecret (27), isSpoiler (73) and
partnerDeepLinkToken (83). [DWL.A01](apk/2.26.43.72-audio-quote-context/clear.txt)
clears mediaDomainInfo (74). That operation alone leaves the other fields intact.

**Inferred Rust policy.** Saved text and supported media snapshots remove
all occurrences of 27 and 83 alongside 74. A context carrying a nonzero
expiration or spoiler flag cannot safely be flattened into a durable quote.
Withhold the affected message even if a later occurrence is zero. Preserve
explicit zeros and reject the wrong wire type. This also applies recursively
to earlier replies and both sides of a quoted question pair.

**Unknown.** Whether Android applies identical exclusions before transmission.
Regression tests use synthetic context values and no live messages.

### Sticker and music quotes

**Confirmed, Android 2.26.43.72.** [F3d.A0A](apk/2.26.43.72-quote-sticker-music/common.txt)
0140..01e2 clears the URL, direct path, media key, timestamp and encrypted
hash of a [Di4 sticker](apk/2.26.43.72-quote-sticker-music/sticker.txt).
[F3d.A0B](apk/2.26.43.72-quote-preview-cleanup/clean.txt) 0322..0408
clears archive and thumbnail transport fields 7, 8, 9, 13, 15 and 17
from [Di2](apk/2.26.43.72-sticker-packs/Di2-dynamicMethod.txt). At
044e..04dc it cleans [Dg1](apk/2.26.43.72-quote-sticker-music/music.txt)
embedded artwork through [F3d.A00](apk/2.26.43.72-quote-preview-cleanup/artwork.txt).
These branches clean context at Di4.17, Di2.11 and Dg1.5 respectively.

**Local policy, offline.** Reuse the nested context checks in direct
saved replies. Preserve repeated pack entries in order. Reduce Di4.26
audio through the ordinary Dhn display projection, including inside
Lottie and audio sticker wrappers. Duplicate or view-once audio falls
back to empty content. The Android sticker branch above does not establish
how the embedded sound is handled at runtime. Live rendering is unknown.

### Contact device-list synchronization (comparison 2.26.37.71)

Same build and hash as the prekey section. The cross-device class names
(`LX/11Q`, `LX/11T`, `LX/17V`, `LX/0bN`, `LX/101`) match the 2.26.37.70
references in docs/protocol/cross-device-sync.md; `LX/0u7` and `LX/0xX`/`0xY`/
`0xb` are cited from 2.26.37.71.

- Query `LX/0u7.A06` `0e52..0fd4`: `iq xmlns=usync/id/type=get` (no `to`) with a
  `usync` child carrying `sid`, `index`, `last`, `mode` (`LX/0xb`: full, delta,
  query, download), `context` (`LX/0xY`: interactive, background, notification,
  message, …) and optional `allow_mutation`; children `query` (`devices
  version="2"`, `0d8c..0db2`), `list` of `user jid=…`, optional `side_list`.
  `SyncDevicesJob.A0G` picks `LX/0xX` presets; the default is
  `INTERACTIVE_MULTI_PROTOCOL_QUERY` (mode `query`, context `interactive`) and
  notification-driven syncs use `NOTIFICATION_MULTI_PROTOCOL_QUERY`.
- Result `LX/0u7.C8f` `0a54..0bb8`: `usync/list/user[jid]/devices/device-list/
  device[id,key-index,is_hosted]` and `devices/key-index-list[ts,expected_ts]`
  whose bytes are the signed ADV key-index list; `devices/error[code]` marks a
  per-user failure. `LX/0bN.A0H` refuses hosted devices for E2EE.
- Verification `LX/11T.A07`: the contact's pinned primary identity ("local")
  verifies the list; the ADV-provided-key branch ("adv") is not implemented, so
  contacts without a pinned identity keep only their primary device. Companion
  filtering is `LX/11T.A08` (`VerifiedIndexList::reconcile_devices`).
- Notification `LX/11Q.A09`: `notification type=devices` with `add`/`remove`
  (`device[jid,key-index,lid]`, `device_hash`, `device_lid_hash`,
  `key-index-list[ts]`) records the user for a sync (`LX/101.A02`). Own-account
  changes go through `LX/17V.A09`/`LX/1Tc.A01` account sync, not implemented:
  captured and acknowledged only.

Implementation (`transport::devices`): pending users/revisions are durable;
each query selects at most 64 users. The receive actor continues eligible
batches and clears only the revision settled by that user's verified/reconciled
reply. Refused, omitted, errored and unanswered work remains pending and is
deferred for the connection. See the current [revision/continuation safeguards](#background-device-revisions-and-continuation-2026-10-07)
and [scoped send-preparation guards](#scoped-device-batches-and-completeness-2026-10-07).
`client.device_list(&chat)` / `request_device_sync(&chat)` and `whatsapp-cli
devices --chat <jid> [--request]` are offline. Device lists feed the explicit
group/status send preparation; full public-outbox group fan-out and own-account
inventory remain unfinished. `sid` is client-chosen. The first live query
(2026-09-19) returned one primary and no signed list for a single-device contact.

### Public ordinary-media download

With the `comparison-client` feature and explicit `comparison_transport(config)`
builder configuration, `client.received_media().await?` returns sealed references
for authenticated ordinary images and voice notes already in the encrypted inbox.
Listing is offline. Pass a selected reference to
`client.download_media(&reference, destination).await?` for a bounded, verified
download and **explicit plaintext export**. This does not require opening the
messaging socket. It reuses verified cached ciphertext and does not retry unknown
GET outcomes. No read or played receipt is sent by downloading.

The destination must be a new file; existing files and symlinks are refused.
On Unix, creation requests mode 0600. After an export I/O failure the owned file
descriptor is truncated on a best-effort basis; a private file can remain and
should be inspected rather than overwritten by a retry. Export is an explicit
opt-in alternative to the existing CLI's memory-only player, not its new default.
References are account-generation-bound; modified metadata, outgoing references
and view-once content are rejected by the download API.

### Public ordinary-media upload

`client.upload_media(source).await?` now accepts bounded PNG images or Ogg/Opus
voice notes for an explicitly configured, registered comparison client. It reuses
the existing TLS-verified one-shot uploader and requires a saved unexpired media
route. Route refresh remains explicit. Uploading does not enqueue a chat or
connect the messaging socket.

The returned account-bound `MediaReference` can be placed in
`MessageContent::Media { reference, caption: None, file_name: None }` and passed
to `send_message` with the caller's stable message request ID. Actual transmission
still requires the separate normal-outbox opt-in. Public upload references are
recipient-independent; message intent/idempotency and Signal encryption remain
recipient-bound at send time. Incoming/download references cannot be sent.

Public upload checkpoints use content plus image/PTT kind, in a namespace separate
from private-JSON lab uploads. Repeating the same encoded file returns the same
sealed reference across restart; moving the file does not create another upload.
Uncertain/refused outcomes are retained and never retried automatically. Editing
the bytes creates different content, not a reset of the old checkpoint. References
bind the exact uploaded protobuf and reject changed metadata or saved payloads.
This API does not expose view-once uploads; the existing explicit JSON view-once
path remains separate. Offline tests verify confirmed reuse, restart, uncertainty
and entry into the normal outbox; a new public-API network upload is not yet a
verified live result.


## Asking for a resend (2026-09-24)

### Runtime parity correction (2026-10-06)

**Confirmed by source inspection:** the earlier implementation below existed
only in `whatsapp-cli::transport`'s lab receive window. The public-client
`transport::connection::drive` classified decryption failures but never called
the retry builder. Both paths now use
`receipts::queue_retry_for_incoming` and the existing durable receipt queue.
This corrects a receive-path difference; it does **not** explain the historical
window where no incoming message stanzas were captured.

**Observed historical evidence:** the retry shape remains the operator handset's
2026-09-24 receipt, recorded below and in `messaging::retry_receipt`. This change
adds no new APK claim or traced retry policy. The existing APK **2.26.37.71**
`LX/Cp2.A05` evidence concerns acknowledgement shape, not the outbound retry
count or limit; those producer branches remain **unknown** here.

Our policy is one request, count 1, per exact sender/chat, participant and
message ID. Timestamp or ciphertext changes on redelivery do not reset it.
The saved Signal registration ID is required; no default ID is invented.
Broadcast routing is unsupported. The capture is stored before processing,
then the request is queued and reserved as `outcome_unknown` before any write.
Write failure, reconnect and process restart do not replay a reservation.
An ordinary receipt ACK matching the queued route, ID and type settles its
outcome through the existing queue; a matching retry ACK settled the live request on 2026-10-06. Acceptance of a retry request is not delivery or
decryption of the replacement message.

`whatsapp-cli receipts` exposes `kind=retry` and its durable outcome offline.
The OpenAPI receipt schema now matches the actual CLI fields (`message_id`,
`kind`, `status`) and status vocabulary instead of the unrelated action states.
Missing registration/routing yields a redacted diagnostic and leaves receive
running; storage failures propagate rather than masquerading as absent input.
The lab receive path shares this policy instead of repeatedly writing count 1.
Tests exercise an actual undecryptable message through the session loop, a
socket write cut, no replay next epoch, continuation without registration data,
queue persistence, sender/participant separation and ACK correlation.

**Observed recovery:** the fresh checkout initially lacked `lab/`. A search
including ignored files found the former checkout under the desktop Trash at
`~/.local/share/Trash/files/WaRustAPI/lab`. It was copied back
with private permissions; the original was preserved and all restored files
remain Git-ignored. Offline inspection of profile `l` opened the saved encrypted
store: registered, last login checkpoint `success`, zero eligible outbox
intents, no queued actions (nine `ok`, one `error`, one already `sent`), six
acknowledged explicit receipts, and 49 uploaded prekeys with none unsent or
uncertain. `transport.mark_read` was already true; request data was unchanged.
This establishes recoverable local state, not a fresh successful server login.
The first filename search respected ignore rules and missed this state; use
`rg --files --hidden --no-ignore` when looking for private recovery artifacts.

When we cannot decrypt an incoming message we now send a `receipt type="retry"`,
which is the mirror of the ones we answer. Not sending them is why several of
the operator's messages simply vanished: the stanza was preserved, nothing was
acknowledged, and the sender was never told to try again.

`IncomingResult` gained `Undecryptable`, separate from `Unsupported`, because
the two want opposite answers: a message we could not open should make us ask
for it again, while one we refused should not. Conflating them silently drops
the first kind. Content that decrypts but that this client does not render is
`Decrypted` and is confirmed. `Unsupported` (an unsupported stanza form, or
content refused after decryption) is captured and **not** confirmed, so the
server redelivers it; an earlier version of this paragraph said it should be
acknowledged, which the code never did (receive audit F8, 2026-10-13).

The receipt's shape is mirrored from the handset's own
(`<receipt to id [participant] type="retry"><retry count id t v/><registration/>`).
The `<registration>` child carries our registration id, which is what lets the
sender choose between reusing their session and fetching a fresh bundle.

Offline replay counts an undecryptable capture rather than answering it: a
replay sends nothing.

## One bad message must not end the session (2026-09-24)

`inbox::process` propagated a decryption failure straight out, so a single
undecryptable `pkmsg` tore down the whole connection and every stanza queued
behind it went unprocessed. From the outside this looked like the server hanging
up on us — `listen` reported "connection ended; reconnect bounds exhausted",
repeatedly, and it was our own error doing it.

The group path had degraded like this since the first live group stanza. The
direct path now does too, but **only for the Signal layer's own failures**,
matched by `field == "direct_message"`. A transactional failure *after* a
successful decryption also surfaces as `InvalidInput`, and that one keeps
propagating: it means the advanced session and the inbox write rolled back
together, which the caller must see rather than have reported as an ordinary
undecryptable message. An existing rollback test caught exactly that distinction
when the first, broader version of this change swallowed it.

**Live 2026-09-25:** a `--receive` window on profile `l` hit one undecryptable
`msg` and wrote the retry receipt. Nothing in that window shows whether the
sender resent it.

**Content refusals no longer end receive (2026-10-13, traced, offline tests).**
The same poison-pill shape remained for stanza *content* the loop refused before
its ACK: a receipt `receipts::record` refuses (unknown aggregate participant
type, bad `t`, oversized list), a `privacy_token` notification
`notifications::handle` refuses, a malformed `pq_count`, and an own-companion
`category=peer` message whose app-state key share does not decode. Each
`InvalidInput` ended the session without reconnecting; the stanza was never
acknowledged, so the server redelivered it and every later `listen` ended on it.
`drive` now logs these, keeps the capture, writes no ACK or confirmation, and
continues. Only the pure wire-content stage is caught (`receipts::validate`,
`notifications::validate`, the `pq_count` parse), as with group dirty and
identity notifications, whose checks also run before any store access; a fault
in our own stored rows found while recording still ends the session. The key
share maps to `Unsupported` with nothing committed, as on the group path.
Storage errors and post-decryption commit failures on the direct path still
propagate. The status-receipt shape observed on 2026-09-24, which the
2026-10-10 aggregate branch had refused, is recorded and acknowledged again.
A redelivered receipt or notification is refused again at the next login; this
change stops it ending the session, not the redelivery. Audit and the findings
left open: [replay-safety-audit](replay-safety-audit.md#receive-side-audit-2026-10-13).

## Read receipts for group messages (2026-09-25)

`mark-read --chat <group>@g.us --id <id>` now queues a read receipt for a group
message. It is the group delivery receipt — `<receipt to=<group> id=<id>
participant=<sender>/>`, confirmed from `LX/Cp2` and live since group receive
— with `type="read"`. The [37.71 read-job trace](read-receipt-job.md)
now **confirms** that shared builder and native extra-ID list construction.
Rust retains one ID per receipt and does not port full native policy/routing. `receipts::record_ack` used to ignore
any receipt ack carrying `participant`; it now settles a receipt only when the
ack names the same participant the receipt did, since in a group an id alone
does not say which member's message was read.

**Live 2026-09-25 (profile `l`):** one group read receipt for the operator's
latest Test-group message, queued with `mark-read` and sent by `listen`, was
settled `server_acknowledged` by a matching ack. Whether the operator's
"Read by" list shows it is the handset check.

### Automatic read receipts (`transport.mark_read`)

With `"mark_read": true` in the private JSON's `transport` section, `listen`
queues and sends a read receipt for each incoming message it decrypts whose
payload carries readable content — `Message` field 1, 3, 6, 7, 8, 9, 26 or 66.
Payloads that are only a sender-key distribution (2), a protocol message (12) or
a reaction (46) get none. It uses the same durable, once-only receipt queue as
`mark-read`, so a redelivered message is not marked twice. A refusal is logged
and the session continues. Off by default: the official client decides "read"
from a chat being on screen, which a headless client cannot infer, so this is
the operator saying so. `lab-transport --receive` applies it too, and now
settles receipt acks there as `listen` does.

### Seeing what a session received

Without `RUST_LOG`, the CLI now logs warnings plus one `incoming` line per
stanza from `listen`: element, `type`, direct/group/broadcast/server, the `enc`
types, the inbox outcome, and whether a delivery confirmation and a read
receipt went back — no identities, ids or content. Keepalive replies are
omitted. The previous empty default printed nothing at all, so on 2026-09-28 a
three-minute `listen` window in which the operator's two messages never arrived
looked identical to one that dropped them; only a store inspection afterwards
showed that nothing but keepalive replies and two notifications had come in.

## LID senders decrypt with the LID session (2026-09-28)

**Observed:** one direct `msg` from the operator's LID (`from=<lid>`, with
`sender_pn`) failed with "Signal key/session operation failed" on its first
delivery and on two resends that answered our retry receipt (`enc count=1`),
across four days. The inbox mapped the LID to the phone JID and decrypted with
`comparison-direct:<phone>`. But a LID-addressed chat encrypts under the LID
(authenticated offline recovery; the older unversioned `LX/CPQ.A00`
citation is not established for current 2.26.37.71), and our group fan-outs had established the session
with that person's LID device under `comparison-direct:<lid>`, so the phone
reply rode a ratchet we were not looking at.

`inbox::direct_session_peer` now picks the LID session when the stanza is
LID-addressed and we hold one (or when a `pkmsg` starts one), falling back to
the phone session otherwise. The inbox record stays keyed by phone JID, so
receipts and events are unchanged. Replaying the preserved captures offline
decrypted the message — an extended text, fields `[6, 35]` — and left zero
undecryptable captures on profile `l`. Resending retries alone could not have
fixed it: the sender correctly reused the session it held.

## Receipt acknowledgements mirror the receipt (2026-09-28)

**Confirmed** from 2.26.37.71 `LX/Cp2->A05` (`WriterThread/write/send-message-ack`):
the ack for an incoming receipt is built from the receipt itself — `id`; `to` =
its `from`, as given (a group, a device); `class="receipt"`; `type` unless the
receipt's is absent or `delivery`; `participant` and `recipient` when present;
`edit` when present and not `"0"`.

`received_confirmation` refused any receipt with `participant` or `recipient`,
or from a group or a companion device, so no group receipt was ever acked and
the server redelivered them at every login — visible in the new `incoming` log
as a burst of `receipt chat=group confirmed=false`. Receipts are now acked in
the APK's shape. Only the types this client processes (delivery, read, played)
are acknowledged; the APK acks every type after handling it, and an ack for a
type we only preserve would claim it was handled.


## Recovered-account receive window (2026-10-06 local / 2026-10-07 UTC)

**Observed:** the rebuilt release CLI ran one 90-second `listen` window for
profile `l`, with the existing `transport.mark_read=true` and without
`--send-outbox`. Certificate-checked login and connection activation succeeded.
Queued traffic included a direct `pkmsg` and a group `pkmsg`/`skmsg`; neither
decrypted. The direct failure queued one retry, a matching ACK settled it as
`server_acknowledged`, and its redelivery failed too. The saved marker suppressed
a second request. Six prior read receipts remained acknowledged; the only new
receipt outcome was the acknowledged retry. The session stopped cleanly.
Private log and receipt snapshots are under `lab/accounts/l/` with prefix
`receive-2026-10-06-runtime-retry`; no content or identities are reproduced here.

The former `signal::direct::crypto` erased the failure variant into one generic
message. It now maps typed `wacore-libsignal` 0.7.0 errors to fixed, redacted
reasons (missing prekey/session, untrusted identity, bad MAC, invalid encoding,
duplicate counter, etc.). It never formats address/string/backend payloads.
A regression test checks those redactions. This is an implementation diagnostic
correction, not new APK evidence or a relaxation of cryptographic checks.
Identity pins, keys and retry reservations stay intact during offline diagnosis.

`lab-inbox --inspect` now includes `prekey_pin_matches` for the first `pkmsg`
child against stored `comparison-direct` pins for its `from`, `sender_pn`,
`participant` and `participant_pn` aliases. `Some(true)` is a matching public
identity, `Some(false)` a mismatch, and `None` no saved pin; malformed inputs
are labelled `invalid_input` (or `invalid_ciphertext` for a non-byte payload). `signal::direct::incoming_prekey_identity_matches`
only parses and compares public keys; neither inspection nor a match authenticates
the ciphertext or permits replacing a pin. It prints no keys or full addresses
and never advances sessions. This exposes the inputs needed to distinguish a
PN/LID routing issue from an identity difference.

**Confirmed by offline inspection of the preserved captures:** both direct
prekey envelopes differ from both existing `from` (LID) and `sender_pn` pins.
The group envelope differs from both `participant` (LID) and `participant_pn`
pins. All four alias types had saved pins (`Some(false)`, not `None`). Switching
only from the saved LID session to the saved PN session therefore cannot fix
these identity comparisons. Offline replay decrypted nothing new, skipped 33
already committed captures and left three unsupported captures; it sent no
receipts. The keys and pins were preserved.

**Unknown:** whether this is a legitimate peer identity change, incorrect
historical pins or another upstream identity/routing issue. A prekey-envelope
key comparison alone does not authenticate the new key. The existing blanket
TOFU/pin guard has no verified identity-change workflow; that is this client's
limitation, not a server requirement or delivery refusal. Do not replace pins
or create a fresh account merely to make these messages decrypt.

Validation after the diagnostic and inspection changes: 496 workspace/all-feature
tests passed, strict Clippy, rustdoc with warnings denied, formatting, generated
CLI-reference verification and repository hygiene passed. The receipt OpenAPI
schema was corrected to the actual CLI fields and states. Handset ticks and
fresh-message automatic-read behavior remain unconfirmed in this run.


## Authenticated duplicate auto-read correction, 2026-10-07

**Observed live:** after canonical recovery, a 45-second receive-only session
logged in and activated successfully. The server redelivered one direct and
one group message; both were `Duplicate`, delivery-confirmed, and not marked
read. No fresh message arrived. The durable queue still held six acknowledged
reads and one acknowledged retry after the window.

**Confirmed in our code / corrected:** `connection::drive` and lab receive
only invoked the automatic-read helper on `Decrypted`, suppressing an eligible
authenticated duplicate that had been recovered offline. Both now also invoke
it on `Duplicate` when `transport.mark_read` is enabled. The helper still
requires a saved decrypted, readable payload and uses the original authenticated
route. Cleared/consumed records and non-readable protocol content are skipped.
Its durable once-only queue prevents repeats after ACK or uncertain writes.
This does not mark arbitrary historical messages read merely at startup; it
responds to a delivered authenticated duplicate under the explicit read policy.

A real node-loop regression starts from an offline-authenticated text row,
observes delivery confirmation plus one read receipt, cuts the read write,
and confirms that another epoch/redelivery sends no second read. The reserve
remains `outcome_unknown` pending actual server acknowledgement.

For bounded validation, the two recovered Text events were selected from the
journal in memory and queued with the existing `mark-read` command. The private
selector JSON contains only their chat/message IDs, no message content. No
network request occurred while selecting/queuing. The subsequent short session
transmits these receipts through the normal durable actor without sending
queued chats; results are recorded after completion. This is an explicit saved-
message read test, not proof of a fresh incoming automatic-read result.


**Observed live, saved-message read test:** the subsequent 20-second receive-
only session logged in/activated successfully and obtained matching server
ACKs for both selected recovered text reads. Final durable totals are eight
`read/server_acknowledged` and one `retry/server_acknowledged`. No queued chat
send was enabled. This verifies direct/group saved-message read receipt
acceptance; it does not confirm handset blue ticks or a fresh incoming automatic
read. Private selectors and redacted outcomes remain under ignored account
storage. No automatic retry of these acknowledged receipts is permitted.


### Scoped device batches and completeness (2026-10-07)

**Confirmed static protocol substrate, APK 2.26.37.71:** the selected
`0u7.A06` request layout and C8f user/device/error parsing, `11T.A07/A08`
signed-list reconciliation, and SyncDevicesJob query presets remain the
sources cited in the contact-device section above. This correction changes
local selection, accounting and send preparation; it does not establish a new
APK/server limit or claim that the APK applies our completeness policy.

**Observed local bugs:** `transport_group_send::fetch_devices` recorded every
recipient as pending, then called global `begin_query` once. That selected only
64 pending users, including unrelated contacts that sorted before recipients.
Groups larger than the local batch size could remain unfetched. Worse, the
caller printed accepted=false/per-user errors and returned success; existing
cached device lists could then let planning proceed despite the failed refresh.
A matching IQ result with omitted users had the same problem. These were our
plumbing failures, not a WhatsApp requirement or evidence that a server refusal
could be bypassed by cached state.

**Implemented:** `devices::begin_query_for_users(store, context, users)` selects
only the explicit pending batch, normalizes to user addresses and deduplicates
model identities. At most 64 supplied entries is a **local bound**, not a server
maximum. Pending validation and durable query reservation share the write
transaction; missing/invalid/oversized inputs create no query or state changes.
An empty selection returns None. It uses the same usync v2 node builder as global
begin_query: a fresh opaque sid/ID, index=0/last=true, mode=query, and explicit
context. Each batch is an independent read, not an unimplemented multi-index
protocol stream. Background global selection remains available.

Group/status lab send preparation captures and deduplicates its recipient
snapshot, records those recipients, and processes fixed chunks once in message
context. It never loops until the global pending queue empties. The reservation
ID and batch/user count are logged before the write; socket uncertainty or
refusal exits without another batch or message reservation. Matching replies
are committed before their completion guard runs. A later explicit read may
query pending users again under the established read policy; the failed query's
ID/status is never reset and this preparation has no automatic retry.

`IngestSummary` now counts distinct ingested and errored requested users and
reports **omitted_users**: requested identities with no recognized user row.
Duplicate recognized rows cannot inflate success to cover a missing identity;
row reconciliation itself still follows the existing loop. A requested user
represented by devices/error is a partial error rather than an omission.
Unrequested or invalid-owner rows do not settle a requested user. A malformed
requested device row still aborts the transaction, preserving unknown outcome,
old lists and pending markers. A top-level refusal represents no user rows and
records the corresponding omitted count; that does not claim “missing field”
is the server's refusal reason.

`IngestSummary::require_complete` stops send preparation on accepted=false,
any per-user errors, or any omissions, with content-free count/category
messages. It does not promote server_acknowledged to complete: an IQ result
can be saved successfully while selected users remain unresolved. Old cached
lists cannot satisfy this guard. Earlier complete batches and successfully
reconciled users in a partial batch stay saved; errored/omitted users keep
pending markers and prior lists. No message/session reservation or outbound
chat occurs after that preparation failure. Own-account device sync is still
separate and unimplemented; no own identity or companion set is fabricated.
No SMS/voice wait, saved refusal, primary key or chat request ID is reset.

QueryRecord persists nullable omitted_users with serde default. **Historical
and unsettled records retain null/unknown**, even when old aggregate counts
look complete; no identity/store migration or inferred retroactive success.
The existing refusal regression has two pending users, including an earlier
per-user failure; the new count honestly reports two rather than the old
Default summary's absent accounting. This also illustrates why a send's
selected recipients must not silently drain global pending users.

**Implemented offline inspection:**

```sh
whatsapp-cli --profile <saved-profile> device-query --id <existing-query-id>
```

No HTTP handler exists. It reads an existing query without login, queuing,
projection, reservation or reset. Output always includes offline_only/found;
found records include status, requested_users, ingested, partial_errors,
omitted_users (nullable unknown) and a bounded numeric code or null. It omits
addresses, supplied ID, timestamps and raw response text. Unknown IDs return
found=false, invalid IDs refuse without echo. A nonnumeric saved code is not
printed or replaced by an invented recognized value. Existing `devices`
inspection/request behavior remains available. Receive logs now include accepted
and omitted counts instead of describing every settled refusal as “lists updated”.
Background partial-success synchronization keeps its existing behavior.

**Observed offline regression:** 130 synthetic requested users settle as
64/64/2 disjoint batches; one unrelated pending contact remains untouched.
Every query is durably unknown before reply and settles once. Missing selection
and oversized/invalid input leave all checkpoints unchanged. A cached-list
503 refusal blocks preparation and preserves both old lists/pending users;
a duplicate-row result counts one ingested user and one omission, still blocks,
and survives encrypted-store reopen. A later explicit 404 per-user-error read
preserves its prior list and blocks without rewriting the earlier refused record.
Historical omission remains null. CLI summary tests hide identifiers/unknown
codes and preserve the null distinction. These are synthetic injected-node
checks, not live large-group or socket-cut batching validation.

**Unknown / unfinished:** full APK fresh/retry device-source selection, own
account-sync inventory/fan-out, active hash feature, full public-outbox group
sending, large-group live batch behavior and complete incoming ADV-key branch.
The selected APK bundles stay unchanged in this correction; it reuses their
existing attributable protocol substrate, not new upstream source differences.


**Observed live, 2026-10-07 21:30:49 UTC:** preflight found zero eligible outbox
intents, queued actions, pending receipts and device users. One existing peer's
device read was recorded; an authenticated 20-second receive-only session
activated and stopped cleanly with chat sending disabled. Saved query inspection
reported server_acknowledged, requested_users=1, ingested=1, partial_errors=0,
omitted_users=0, code=null. Pending device users returned to zero. The retained
list contains one primary, companions_verified=false, reason “no signed index
list”; this does not establish companion coverage. No new chat intent was
created/transmitted. Action counts stayed error=1/ok=15/sent=1 (including the
unresolved sent action); all nine existing receipts remained acknowledged.
Original identities, keys, send IDs, refusals and waits were preserved.
This validates the shared one-user reservation/parser/accounting path and saved
inspector against a real reply, **not selected multi-batch or group-send parity**.

**Observed diagnostic limitation:** the first validation harness expected the
settlement INFO line in default stderr and falsely failed its log assertion.
The CLI defaults to `warn,whatsapp_api::incoming=info`, hiding connection INFO
counter events. No request was restarted because of this observation failure;
the same session had already stopped normally. Offline canonical-store inspection
found the single new peer query, and device-query established its saved complete
counts; pending/action/receipt state was rechecked. Connection INFO can be
explicitly selected through RUST_LOG; the offline saved inspector is independent
of log filters. Raw private outputs and the query ID remain in ignored lab data.

**Observed verification:** 644 workspace all-feature tests and 24 default CLI
tests passed; strict workspace/all-target Clippy, warning-free Rustdoc, formatting
and CLI reference regeneration passed. Actual device-query CLI probes on an
isolated encrypted synthetic store covered acknowledged-with-omission, refused,
outcome_unknown, historical null, absent ID, invalid ID without value echo, and
unchanged refused status on repeat. The live saved query was also inspected by
the actual CLI. Repository hygiene checked 641 local links and 2405965 bytes across all four
independent APK checksum bundles; cached APK snapshots remain unchanged.


### Background device revisions and continuation (2026-10-07)

**Confirmed substrate, APK 2.26.37.71:** this correction uses the existing
`LX/0u7.A06` usync request and `C8f` response traces, `SyncDevicesJob`
context presets, `LX/11Q.A09` notification parsing and `LX/11T.A07/A08`
signed-index verification/reconciliation. The exact instruction evidence remains
in this document's device-sync section and [cross-device analysis](cross-device-sync.md).
`LX/Cp2.A05` establishes ACK shape, not retry policy. No APK snapshot or wire
field changes are introduced. The 64-user bound and revision bookkeeping below
are **local implementation safeguards**, not inferred server requirements.

**Observed local defects:** the receive actor previously queried only the first
startup batch. An in-flight old reply could delete a newer notification's pending
marker. A failed notification ACK write could terminate the connection before
pending work was recorded. These are our implementation defects; none establishes
a server refusal or ban condition.

Pending work now carries a monotonically increasing local generation. Its
separate durable counter survives marker deletion, preventing deletion/recreation
from reusing an old revision. Overflow refuses without changing state. A plain
refresh preserves an existing pending notification hash; no hint is manufactured.
Reservation atomically snapshots the generations beside the selected users.
A reconciled reply stores its list but clears pending only for the matching
revision. Newer work remains pending and successful superseded users are counted.
`require_complete` refuses that count before group/status send preparation.
These generations are not on-wire fields, keys, account identities or APK values.
Historical pending rows default generation zero; historical query generations and
superseded counts remain null, rather than guessing completion.

The per-connection `DeviceSyncCursor` reserves remaining eligible batches after
settlement or timeout. Each unchanged revision is attempted once. Exact refused,
errored, omitted or unanswered users are deferred for the rest of the connection,
including after a newer notification; their pending work remains saved. Successful
users with newer work remain eligible even if another user failed. A later
connection may perform its normal read with a fresh query ID; it never retransmits
an old reservation. Startup uses interactive context; after a notification trigger
continuation uses notification context. This scheduling is local behavior over the
known presets, not a claim of exact APK job grouping.

Contact notification pending work commits before ACK socket writing. Own-account
notifications retain the existing capture/ACK path; full own-account/LID sync is
still **unknown/unimplemented**. Notification-ID duplicate/conflict semantics and
durable deduplication across restart remain **unknown/untraced**. A repeated
notification can still produce a new local revision; unchanged-revision eligibility
does not prove deduplication of repeated upstream notifications.

**Observed offline regression:** injected-link receive tests cover 130 startup
users across 64/64/2 queries with a refused first batch retained; an ACK write cut
followed by encrypted-store reopen and recovery without rewriting the account;
an unanswered batch followed by another batch and an ignored late old reply; and
a new notification during an in-flight query requiring a distinct follow-up query.
Library tests cover durable counter non-reuse, hash-hint preservation, exact
failed-user deferral alongside eligible successful newer work, and omitted-user
holding despite newer notifications. Historical null and redacted CLI summaries
are tested. `device-query --id` exposes nullable `superseded_users`; private
aligned generations and addresses are not exported. No new command or HTTP route.

**Unknown live boundaries:** large-batch continuation, notification race, ACK
socket-cut recovery and timeout/late-reply cases are offline verified only. The
previous one-user live read predates this correction and is not proof of these
new branches. No canonical account or live request was touched while developing
these regressions. Full own-device inventory, ADV-key verification and public
outbox group fan-out remain unfinished.


**Observed live, 2026-10-07 21:57:48 UTC:** after zero eligible outbox,
queued-action, pending-receipt and pending-device preflight, one existing peer's
device read was queued and a 20-second authenticated receive-only session ended
cleanly. Actual saved-query CLI inspection reported server_acknowledged,
requested_users=1, ingested=1, partial_errors=0, omitted_users=0,
superseded_users=0, code=null. Pending users returned to zero; outbox, all
17 actions (1 error/15 ok/1 sent) and nine acknowledged receipts were unchanged.
One primary remains, companions_verified=false, reason “no signed index list”.
No chat sends, identity rotation, reset or refusal replay occurred. This proves
the new cursor/reservation/settlement path for one live user; it does not prove
live large-batch, notification-race, ACK-cut or timeout behavior.

**Observed verification:** 651 workspace/all-feature tests and 24 default CLI
tests passed. Strict workspace/all-target Clippy passed after removing four
unnecessary clones in test assertions; warning-free Rustdoc, formatting and CLI
reference regeneration passed. Six actual offline CLI probes on an isolated
encrypted synthetic store covered omission, refusal, unknown, historical null,
superseded and absent records; no private generations, addresses or query IDs
were exported. The live saved query was inspected by the actual CLI. Repository
hygiene checked 645 local links and 2405965 bytes across four independent APK
checksum bundles, unchanged by this correction.


Device synchronization now preserves rejected signed candidates and records fixed
local verification reasons, separately from server per-user errors.
[Current retention/inspection behavior](cross-device-sync.md#rejected-device-candidate-retention-2026-10-07).


Device work queued after authenticated primary replacement is picked up on
the receive heartbeat; saved list authority is bound to its actual verifier.
[Current authority/refresh behavior](cross-device-sync.md#signed-device-authority-and-authenticated-refresh-2026-10-07).


### Missing group sender-key recovery (2026-10-07)

**Observed source defect / refuted local assumption:** supported group `skmsg`
with no stored/distributed sender key returned `Unsupported`. The normal actor
and comparison receive loop only queue retries for `Undecryptable`, so that
message silently missed the existing recovery request. A prior regression even
required this outcome. Separately, a stored sender key could make an empty or
structured `skmsg` body fall through to `Decrypted` without plaintext, allowing
an incorrect delivery confirmation. The same fallthrough affected an empty
pairwise-only group child with an old stored sender key.

**Implemented:** supported nonempty `skmsg` ciphertext without a usable key now
returns `Undecryptable`, preserves its capture and reaches the existing durable
once-only retry queue. Empty/structured bodies remain `Unsupported`, regardless
of stored key, and cannot commit group state or earn a delivery confirmation.
An old stored key alone is never sufficient: without authenticated plaintext or
a newly applied SKDM, a pairwise-only group stanza stays unsupported as well.
The shared direct/group ciphertext byte view accepts both Bytes and unchanged
UTF-8 Text. `binary::decoder::read_content` uses read_value(false), so raw binary
bodies remain Bytes even when UTF-8-valid; token/string values can yield Text.
This is not a universal UTF-8 conversion of binary ciphertext. This is an
implementation correction, not an APK-required text encoding.

**Evidence/status:** the retry stanza remains the **observed** 2026-09-24 handset
shape with group participant routing recorded in [groups](groups.md#the-fan-out-works-one-device-asks-for-a-retry-2026-09-24).
Existing APK **2.26.37.71 Cp2.A05** supports ACK construction only; the exact
missing-sender-key retry producer and APK count/limit branches remain **unknown**.
One count-1 request per exact chat/participant/message ID is the existing local
policy, unchanged here. Broadcast retry routing stays unsupported; no registration
ID is invented. This change does not broaden retry scheduling after a saved
uncertain/refused request or reset a consumed/send/event marker.

**Offline evidence:** a real sender-key ciphertext first returns Undecryptable,
then decrypts the same original capture after a trusted late test SKDM is installed.
A repeat becomes Duplicate and leaves the ratchet unchanged. The already reserved
retry remains outcome_unknown; no new request is queued or reserved. This does
not test authentication of that imported distribution, which is covered separately
by the pairwise receive path. Empty and structured skmsg bodies with a stored key
stay Unsupported and do not advance it. Byte/Text missing-key bodies yield the
same recovery classification. The actual receive-loop write-cut test now runs
both direct and group cases: capture persists before a retry write, socket failure
retains its reservation, next-epoch redelivery emits neither another retry nor a
delivery ACK, and a later receipt proves receiving continues. Initial new harness
compile failed converting Zeroizing ciphertext directly to Bytes; corrected to
an explicit fixture copy before passing.

**CLI/API:** existing `listen` and comparison receive use the shared result and
queue; `receipts` inspects the same retry outcome. No new command/field/HTTP route
or server status is introduced. `lab-inbox` processing uses the corrected local
classification but does not itself transmit a retry. **Unknown live:** fresh
missing-group-key arrival and recovery; an ordinary receive window alone cannot
prove these branches ran.


Validation: 668 workspace/all-feature tests, 24 default CLI tests, strict
workspace/all-target Clippy, warning-free Rustdoc and CLI reference generation
passed for the final classification/body guards. APK research artifacts and
wire builders were unchanged; no new claim of APK retry-limit parity is made.


**Observed live regression check:** rebuilt client, 20-second receive-only
window after queue preflight. Session ended cleanly; peer/device/action/outbox/
receipt inspections were unchanged, with no added query or chat intent. Private
evidence index: `lab/releases/group-key-live/active.json`. No fresh missing-key
group message was established, so live recovery/late-SKDM decryption remain
unverified; the window establishes existing receive compatibility only.


**Next source-audit boundary:** `inbox::process_group_inner` currently writes
its `received:` checkpoint only when group_plaintext is present. An SKDM-only
group control can return Decrypted after committing its key without that
plaintext checkpoint. The new late-key fixture covers a subsequent skmsg, not
SKDM-only redelivery. Whether all such controls get durable duplicate handling
elsewhere is **unknown/unverified**; trace/test that path before claiming full
group-control idempotency. This finding is not fixed by the missing-key guard.


### Durable sender-key-only group controls (2026-10-07)

**Observed / reproduced local bug:** a real independently established Signal
session delivers an SKDM-only group control, which commits the new sender key
and pairwise session. The prior implementation wrote no `received:` marker when
there was no user plaintext. After store reopen, redelivery therefore returned
**Undecryptable** (real regression failure), rather than Duplicate, potentially
entering the once-only retry queue for an already accepted distribution. The
preceding missing-key guard did not solve this distinct deduplication gap.

**APK context / confirmed existing schema:** Message field **2** carries the
sender-key distribution; its inner group ID/axolotl fields are **1/2**, recorded
in [groups](groups.md) with the 2.26.37.71 descriptor/call evidence and historical
live decrypts. These are key exchange inputs, not user conversation text.
**Unknown:** exact APK internal SKDM-only storage/duplicate marker policy. The
checkpoint added below is a **local atomicity/idempotency correction**, not an
APK-derived new field or outbound wire requirement.

Newly authenticated SKDM-only group controls now commit a private
`status=sender_key_distributed` marker with their key, pairwise session, applicable
prekey consumption and original capture/route. The marker has **no protobuf**,
publishes no user event, and earns no automatic read receipt. Redelivery returns
Duplicate before decryption and preserves the original marker, key and ratchet,
even if the redelivered ciphertext bytes differ. Existing delivery-confirmation
handling can acknowledge the already stored control; this does not mean a user
message was received or read. Event backfill and read scheduling already skip
statuses other than decrypted, so they do not parse missing control plaintext.

**CLI/API:** `lab-inbox --inspect` recognizes the marker and prints only
`sender-key distribution committed; no user payload or read receipt`. Without
this explicit branch, inspection would fail trying to parse its absent protobuf.
The existing command remains offline and CLI-only. `listen` and comparison receive
share the corrected Duplicate outcome; no new command/flag/HTTP route or retry
reset exists. Aggregate decrypted outcomes still describe processing, not proof
of a human reply; use the event journal for user-message projection.

**Offline regression:** independently generated accounts/signed prekey establish
both sides of a real pairwise session; a subsequent Signal msg distributes a
fresh own group key. The first process succeeds and the marker lacks plaintext;
reopen/redelivery returns Duplicate, stored keys/sessions remain unchanged,
read scheduling returns zero, and no receipt or user journal event is created.
Changed-ciphertext redelivery preserves the original marker/capture/route. The
initial test failed with Undecryptable instead of Duplicate, confirming the gap
before the correction; the corrected regression passes.

**Historical boundary / unknown live:** do not synthesize markers for past
controls based solely on unauthenticated captures or rewind ratchets to replay
them. Prior controls without an authenticated durable marker remain unclassified;
no migration/reset is implemented. Fresh live SKDM-only arrival/redelivery is
not established by these offline tests.


Validation: 669 workspace/all-feature tests, 24 default CLI tests, strict
workspace/all-target Clippy, warning-free Rustdoc and regenerated CLI reference
passed. API/CLI coverage is included in workspace checks. Existing APK bundles
and all outbound wire builders remain unchanged.


**Observed live receive regression:** rebuilt client, 20-second receive-only
window after protocol queue preflight. Clean exit, no added query/chat intent,
and peer/device/action/outbox/receipt inspections unchanged. Private evidence:
`lab/releases/skdm-control-live/active.json`. No fresh SKDM-only control or its
redelivery was established; this checks existing receive compatibility only.


### Retry reservation identity across JID encodings (2026-10-07)

**Observed / reproduced local bug:** the retry selector serialized the entire
Jid tuple, including `kind` (wire encoding). A regression changed only a saved
sender's Plain/AgentDevice representation after an uncertain reservation and
obtained **1** new retry instead of **0**. The peer, server, agent, device and
message ID were unchanged. Receipt ACK matching also compared encoding kind,
so equivalent representations could leave a valid acknowledgement unmatched.

**Implemented local correction:** logical comparisons retain **user, server,
agent and device**, while ignoring only `JidKind`. Never use `to_non_ad` here:
that would merge distinct devices. New retry selectors retain the predecessor's
JSON tuple spelling with canonical Plain kind; ordinary historical Plain
selectors therefore retain their spelling. Before reserving, the same transaction
probes every predecessor enum-kind selector (at most 16, or 4 without a participant).
Any existing row blocks another reservation, including pending, outcome_unknown,
refused and acknowledged. No row is deleted, rewritten, renamed or assigned a
new outcome; original request IDs, wire and waits remain intact. Outbound retry
encoding still uses the original validated input route, not the lookup-normalized
JID. Enum-kind probing does not establish that all those formats are used by the
APK or broaden accepted server families.

ACK matching now compares the same logical address fields for destination and
any named participant. Existing class/type/message ID, recipient/edit exclusions
and participant-presence policy are unchanged; a different device, agent or
server still cannot settle the receipt. This applies to the shared receipt queue,
not only retries. Previously created duplicate historical rows are **not** merged
or given invented ACK outcomes; retrospective reconciliation remains unknown.

**Evidence boundary:** observed handset retry construction from 2026-09-24 and
APK **2.26.37.71 Cp2.A05** ACK construction remain the wire substrate. The APK's
internal duplicate selector and retry limits remain **unknown**. This corrects
Rust model/guard behavior, not a new APK-derived wire attribute, count or policy.

**Offline tests:** the original regression fails before the fix and passes after.
An independent Python hashlib fixture pins the a1d4c05 historical JSON selector
for a synthetic group AD/0 + LID AD/3 + message ID. Across store reopen and all
four saved statuses, all 16 kind combinations return zero with byte-identical
protocol checkpoint records; device 4 remains a separate request. ACK tests
refuse foreign device/agent/server and accept encoding-only differences. The
actual direct/group receive-loop write-cut regression changes encoding on the
next epoch's redelivery and still emits no second retry or delivery ACK, while
continuing to handle later receipts.

**CLI/API:** `receipts` exposes the original outcomes and selectors; no new
command/flag/HTTP route exists. `listen` and comparison receive share this guard.
No new live retry is requested merely to test it. **Unknown live:** an actual
encoding-altered retry/redelivery or ACK from the server; saved-state inspection
cannot prove that branch occurred.

**Validation:** 671 workspace/all-feature tests, 24 default CLI tests, strict
Clippy, warning-free Rustdoc and regenerated CLI/API checks passed. No live
retry was manufactured, settled request replayed or account identity changed.

### Retry once-only across PN and LID (2026-10-13)

**Found by code audit, not observed live:** the selector above is keyed by the
stanza's raw `from`/`participant`. Read receipts resolve a PN/LID redelivery
through the stored inbox record (`inbox::direct_record_in`, group selection),
but the retry probe only varied encoding kind. Message X delivered as
`from=<PN>` and undecryptable reserved one retry; a redelivery as
`from=<LID> sender_pn=<PN>`, still undecryptable, missed that row and would
queue a second count-1 retry for the same message.

**Correction:** inside the same write transaction, the probe now also covers
the address's other spelling, keeping its device and agent:

- a LID address adds the stanza's `sender_pn` (direct) or `participant_pn`
  (group) and the authenticated `authenticated-lid:<lid>` LID-to-PN mapping;
- a PN address adds the stanza's `sender_lid` / `participant_lid`.

All four attribute names are read by **2.26.37.71** `LidMessageStanzaParser`
(**confirmed**, [metadata-parser.txt](apk/2.26.37.71-primary-lid/metadata-parser.txt)).
Extra probes can only suppress a request, never add one. The new reservation
keeps the canonical raw-address selector; no row is renamed or merged. A PN
redelivery of a LID-first message with no `sender_lid`/`participant_lid` is
still a separate request: there is no PN-to-LID index, and scanning mappings is
not justified for a suppression probe. A saved mapping that is not a phone JID
refuses (fail closed, nothing queued), matching the inbox's treatment.

**Test:** `retry_queue_is_once_across_pn_and_lid_redelivery` covers direct and
group, attribute and mapping aliases in both directions, companion devices, and
controls (another sender, another device, unmapped address) that still queue.
**Unknown:** whether the server redelivers under the other address in practice,
and the APK's own duplicate-retry selector.

## Direct LID sessions across attribute representations (2026-10-07)

**Confirmed local bug, corrected offline:** direct contact routing accepted
both textual and typed `from`/`sender_pn` JIDs, but lid_sender only accepted
AttributeValue::Jid. Consequently a textual LID `from` supplied a valid PN
contact while selecting the PN session instead of an existing LID ratchet.
A real Signal handshake/reply fixture reproduced Undecryptable before the
correction. The shared receipts::jid parser now supplies the LID session
selector for both representations, preserving the existing namespace/device
filter and normalized storage key. No identity policy or PN fallback rule changed.

**APK evidence and its limit:** APK 2.26.37.71 SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`,
[DEw.CF0](apk/2.26.37.71-core/group-mode-incoming-parser.txt) resolves
sender/participant PN/LID attributes through typed JID parsing. This source
supports treating addresses as semantic identities; it does not establish
that every server sends both representations or the entire direct-session
producer graph. The ratchet selection itself is grounded in the earlier
**observed** 2026-09-28 LID-session recovery. This change fixes our in-memory
representation mismatch without deriving new cache-mode or alias authority.

The regression establishes a real LID-keyed Signal session, encrypts a reply,
and checks each first-delivery representation in separate synthetic stores.
Both decrypt, keep exactly the LID session with no PN session created, and
return Duplicate for the opposite representation after closing/reopening the
store. Saved session and identity rows remain byte-identical on redelivery.
No ratchet is rewound in a saved account, no marker is deleted, and no failed
or uncertain outbound reservation becomes eligible through this correction.

Direct-LID correction validation: 676 workspace/all-feature tests and 24 default
CLI tests passed, along with strict all-target/all-feature Clippy, warning-free
Rustdoc, CLI reference/API checks and the experimental CLI build. The first
local preflight ran before that build was terminal and encountered an older
CLI without outbox-pending; it stopped before opening an account connection.
A subsequent preflight uses the completed build.

**Observed live follow-up:** the completed experimental CLI passed queue preflight
and authenticated for one 20-second receive-only window, then stopped cleanly.
Outbox, actions, receipts, retained devices and peer pins matched their preflight
inspections afterward. No fresh encrypted user-message stanza was logged, so
live text/typed-LID decryption is not established by this window. Private evidence
index: lab/releases/direct-lid-live/active.json. No queued chat transmission,
new identity query, reservation reset or manufactured recipient message.

## Receipt ACK participant presence (2026-10-09)

[Confirmed APK/local guard correction](receipt-ack-correlation.md): group
read/retry ACKs must carry the same participant presence and address as the
saved receipt. Incomplete success/error ACKs leave outcome_unknown intact,
including after restart, without replay. Cb1 is the 37.71 parser-produced
stanza key; the old CZH comment was not correctly attributed to that key.
Full native callback lifecycle and fresh live validation remain unverified.

### Concrete trusted-contact peers (2026-10-09)

**Confirmed local/static-backed:** [token notification peer guard](token-notification-peer.md)
records the empty-user receive correction against APK 37.71 `11P.A09` typed
UserJid inputs. Server-only PN/LID values do not create tokens or ACKs; invalid
supplied sender_lid reports a fixed diagnostic. No native fallback-policy or
real-account live validation is claimed.

## Reconnect budget stability (2026-10-13)

**Found by code audit:** the runtime reset its consecutive-attempt count as
soon as the server activated a connection. A server that activates and then
drops at once (peer close at a frame boundary is recoverable) therefore gave an
unbounded cycle: every 1.5-2 s a fresh Noise handshake, login, active IQ,
presence, ping and prekey/device work. Nothing reserved was replayed, but
repeated logins are exactly the avoidable client-induced load this project
must not generate.

**Correction (client policy, not an APK value):** the count now resets only
when a connection that reached Ready ends after staying up for at least
`transport.reconnect.max_delay_ms` (default 60 s), or on an explicit `connect`.
An activate-then-drop loop exhausts `max_attempts` with the usual doubling
delays and then stops as `Disconnected`. A flaky network whose connections
last under a minute now ends `listen` after the budget instead of retrying
forever; restart it deliberately. The APK's own reconnect schedule is
**untraced**; this is a conservative local bound.

**Tests:** `recoverable_loss_reconnects_with_fresh_epochs_bounded_attempts_and_kept_reservation`
now shows a stable connection resetting to attempt 1, then three activated but
immediately dropped connections exhausting the budget;
`waiters_span_backoff_while_nudge_connect_and_disconnect_control_the_wait`
shows a brief activation continuing the count (attempt 2).

## Activation reply admission correction (2026-11-04)

**Confirmed / implemented offline:** activation requires exact result/error
before the pending-ready branch can complete or refuse it. Same-ID non-reply
IQs stay captured without ending receive or starting post-activation writes.
[APK 43.72 0ln.A01 and actor regression](network-correctness-audit.md#activation-reply-type-admission-2026-11-04).

## Keepalive reply admission correction (2026-11-04)

**Confirmed / implemented offline:** pending pings require exact result/error
for settlement. Non-reply IQs remain captured without refusal or clearing the
pending ping; its original timeout remains active. [APK 43.72 0ln.A01 and actor tests](network-correctness-audit.md#keepalive-reply-type-admission-2026-11-04).

### Independent keepalive response deadline (2026-11-04)

**Fixed, offline:** heartbeat maintenance writes could delay an outbound ping,
then the next heartbeat expired it after only the remaining fraction of the
interval. A paused-clock regression reproduces a19-second maintenance delay
followed by a ping that previously timed out1second later. Each ping now owns
an admission-time deadline and a separate timeout selection; silence still
produces the existing recoverable Timeout after the configured full window.
Heartbeats cannot send a second ping while one is pending. Existing response
correlation, duration policy, request shape and reconnect classification remain.

**Confirmed static, APK43.72:** the pre-ACK confirmation ping is an empty
IQ/get/w:p to s.whatsapp.net. 0Sf.A06 registers its ID callback in0ln.A08 before
send admission, with an independent Handler delay (32000ms for this native
purpose). [Request, timer methods and regression limits](apk/2.26.43.72-prekey-upload-replies/README.md#confirmation-ping-request-and-independent-timeout-2026-11-04).
The native pre-ACK delay does not replace Rust's local keepalive setting. This
does not port durable ACK replay/retirement, or guarantee timely observation
while the actor is blocked in a write. No live operation was performed.

### Keepalive queue lookup in large stores

**Confirmed in Rust, offline.** On a maintenance tick the listener checks for
pending device syncs and read receipts before sending a due ping. It also
starts draining pending actions. Each queue used to decrypt the whole checkpoint
table to find its rows, including archived inbound frames.

Device selection now reads the `device-sync-pending:` range. Automatic selection
and reservation share one write transaction, so a completed or changed device
request cannot disappear between selection and reservation. Device ordering,
the local 64-user batch size and the connection's attempted revisions still
apply. Action and receipt reservations page through the `action-outbox:` and
`receipt-outbox:` keys respectively. They open the current row in the reservation
transaction, where the account, deferral and pending-state checks run. Receipt
ACKs open their original callback and members. Action settlement validates the
first sequence counter against the action rows. Receipt and action inspection
also read only their respective ranges.

| Median time for three idle queue checks | Empty store | With 8 MiB of unrelated checkpoints |
| --- | ---: | ---: |
| Before | 207 µs | 3,337,277 µs |
| After | 250 µs | 190 µs |

**Observed locally.** Both binaries used the debug workspace library on the
same workstation and database files. The fixture wrote 1,024 encrypted v1
checkpoint values of 8,192 bytes each. Each sample called
`DeviceSyncCursor::begin_next(Interactive)`, `receipts::reserve_pending_owned`
and `actions::reserve_pending` against empty queues. Each cell is the median of
five passes after a warm-up. Network latency, phone performance and the cost of
scanning a queue with many settled rows were outside this measurement.

The actor regression places an unrelated checkpoint with a different record
version in the active store. Previously the listener closed before the next
scheduled write. The corrected listener writes the device query, read receipt,
ping and action, processes both matching acknowledgements, then answers a
server ping. Reopening the store shows the accepted outcomes and the original
unrelated bytes. A separate regression places an unreadable row inside each
queue and verifies that reservation fails atomically and pending work survives.

**Confirmed in APK 2.26.43.72.** `0Sf.A06` calls `0ln.A08` to register the
callback before dispatch on its ready branch. The database measurements describe
the Rust implementation. Actual keepalive timing during multi-week use remains
**unknown**. [APK request and timer evidence](apk/2.26.43.72-prekey-upload-replies/README.md#confirmation-ping-request-and-independent-timeout-2026-11-04).

### Actor IQ waits expire independently (2026-11-04)

**Confirmed local defects, fixed offline:** prekey upload and device-query waits
had30-second monotonic deadlines, but only a20-second heartbeat checked them.
A reply at31seconds could settle either request before the40-second tick. In
paused-clock regressions, the old code promoted50 prekeys to uploaded and
converted a reserved device query to server-refused from such late replies.

The actor now selects each wait's own deadline. Expired uploads drop only their
session-local waiter and keep durable outcome_unknown/key reservations. Expired
device queries are deferred for this session while pending users and the durable
query row remain unchanged. Existing admission
triggers and the selected30-second local durations are retained.

Prekey, device-query and keepalive reply admission also checks that its waiter
has not expired, so a simultaneously ready incoming branch cannot settle an
expired waiter merely by winning select. Original inbound capture still commits
before reply handling. Session monotonic deadlines are not reconstructed from
wall-clock/server timestamps after restart; offline library settlement/inspection
and other request families remain separate authority boundaries.

**Confirmed static timing architecture, APK43.72:** 0Sf.A06 registers a pending
ID callback through0ln.A08 before send dispatch; positive delays use an
ID-specific Handler message. [Retained methods](apk/2.26.43.72-prekey-upload-replies/README.md#confirmation-ping-request-and-independent-timeout-2026-11-04).
That supports independent request timers, not proof that30seconds is this APK's
native timeout for both families or that Rust now ports its entire callback map.
The earlier native pre-ACK confirmation ping's32-second delay remains distinct.

Regressions: late_prekey_reply_cannot_settle_between_deadline_and_heartbeat and
late_device_reply_cannot_settle_between_deadline_and_heartbeat. They preserve
late captures, check uncertain/query/pending-user state, service an inbound ping
and reopen without reinstalling account material. The former verifies50 keys
remain uncertain and none uploaded; the latter verifies the query remains
identical instead of storing a late503 refusal.

**Limits:** awaited writes may still delay observing expiry. Device admission
and unrelated maintenance remain on their existing cadence. Outgoing/group
waits and other request families are not converted by this chunk; full
network timing remains unverified. No live operations.

### Preparation expiry hardening (2026-11-04)

**Confirmed local / offline:** the actor now owns independent direct/group
preparation timers and refuses expired replies before advancing dependent sends.
Existing durations, durable uncertainty and no-retry policy are preserved.
The late group-device regression fails before the fix and passes afterward,
including durable reopen. Native distribution ACK ownership remains untraced.
[Evidence, regression and limits](network-correctness-audit.md#outgoing-preparation-owns-its-deadline-2026-11-04).

### Comparison sends share message ACK classification (2026-11-04)

**Confirmed local defects / fixed offline:** CLI comparison direct and final
group sends stored every nonaccepted ACK as server_refused, including numeric459.
The out-of-band group distribution loop accepted any ACK family without an
error and did not preserve the matched ACK itself with its other captures.

All three now use messaging::message_ack_outcome: ordinary message-class ACKs
classify as accepted/refused; numeric459 is AuthChallenge before class dispatch;
other ACK families are Unrelated. Challenge/unrelated map to outcome_unknown
and return an explicit no-retry error after saving the response. Distribution
ACKs are preserved through the encrypted inbound capture path, and unresolved
ones stop the loop before any later distribution/group write. They do not
confirm sender-key possession. Original intents remain nonreplayable.

**Confirmed static support, APK43.72:**1rH.A03's class dispatch and special459
diversion, Integer.parseInt grammar and callback-map distinction are retained
in [auth-challenge evidence](apk/2.26.43.72-ack-auth-challenge/README.md) and
[ACK admission evidence](apk/2.26.43.72-distribution-ack-admission/README.md).
The shared helper classifies a node only; ID/address binding remains the caller's
duty. Existing wait_for matches tag/ID. Full native expected-address tuples,
participant/type/edit rules and challenge recovery remain incomplete.

The bounded CLI exits with uncertainty rather than waiting for a later matching
family; this is local no-replay policy, not a port of the native callback
scheduler. Existing ordinary refusal statuses remain unchanged. Historical
saved server_refused rows are not rewritten. This chunk adds no retry, reset,
new request shape or live operation.

Validation: protocol table covers missing/wrong classes, numeric459 decimal
variants including full-width digits, ordinary500, accepted ACKs and non-ACK
nodes. Existing durable actor reservation regressions still exercise the same
shared challenge parser. Full socket-level CLI sequence coverage is not claimed.

### Comparison IQ waiter reply admission (2026-11-04)

**Confirmed local defect / fixed offline:** messaging::wait_for matched only
node tag and ID. A same-ID IQ get/set, absent type, empty type or differently
cased Result could return as a request response, ending the wait and reaching
a caller's success/refusal or parsing path. The shared comparison waiter now
requires exact result/error for IQs. Other stanza families keep tag/ID matching;
message ACK classification remains separate.

**Confirmed static, APK43.72**, SHA-256887a6f94…0c2e:
0ln.A01 reads type and invokes CK4 only for result and Bvj only for error;
unexpected types reach unexpected_recv_iq_type diagnostics/assertion.
[Retained REA method](rea/2.26.43.72-authkey-outcomes/incoming-iq-callback.json),
Evidence ev_445bcabed23b1091f4b30e63e2bd073f980299ad5b82df8787e84b425d8bf9c2.
This supports dispatch grammar, not identical native pending-map lifetime or
assertion/error policy. Rust retains unmatched IQs in its existing bounded
pending buffer and continues awaiting a valid reply. No new resend.

The existing30-second whole-operation timeout and32-node count bound remain
local policy. Regression comparison_iq_wait_only_admits_native_result_error_replies
fails with the old extracted predicate and passes after the guard; it covers
request/absent/empty/case-mismatched types, both response types, wrong IDs/tags
and unchanged ACK tag/ID admission. This is a predicate regression, not a new
encrypted-socket integration proof or complete native callback-map parity.

**Remaining capture gap:** wait_for returns buffered unmatched nodes only on
success. Timeout, terminal stanza, read error and count exhaustion currently
discard that local buffer; the helper has no store parameter. That loss is not
fixed by this admission guard and must be addressed separately. Generic ACK sender
normalization and challenge-controller integration also remain incomplete.
No live traffic or account operation.

### Comparison wait captures survive failed exits (2026-11-04)

**Confirmed local defect / fixed for repository CLI callers:** wait_for kept
unmatched decoded nodes only in its pending Vec, returned only on success.
Timeout, transport error, terminal stanza and count exhaustion discarded that
buffer before callers could persist it. This impaired diagnosis of reserved
requests; it was not evidence those requests had never reached the server.

New messaging::wait_for_captured uses the same bounded read/match loop with an
observation callback that commits each decoded node through inbox::preserve
before matching, checking a terminal tag or advancing the count. It captures
the matched reply too. Capture failure propagates and stops the operation; it
does not authorize settlement or another write. Every current repository CLI
comparison IQ/ACK wait now supplies its existing encrypted store, including
media routes, direct/group key queries, distributions and group retry refetch.
Older successful-path captures remain for compatibility and content-hash writes
remain idempotent; these are diagnostics, not ACKs or processing confirmations.

The existing public wait_for signature is retained for callers without a store;
it still has no durable capture guarantee. Both wrappers share the same IQ
result/error admission,30-second whole-operation deadline and32-node bound.
An explicit post-observation monotonic check prevents capture latency from
allowing reply settlement after the deadline. Blocking storage can delay
observing expiry; no hard real-time responsiveness guarantee is claimed.

**Evidence scope:** this is local diagnostic/persistence hardening, not a claim
that the APK uses our inbox table or content-hash keys. The pinned43.72
[IQ callback grammar](rea/2.26.43.72-authkey-outcomes/incoming-iq-callback.json)
remains the admission reference; native callback-map/challenge parity and
per-request durable recovery are separate work.

Regression decoded_wait_captures_survive_each_exit_and_reopen_without_settlement
uses the actual shared wait loop and encrypted ProtocolStore. Synthetic readers
exercise valid response, timeout, read error, terminal stanza, count exhaustion
and injected capture failure. After reopen, every committed decoded-node
capture exists and a saved uncertain intent remains unchanged.
Capture failure prevents reading the queued matching response. The test is
not an encrypted-socket/Noise interoperability proof.

**Limits:** undecodable or partially read frames do not produce a Node and are
not captured by this helper. Nodes not yet read at timeout cannot be preserved.
No existing historical loss is reconstructed, uncertain send is replayed,
identity is changed, or server wait is overridden. Raw-node capture alone does
not perform protocol ACK/business processing for unrelated notifications.
No live account or network operations were used.

### Undecodable comparison wait frames retained (2026-11-04)

**Confirmed local gap / fixed offline:** wait_for_captured persisted decoded
nodes but still used read_node, which discarded a decrypted frame on stanza
inflation or binary decode failure. It now reads FrameRead and preserves an
Undecodable frame through the existing encrypted inbox capture mechanism
before returning a fixed uncertainty/no-retry error. Already captured decoded
nodes remain. The loop never classifies the malformed frame as a response or
ACKs it, and never reads another node after that failure.

The stored record retains the exact decrypted, pre-inflation frame, fixed codec
error class, first observation time and epoch=None (comparison/lab window),
using the existing content-hash identity. The existing default `undecodable`
command lists these captures redacted and rechecks them with the current
decoder; it does not send traffic or automatically settle them. Capture-store
errors propagate and cannot become successful request settlement.

The shared wait-loop regression now includes malformed binary and invalid
compressed payload cases after two decoded unmatched nodes. It verifies the
error, all prior captures, exact saved frame bytes/class/size, absent actor
epoch and unchanged uncertain send intent after reopening the encrypted store.
Reader injection tests the shared control flow and capture storage; it is not
a Noise-handshake or live malformed-server test.

**Evidence/authority:** this is local diagnostic hardening, not a reconstructed
APK decoder-failure policy. Existing native result/error dispatch evidence
remains the admission reference; whether the APK continues or closes after each
decode failure remains untraced. The comparison waiter exits conservatively.
The ordinary actor's existing continue/capture policy is unchanged.

**Limits:** ciphertext that fails authentication, incomplete frames and data not
yet read do not yield a decrypted frame for this path. The legacy no-store
wait_for remains uncaptured. The earlier decoded-only comparison limitation is
closed for successfully decrypted records; no old missing evidence is restored.
This adds no replay, account reset, fabricated response, new route or live operation.

### Activation reply grammar and deadline ownership (2026-11-04)

**Confirmed local defects / fixed offline:** comparison receive classified any
same-ID IQ as activation result/refusal, including request-shaped IQs. Actor
activation already checked result/error but could admit a late result when the
incoming select branch won against its elapsed timer. Both also started their
30-second response window only after the activation write completed.

The comparison path now uses shared messaging::iq_reply_matches, admitting only
exact IQ/id/result-or-error, and checks its deadline after capture. The actor
checks the same grammar and monotonic deadline before activation-triggered
availability, readiness and startup work. Both create the existing30-second
deadline before sending the request. An awaited write can still delay timer
observation; completion does not restart the response window or authorize a
late result. No activation resend or identity reset was added.

**Confirmed static architectural support, APK43.72:**0ln.A01 dispatches exact
result/error, and0Sf.A0A registers through0ln.A08 before request dispatch.
A08 schedules an ID-specific delayed Handler message for a positive duration.
[Retained callback grammar](rea/2.26.43.72-authkey-outcomes/incoming-iq-callback.json),
[registration](rea/2.26.43.72-authkey-outcomes/pending-registration.json) and
[send order](rea/2.26.43.72-authkey-outcomes/send-iq-internal.json).
This supports grammar and timer ownership, not proof of a native30-second
activation duration or complete callback-map/activation scheduler parity.

Regressions: activation_admission_rejects_the_deadline_boundary_and_later_replies
checks result/error before, at and after expiry using the production admission
helper. slow_activation_write_does_not_restart_the_response_deadline holds the
fake activation write for31seconds, then verifies prompt terminal uncertainty,
no readiness and no availability/startup write. Existing non-reply IQ actor
coverage and native server ping/activation cut tests remain. The comparison
loop's encrypted-socket behavior is not independently newly exercised here.

Captures precede reply admission. A comparison request-shaped activation IQ
stays captured rather than becoming a refusal; if no timely valid
response arrives, activation remains unconfirmed. Existing account/key/send
reservations are not cleared by expiry. Other reply families, awaited-write
responsiveness and full native request-address policy remain separate audits.
No live operations.

### Activation and keepalive during a stalled write

**Confirmed in Rust, offline.** On commit `216d0fe0`, the persistent listener's
writer admitted an activation request at the instant its response window
expired. A separate encrypted comparison request had a 30-second callback
window and a 60-second socket timeout. When the peer stopped reading partway
through the request and resumed at 40 seconds, the write completed and the
caller only then reported expiry.

The listener now carries the activation or keepalive deadline from admission to
writer dequeue and through encrypted I/O. The same deadline bounds the actor's
wait for writer capacity and completion. A delayed-wakeup regression made
the socket writable at the exact deadline. The timer wrapper alone resumed
the write. The writer now checks the deadline on every poll, including that
wakeup. Expired queued requests are refused
before encoding. Activation expiry retains its uncertain, terminal outcome.
Keepalive expiry retains the configured bounded reconnect policy for the same
account. When the write stalls, a change to the authenticated account or
a server end already identified by the reader stops automatic reconnect.

The comparison CLI uses `messaging::write_node_until` for receive activation.
Its correlated request helpers also use this writer, including the media-route
helper with its separate 32-second callback window. A partial record consumes
the encrypted channel and leaves the original reservation uncertain. The
existing shorter socket timeout can still expire first.

**Tested with an encrypted local peer.** A one-byte duplex buffer lets the peer
read the record header and one byte, then stall an actual listener write. With
a 60-second socket timeout and a paused Tokio clock, activation ended at 30
seconds. On a separate connection the peer completed activation and received
presence. The first keepalive became due at 20 seconds and expired at 40
seconds from startup. The peer received only a prefix of either stalled
record. A 32 KiB comparison request expired at 30 seconds, refused a further
write on that channel, and retained its original reservation across reopen.

**Confirmed in APK 2.26.43.72.** On their ready branches, `0Sf.A0A`
(`0076..007c`) and `0Sf.A06` (`0052..0058`) call `0ln.A08` before handing
the message to `0Sf.A05` (`00a6..00ac` and `0080..0086`, respectively).
These are method-relative byte offsets from `xtask apk-smali`, APK SHA-256
`887a6f94f6614791cfa845fe0b9990c064326d8b89cd71d81e817fc9fd530c2e`.
The stalled-write policy and measured intervals describe Rust. Native kernel
write cancellation and multi-week live behavior remain **unknown**.
[APK callback registration](rea/2.26.43.72-authkey-outcomes/pending-registration.json).

### Comparison request deadlines start before write (2026-11-04)

**Confirmed local timing gap / fixed offline:** comparison IQ/message callers
performed write_node and only then started wait_for_captured's30-second window.
A slow request write could therefore extend request ownership by a fresh30s.
Activation was already fixed separately; the remaining9 repository comparison
write/wait pairs now use messaging::write_and_wait_captured.

The helper creates the existing30-second monotonic deadline before exactly one
write and passes that same deadline into the capture-aware wait. An expired
deadline immediately returns uncertainty without reading a queued late response.
The existing post-capture expiry guard also remains. Request envelopes, IDs,
query batching, encryption and saved send reservations are unchanged. No send
is reserved or retried by the helper itself; the caller retains that duty.
Membership/read-only and retry-refetch request durability is not newly claimed.

Covered pairs: group membership, device batches, directory batches, direct
distributions, final group send, group retry key refetch, direct message send,
media-route query and direct-message key query. Other unpaired writes and
receive loops retain their existing policies. Read-only wait_for and
wait_for_captured APIs still start a window when called; request senders should
use the new combined helper to avoid splitting deadline ownership.

**Confirmed static architectural support, APK43.72:**0Sf.A0A calls0ln.A08
registration before A05 dispatch; A08 schedules its positive-duration callback
timer by ID. [Retained send order](rea/2.26.43.72-authkey-outcomes/send-iq-internal.json)
and [registration](rea/2.26.43.72-authkey-outcomes/pending-registration.json).
The separate [ACK APIs](apk/2.26.43.72-ack-api-variants/README.md) also register
with0Th before dispatch; their full timer policy remains distinct.
This supports registration-time ownership, not a claim that30s is the native
duration for every covered request or that all native scheduling is ported.

Regression expired_request_deadline_is_not_restarted_when_reply_wait_begins
advances the paused clock past a preexisting deadline before entering the actual
shared wait loop, then verifies Deadline and zero reader calls despite a queued
matching result. This models slow-write latency; it is not a new encrypted
socket integration test. Existing decoded/malformed capture and uncertainty
reopen regressions exercise the same deadline-aware core.

**Limits:** a pending write is still governed by its existing transport I/O
policy and can delay observation of the response deadline; it is not silently
cancelled by this helper. A failed write returns its existing error. Unread
late records are not captured, and expiry never proves the server did not
receive the write. Original uncertain intents remain nonreplayable. No native
request-address/challenge-controller parity, new route or live operation.

### Receive application-padding admission — 2026-11-05

APK43.72 EHq.A00 uses the unsigned final count and keeps only a nonempty prefix;
it does not require repeated tail bytes or count<=16. Shared direct/prekey/group
receive now follows that rule after crypto authentication/block unpadding. Empty
or invalid framing stays captured without retry, confirmation or Rust atomic
message-state commit. [Evidence, tests and native durability/ACK limits](outgoing-retry-receipts.md#application-padding-count-and-retry-admission-corrected--2026-11-05).
No live acceptance or complete native commit policy is claimed.

### Action callback lifetime — 2026-11-05

Normal receive settles one-shot IQ actions only through callbacks owned by a
locally successful write on the current drive. Durable Sent reservations survive
disconnect as holds, not live callbacks. Explicit captured-reply reconciliation
and independently owned membership waits are separate. [Evidence, regressions and limits](replay-safety-audit.md#one-shot-action-callbacks-stay-with-their-connection--2026-11-05).

## AB-properties callback timer ordering — 2026-11-05

**Confirmed static / inferred race boundary:** current APK HBE.A00 passes
32000ms to0Sf.A0W/A0A; ready admission registers0ln.A08 before dispatch.
The positive-duration timer starts with queued ownership and is not restarted
byA0C promotion. Expiry handler4/A03 removes callback ownership; HyT selector2
BsS returns without scheduling a retry. Response lookup cancels the tracked
timer before its later response claim, without an independent age comparison.
An overdue timer is not proof that its callback has already expired.
[Complete producer/admission/expiry exports and limits](apk/2.26.43.72-abprops-callback-timer/README.md).
Rust's connection-scoped action owner still lacks per-action expiry. Porting
requires producer-specific timing and competing claims; a universal32s cutoff
or fresh post-write budget is unsupported. No runtime behavior or live traffic
changes in this research chunk.

## Initial AB-properties callback expiry ported — 2026-11-05

**Implemented offline / confirmed static timer:** the normal connection now
expires the initial abt/get/props protocol1 empty-hash callback32s from the
pre-write boundary, including local-write delay. A dedicated select branch
releases callback authority without changing the durable Sent row, replaying,
applying configuration or stopping receive. Response claims cancel the timer;
an overdue timer not yet dispatched remains a competing event, not a separate
reply-age predicate. Other action producers receive no invented default timeout.
[Producer, not-ready placeholder removal, implementation and regressions](apk/2.26.43.72-abprops-callback-timer/README.md).
Paused-clock unit and normal-driver tests cover expiry, reply cancellation,
late replies, write delay, unrelated IQs and continued receive. Rust serializes
expiry after awaited local writes; full Android concurrent scheduling, other
producer durations and configuration scheduling remain open. No live traffic.

## Block-list read/change callback timing corrected — 2026-11-05

**Confirmed static / implemented offline:** current APK1dH.A05 block/unblock
uses20000ms through0Sf.A0W/A0A;1dH.A0M fetch passes0 throughA0Q/A06,
which supplies no positive-duration replacement. The normal Rust loop now
expires block/unblock live callbacks20s from the pre-write boundary, retaining
Sent uncertainty without list/hash mutation, rollback or retry. Fetch receives
no invented20/32s timeout. Reply cancellation and expiry remain competing claims.
[Complete producer, failure callback, tests and limits](apk/2.26.43.72-blocklist-callback-timing/README.md).
Paused-clock tests cover19/20s, delayed write, result/error cancellation and
fetch reply at60s. Normal-driver delayed-write/late-reply tests now cover both
changes and initial AB-properties, continued receive and no resend/projection.
The native change failure callback reaches2KT.CE5(false); its concrete downstream
side effects remain open. Full native scheduler parity and other producers'
deadlines remain unfinished. No live account operation.

## Account-default disappearing timer callback expiry — 2026-11-05

**Confirmed static / implemented offline:** current APK ChangeDMSettingActivity.A0c
set and0oy.A00 get both pass20000ms to0Sf.A0W. Normal live action ownership
now assigns20s to these account-default shapes from the pre-write boundary.
Expiry preserves durable Sent uncertainty without replay, applying the requested
value or local rollback. Result/error cancels that timer. Per-chat E2E timer
messages and usync disappearing_mode children do not inherit it.
[Producer, native success/failure distinction, tests and limits](apk/2.26.43.72-default-timer-callback/README.md).
Paused-clock tests cover19/20s, delayed write, result/error and a separate
AB-properties callback surviving until32s. The normal-driver expiry test also
covers default-timer write delay, late reply, receive ACK and no resend.
Native timeout publishes the saved duration through observers; successful
callback has a distinct preference-write path. Complete Rust default-setting
adoption, alternate-mode gates, native error/observer behavior and exact
concurrent scheduling remain open. No live account operation.

## About reply semantics and UI/network lifetime distinguished — 2026-11-05

**Confirmed static / implemented offline:** current APK FxR.A04 sends writer29,
which storesJAj in a legacy map shared by1rj/1rh/1rD. SetAboutInfo.A5f's32s
UI wait does not itself remove the callback in the selected handler. No32s
network timer is invented for About. Selected reader teardown invokes failure
callbacks then clears this map; full lifecycle/concurrency policy remains open.
Native outer result removes the callback andJAj.A02 ignores the payload, so a
synthetic nested error extension must not turn typed About success into refusal.
Rust now preserves this producer-specific meaning; outer error/code and other
producers' nested refusals remain intact. [Full alias/dispatch evidence and regression limits](apk/2.26.43.72-about-callback-lifetime/README.md).
Paused-clock regression covers empty/nonempty About at60s, independent32s
AB-properties expiry, outer result/error and duplicate claims. Normal-driver
regression verifiesOk/no refusal code, continued receipt ACK and no resend.
Saved About adoption, UI observers and full native lifecycle remain unfinished;
no live account operation or observed server extension response is claimed.

## Profile-photo callback construction and upload result — 2026-11-05

**Confirmed static / implemented offline:** current Hyd.A00's namespace helper
also returns the to=s.whatsapp.net attribute, which Hyd appends; the existing
Rust address is confirmed rather than inferred. 6p1 lookup builds that address
explicitly. Both selected producers pass duration0 through distinctA0W/A0R
wrappers, so no generic20/32s callback timer is assigned. Upload success requires
the first child picture and ignores later error extensions; Rust now preserves
this typed success shape instead of reporting a synthetic nested refusal.
Outer errors and other action refusal parsers remain intact.
[Producer/helpers, separate lookup parser, tests and limits](apk/2.26.43.72-profile-photo-callbacks/README.md).
Tests cover exact4/5 attribute counts, server address, same-connection claims at60s,
outer result/error, duplicate/mislabeled requests and normal receive continuation.
Lookup result adoption, full malformed-result admission, cache/removal/account-center,
target normalization and image transforms remain unfinished. No live traffic or
observed server extension response is claimed.

## Two-step verification callback and diagnostic privacy — 2026-11-05

**Confirmed static / implemented offline:** current1HL.A07 passes32000ms to
0Sf.A0W; FUS.CK4 schedules original supplied values without reading response
payload. Normal two-factor-set callbacks now expire32s from pre-write start,
retaining Sent uncertainty without retry or credential adoption. Typed outer
result ignores nested error extensions; outer error/code remains separate.
[Producer, timeout/success paths, tests and limits](apk/2.26.43.72-two-factor-callback/README.md).
TwoFactorChange's derived Debug exposed PIN/email; custom Debug now preserves
field presence and redacts values without changing inputs or request bytes.
Paused-clock tests cover31/32s, delayed write, PIN/disable/email-only changes,
result/error/duplicate and unchanged durable rows after expiry. Normal-driver
late-result/receive/no-resend test includes this producer. Native credential
adoption, encryption, email-status job and error/observer behavior remain open;
no live account operation or server extension response is claimed.

## Trusted-contact token callback and execution-time gap — 2026-11-05

**Confirmed static / implemented offline:** current infra/privacytoken
GeneratePrivacyTokenJob.A0L request299 uses32000ms through0Sf.A0W. This is
separate from client-auth request314. Normal trusted-contact callbacks now
expire32s from pre-write start, retaining Sent uncertainty and scheduled state
without retry/window reset. Typed result follows8R8 selector3's captured-data
success rather than generic nested-refusal parsing; outer errors stay separate.
[Full job/callback evidence, tests and important remaining gap](apk/2.26.43.72-privacy-token-callback/README.md).
PN/LID tests cover31/32s, delayed write, result/error/duplicate, checkpoint
preservation, unchanged same-window scheduling and same-namespace exclusions.
Normal-driver late-reply/receive/no-resend test includes the actual scheduler.
**Remaining confirmed gap:** the APK reloads scheduled state and checks the
execution-time threshold before constructing the request; Rust freezes t at
queue time. Queued supersession/coalescing, effective expiry/clock, success-store
and native job retry policy need a separate port. Sent rows must not be rewritten
or replayed as a workaround. No live account operation.

## Trusted-contact queued timestamp reload and age floor — 2026-11-05

**Confirmed static / implemented offline:**87x.A04 advances scheduled state before
pending-set admission; the job reloads the stored timestamp at execution. Queued
Rust token actions now coalesce by user/schedule owner and refresh their stored
wire from current state in the same transaction that marks Sent. Reserved bytes,
IDs and send facts are never rewritten or replayed. Legacy duplicate ownership
is recovered without resurrecting a current Sent/Ok/Error action.
[Native age-floor proof, ownership, clock and regressions](apk/2.26.43.72-token-reservation-refresh/README.md).
0hu's max-per-branch then min construction proves a mandatory182-day lower bound.
Reservation defers missing state, below-floor time and superseded rows, recording
optional ActionOutcome.deferred_reason for actions plain/JSON; unrelated drain
and receive continue. Scheduling/reservation use confirmed A04 clock semantics,
without inferred stanza time. Boundary, reopen, corruption rollback, legacy and
normal-driver tests cover these paths. Stricter configured bucket admission,
full native job/pending/retry/counterpart and success-store policy remain open.
No live account operation; the age floor is necessary, not full eligibility.

## Trusted-contact successful issue state — 2026-11-05

Confirmed current 0ht.A0V/8R8.CK4 selected timestamp persistence now accompanies
Rust token action settlement atomically. Captured request time confirms a matching
schedule/nulls real metadata, or advances nonnull real time while protecting a
newer schedule; missing state inserts captured completion, dominating state stays
unchanged. A0W carries nonnegative decoded issue time: known SQL NULL means prior
sent time, raw zero means unissued. Missing/negative projection initializes zero.
Legacy unknown completion history stays distinct.
Existing actions plain/JSON reports optional token_issue_completion without users
or times. No historical Ok replay/backfill; legacy missing metadata is unknown.
[Native source, independent SQL vectors, reorder/reopen/rollback tests and limits](apk/2.26.43.72-token-success-state/README.md).
Configured bucket policy, canonical counterparts and full job/cache lifecycle remain
unfinished. No live account operation or automatic replay is introduced.

## Contact-check preparation and reservation atomicity —2026-11-05

Confirmed local fault: separate action/correlation commits could leave a sendable
orphan on disk. queue_check now prepares both atomically. Real full-disk and
uncertain-fsync tests verify neither/both consistency after reopen. Existing
Queued requests lacking correlation defer with contact_check_correlation_missing;
invalid/mismatched correlation refuses locally, and unrelated eligible traffic
drain continues. No automatic correlation repair, Sent reset or replay.
[Fault evidence, native caller-dependent usync timers and tests](apk/2.26.43.72-contact-queue-atomicity/README.md).
Current0pD.A07 receives a caller timeout: selected HxV lightweight call is32s,
while another0p7 call is128s. Rust contact-check's exact factory/deadline remains
unported; no universal usync timer is inferred. No live traffic was sent.

## Single-contact projection bound to original request —2026-11-05

A reproduced local defect let a successful contact-check reply overwrite status
for any returned phone. Projection now reloads/validates saved request provenance
and applies only a uniquely matching requested number. Unrelated/duplicate/
missing-origin/malformed cases preserve contact data and record a content-free
ActionOutcome.contact_projection through existing actions inspection. Status,
projection diagnostic and once-only marker commit atomically; settled wire/reply/
sequence and historical consumed markers stay unchanged. No query is replayed.
[Red regression, disk-fault/reopen tests, inspection and native-policy limits](contact-projection-correlation.md).
Current native protocol integrity/backoff and exact factory/deadline remain open.

## Usync outer-refusal numeric metadata —2026-11-05

Confirmed current0pD.Bvj uses absent code0/backoff-1, unlike protocol-result
A01's absent-backoff default before its cap. Present values use signed JVM
parse and wrapping seconds*1000 capped at3600000ms. Durable usync get-action
outer errors now save optional ActionOutcome.usync_refusal with presence flags
and fixed numeric parse failures, exposed through existing actions plain/JSON.
Metadata survives projection/reopen; duplicate replies do not rewrite it.
[Full callback, independent JVM vectors, tests and scope limits](apk/2.26.43.72-usync-outer-refusal/README.md).
This does not enforce a wait, select an observer/deadline or replay historical
callbacks. Factory/read/reset/clock adoption remains unfinished; no live traffic.


## Contact backoff gates and reset callers — 2026-11-05

**Confirmed static**, APK2.26.43.72: the selected contact executor filters
protocols individually; its FULL contact/sidelist wait-key selection depends on
property37559. Exact0pQ.A02 direct callers are registration contact-sync start
and IBi selector16 scheduled by a contact `sync` notification. This event-bound
reset does not clear every wait key and is not generic retry permission.
[Evidence, delay arithmetic, branch scope and remaining port requirements](apk/2.26.43.72-contact-backoff-gates/README.md).
Rust eligibility/reset behavior is unchanged; query reachability, clock authority,
authenticated notification/reset adoption and effective configuration remain open.
No live account operations or server acceptance claims.


## Contact protocol refusal inspection — 2026-11-05

**Confirmed static and locally tested**, APK2.26.43.72: an outer usync IQ result
can carry a separate contact-protocol refusal. Actions now durably expose
`contact_protocol_refusal` with native backoff-first parsing, absentcode-1 and
absentbackoff3600000ms. Outer-IQ refusal defaults remain separate. Numeric
parse failures are fixed/redacted diagnostics, not guessed waits. Existing
plain/JSON actions inspection retains the field across projection and reopen;
duplicates cannot settle again. Legacy absent fields remain unknown.
[Source readers, JVM oracle, tests and unported adoption/wait policy](apk/2.26.43.72-contact-protocol-refusal/README.md).
Outer action status/per-user projection remain separate; no automatic retry,
wait enforcement, live operations or complete native integrity-policy claim.


## Pinned contact backoff clock and NTP scheduling — 2026-11-05

**Confirmed static**, APK2.26.43.72: contact backoffs use NTP-preferred08q.A00,
whereas token scheduling uses08q.A04. Constructor NTP cache admission is less
than one day; selected in-process getters do not expire it. Newly traced
property170 selects WorkManager12h/6h-flex versus12h elapsed alarm scheduling;
both setup paths also invoke acquisition immediately. A separate six-hour
process-static recent-success guard may skip it. Property2225 conditionally
controls the dual one-day adoption rejection; neither effective value is known.
[Source exports, field/caller census, search limits and port obligations](apk/2.26.43.72-contact-backoff-clock/README.md).
No Rust clock/eligibility, NTP acquisition, retry/reset or live account changes.


## Client keepalive error response correction — 2026-11-05

**Confirmed static / locally corrected**, APK2.26.43.72:1xa.Bvj routes a ping
IQ error through the sameFea(24) manager response as validated success. Rust
previously ended receive as nonrecoverable keepalive refused. A matched live
ping error now clears only that ping and receive continues with a fixed
redacted diagnostic. Duplicate old errors do not consume successor pings;
non-replies/late replies and unowned IQs retain existing admission. No clock,
account, request retry or restriction-reset authority is added.
[Callback binding, red/green regression and open cadence/schema gaps](apk/2.26.43.72-client-ping-errors/README.md).
Full native keepalive scheduling/configuration and successful-result schema
remain unported; no live account operation.


## Client pong success schema and consumed callback — 2026-11-05

**Confirmed static / corrected locally**, APK2.26.43.72:1xa.CK4 requires parsed
from, original-request ID equality, bounded signed-long t and exactresult.
Malformed responses throw recoverableLIL before the manager response, after
one-shot IQ callback removal. Rust now separates callback claim from ping timer:
malformedresult consumes the claim, leaves the original timeout active and
continues receive; a later same-ID validresult/error cannot revive it. Fixed
field diagnostics contain no supplied values. Error-response behavior remains
separate. Existing Rust JID text bounds are a local supported-path limit.
[Reader/exception/ownership proof, regressions and remaining gaps](apk/2.26.43.72-client-pong-schema/README.md).
No clock adoption, replay, new request, cadence/timeout change or live traffic.


## Client ping interval restarts on response — 2026-11-05

**Confirmed static / locally corrected**, APK2.26.43.72:1A7.A05 schedules the
next periodic ping from its accepted response. Rust's fixed shared tick could
send again1second after a response delayed19seconds. Separate maintenance and
next-ping deadlines now restart only the ping interval; queued work still drains
at its original local maintenance deadline. Invalid/duplicate/unowned replies
do not restart it. Red/green actor regression covers bothresult anderror.
[Evidence, packaged15s/240s/32s entries and resolver limits](apk/2.26.43.72-client-ping-scheduling/README.md).
Effective native durations/configuration/mode remain unported; existing local
values, wire requests, uncertainty guards and no-live-operation boundary remain.


## Client ping first-access configuration precedence — 2026-11-05

**Confirmed static**, APK2.26.43.72: ping getters use00G.A02 with
firstAccessValue=true, selectingA07 rather than the token getters' ordinary
cache. Selected readiness resetA0t replacesA0d, notA07. The SDK comparison
branch clones exposure options while preserving first-access semantics; a
successful legacy read can populate the winner before SDKputIfAbsent. Direct
SDK selection remains distinct. No effective value is inferred from raw AB
rows or missing specifiers, and cache owner/replacement scope remains open.
[Complete options/getters, field census and conditional precedence proof](apk/2.26.43.72-client-ping-first-access/README.md).
Research only; native effective timing/configuration remains unported. No live,
request, timer, retry/reset, account or clock behavior changed.

### 2026-11-05: final compiled ping defaults

**Confirmed static / derived static, APK 2.26.43.72:** whole integer-builder
argument-flow analysis of 08Y.<init>, A0B, A0I and A0Q finds 4158 integer puts,
3585 distinct keys, and exactly one write each for 15103=32000, 15183=240000
and 15270=15000. The final snapshot binds to this.A02; no later target write
replaces those entries. This closes the selected-assignment-only caveat for
these three keys. **Unknown/unported:** effective account values and configuration
owner lifetime. No runtime timer, retry, replay or live-account behavior changes.
[Reproducible bounded proof and limits](apk/2.26.43.72-client-ping-final-defaults/README.md).

### 2026-11-05: ping channel lifecycle and scheduler-mode authority

**Confirmed static, APK 2.26.43.72:** 0YB.A01 -> 2JJ selector 2 binds startup.
Same connected callback identity returns without resetting; new accepted channel
resets the ping counter/outstanding timestamp/timeout flag and schedules the
initial interval. Counter reset does not reset the configuration first-access
cache. Scheduler mode derives from push-registration preference presence and
logins_with_messages < 3, then effective property 6493 for Runnable selection.
**Unknown/unported:** actual preference/config values, complete owner lifetime,
on-demand/channel-replacement callback interactions and receiver failure paths.
[Source, exact field census and transition table](apk/2.26.43.72-client-ping-channel-lifecycle/README.md).
No runtime policy or live-account behavior changed.

### 2026-11-05: normal pings and ACK-confirmation callbacks differ

**Confirmed static, APK 2.26.43.72:** A08 uses normal A04 pending guards; direct
A0B callers also include offline-resume and coroutine pre-ACK confirmation.
Bound Fef14 and Feq9 continuations request A0J(marker) only after 1xa's validated
success, not IQ error or delivery failure. Enqueued manager-liveness work and
synchronous success completion have no join establishing a fixed execution order.
A0A additionally serves arbitrary calling/signaling callback families; shared
request shape does not establish shared response policy. **Still open:** registry
cleanup across channel replacement, coroutine cancellation and complete durable
replay/retirement parity. No Rust timing, retry, replay or account behavior changed.
[Producer census, constructor bindings and limitations](apk/2.26.43.72-client-ping-producer-families/README.md).

### 2026-11-05: ping registry reset and already-claimed callbacks

**Confirmed static, APK 2.26.43.72:** 1xZ.BVv selects gated alternate dispatch;
nonnull success continuations use 1xa's serial path. Reset A0F posts handler 3,
which snapshots/clears awaiting-response map A0H and schedules delivery failure.
Queued A0I and already-claimed worker ownership are distinct; no synchronous
all-callback cancellation follows. **Verified locally:** stale result/error from
a prior closed link cannot settle or extend the restarted link's ping after store
reopen. **Open:** complete queued disposal, native executor/registration ordering
and claimed-worker cancellation. No production timing/retry policy changed.
[Evidence, regression and limits](apk/2.26.43.72-client-ping-registry-lifecycle/README.md).

### 2026-11-05: disconnect cancels a scoped retriable-IQ job map

**Confirmed static, APK 2.26.43.72:** 0Sf.A0E holds delayed T56/TKl retry jobs,
not queued IQ callback ownership. Disconnect requests job cancellation; selected
coroutine cancellation forwards original delivery failure. Scheduling requires
remaining budget and callback CmQ permission; errors additionally require allowed
500..599 code excluding the retained eight-code set. Direct application caller
is a feature-gated status-privacy job, not every IQ. **Unported/unknown:** caller
callback eligibility, full job-queue/cancellation ordering and durable recovery.
[Complete callback/budget bodies, caller census and boundaries](apk/2.26.43.72-iq-retry-job-cancellation/README.md).
No runtime retry, replay, timer, account or persistence policy changed.

### 2026-11-05: status-privacy callback distinguishes root and nested errors

**Confirmed static, APK 2.26.43.72:** original 8RJ17 permits bounded wrapper retry,
but T56 reads root IQ code/backoff while the original reads nested error code.
Nested 500 alone reaches original code/future handling and the job's exception;
404 logs no settings without success adoption. Successful parser requires privacy
child/type before conditional audience persistence. **Open:** effective flags,
store transactions, scheduler limits and durable recovery. Rust has no matching
status-audience fetch/adoption path; no runtime retry or settings change added.
[Exact callback binding, branch table and limits](apk/2.26.43.72-status-privacy-fetch-callback/README.md).

### 2026-11-05: preserve About refusal callback codes

**Confirmed static / implemented offline, APK 2.26.43.72:** the ordinary About
error path processes signed Java Integer codes for each direct error child in
order, stopping on malformed present input. Existing generic u16 metadata lost
signed/large/subsequent values. Optional ActionOutcome.about_refusal now retains
the codes and malformed boundary atomically with settlement, exposed by actions
plain/JSON. Legacy absence remains unknown. Duplicate/reopen/no-replay and JVM
oracle tests cover the correction. No retry, cooldown or saved About adoption.
[Exact source, oracle and limits](apk/2.26.43.72-about-error-codes/README.md).

### Cancelled group preparation replies (2026-11-05)

**Confirmed local defect / corrected offline:** a cancelled pre-reservation group
intent now settles its owned current query and stops with intent_cancelled,
without another query, crypto adoption or actor disconnect. Cancellation after
InFlight remains rejected by the existing API.
[Actor red/green test, reply history, reopen and boundaries](normal-group-outbox.md#cancellation-while-a-preparation-query-is-pending-2026-11-05).
No reset, replay or live account operation.

### Direct-send cancellation reply audit (2026-11-05)

**Confirmed local behavior, regression added:** outgoing::Pending checks the
original outbox progress before directory parsing. A cancelled direct intent
returns no stanza for its matching result/error reply. Unlike the earlier group
defect, this path already avoided follow-up work and actor disconnection.
No production behavior was changed by this audit.

`cancelled_direct_key_reply_keeps_receive_and_original_reservation` exercises
the actual connection actor for both result and error replies after cancelling
a written key query. The result deliberately lacks a usable directory bundle,
proving cancellation is observed before that parser. Each reply is also
redelivered. The actor answers a subsequent server ping, writes no dependent
stanza, adopts no pins/sessions/sender keys and preserves the cancelled original
intent with zero attempts. Reopening retains both intent and query reservation
byte-for-byte and cannot select a new send for the same ticket.

**Diagnostic boundary:** the direct key-query checkpoint remains in its original
held state (normally outcome_unknown). That status describes the existing
reservation/replay guard; this audit does not reinterpret it as proof no reply
arrived. Authenticated inbound capture remains separate. The group cancellation
fix uses its existing action/device/key-batch settlement handlers; it does not
imply the direct path shares that checkpoint schema or must adopt cancelled
reply contents. Native job cancellation equivalence remains unproven.

**Next review boundary:** non-cancelled malformed classic directory input still
passes through prekey_user_for/prekey_bundle fallible calls in prepare_with_policy;
this cancellation regression does not establish their receive-failure handling.
No live operation, reservation reset, cancellation-after-InFlight capability
or automatic replay was added.

### Malformed direct directory replies stay intent-local (2026-11-05)

**Confirmed local defect / corrected offline:** matching result replies with
missing/foreign/duplicate selected users or malformed classic key fields escaped
prekey_user_for/prekey_bundle into the connection actor as errors, ending
receive. A bad signed prekey on a new classic session could likewise reach
connection-fatal crypto preparation. The actor regression reproduced closure.

Only the pure wire selector/classic-bundle parser failures are now converted to
the fixed invalid_directory_reply suspension reason. A new classic session's
signed prekey is verified before encryption; refusal uses existing
invalid_signed_bundle. The existing suspension transaction preserves the exact
authenticated reply encrypted at rest, original query ID/time, current pin
fingerprint and queued intent; it adopts no keys, reserves no ciphertext and
returns no outgoing node. outbox-suspended and the identity_suspension library inspector expose fixed
reason metadata. Neither reason satisfies identity_query_resumable, even under
ApkAuthenticated policy, and existing reservation/reopen guards prohibit a new
query for that ticket. No malformed bundle is retried classically or auto-resumed.

The actor regression malformed_direct_directory_reply_suspends_only_its_intent
covers missing list, foreign exact device, missing identity, short signature,
duplicate selected user, an error child under result, and a width-correct bad
signature. Matching redelivery produces no second send; an inbound ping proves
receive remains active. Original intent/zero attempts and empty pin/session/own
key tables remain unchanged. Suspension and exact query row survive reopening.
A stored pin with the wrong saved JSON type is a separate control: its read error
still terminates the actor, preserves the damaged row and is not converted to
a wire suspension. Store reads occur outside parser error handling; suspension
OCC/commit errors and later payload/crypto failures also remain visible.

**Evidence / limits:** classic field widths, exact selected-device matching and
new-session signed-prekey authentication reuse the existing APK-derived
signal::direct contracts (37.71 Bot.A03/CQc.A00). Current43.72 Dxh callback
parsing remains separately retained in
[wire attribution](apk/2.26.43.72-prekey-wire-error-attribution/README.md).
This is local intent/connection failure isolation, not proof of native callback
exception or job-scheduler equivalence. Outer IQ error behavior is unchanged;
error-under-result is not manufactured into a terminal server refusal. Existing
session signature policy, every later crypto failure and all other request
families are outside this correction. No live account operation or replay.

### Explicit resume refusal for invalid directory suspensions (2026-11-05)

**Confirmed local / regression strengthened:** all seven malformed-directory
and bad-new-session-signature cases now call the real resume_identity_selected
API after reopening, under both Pinned and ApkAuthenticated policies. Every
call returns no stanza and preserves every saved table and journal head. This
checks the explicit offline resume entry point, beyond the existing automatic
selection/no-send proof. No runtime resume policy changed: only the original
identity_changed reason is eligible for that policy path.

The outbox-suspended CLI help and plain summary now describe fetched directory
replies generally; the old identity/PQ-only wording omitted malformed directory
refusals. Individual fixed reasons and redacted peer tickets remain the same.
Inspection grants no send, trust adoption, query, reset or replay authority.
Native job equivalence and other suspension families remain outside this test.
No live account operation.

### Device-query deadlines fence ingestion and queued writes (2026-11-06)

**Confirmed local fixes:** public direct/cursor ingestion now rejects expired
claims with transaction rollback; cursor expiry defers users despite fresh
revisions. Standalone receive continues on classified expiry; grouped sends
block without adopting lists. Standalone/group device-query envelopes retain
the original deadline and refuse expired writes before encoding. Existing
prekey guards remain in the typed envelope. [Boundary regressions, coverage and
remaining limits](device-query-deadlines.md). No wire/timeout-length change or
live account operation.

### Device-query durable user/revision ownership (2026-11-06)

**Confirmed local fix:** writer dequeue and ingestion now require the saved
uncertain query's users/revisions to exactly match the original callback.
Changed/missing bindings refuse before encoding or application; historical
missing revisions are not inferred. Newer pending notifications remain distinct
from the original query binding. [Regression matrix, snapshot scope and limits](device-query-deadlines.md#durable-userrevision-ownership-2026-11-06).
No repair, new retry policy or live operation.

## Unexpected initial login nodes retain uncertainty

**Confirmed local result-classification defect, corrected offline**, baseline
`e0383e87`. record_login_reply_checked previously treated every non-success node
as refused and could copy its reason attribute into an authentication error.
A real-store regression supplied an IQ with reason403 after an owned login
reservation and reproduced status=refused. Such a node is not itself an explicit
login failure. This is a local classification correction, not a newly traced
APK state machine or proof of a server/account refusal cause.

Settlement now recognizes success and failure as its supported login outcome
classes. Other descriptions return a fixed redacted, non-reconnectable error
without modifying the original reservation, account, clock, identity/session
state or journal. The connect path still captures the authenticated node before
settlement, ends the attempt and drops its connection; it does not read another
node, invent success, reconnect or release uncertainty. stream:error remains
terminal but is not relabeled an explicit login failure by this result setter.
Full native pre-login interleaving/continuation behavior remains unported here.

Offline owned-reservation controls cover IQ, ACK, notification, stream:error and
an unrecognized description, each carrying reason403/time fields. The test uses
the actual capture/checked-settlement store seams, verifies fixed redacted error,
unchanged account/checkpoint/peer/session/outbox snapshots and journal, then
reopens the encrypted store and confirms the uncertain reservation still blocks
reserve_login. It does not emulate Noise/socket admission. Existing known success/
failure and stale-ownership tests remain controls. No live operation or wire
construction changed, and no server-directed wait/refusal is cleared.

## Initial login failure reason admission

2026-11-07. **Confirmed static/local defect, corrected offline**, baseline
`41f5204a`: pinned 0ZJ.A13 calls0Tp.A04(reason), whose required-text and
Integer.parseInt getters throw before reason mapping on missing/malformed input.
Rust previously stored such failure roots as refused/code=null and imposed a
five-byte unsigned parser on valid reasons. The initial checked result setter
now requires Java decimal text bounded to signed i32 before any settlement.
Invalid input preserves raw capture and the owned uncertain reservation with a
fixed terminal local error; no reconnect/replay follows. Valid failures still
settle as refused. Existing Option<u32> code representation retains nonnegative
values and represents negative native values as None; no reason meaning invented.

Owned real-store/reopen controls cover missing, malformed, i32 overflow, whitespace
and nontext input, unchanged state/journal and blocked re-reservation. Valid
Java sign/leading-zero/BMP-digit/i32-boundary controls check stored refusal/code.
This changes the initial library-login setter only; CLI lab-login, active-session
failure handling and complete native exception lifecycle remain separate.
See [complete methods and reproducible limits](apk/2.26.43.72-login-failure-reason/README.md).
No live request or server-directed refusal/wait was cleared.

## CLI shares initial login reply admission

2026-11-07. **Confirmed local defect/fixed offline**, baseline `51e5c1e6`.
The CLI lab-login path independently wrote malformed failure reasons as failure
and unrelated roots as stream_error/unrecognized, replacing an owned uncertain
reservation. Its five-byte ASCII-only reason filter also lost native-valid signed,
leading-zero, BMP decimal-digit and longer i32 values. The initial APK reader and
required integer evidence retained in the preceding section apply to this same
selected login sequence; no new native lifecycle is claimed.

Public pure connection.login_reply_reason now supplies common success/failure
root and required signed-i32 reason admission to both library and CLI. None
means success, Some means numeric failure, and unsupported roots/malformed failure
reasons return fixed local terminal errors. This helper authenticates nothing,
changes no storage and does not validate success identity fields or authorize
continuing/retrying login. Each caller still owns capture, snapshot and exact
reservation checks; CLI retains apply_cli_login_success in its settlement
transaction. Existing account/material ownership checks are unchanged.

CLI's actual settlement is extracted as record_cli_login_reply. The live path
still durably captures before calling it. Invalid replies now leave the original
unknown row intact and end the attempt. Valid failure retains historical CLI
status=failure and reason as canonical decimal text, including negative i32.
The library retains its existing optional unsigned code representation. Original
reason formatting remains in captured evidence; CLI output uses only parsed
numeric text. No arbitrary wire reason is printed. No historical row is migrated,
refusal cleared, payload replayed or active-session failure behavior changed.

The failing-before CLI regression settled missing reason as (failure,None).
Actual capture/settlement/reopen controls now cover missing/nonnumeric/overflow
reason and IQ/stream:error/notification roots carrying403; they preserve account/
checkpoint rows and journal, redact errors and keep re-reservation blocked.
Valid signed/leading-zero/BMP-digit/i32-boundary failures and success (with an
irrelevant malformed reason) verify stored outcome plus no second settlement
after reopen. Existing CLI identity/ownership and library malformed-reason
controls remain. Synthetic offline data only, no live account operation.

Validation: full workspace/all-feature suites, strict Clippy, CLI-reference
regeneration, OpenAPI library-symbol test, APK coverage, formatting, whitespace
and staged hygiene passed. Existing pinned evidence is reused; no raw APK or
private state is added.
