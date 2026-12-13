# Feature parity tracking

2026-10-13. One row per WhatsApp feature area named in the project goal, with
what is true now. This is an index, not evidence: each row links the document
that carries the APK build, method and confirmed / inferred / observed /
unknown labels. When a row and its linked document disagree, the document wins
and this row is stale. Update the row in the same change as the work.

**States.** **live** = seen working against the real server; **acked** = the
server accepted it, handset result unconfirmed; **offline** = implemented and
tested locally only; **partial** = some paths implemented; **modeled** = types
exist but nothing sends/applies it; **absent** = not implemented;
**parked** = deferred by the owner.

**Exposure.** CLI = `whatsapp-cli` command (see [cli.md](cli.md)). HTTP: by
default `whatsapp-cli serve` serves only the service/profile endpoints, `connect`
and `registration begin`; with `--store-routes` it also serves sixteen read-only
store inspections ([HTTP API parity](#http-api-parity)). Every other operation in
[openapi.json](api/openapi.json) is `x-transport: cli`. Library = public
`whatsapp_api` items listed in each operation's `x-library`.

## Account, registration and session

| Feature | State | CLI | Evidence | Blockers / next |
|---|---|---|---|---|
| Primary registration (SMS request, verify, 2FA PIN) | live (lab recipe): code request, OTP and DOB consent; account-PIN (`verify-pin`) and email-OTP branches offline | `lab-signup …` | [registration-lab](protocol/registration-lab.md), [after-otp](protocol/after-otp.md) | Default `registration begin` stays blocked until the pinned profile is observed; device_confirm_or_second_code, wa_old and passkey unimplemented; a wrong OTP (`mismatch`) and a `/v2/code` `ok`/`attached` answer stay blocked because their APK consumers are untraced ([audit](protocol/registration-safety-audit.md#plausible-not-verified)) |
| Login (Noise XX, certificate, primary payload) | live | `lab-transport`, `listen` | [messaging-transport](protocol/messaging-transport.md), [login-payload](protocol/login-payload.md) | Pinned 2.26.36.75 profile equivalence unobserved; login user agent/display name/attempt counter/session id/dnsSource/packed sequence info now APK-shaped, reconnect reason `UNKNOWN`; connectType only when the operator states the network class; startup writes unified-session `ib` before availability ([startup](protocol/startup-requests.md)) |
| Prekey upload and replenishment | live | `prekeys`, `listen` | [messaging-completion](messaging-completion.md) | KEM prekey upload untraced (see PQ row); no error backoff (local deviation) |
| Reconnect after recoverable loss | offline | `listen` | [messaging-transport](protocol/messaging-transport.md#reconnect-budget-stability-2026-10-13) | Refusals never retry by design; budget resets only after a stable connection; APK reconnect schedule untraced (local bound); no live reconnect observed |
| Two-step verification | live (set) | `two-factor` | [registration-lab](protocol/registration-lab.md#two-step-verification-and-resolving-an-unknown-outcome-2026-09-24) | Change/disable not live-verified; the first set attempt stays Sent/unknown |
| Ban appeal | partial: token recovered, nothing submitted | `ban-appeal` | [ban-appeal](protocol/ban-appeal.md) | Owner's decision; SubmitAnAppealForIP doc_id not recovered; named-operation acceptance unverified |
| Account recovery / re-registration of a banned number | absent | — | — | Out of scope without owner authority |
| Server AB properties / feature configuration | partial: one read sent live 2026-10-08, outcome unknown (stream ended); settled values are now applied per code (21198/21200/21201), and the `abprops` notification queues a forced read when the channel is ready | `abprops-query` | [feature-configuration](protocol/feature-configuration.md), [startup-requests](protocol/startup-requests.md#server-requested-refetch-abprops-notification) | Effective MobileConfig precedence; properties 2983 and 23639/23463 still lack an enabled consumer |

## Encryption and identity

| Feature | State | CLI | Evidence | Blockers / next |
|---|---|---|---|---|
| Classic Signal direct/group sessions | live | `lab-transport`, `listen`, `outbox-send` | [messaging-transport](protocol/messaging-transport.md), [groups](protocol/groups.md) | — |
| ML-KEM-1024 hybrid (0x44) sessions: send to verified PQ bundles, fan-out, refresh, inbox receive | offline | via `listen`, `outbox-send`, `actions --show` | [hybrid-outbox](protocol/hybrid-outbox.md), [hybrid-fanout](protocol/hybrid-fanout.md), [hybrid-identity-refresh](protocol/hybrid-identity-refresh.md), [kem-prekey-inventory](protocol/kem-prekey-inventory.md) | KEM generation/upload and the `pqsupport` predicate are implemented behind 21198/24160 (both false at the static default); PQ upgrade job, companion/attestation PQ and `context_jid` unported; no live hybrid message |
| Peer identity change (incoming, refresh, outgoing replacement) | offline; directory reads live (`peer-keys` 2026-10-07; automatic identity_refresh read 2026-10-09) | `peer-identity`, `peer-keys`, `peer-identity-query`, `identity-conflicts`, `actions`, `outbox-suspended` | [peer-identity](protocol/peer-identity.md), [identity-refresh-application](protocol/identity-refresh-application.md) | Native attestation state persistence; non-E2EE routing; no live identity change applied |
| Safety numbers / manual verification | partial offline | `fingerprint-display`, `fingerprint-compare`, `peer-verification` | [safety-number](protocol/safety-number.md) | Active scheme and complete inventory selection unverified |
| Read-receipt privacy setting | incoming account_sync adoption live-untested; classic SMAX fetch offline; explicit one-shot SMAX set offline | `account-privacy-inspect --fetch`, `account-privacy-set --value … --confirm --allow-live-request` | [read-setting-bootstrap](protocol/read-setting-bootstrap.md), [read-setting-sync](protocol/read-setting-sync.md), [account-privacy-notifications](protocol/account-privacy-notifications.md) | MEX/shadow fetch, MEX set, adoption of fetched values, live set validation | 
| PQ prekey deletion (`DeleteKyberPreKeysJob`) | writer + local wipe offline; startup trigger gated on a settled 21198 reply | `pq-delete --show`, `pq-delete --queue --confirm --allow-live-request` | [kem-prekey-inventory](protocol/kem-prekey-inventory.md#pq-disabled-deletion-implemented-2026-11-22) | PQ-session deletion, upgrade-candidate cleanup, live server acceptance | 
| PQ session upgrade (`isPqSessionUpgrade`) | writer reproduced offline; producer traced to a candidate drain; not sent | `peer-keys --preview-pq-upgrade` | [key-query-context](protocol/key-query-context.md#producer-is-candidate-driven-not-a-property-predicate-2026-11-22), [KEM inventory](protocol/kem-prekey-inventory.md) | session-type (REGULAR/PQ) keying, candidate store, live upgrade | 
| Trusted-contact (privacy) tokens | incoming stored and attached to presence subscribe; **issuing ours after a server-ACKed direct send implemented offline** (APK `HxT.A04` → `GeneratePrivacyTokenJob`, 182-day fallback window) | `listen` (automatic), `actions` | [token-issue](protocol/token-issue.md#implemented-issuing-our-token-after-a-direct-send-2026-11-01), [identity-token-refresh](protocol/identity-token-refresh.md) | Bucket properties unapplied; first live issue not yet observed |

## Messages

| Feature | State | CLI | Evidence | Blockers / next |
|---|---|---|---|---|
| Event responses | saved direct, group and held own-device fixtures offline | `events` | [responses](protocol/event-responses.md) | Live authentication, alias fallback, expiring parents, aggregation and sending |
| Event covers | ordinary image receive and cached retrieval offline | `events`, `media-list` | [covers](protocol/event-covers.md) | Parent association, live download, sending and display |
| Revoked album members | offline callbacks and scoped journal keys | library | [Revocations](protocol/album-links.md#revoked-album-members) | Live ordering unknown |
| TEE album selection | offline cursor lookup and peer recheck | library | [Selection](protocol/album-links.md#tee-album-member-selection) | Live races unknown |
| TEE album request rows | offline extra_data and peer checks | library | [Request rows](protocol/album-links.md#tee-album-request-rows) | Live transactions unknown |
| TEE album composition | offline branch classification | library | [Composition](protocol/album-links.md#tee-album-composition) | Persistence and live outcomes unknown |
| Album counters | offline stored row conversion and loaded and unloaded callbacks | library | [Counter rules](protocol/album-links.md#album-counter-callbacks) | Live callback timing unverified |
| Album membership | offline links, late headers, journal ordering and removal reconciliation | `events`, library | [album links](protocol/album-links.md) | Native late-header behavior, alternative insertion paths and live validation |
| Group invitations and album headers | receive offline | `events` | [readers](protocol/collections.md) | Joining, album sending and live validation |
| Calendar events and invitations | direct, group and held own-device receive offline | `events` | [calendar](protocol/calendar.md) | Updates, reminder scheduling, sending and live validation |
| Order messages | direct, group and held own-device receive offline | `events` | [orders](protocol/order-messages.md) | Sending, order actions and live validation |
| Catalog snapshots | structural direct, group and held own-device receive offline | `events` | [catalogs](protocol/catalog-cards.md) | Media validation, display, fetching, sending and live validation |
| Product cards and carousels | structural direct, group and held own-device receive offline | `events` | [cards](protocol/product-cards.md) | Rendering, fetching, sending and live validation |
| Native-flow menus | structural direct, group and held own-device receive offline | `events` | [interactive](protocol/interactive-menus.md) | Action handling, widget, sending and display |
| Hydrated templates | direct, group and held own-device receive offline | `events` | [templates](protocol/template-menus.md) | Non-hydrated formats, attachment retrieval, sending and handset behavior |
| Button menus | structural receive for direct, group and held own-device copies offline | `events` | [button menus](protocol/button-menus.md) | Flow-specific dispatch, media retrieval, forwarding exceptions, sending and handset behavior |
| Single-select and product menus | direct, group and held own-device receive offline | `events` | [list menus](protocol/list-menus.md) | Runtime limits, reply matching, sending and handset behavior |
| Template, list, button and native flow replies | direct, group and held own-device receive offline | `events` | [selection replies](protocol/selection-replies.md) | Runtime limits, parent validation, sending and handset behavior |
| Phone number requests | offline direct, group and own copies | events | [Phone requests](protocol/phone-request.md) | Live validation, sending and consent UI |
| Location requests and cancellations | requests, direct cancellation keys and own copies offline | `events` | [location](protocol/location.md#requests-and-cancellations) | [Saved direct parent matching](protocol/location.md#saved-cancellation-parents) offline. Legacy LID route matching tested offline. General alias migration, sending and handset behavior remain open |
| Live-location snapshots | direct, group and held own-device receive offline | `events` | [location](protocol/location.md#live-location-snapshots) | Session expiry, update ordering, sending and handset behavior |
| Static map pins with signature-checked previews | direct, group and held own-device receive offline | `events` | [location](protocol/location.md) | Live receive, native preview classifier, sending and live updates |
| Shared contact cards and bundles | direct, group and held own-device receive offline | `events` | [contact cards](protocol/contact-cards.md) | Live receive and sync, sending |
| Direct text (PN or LID) | live, incl. normal outbox (`send` + `listen --send-outbox`: delivery and read receipts 2026-09-19) | `send`, `outbox-send` | [messaging-transport](protocol/messaging-transport.md), [messaging-completion](messaging-completion.md) | `outbox-send` test: read receipt and handset confirmation pending |
| Replies / quotes | live (text); quoted media send and receive offline | `reply`, `outbox-send` (direct and group JSON replies with text, image or voice note) | [messaging-transport](protocol/messaging-transport.md#quoted-replies-comparison-2263771), [quoted-media](protocol/quoted-media.md) | Live quoted media; quotes of another chat (status replies) ignore `remoteJid` |
| Reactions | direct live; group live via `lab-transport` (delivered and decrypted between own accounts 2026-11-01 once distributions go out of band); normal group outbox blocks group reactions | `react`, `lab-transport --message` (JSON `quote` + `emoji`) | [reactions](protocol/reactions.md), [groups](protocol/groups.md#root-cause-a-group-reaction-must-not-carry-distributions-2026-11-01) | Handset rendering of a fixed group reaction; out-of-band distribution in the normal group outbox |
| Personal vote selection | offline direct and received group preview and [unsent drafts](protocol/android-polls.md#unsent-vote-drafts) | library | [Tap and withdrawal](protocol/android-polls.md#personal-vote-selection) | [Group notices](protocol/android-polls.md#group-notices-before-voting) offline, sending unverified |
| Poll result bars | offline direct and incoming group counts with [personal checks](protocol/android-polls.md#personal-checks-on-display-rows) including [initial rows](protocol/android-polls.md#initial-poll-display) | library | [Relative bars](protocol/android-polls.md#relative-vote-bars) | [Quiz visibility](protocol/android-polls.md#quiz-count-visibility) offline, [membership columns](protocol/android-polls.md#newsletter-membership-and-deletion) supplied by caller |
| Poll removal controls | offline [ordered options](protocol/poll-add.md#poll-loader-order), pending proposals and removal predicates | library | [Rules](protocol/poll-add.md#poll-option-controls) | Runtime flags supplied by caller |
| Chat preview after hiding | offline encrypted six-column checkpoints | library | [Preview](protocol/poll-add.md#encrypted-preview-checkpoints) | Live ingestion and observers pending |
| Chat preview after deletion | offline last visible row and sort lookup | library | [Preview](protocol/poll-add.md#legacy-message-removal-and-chat-preview) | Live observer effects unknown |
| Poll child removal | offline pending cleanup, revoked option references and ballot totals | library | [Removal callbacks](protocol/poll-add.md#removing-an-associated-option) | Automatic live callback routing and recovery of trimmed legacy votes pending |
| Local poll option preparation | offline journal ownership, current rows, label, digest and eligibility | library | [Sender rules](protocol/poll-add.md#resolving-a-saved-local-child) | Local children and supplied acknowledgements persist offline. Sending and live routing pending |
| Poll creator edits | offline journal and scoped checkpoint validation | library | [Journal check](protocol/poll-add.md#journal-bound-creator-edit-check) | Edit transmission, application and live checks pending |
| Poll option conflicts | offline transactional acknowledgement and rejection | library | [Reconciliation](protocol/poll-add.md#stored-poll-reconciliation) | Live ingestion and preview notifications |
| Poll proposal lookup | offline, automatic for new events and resumable for retained history | library | [Parent index](protocol/poll-add.md#historical-proposal-backfill) | Live verification pending |
| Poll option additions | offline automatic direct and group reconciliation with local IDs | events, library | [Proposals](protocol/poll-add.md#automatic-inbox-poll-rows) | Historical reconstruction, sending and live validation |
| Android poll creation and quizzes | offline metadata and parent links | `events` | [Android polls](protocol/android-polls.md) | Extended voting, timer enforcement, option mapping and live validation |
| Late poll images | offline journal lookup with removal handling | library | [Image options](protocol/android-polls.md#image-options-from-journal-history) | Native duplicate ordering and live checks pending |
| Poll snapshots and option images | offline receive, including V3 quiz results | `events`, `media-list` | [poll results](protocol/poll-results.md) | Live validation and sending |
| Image poll and quiz votes | offline exact name lookup independent of optional hash | events | [Image votes](protocol/android-polls.md#image-ballot-lookup) | [Unique attachment lookup](protocol/android-polls.md#matching-attachments-to-options) offline, live checks pending |
| Personal quiz feedback | offline hidden and revealed choice states | library | [Quiz feedback](protocol/android-polls.md#personal-quiz-feedback) | Live rendering, anonymous voting and numeric scoring unverified |
| Text quiz ballots | offline direct, synchronized and group receive | events | [Quiz votes](protocol/android-polls.md#text-quiz-ballots) | Anonymous votes, scoring and live checks pending |
| Text ballot parents V1–V6 | offline shared decoder including wrapped V4 | events | [Versions](protocol/android-polls.md#text-ballot-parents-across-versions) | Live secret placement and feature gates unknown |
| Timed text votes | direct [outgoing payload](protocol/poll-votes.md#outgoing-direct-text-votes), [write checks](protocol/poll-votes.md#rechecking-a-prepared-vote) and direct, synchronized and group receive tested offline | vote, events | [Deadline](protocol/poll-votes.md#incoming-timed-text-votes) | Live timestamp mapping unknown |
| Pending vote expiry | offline daily cleanup with disconnected catch-up | library, listen | [Retention](protocol/poll-votes.md#pending-vote-cleanup) | Live timing and native clock parity pending |
| Poll totals after option changes | offline duplicate replacement and displacement | library | [Vote updates](protocol/poll-votes.md#option-replacement-and-displacement) | Trimmed legacy group history and live checks pending |
| Pending ballots | offline direct and group reconciliation after option acceptance | library | [Dependencies](protocol/poll-votes.md#pending-ballots) | Historical backfill, eviction and live validation pending |
| Group ballot totals | offline per-voter replacement, withdrawal and counts for received parents | library | [Group totals](protocol/poll-votes.md#group-ballot-totals) | Alias reconciliation, history and live checks pending |
| Direct ballot totals | offline selection validation, replacement, withdrawal and counts including accepted direct additions | library | [Vote totals](protocol/poll-votes.md#direct-ballot-totals) | Historical reconstruction and live confirmation pending |
| Polls and votes | direct live | `poll`, `vote` | [poll-votes](protocol/poll-votes.md) | [Incoming choices after edits](protocol/poll-add.md#incoming-proposals-after-edits), [Pending choices after edits](protocol/poll-add.md#pending-choices-after-edits), [Controls after edits](protocol/poll-add.md#controls-after-edits), [Edited results and drafts](protocol/poll-votes.md#results-after-edits), [Own ballot rechecks](protocol/own-device-vote.md#rechecking-own-ballots-before-writing), [Peer question edits and choice removals](protocol/message-edit.md#retaining-original-choices), [original revision storage](protocol/poll-votes.md#original-revision-storage), [outgoing question hashes](protocol/poll-votes.md#outgoing-original-question-hash), [incoming group votes](protocol/poll-votes.md#incoming-group-votes) and [direct revision checks](protocol/own-device-vote.md#original-question-verification) plus [original question hashes](protocol/poll-votes.md#original-question-hash) offline. Group sending and live checks pending |
| Edits | receive own-device text, caption and [poll question edits and synchronized V3 removals](protocol/message-edit.md#synchronized-poll-questions) offline; direct and group peer text edits, plus media-caption edits, applied offline only inside a settled property-2983 window; outgoing direct and group text edits (`edit-message`, stanza `edit=1`) live 2026-11-02 | — | [message-edit](protocol/message-edit.md), [media-caption-edit](protocol/media-caption-edit.md) | Peer window absent without a settled 2983 reply; quoted/expiring/view-once caption parents unported; outbox has no edit sender ([why](protocol/unknowns.md#outgoing-revoke-and-edit-2026-10-13)) |
| Revokes (delete for everyone) | receive direct peer/own-device offline; outgoing direct and group sender revoke (`revoke`, stanza `edit=7`) live 2026-11-02 | — | [sender-revoke](protocol/sender-revoke.md), [sender-revoke-window](protocol/sender-revoke-window.md) | Physical deletion; group/admin/status revokes; native time/type policy; outbox has no revoke sender; native sender edit value traced to 7, two links inferred ([why](protocol/unknowns.md#outgoing-revoke-and-edit-2026-10-13)) |
| Keep in chat | acked 2026-09-20 (delivered; handset unconfirmed); own-device keep sync and group keep send offline | `keep` | [chat-actions](protocol/chat-actions.md#4-keep-in-chat), [own-device-keep](protocol/own-device-keep.md), [group-keep](protocol/group-keep.md) | Handset display; permission/expiry application; live group keep; own-target `--undo` now carries native `edit="7"` in direct/group outbox (offline; [trace](protocol/own-unkeep-edit.md)) |
| Disappearing messages | per-chat timer acked 2026-09-20 (delivered, read receipt; handset unconfirmed); default timer offline | `disappearing`, `disappearing-default` | [chat-actions](protocol/chat-actions.md#3-disappearing-messages), [own-device-timer](protocol/own-device-timer.md) | `disappearing-default` never sent live; after-read mode, full setting application; our sent messages carry no `contextInfo.expiration` (sender producer untraced) |
| Interactive media annotations | offline receive and replay | events | [Polygons and actions](protocol/media-annotations.md) | Native fallback display, sending and live validation |
| Document labels and media captions | offline Unicode limits and replay | events | [Text limits](protocol/media-display.md#media-text-limits) | Handset rendering unverified |
| Remote preview declarations | offline context and replay | events, library | [Preview conditions](protocol/media-display.md#remote-thumbnail-declarations) | No remote retrieval |
| Media dimension assignment | offline context and replay | library | [Dimension rules](protocol/media-display.md#dimension-assignment) | Live Android context unverified |
| Video metadata and DASH links | offline host and feature checks | events, library | [Link selection](protocol/media-display.md#video-link-selection) | Runtime feature values unknown |
| Image QR selection | offline feature lookup and replay | events, library | [QR selection](protocol/media-display.md#image-qr-selection) | Runtime feature values unknown |
| Processed videos and thumbnail timestamp | offline event projection and replay | events | [Variants](protocol/media-display.md#processed-video-variants) | Selection and playback unverified |
| Image and video source, GIF attribution | offline typed values and replay | events | [Enum mappings](protocol/media-display.md#image-and-video-source-declarations) | Handset rendering unverified |
| Audio waveform count and background | offline private event projection and replay | events | [Audio display](protocol/media-display.md#audio-waveform-length-and-background) | Handset rendering unverified |
| Progressive images and video timing | offline metadata, validation and replay | events | [Scan rules](protocol/media-display.md#progressive-images-and-video-timing) | Partial retrieval, rendering and live validation |
| Media accessibility and display | offline private event projection and replay | events | [Media fields](protocol/media-display.md) | Native rendering, outgoing labels and live validation |
| Sticker pack manifests | offline receive and display limit | `events` | [sticker packs](protocol/sticker-packs.md) | Archive retrieval, installation, sending, live validation |
| Stickers, video, video notes, documents (receive) | offline, including declared sticker dimensions, [display flags and key time](protocol/stickers.md#display-flags-and-key-time), embedded sound metadata and [private display data](protocol/stickers.md#private-sticker-display) | `events`, `media-list`, `media-open`, `media-save` | [stickers](protocol/stickers.md), [video-media](protocol/video-media.md), [document-media](protocol/document-media.md) | No live receive sample. [Document sending carries both upload locations](protocol/document-media.md#outgoing-document-download-locations) (offline). [Captioned documents and Lottie export](protocol/wrapped-media.md) offline. DirectPath-only retrieval and Lottie playback unsupported |
| Ordinary incoming audio files | offline, five exact MIME types and [waveform access](protocol/media-network-outcomes.md#audio-display-metadata) | `media-list`, `media-open`, `media-save` | [audio](protocol/media-network-outcomes.md#ordinary-audio-files) | Live non-PTT transfer and handset playback |
| Ordinary incoming image and voice note | image live (downloaded, authenticated, shown in mpv); voice note offline (no live sample) | `media-list`, `media-open`, `media-save` | [messaging-transport](protocol/messaging-transport.md#persistent-receiving-and-ordinary-incoming-media) | Live voice-note sample and audible playback |

## Receipts and delivery

| Feature | State | CLI | Evidence | Blockers / next |
|---|---|---|---|---|
| Delivery confirmations for received messages | live | `listen` | [messaging-transport](protocol/messaging-transport.md) | — |
| Read receipts (manual, automatic, batched) | acked (explicit direct 2026-09-19, group 2026-09-25); automatic and batched offline | `mark-read`, `listen`, `receipts` | [read-receipt-batching](protocol/read-receipt-batching.md), [messaging-completion](messaging-completion.md) | Handset blue ticks unconfirmed; fresh-message auto-read and multi-ID batch ACK unverified; native privacy/read-self policy unported |
| Incoming receipt facts (direct, group, aggregate) | direct delivery/read on our sends live (2026-09-19; outbox media `delivered=true`); device-qualified, group-participant and aggregate projection offline (no qualifying live sample) | `status`, `outbox-versions`, `group receipts`, `status-viewers` | [direct-receipts](protocol/direct-receipts.md), [group-receipts](protocol/group-receipts.md) | Native privacy/read-self policy |
| Retry receipts we send | live (server-acked); PN/LID once-only offline | `listen`, `receipts` | [messaging-transport](protocol/messaging-transport.md#retry-once-only-across-pn-and-lid-2026-10-13) | PN redelivery of a LID-first message without alias attributes stays separate |
| Answering a peer's retry receipt | normal direct saved/refetched-session count 1/2 offline; lab group-send window separate | `listen`, `lab-transport` group send | [groups](protocol/groups.md), [retry-answers](protocol/retry-answers.md) | Outgoing `enc count` now matches the received count ([trace](protocol/retry-enc-count.md)); higher-count base-key policy, receipt keys and normal group/broadcast answers remain unported |

## Media and voice

| Feature | State | CLI | Evidence | Blockers / next |
|---|---|---|---|---|
| Image send | live (lab path handset-confirmed); normal outbox acked with delivery receipt | `lab-transport --message` (JSON `image`), `outbox-send` | [messaging-transport](protocol/messaging-transport.md), [messaging-completion](messaging-completion.md) | PNG only; no caption/thumbnail; normal-outbox handset display unconfirmed |
| Voice note send | live (receipt; playback unconfirmed) | `lab-transport --message` (JSON `voice_note`), `outbox-send` | same | Audible playback unconfirmed; Ogg/Opus only; waveform omitted |
| View-once image send and single local opening | live send; incoming ciphertext download live (one GET); local viewer and opened receipt offline | `lab-transport --message` (JSON `image` + `view_once`), `lab-download-view-once`, `lab-open-view-once` | same | Opened (played) receipt after viewing implemented but never sent live; no fresh incoming sample; group view-once refused by `outbox-send` |
| Video/document/sticker send, HD variants | document and MP4 video send live 2026-11-02 (private JSON `document` / `video`); sticker/HD absent | — | [why](protocol/unknowns.md#document-and-video-sending-2026-10-13) | Stanza `enc mediatype` for document/video untraced (key domains and schemas are known); thumbnails untraced |
| Status attribution | offline receive and replay | events | [Credits](protocol/status-attribution.md) | Source-specific rendering, sending and live validation |
| Status context | offline [group status](protocol/status-context.md#group-status-context) and broadcast receive, [text presentation](protocol/status-context.md#text-status-presentation), replay and [text writer](protocol/status-context.md#text-status-writer) and [image writer](protocol/status-context.md#image-status-writer) | events, lab-transport --message | [Audience and layout](protocol/status-context.md) | Live property precedence, UI eligibility and live validation |
| Selected text | offline receive and replay | events | [Partial selections](protocol/selected-text.md) | Sending, native display and live validation |
| Forwarding labels | offline receive with feature declarations and reshare score | events | [Attribution](protocol/forwarding.md) | UI policy, sending and live validation |
| Quoted question pairs | offline text and media replies | events | [Snapshots](protocol/questions.md#quoted-question-pairs) | Sending, native display and live validation |
| Question replies and status answers | offline text and scoped parent references | events | [Answers](protocol/questions.md#replies-and-answers) | Live validation, parent verification and sending |
| Spoiler messages | offline wrapped text, image and video plus context-marked text, image, audio and video | events, media-list | [Spoilers](protocol/spoilers.md) | Live eligibility, UI reveal behavior and sending |
| Question and reply media | offline wrapped attachments and context-marked questions | events, media-list | [Media](protocol/questions.md#media-attachments) | Live rollout and sending |
| Text questions | offline wrapper and context flag for direct, group and authenticated own copies | events | [Questions](protocol/questions.md) | Live settings and sending |
| Channel invitations | offline admin and V2 follower receive | events | [Channel invitations](protocol/channel-invitations.md) | Live validation, legacy follower format, acceptance and sending |
| Received call logs | offline direct, group and authenticated own copies | events | [Call logs](protocol/call-log.md) | [History candidates](protocol/call-log.md#history-candidates) via `events --call-history`. [Quote reconciliation](protocol/call-log.md#quoted-call-reconciliation) and [media replies](protocol/call-log.md#media-call-quotes) via `events --quoted-calls`. [Cursor lookup and privacy silence](protocol/call-log.md#history-lookup-and-privacy-silence) offline. [Encrypted local history](protocol/call-log.md#encrypted-history) and [matched diagnostics](protocol/call-log.md#matched-call-inspection) via `events --matched-calls` offline. [Joined cursor projection](protocol/call-log.md#joined-lookup), [typed local columns](protocol/call-log.md#local-call-columns), [notification modes and reminders](protocol/call-log.md#notification-columns), [joined link metadata](protocol/call-log.md#joined-link-metadata), [creator devices and identifiers](protocol/call-log.md#creator-device-and-identifiers) and [joined call flags](protocol/call-log.md#joined-call-flags) offline. Phone database import, live validation and sending open |
| Calls (voice/video) | absent | — | — | Not researched |

## Groups, communities, channels, status, broadcast

| Feature | State | CLI | Evidence | Blockers / next |
|---|---|---|---|---|
| Group receive/decrypt | live | `listen` | [groups](protocol/groups.md) | — |
| Group send (sender-key fan-out) | live (lab); normal outbox offline | `lab-transport`, `outbox-send` | [groups](protocol/groups.md), [normal-group-outbox](protocol/normal-group-outbox.md), [key-query-context](protocol/key-query-context.md) | Own-device inventory and feature selection; group directory queries now carry `context_jid` under property 25904 (default on) |
| Group participant number change | [Offline roster update and recovery](protocol/groups.md#participant-number-changes) | `group list --json` | Android 2.26.43.72 0w9.A09 | Alias and location-sharing effects open |
| Suggested group reload and counters | [Offline projection](protocol/groups.md#suggestion-reload-and-counters) | `group suggestions <PARENT> --counts` or `--reloaded` | Android 2.26.43.72 8Oz.ATc and 8bX.run | [Local view time](protocol/groups.md#suggestion-view-time) via `--mark-viewed`. NTP preference and UI trigger open |
| Bulk and [individual suggestion decisions](protocol/groups.md#individual-suggestion-actions) | [Offline selection and capacity](protocol/groups.md#bulk-suggestion-selection) | `group suggestions <PARENT> --bulk-preview` | Android 2.26.43.72 A0w and 3jP.invokeSuspend | [Saved capacity](protocol/groups.md#saved-suggestion-capacity) or manual override. [Bulk entry points](protocol/groups.md#bulk-suggestion-entry-points), [role buttons](protocol/groups.md#suggestion-row-buttons), [row transitions](protocol/groups.md#suggestion-row-transitions), [simulated results](protocol/groups.md#bulk-suggestion-results) and [binary IQ inspection](protocol/groups.md#binary-suggestion-action-results) with [optional metadata](protocol/groups.md#optional-suggestion-reply-identities). [Request fixtures](protocol/groups.md#suggestion-action-request-fixtures). Availability simulated. Dispatch open |
| Suggested group management | [Offline role and sections](protocol/groups.md#suggestion-management-sections) | `group suggestions <PARENT> --management` | Android 2.26.43.72 MemberSuggestedGroupsManagementViewModel.A02 | Contact rendering and live actions open |
| Suggested group cache | [Ordering and change detection](protocol/groups.md#suggestion-cache-order-and-change-detection) | `group suggestions <PARENT> --cache` | Android 2.26.43.72 3eR.compare and MemberSuggestedGroupsManager.A06 | Offline reset tested. UI acknowledgement and live refresh open |
| Community admin notices | [Offline journal and visibility](protocol/groups.md#community-admin-notices) | `events --summary` | Android 2.26.43.72 0w9.A09 | [Parent flag and offline request](protocol/groups.md#community-admin-parent-state) implemented. [Offline response storage](protocol/groups.md#suggested-group-results) implemented. Live delivery open |
| Own group participation | [Offline role cache](protocol/groups.md#cached-group-participation) | `group list --json` | Android 2.26.43.72 0iB.A01/A03/A05 and 0i9.A0l | Live changes and alternate identity matching unverified |
| Incoming group deletion | [Offline deactivation and parent cleanup](protocol/groups.md#group-deletion-notifications) | `group list --json` | Android 2.26.43.72 0w9.A09 | Integrity deletion uses local membership. Reactivation and live delivery open |
| Incoming group creation | [Offline initialization](protocol/groups.md#group-create-notifications) | `group list --json`, `events --summary` | Android 2.26.43.72 0w9.A09 | Existing group reconciliation and live delivery unverified |
| Group management (create, info, refresh, add/remove, promote/demote, subject, description, invite, leave) | create reply observed 2026-09-22; info and batch refresh live (2026-10-07); add/remove/promote/demote/subject/description/invite/leave not live-verified | `group …` | [groups](protocol/groups.md), [live record](protocol/groups.md#live-record), [queued replies](protocol/groups.md#apply-queued-replies-during-receiving-2026-10-07) | Live verification per action; the first create (2026-09-20) preceded stream:error 503 and the account's 403 suspension (causal role unknown); unsolicited group notifications unverified |
| Group descriptions | offline complete replies, batch refresh and [changes](protocol/groups.md#group-description-and-timer-notifications) | `group list --json` | [Description records](protocol/groups.md#complete-group-descriptions) | Live description changes unverified |
| Group reply fields | offline participant and description selection, size and [ephemeral duration changes](protocol/groups.md#group-description-and-timer-notifications) | library, `group list --json` | [Field selection](protocol/groups.md#group-reply-field-selection) | Runtime sync masks and timer application unverified |
| Group settings | offline complete replies and [sixteen notification types](protocol/groups.md#group-setting-notifications) including [moderation](protocol/groups.md#group-moderation-notifications), [member permissions](protocol/groups.md#group-member-mode-notifications), [join approval](protocol/groups.md#group-join-approval-notifications) and [invite restrictions](protocol/groups.md#group-invitation-restrictions) | `group list --json`, `group communities --json` | [Settings](protocol/groups.md#complete-group-settings) | Other settings changes and live freshness unverified |
| Communities | offline parent, subgroup and unresolved link inspection plus [system notices](protocol/groups.md#parent-side-community-notices), [parent](protocol/groups.md#community-parent-notifications) and [sibling notifications](protocol/groups.md#community-sibling-notifications) | `group communities`, `events` | [Saved community links](protocol/groups.md#saved-community-links) | Live membership, creation, linking and announcements unverified |
| Channels (newsletters) | parked | — | — | Owner deferred |
| Status link previews | offline extended text status receive with [first-match bounds](protocol/status-previews.md#first-match-bounds), [Unicode classes](protocol/status-previews.md#unicode-character-classes), [V2 invite categories](protocol/status-previews.md#invite-category) and [remote image metadata](protocol/status-previews.md#remote-image-metadata) | events | [Layout and link](protocol/status-previews.md) | Android ICU boundary parity, remote image retrieval, sending and live checks |
| Quoted status answers | offline text and [media replies](protocol/status-interactions.md#media-status-quotes), [both ownership branches](protocol/status-interactions.md#quoted-status-ownership-setting), [saved incoming matches](protocol/status-interactions.md#saved-status-lookup) | events | [Quoted status](protocol/status-interactions.md#quoted-status-answers) | Native setting precedence, other carriers, mapping invalidation and live validation |
| Status sticker interactions | offline direct, group and own copies | events | [Sticker reactions](protocol/status-interactions.md) | Sending, applying reactions and live validation |
| Status notifications | offline direct, group and own copies with [indexed post lookup](protocol/status-notifications.md#own-status-index) | events | [Notifications](protocol/status-notifications.md) | Live validation, other sending clients and sending |
| Status receive, viewers, likes received | live (viewers observed 2026-09-24) | `status-viewers`, [recent broadcasts](protocol/status-context.md#broadcast-age-window), [poster revocation filtering (offline)](protocol/status-context.md#poster-revocations), [early revocations (offline)](protocol/status-context.md#revocation-before-arrival), [cleanup](protocol/status-context.md#pending-revocation-retention), [status clock](protocol/status-context.md#status-clock-selection), [clock-sync](protocol/status-context.md#ntp-acquisition), [periodic sync](protocol/status-context.md#periodic-ntp-scheduling), [restart](protocol/status-context.md#restart-and-missed-periods) | [status](protocol/status.md) | Viewer receipts were refused, ending `listen`, from 2026-10-10 until the 2026-10-13 offline fix ([details](protocol/status.md#views-status-receipts-observed-2026-09-24)); not re-verified live |
| Status post text | live | `lab-transport --message` (private JSON `status`) | same | — |
| Status post image | acked as text earlier; media form not yet live | `lab-transport --message` (private JSON `status`) | same | Live check |
| Status like send, audio, HD dual upload | absent | — | same | — |
| Broadcast lists | partial: ordinary-list delivery confirmations offline; list send/management absent | — | [broadcast-dispatch](protocol/broadcast-dispatch.md), [broadcast-receipt](protocol/broadcast-receipt.md) | Effective status-gate property application; list send/creation not researched |

## Contacts, presence, privacy, settings, app state

| Feature | State | CLI | Evidence | Blockers / next |
|---|---|---|---|---|
| Contacts (local book, check, status, sync, app-state publish) | check (2026-09-20, 2026-10-09), full sync (2026-09-22) and app-state publish (2026-09-24) live; local book and status local-only | `contacts …` | [chat-actions](protocol/chat-actions.md#7-contacts), [status](protocol/status.md#contact-registration-the-one-remaining-lever) | In/out/invalid state parity and refresh/backoff unported; fresh post-fix replies unverified |
| Presence subscribe, availability, typing | live (typing handset-confirmed) | `lab-transport --subscribe` / `--typing` / `--typing-state` | [presence](protocol/presence.md) | Recording/incoming indicators unconfirmed; `last="deny"` cause unestablished; group presence count unimplemented |
| Display name, about text | name presence written (no reply); pushNameSetting app-state acked 2026-09-25; About acked 2026-09-28 (session export); handset unconfirmed | `push-name`, `about`, `lab-transport --push-name` | [presence](protocol/presence.md), [session-export-review](protocol/session-export-review.md) | Handset/companion display unconfirmed; official client's name-presence timing untraced |
| Profile picture | live: own JPEG set and URL lookup both answered `result` (2026-11-01; 2.26.37.71 `IXF.A00`, `8kn.A00`) | `profile-picture set`, `profile-picture get` | [profile_picture.rs](../crates/whatsapp-api/src/transport/profile_picture.rs) | Crop/resize not traced (supply a square JPEG); group photo, removal and preview type not ported |
| Block/unblock, block list | live | `block`, `unblock`, `blocklist` | [chat-actions](protocol/chat-actions.md) | — |
| Privacy settings (last seen, photo, groups…) | absent (no mutation command) | — | [read-setting-sync](protocol/read-setting-sync.md) | SMAX `<iq xmlns="privacy"><privacy><category name value/>` is confirmed for `readreceipts`, but property 23639 selects MEX vs SMAX (effective value unknown); other category/value names are listed by `LX/I4X` ([status](protocol/status.md#status-privacy-the-surface-traced-but-not-wired)) but their setter callers are untraced |
| Per-chat privacy ("limit sharing") | acked 2026-09-20 (delivered, read receipt; handset unconfirmed) | `chat-privacy` | [chat-actions](protocol/chat-actions.md#5-advanced-chat-privacy-limit-sharing) | Only v1 sent; which generation (v1/ACP2) the sender picks is unknown |
| Spam report | offline (never sent; reply shape unknown) | `report` | [chat-actions](protocol/chat-actions.md#2-report-xmlnsspam) | Reported-message children unknown; never send against the lab contact |
| Clear chat | offline, local-only | `clear-chat` | [chat-actions](protocol/chat-actions.md#6-clear-chat-and-app-state-sync) | clearChatAction app-state patch unimplemented (boolean semantics unknown) |
| App-state sync (contact action writes, 409 catch-up) | live | `contacts fetch-app-state`, `contacts publish-app-state`, `push-name` | [chat-actions](protocol/chat-actions.md) | Only contactAction (critical_unblock_low) and pushNameSetting (critical_block) written; clearChat/star/mute/pin/archive not exposed; snapshot reconciliation unfinished |

## Devices, history, sync

| Feature | State | CLI | Evidence | Blockers / next |
|---|---|---|---|---|
| Peer device lists and companion admission | device-list query live (2026-09-19, primary-only reply); companion admission offline | `devices`, `device-query` | [companion-directory-addition](protocol/companion-directory-addition.md), [messaging-transport](protocol/messaging-transport.md#contact-device-list-synchronization-comparison-2263771) | First-seen companions, raw-ID changes |
| Own companion pairing (QR) | parked | — | [cross-device-sync](protocol/cross-device-sync.md#one-system-android-apk-rule-and-parked-companion-pairing-2026-12-09) | Owner rule: one system (Android APK primary client only); Chrome/Web companion identity is removed and forbidden. Official APK 2.26.43.72 contains native Android companion registration (`LX/0Xl`, `ANDROID_PHONE`/`ANDROID_TABLET` over `g.whatsapp.net`), which remains untraced and parked; `lab-pair` is a two-profile text check, not pairing |
| Own-device message sync (held sessions) | partial offline | `listen` | [own-device-text](protocol/own-device-text.md), [cross-device-sync](protocol/cross-device-sync.md) | Own-account device sync, history transfer |
| History sync / message history notices | partial: notice inspection and control event | `lab-inbox --inspect` | [cross-device-sync](protocol/cross-device-sync.md), [history-mode](protocol/history-mode.md) | History is not applied |

## HTTP API parity

The library and CLI cover the rows above; HTTP covers little of it. Default
`serve` is store-less and unauthenticated (loopback by default) and serves only
secret-free profile and capability data.

**2026-10-13, opt-in store routes:** `serve --store-routes --token-file <new
path>` (experimental-transport build) also serves fourteen read-only, redacted
inspections: `GET /v1/store` (the `store inspect` report) and
`/v1/signup/status` (the redacted `lab-signup status --json` attempt), both
added later the same day, `/v1/receipts`, `/v1/prekeys`, `/v1/outbox/suspended`,
`/v1/actions` (list form only), `/v1/identity-conflicts`,
`/v1/outbox/group-preparations`, `/v1/outbox/{local_id}/versions`,
`/v1/diagnostics/own-lid`, `/v1/inbox/undecodable`, and the counts-only `/v1/groups/receipts`,
`/v1/groups/key-queries` and `/v1/groups/refresh-status` (one ID query
parameter each, added the same day), then `/v1/media` (the `media-list`
selectors, kinds and sizes) and `/v1/events/summary?consumer=<name>` (cursors
and event kinds, never acknowledging), the same library calls and JSON as the CLI. Inspections whose output carries raw
addresses (for example device queries, message status facts, contacts,
blocklist, `outbox-pending`) or message content (full events) are not served. The access-control design is the
conservative one this page previously left open: loopback only (even with
`--allow-non-loopback`), a fresh 256-bit bearer token written only to a new
mode-0600 file (never overwritten, never printed or logged, removed on
Ctrl-C/SIGTERM/SIGHUP), the store opened per request so other commands can use
it in between (a held store answers 503; a command starting during a request
can fail to open and must be rerun), and nothing that sends or changes
protocol data. Caveats and response codes: [API README](api/README.md#store-routes-opt-in). Every
other store-backed operation remains CLI-only (`x-transport: cli`); in
particular no send, queue, receipt-transmitting or live operation is served.
Extending the routes is mechanical but each one needs its output checked for
redaction first. No document may describe a CLI-only operation as served over
HTTP.
