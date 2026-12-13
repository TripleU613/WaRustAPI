# Own-device ordinary text edits

Pinned APK: WhatsApp **2.26.37.71**, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.

Authenticated held own-device sessions now receive ordinary text edits as the
existing `MessageUpdated` / `MessageChange::Edited` event. They target a loaded
normal synchronized own text message or an attributed outgoing text intent.
The event retains its original chat namespace, outgoing direction and ID.
It does not replace stored parent bytes, journal history or send-status facts.

## Native evidence

The [seven-topic recipe](apk/recipes/2.26.37.71-message-edit.json) reproduces
[12 files, 159,857 bytes](apk/2.26.37.71-message-edit/targets.json), including full
method signatures, register flow and exception tables. Complete REA Evidence
records independently retain the [decoder](rea/2.26.37.71-message-edit/parser.json),
[parent mapper](rea/2.26.37.71-message-edit/parent-key.json),
[metadata constructor](rea/2.26.37.71-message-edit/metadata.json),
[ordering](rea/2.26.37.71-message-edit/ordering.json),
[descriptor](rea/2.26.37.71-message-edit/protocol-descriptor.json) and
[text kind](rea/2.26.37.71-message-edit/text-kind.json).
These are static APK observations, not an execution of the Android client.

`D9B.CF4` selects protocol `MESSAGE_EDIT=14`. `BZb.dynamicMethod` assigns
`editedMessage` field 14 and signed int64 `timestampMs` field 15. Replacement
content is decoded through the normal factory with edit mode 1; `C1he` text
and `C1iB` media are accepted without the poll/event feature gates.
`C1he`'s ordinary constructor sets native message kind zero.

`Ayo.A0S` reads only the embedded parent ID. Chat and ownership come from the
authenticated envelope; embedded `remoteJid`, `fromMe` and `participant` do not
select another parent. `D9B.CF4` inherits outer Message context only when inner
Message context is absent. A present empty inner context wins. Raw singular
submessage bodies concatenate in wire order to preserve protobuf merge behavior.
The original authenticated wrapper remains intact in its sealed checkpoint.

`D5e` stores stanza time and sender edit time separately. An absent wire sender
timestamp becomes native proto2 zero. `152.A03` rejects strictly older sender
edit time when current edited metadata exists; equal time is permitted.
`152.A00` at `02b8..02ee` rejects a revoked/terminal `1ii` parent. At
`033e..034e`, authenticated fromMe takes the branch to `045e`, bypassing the
peer window. Peers instead compare signed stanza-minus-parent time with the
effective integer property **2983** times 1000 at `042c..045a`. Its effective
runtime value remains unresolved; this implementation does not invent 15 minutes.
At `0b76..0bd6`, ordinary replacement and original kinds must agree.

**Implemented offline (2026-11-22):** the receive path now applies a peer
`MESSAGE_EDIT` only when a settled A/B reply returned property 2983, the target
is a saved authenticated direct message from that peer, and
`stanza_t − parent_t ≤ 2983` seconds (the boundary applies, like the APK's `>`
comparison). The value is read with the same collection rules as
`abprops::property_value`; no default is invented, so without a settled value
the edit is captured but published as an unsupported event instead of changing
the parent. Own-device edits keep their existing path.

**Media caption edits (implemented 2026-11-22):** when the replacement carries
a media caption (image, video or document), the parent's saved payload is
projected through `media::event_content` under its own record key, so the
original attachment (including its sealed reference) is preserved, and only the
caption changes. The replacement kind must equal the parent's saved kind
(`152.A00 0b76..0bd6`); video/GIF share the model kind, so a GIF parent is
edited as a video replacement, matching the APK's `3`/`13` allowance. Quoted,
expiring, view-once and unknown-mime parents project to no content and stay
unsupported. A group parent uses the participant-scoped group record the same
way, and the rebuilt reference opens the original attachment (both the direct
and the group case are covered by encrypted regressions).

**Group peer edits (implemented 2026-11-22):** a group edit resolves its parent
through the participant-scoped group record (`group_inbox::select`), so the
embedded key cannot retarget another member's message; the update key keeps the
authenticated original participant device, and the parent's server time comes
from that record's authenticated route. The same settled property-2983 window
applies. A group projection must carry `participant` (a direct one must not).

Encrypted regressions:
`peer_edit_receive_applies_only_inside_the_settled_window` and
`group_peer_edit_receive_applies_only_inside_the_settled_window` (no property,
inside, one second past the boundary, sender chain still advances) plus
`peer_edit_applies_only_inside_the_settled_window` (missing parent) and
`group_peer_edit` coverage through `publish`. The direct encrypted regression
also covers an image parent with a caption replacement (caption changes,
`reference.kind` stays `Image`) and a one-second-late caption edit refused;
`group_media_caption_edit_keeps_the_saved_attachment` runs the same flow over a
sender-key group message and asserts the rebuilt reference still opens the
original sealed attachment.

## Receive behavior

The existing account/source/recipient/held-pin/session guards authenticate and
bind the wrapper before projection. Local outbox attribution takes priority;
otherwise the normal own-parent selector preserves its original PN/LID chat.
A directory alias alone cannot bind chats. Missing, ambiguous or cleared parent
content is not fabricated or fetched. Text replacements cannot edit poll/media
parents through this path.

Ordering and terminal checks use only previously committed `message_updated`
own controls with decrypted wrappers, valid saved own-device source and an
authenticated matching chat. A stale edit or edit after a received own revoke
commits its ratchet/capture and an opaque `UnsupportedMessage`, preserving the
original accepted event. Equal-time edits remain accepted. These history scans
are paged; a dedicated index is still needed for large histories.

The sender timestamp remains in the sealed original checkpoint, while the
existing event's `server_timestamp` carries stanza time. No public event or API
schema is added. Existing listen/event consumers can handle `Edited`. Atomic
publication, sender confirmation, reopen deduplication and own-message clearing
use existing paths. A forged edited redelivery of saved ordinary text still
refuses. Outbox facts, IDs, idempotency records, identities, pins and waits are
not rewritten; only the authenticated receive session advances.

## Verification and remaining work

The encrypted Signal regression failed at unsupported receive before the change.
It now covers accepted, strictly older, equal-time and newer edits, terminal
revoke/edit ordering, envelope ownership despite conflicting embedded keys,
stanza times outside the peer window, sender confirmation, reopen deduplication,
clearing, continued ratchet reception and unchanged uncertain sends/idempotency.
A separate encrypted-store matrix covers local text/poll intents, original PN
namespace via authenticated LID mapping, directory-only aliases, foreign chats
and unloaded parents without writing any table or journal. Literal decoder
checks cover merged replacement bodies, inner context presence, outer fallback,
default and negative sender timestamps, unknown/unsupported enum values,
mixed content, malformed lengths and unsupported media replacement.

[Own image/video/GIF/document caption edits](media-caption-edit.md) now retain
the original media reference through the native clone/caption path and enforce
nonempty ordinary captions. Other media/caption,
peer/group/status and gated poll/event edits, future-proof
edited wrappers, orphan storage, expiry application and full native validation
remain unfinished. Repeated content fields still meet the existing normal text
projection gate; merged replacement fragments with one content field are covered.
Replacement text with an unresolved expiration declines projection under the
existing guard. Fresh live edit interoperability and a
second APK release comparison remain unverified. No live account operation ran
for this change.

Validation passed 966 workspace/all-feature tests, strict Clippy and
warnings-denied Rustdoc, the real Signal regression with TCP/Noise/Signal
features, 26 default CLI/API-symbol tests and the experimental CLI build.
The seven-topic APK bundle reproduced exactly. The reduced-feature build retains
three existing unused warnings in app-state test helpers and outgoing media;
strict all-feature checks pass without warnings.

### Peer poll questions

**Confirmed, Android 2.26.43.72.** The [edit manager and predicates](apk/2.26.43.72-poll-edit-time/)
show 16C.A00 0470..04ae checking the two poll types and chat exclusion.
1xJ.A01 0014..002a reads integer 0x6136 (24886) and compares it with 2.
On that enabled branch F3D.A05 0008..0026 reports a late edit only when
the incoming timestamp exceeds the saved end time. At 0b12..0b1c the
manager copies the new question into the cloned poll. At 0420 and 2206
it calls [Eec.A00](apk/2.26.43.72-poll-history/poll-history-edit.txt)
to append a named revision if history exists. [Dji.AET](apk/2.26.43.72-vote-clock/writer.txt)
01ce..0246 pairs the digest with the nonempty edit stanza ID.

**Inferred mapping.** The peer projector requires the enabled branch,
an authenticated original direct or group parent and the existing 2983
edit window. Rust accepts a full text poll replacement only when version,
selection limit, deadline and other projected settings
match. Quiz, image, hidden and quoted forms are excluded. The journal
emits an Edited event. The encrypted parent keeps its original creation
bytes and secret. A separate current revision stores the digest, edit ID
and stanza time. Older edits cannot replace it. Existing question history
keeps each admitted edit digest under its ID. These writes share the event
transaction and chat clearing removes both revision fields.

Votes referencing edits require a matching saved revision. Direct vote
preparation binds the latest edit ID and digest into its existing pre-write
check and includes both in metadata when property 31593 is enabled.
The ballot uses retained originals, accepted additions and the original secret.

**Verified offline.** Deadline equality and overflow past the deadline,
changed end time, stale and duplicate edits, renamed choices, direct and
group isolation, journal updates, reopen and stamped direct vote decryption.

**Unknown.** Live delivery, option mutations,
revoked or orphaned edit reconciliation and historical edit imports.

### Synchronized poll questions

**Confirmed, Android 2.26.43.72.** The [poll edit manager](apk/2.26.43.72-poll-edit-time/poll-edit-manager.txt)
at 0b12..0b1c copies the replacement question. The revision writer at
0420 and 2206 calls [Eec.A00](apk/2.26.43.72-poll-history/poll-history-edit.txt).
[Dji.AET](apk/2.26.43.72-vote-clock/writer.txt) 00f8..014e has a distinct
unconfirmed own-edit path that skips the question stamp.

**Inferred Rust mapping.** The held own-device receiver accepts a question
replacement on a saved direct poll after source, recipient and parent
checks. It requires edit 1, a distinct stanza ID, a stanza time and
settled 24886 at least 2. The ordinary peer window does not apply.
The [16C.A00 retention loop](#retaining-original-choices) also informs
synchronized direct edits. Rust accepts ordered removals from ordinary V3
parents with at least two original choices left. It stores their positions
with the revision in the same transaction. Both incoming vote resolution
and outgoing preparation rebuild the ballot from the authenticated creation
and these positions. A later edit cannot restore a removed position.
Extended synchronized polls still require unchanged options and the same
deadline checks as peer polls. Local reservations use the ordinary V3 choices and
selection count. Existing own-control history rejects older sender times
and edits after revocation. Unknown parents remain unsupported.

The current edit digest and ID commit in the session transaction. Property
31592 enables original history for new synchronized parents and local
reservations. Existing history permits a matching named vote revision.
The original creation and vote secret stay intact. A synchronized edit
alone supplies no delivery proof, so outgoing votes omit the question
stamp until own edit confirmation is understood.

**Offline regression.** The encrypted LID chat fixture exercises a valid
removal, older sender time, attempted restoration, renamed options, revoke, post-revoke edit,
confirmation and duplicate replay after restart. The outbox fixture
separately checks projection without rewriting send state.

**Unknown.** Live synchronization, native own edit confirmation, option
changes, and own group edits.

### Retaining original choices

**Confirmed, Android 2.26.43.72.** In the [edit manager](apk/2.26.43.72-poll-edit-time/poll-edit-manager.txt),
16C.A00 0b2c..0b44 checks 1xJ.A01 and excludes JID type 21. At
0b4e..0ba4 it builds a set of replacement keys using Shm.A00 with the
option name or fallback hash. At 0ba4..0c16 it walks saved options in
order. It keeps added rows and tests original rows (F1C.A02) against
the set. The [creator checks](poll-add.md#creator-option-edits) also
constrain order and count.

**Inferred Rust mapping, verified offline.** Direct and group peer edits
accept an ordered subsequence of at least two exact original choices.
This conservative minimum excludes edits relying on additions to reach
two. A later edit cannot restore a removed choice. The encrypted revision
stores zero-based original positions. Older revisions without positions
retain all originals. Vote resolution loads additions before filtering,
so surviving choices keep their original IDs and added rows stay available.
Removed names no longer resolve for new votes. Direct sends recheck the
revision and selected rows before writing. Historical votes are unchanged.

**Unknown live.** Server and handset behavior after removal remains
unverified. See [synchronized originals](#synchronized-poll-questions) for own-device limits.

## Retained message revisions

**Confirmed static, Android 2.26.37.71.** The [parent mapper and edit ordering](#native-evidence)
in Ayo.A0S and 152.A00/A03 distinguish parent identity, terminal state,
matching content kind and sender time. The edit stanza timestamp alone
cannot establish replacement order.

**Inferred Rust mapping, offline.** In one store read transaction,
`MessageRevision::read` takes the cursor of a retained `NewMessage`.
It follows already accepted updates in commit order through that snapshot's
head, reading 64 events at a time. It preserves original stanza time,
distinguishes a missing caption from an empty string and returns only the
display value, media kind, edit count and latest revision cursor. Group
authors match across devices within the same address namespace. A missing
incoming group author makes a matching update ambiguous.

For a message at journal cursor 42, run `whatsapp-cli events --revision-at 42 --json`.
The CLI shows only kind, edit count and revision cursor. A null result
means no eligible display value. A trimmed parent raises a cursor error.
The operation leaves consumer positions, original records and saved reply
previews unchanged. It scans the retained suffix once per lookup.

**Limits.** This is a local view of committed events. It does not reapply
server admission policy, resolve address aliases or fetch missing parents.
Deleted, revoked, duplicate, wrong-generation, view-once, disappearing,
spoiler, broadcast and unsupported parents are withheld. Supported parents include ordinary text, image, video and document
captions and eligible text polls. The result cannot
establish current handset state or remote availability.

### Clears and poll question display

**Confirmed static, Android 2.26.43.72.** [16C.A00](#peer-poll-questions)
copies the replacement question at 0b12..0b1c and retains surviving
original options in order at 0ba4..0c16. The journal already records
accepted changes. The reader applies them without recalculating the
edit window.

**Local policy, offline.** A matching [local chat clear](chat-actions.md#6-clear-chat-and-app-state-sync)
after the selected message ends its display lifetime, even when a later
edit survives. Journal position determines the boundary. Clearing another
chat leaves the result unchanged, and subsequent messages start fresh.

The reader uses the poll tally's option checks for both ordinary and
Android text polls. It requires an exact poll key, at least two remaining
original choices in order and unchanged poll settings. Reintroducing
a removed option invalidates the result. Image, quiz, quoted and
participant-hidden Android polls are excluded. A missing required
creator lookup also withholds the question. The library returns the
current question and sets `poll_question`. The CLI reports
`kind=poll_question`, edit count and revision cursor only.

**Unknown.** This local view makes no claim about synchronized clears,
handset display or edits outside retained journal history.

## Retained method ownership

**Confirmed static, Android 2.26.37.71.** The [six ownership entries](rea/2.26.37.71-message-edit/ownership.json)
link the [exported methods](#native-evidence) to these Rust consumers.

| Android method | Rust use |
|---|---|
| D9B.CF4 | `chat_settings::decode_edit` checks the edit type, merges replacement bytes and inherits outer context. |
| BZb.dynamicMethod | `chat_settings` reads replacement field 14 and signed timestamp field 15. |
| D5e constructor | `decode_edit` keeps sender time separate and defaults it to zero. |
| Ayo.A0S | `decode_edit` takes only the embedded ID. `inbox_events` resolves the original key. `store::revision` uses that committed namespace. |
| 152.A03 | `inbox_events::own_device_edit` compares the incoming sender time against prior committed edits. |
| C1he constructor | `inbox_events` distinguishes ordinary text from media when checking a parent. |

**Inferred.** Ownership records describe where each observation informs
Rust behavior. They do not imply full execution coverage. The separate
152.A00 manager is retained in the APK bundle and has no corresponding
REA envelope in this directory.

**Verified offline.** The [CLI regression](../../crates/whatsapp-cli/tests/message_revision.rs)
opens an encrypted fixture across separate processes, checks the exact
redacted JSON for an edit, deletes the parent and checks for a null result.
It also verifies the journal head and consumer position.
