# Incoming quoted media replies

2026-10-13. **Implemented/offline.** Incoming ordinary media (image, voice
note, sticker, video, video note, document) whose context quotes another
message now projects as a normal media event with `quoted` set, instead of an
opaque `unsupported_message`. No live quoted media has been received since.

## Evidence (reused)

Comparison 2.26.37.71, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`: media
messages carry `contextInfo` at field 17, whose ContextInfo type has
`stanzaId`=1, `participant`=2, `quotedMessage`=3 and `expiration`=25. The
same ContextInfo fields attribute text replies, which were observed live.
**Class names (corrected 2026-10-13):** in 2.26.37.71 the image and audio
classes are `BZD` and `BZ0`, and both retained descriptors list
`contextInfo_` of type `BZL`
([image](rea/2.26.37.71-own-device-media/image-descriptor.json),
[audio](rea/2.26.37.71-own-device-media/audio-descriptor.json)). The names
`BWp`/`BWZ`/`BWx` in older comments come from another comparison release
([own-device media](own-device-media.md)); the field numbers are unchanged. The media
context and expiry handling are described in
[messaging-completion.md](../messaging-completion.md) (media context follow-up).
No new APK trace was made; this extends the existing text rule to the same
context type on media.

## Behavior

`media::event_content(.., allow_quote)` keeps refusing a context that carries
`quotedMessage` without `stanzaId` (it names no target), exactly as text does.
With a stanza ID, projection produces the media content and the shared
`inbox_events::quote_reference` attributes the quote: a participant naming one
of our login identities means our outgoing message; otherwise the participant
is the quoted author (often a third member in a group), falling back to the
stanza sender when absent or unparseable. An unrepresentable stanza ID leaves
the event opaque. The quote is a reference with optional [call metadata](call-log.md#media-call-quotes) or a [status answer](status-interactions.md#media-status-quotes). No quoted attachment is fetched or verified against a saved parent.

Own-device synchronized media uses the same projection key as its text path
for attribution and the original record key for sealing the media reference.
Caption-edit parent resolution still refuses quoted parents (`allow_quote`
false), so edit behavior is unchanged. Outgoing quoted media became sendable
the same day ([sending](#sending-2026-10-13)).

`MessageContent::Media` gains `quoted`, serialized only when present, so
existing journal records, saved intents and outbox semantic hashes are
unchanged. Expiry, view-once exclusion and retrieval checks are unchanged.

## Validation

`quoted_media_replies_project_with_text_reply_attribution` publishes five
images through the normal inbox event path: direct with no participant
(incoming, sender's own), participant naming our PN (outgoing), a group quote
of a third member (incoming, that member), `quotedMessage` without stanza ID
(opaque) and an empty stanza ID (opaque). Existing media tests now assert that
a stanza-less quote refuses even when quotes are allowed and that edit-parent
resolution still refuses quoted documents.

## Sending (2026-10-13)

**Implemented/offline.** An uploaded image or voice note can now reply to a
message: `MessageContent::Media { quoted: Some(..) }` in the direct and normal
group outbox. `quotes::media_reply_payload` inserts `contextInfo` (17) into the
encoded `imageMessage` (3) or `audioMessage` (8) with the same `BWx`
`stanzaId`/`participant`/`quotedMessage` a text reply carries, copying every
other field byte for byte. The attribution is the existing text rule:

- direct: `participant` is the contact's LID (or phone number) for their
  message and our LID (or phone number) for ours; `quotedMessage` is the saved
  incoming payload with `messageContextInfo` stripped, our own text intent, or
  an empty `conversation` (shared `quote_for`);
- group: the guarded reference path (`group_references`), so the parent and its
  author are re-checked in the reservation transaction (`reference_changed`
  blocks), and `quotedMessage` is the saved parent text only.

**Evidence:** the field placement is the one the receive path already reads
from the 2.26.37.71 descriptors (`BZD`/`BZ0` `contextInfo_`=17 of type `BZL`;
see [Evidence](#evidence-reused)). No native sender for quoted media was
traced in this session (no APK in the container); the encoding mirrors the
live-verified text reply, not a traced media-reply producer. **Not
established:** whether the native client adds other context fields (for
example `expiration` in a disappearing chat, which no outgoing message of ours
carries yet) or a quoted-media `quotedMessage` with the parent's media fields.

**Refused locally:** a view-once payload (wrapper 55; its quote semantics are
untraced), a payload without exactly one image/audio field, a media message
that already has a context, captions and file names (unchanged), and a quote
of another chat (outbox validation). Direct quotes (text and media) are built
at selection exactly as preparation builds them, before any key query is
reserved: a wrong-chat or ambiguous saved parent, a missing own identity, an
unsupported media shape, or a payload over the 32 KiB direct bound
(`direct::prepare_payload`; the quote copies the whole saved parent) marks the
intent failed locally (`unbuildable_quotes_fail_locally_before_any_query`).
Before the review fix only the shape was checked there, so the other cases
failed after the key query and ended the session with the intent stranded. In
groups an unsupported shape blocks the preparation as unsupported content.

**Exposure:** library `send_message`; `outbox-send` group JSON replies
(`quote` without `emoji`/`quoted_text`) with exactly one of `text`, `image` or
`voice_note`. The `reply` command stays text-only. (Later the same day, direct
private JSON replies were added to `outbox-send`: the author must be the contact,
in the same form as `to`, or one of our identities; the comparison path refuses
any direct quote via `require_comparison_support`.) The same change moved the comparison path's group text-only
refusal out of the shared JSON reader: it had also blocked the documented
`outbox-send` group image/voice note path, which was therefore unreachable from
the CLI. **Correction (review, same day):** as first committed, the reader
still required `text` on every reply, so image/voice-note replies were refused
by `MessageRequest::read` and only reachable through the library; the CLI test
had built the request with serde and bypassed the reader. A reply now needs
exactly one body, tested through `read()`. JSON reactions and `quoted_text`
are refused before the store opens and before the request ID is claimed for
the outbox path, so the same JSON can still go to `lab-transport`.

**Re-running the same JSON:** whether `participant` names our own message is
decided from the current own PN/LID. If our LID is learned between two runs,
the same reply JSON maps to a different target direction and `outbox-send`
refuses with an idempotency conflict instead of reporting the saved result.
This fails safe (nothing is resent); reuse the original saved outcome through
`status`.

**Tests:** `media_reply_context_round_trips_through_the_receive_parser`
(image/audio placement read back by the receive parser) and
`media_reply_payload_keeps_fields_and_refuses_ambiguous_shapes` (byte layout,
refusals);
`quoted_uploaded_media_carries_the_reply_context_to_the_peer` (outbox to a
decrypted peer plaintext, incoming and outgoing parents);
the `quoted` case of `uploaded_group_media_is_chat_bound_and_late_crypto_changes_roll_back_reservation`
(guarded group payload, sent as `mediatype=image`);
`group_json_replies_map_authors_and_refuse_comparison_only_quotes` (CLI
mapping, early refusals and request-ID reuse);
`a_group_quote_is_a_reply_or_a_reaction_but_not_both` (media replies through
the JSON reader). No live quoted media was sent.

## Remaining

Live receipt of a quoted media reply; a live quoted media send; quoted-parent
caption edits; verifying the quoted body against a saved parent.

**Known gap (review, 2026-10-13): quotes of another chat.** `quote_reference`
reads only `stanzaId`/`participant`; ContextInfo's `remoteJid` is never read. A
reply to a status (or any quote whose target lives in another chat) is
therefore projected as a reference into the current chat, under the status's
stanza ID: it points to nothing or to an unrelated message. Text replies have
always behaved this way; this change extends it to media. Not fixed because the
field number is **unverified here**: field 4 comes from general protocol
knowledge, and no committed 2.26.37.71 `BWx` dump records it. The fix, once
traced, is to leave the quote unattributed (or attribute it to that chat) when
`remoteJid` names a different chat.

## Saved direct reply coverage

**Implemented offline, 2026-12-13.** In the Rust direct outbox,
`quote_for` reads a saved incoming message and calls `saved_quote`.
The following table links the Android 2.26.43.72 evidence and the local
rules applied when building that snapshot.

| Saved content | Projection and evidence |
| --- | --- |
| Extended text | [Preview cleanup](messaging-transport.md#quoted-link-previews) and [earlier replies](messaging-transport.md#nested-quote-cleanup) |
| Ordinary media | [Audio](messaging-transport.md#saved-audio-quote-snapshots), [images, videos and documents](messaging-transport.md#saved-image-video-and-document-quotes), [video notes and wrappers](messaging-transport.md#wrapped-media-quotes) |
| Stickers and music | [Sticker packs, audio and artwork](messaging-transport.md#sticker-and-music-quotes) |
| Selection responses | [Display labels and context](selection-replies.md#saved-selection-previews) |
| Call logs | [Scalar preview without participant identities](call-log.md#saved-call-previews) |
| Question pairs | [Both nested messages](questions.md#saved-question-pair-cleanup) |
| Polls, contacts and locations | [Poll keys, individual cards and live location flags](#saved-polls-contact-cards-and-locations) |
| Orders, lists and events | [Tokens, join links and nested event locations](#orders-lists-and-calendar-replies) |
| Product and interactive cards | [Product and catalog images](product-cards.md#saved-product-replies), [headers, footers and carousels](product-cards.md#interactive-reply-snapshots) |
| Templates, buttons and comments | [Alternate formats](template-menus.md#saved-template-replies), [menu headers and comment bodies](button-menus.md#saved-button-menus-and-comments) |

**Limits.** [Private context cleanup](messaging-transport.md#private-fields-in-saved-reply-context)
covers supported paths. Unknown or mixed message roots yield an empty
preview. The standalone strip_message_context helper only strips field 35
and does not establish that a saved message is safe to quote. The direct outgoing-history
branch reconstructs text and otherwise returns an empty conversation.
These tests do not establish live handset display or group behavior.

## Saved group text previews

**Inferred local policy, Android 2.26.43.72 field mapping.** After
authenticating the stored group route, group references accept only a
single conversation or extended text root. Apply the [DiB context checks](messaging-transport.md#private-fields-in-saved-reply-context)
before flattening to text. Otherwise the copied text could outlive the
expiration attached to the original. An unsafe parent keeps the reference
and participant with an empty preview. Tests exercise mixed roots, explicit
zero, nonzero expiry and conflicting duplicate flags. **Unknown** whether
Android displays the same fallback.

## Saved polls, contact cards and locations

**Confirmed static, Android 2.26.43.72.** [DhK.dynamicMethod](apk/2.26.43.72-android-polls/DhK-dynamicMethod.txt)
at 0032 and 00ba places encKey at 1, contextInfo at 5 and correctAnswer
at 8. The [creation reader](android-polls.md) uses this descriptor for
all six versions. V4 wraps a V1 message at DiW.93 → DXv.1 → DiW.49.
Removing only the outer DiW.35 context cannot remove the inner key.

[Contact cards](contact-cards.md) use DeT.17 and Dd9.17 for context.
Dd9.2 repeats DeT, so each card has an independent context.
[Location](location.md) uses DhQ.17 and distinguishes isLive at 6 from
the separate DiW.18 live location root. The same DhQ appears in
[button](button-menus.md), [template](template-menus.md) and
[interactive](interactive-menus.md) headers.

**Observed offline.** Before cleanup a synthetic V1 quote retained
two key occurrences, a nested shared secret and the quiz answer.

**Inferred Rust policy.** Omit every poll key and answer while retaining
title and option order. Clean each supported context recursively.
Withhold live locations and malformed V4 wrappers. A later explicit
false cannot override a true live marker. Static locations and contact
details remain visible in the quote. **Unknown** whether Android applies
the same exclusions or how the resulting preview displays on a handset.

## Orders, lists and calendar replies

**Confirmed static in Android 2.26.43.72.** The [order descriptor](order-messages.md)
places the order token at 9 and context at 17. The [list descriptor](apk/2.26.43.72-menus/BOY.fields.txt)
uses 8 for context. [Saved list previews](list-menus.md#saved-list-previews)
retain visible rows and omit selection IDs. [Calendar events and invitations](calendar.md)
both use 1 for context. DhP.6 contains the join link, while DhX.6 is
a caption. DhX.9 and .10 contain the call link and cover handle.
[FOx.CR7](apk/2.26.43.72-calendar/event.txt) at 01a8 reads DhP.5
as a location message with its own context.

**Inferred local policy.** For saved replies omit the order token,
join links and invitation cover handle, retaining display fields. Apply
ordinary location checks to the nested event location. Tests check field
selection, repeated cleanup and live location suppression. **Unknown**
whether Android applies equivalent exclusions to these replies.

## Direct preview checkpoint eligibility

**Observed offline.** A synthetic direct checkpoint marked consumed
but retaining an ordinary text protobuf previously yielded the text in
a saved reply. This was an inconsistent test row. It does not establish
that normal view-once consumption leaves readable content.

**Local policy.** Direct incoming previews require an explicit decrypted
status before parsing the stored protobuf. For consumed, missing or unknown
status keep the target and use an empty conversation. This matches the
existing group preview eligibility rule. The encrypted-store regression
checks the preview and reads back the original record after each case.

**Unknown.** Android's storage policy. The Android 2.26.43.72 FQr.C9P
[evidence for constructing a snapshot](messaging-transport.md#saved-audio-quote-snapshots)
describes message construction. Rust checkpoint statuses are local.

## Preview invalidation after journal updates

**Observed offline.** With an intact decrypted checkpoint, appending
MessageDeleted previously left a direct reply able to copy the original
text. The journal and the original checkpoint have separate lifetimes.

**Confirmed static.** Android 2.26.37.71 [Bua.CF4](sender-revoke.md)
identifies a revoked parent by its message key. Android 2.26.37.71
[152.A00](message-edit.md) distinguishes terminal parents from editable
ones. Neither trace establishes how Android rebuilds a quoted preview.

**Inferred local policy.** A newly journaled deletion, revocation or edit
invalidates the original preview in the same store transaction. The marker
contains no message text. Its hashed key separates account generations, chats, direction and
wire ID. Incoming group keys additionally separate authors, ignoring
device suffixes. A missing group author suppresses every matching author.
The marker survives journal trimming. Group reservation rechecks it.
The reply keeps its target with an empty preview, without reconstructing
an edit from the original message.

**Unknown and limits.** The [retained history pass](#retained-history-on-open) cannot recover trimmed events,
erase original records or retract already prepared messages. Direct
replies also [recheck before reservation](#direct-preview-reservation). Android rendering
and live behavior remain unverified.

## Retained history on open

**Local policy, offline.** The [Android parent checks](#preview-invalidation-after-journal-updates)
inform which updates invalidate a preview. Rust journal migration is a
local storage decision. It runs under the existing owner lock before
returning a store handle. Starting at the later of the retained journal
floor and an encrypted generation-specific metadata cursor, each transaction
reads at most 64 events and stores missing invalidations alongside its
new cursor. A different account generation cannot invalidate the current
one. No consumer advances and no message is republished.

**Verified offline.** A synthetic legacy store with removed markers spans
three retained pages and two account generations. Reopening restores the
current generation's markers, preserving the journal head. A separate
fixture injects a record version mismatch on the second page. Its partial
writes roll back and processing resumes after the last committed page
once the fixture is repaired.

**Limits.** First open can take time proportional to retained history.
Later opens process events after the previous checkpoint. A read or write
error propagates to the opener. Events trimmed before any invalidation
was recorded cannot be reconstructed from the journal.

## Direct preview reservation

**Local policy, verified offline.** Android 2.26.43.72 `FQr.C9P` informs
[snapshot construction](messaging-transport.md#saved-audio-quote-snapshots).
The concurrency check is a Rust storage decision. Direct text and media
replies keep an in-memory SHA-256 digest of the preview bytes. Inside the
reservation transaction the client rebuilds the preview with the same
chat, checkpoint eligibility and invalidation checks. A changed digest
aborts the transaction before the send can be reserved.

**Limits.** Fixtures cover a deleted outgoing parent and consumed incoming
media between reads. Changes that leave the preview bytes identical pass.
This check cannot detect a remote deletion before it reaches local storage
or retract a reservation after commit. Live behavior remains unknown.

## Local clear and outgoing text

**Confirmed static.** Android's [clear operation](chat-actions.md#6-clear-chat-and-app-state-sync)
has a separate synchronization component. Android 2.26.43.72
[FQr.C9P](messaging-transport.md#saved-audio-quote-snapshots) supplies
evidence for constructing previews. Neither observation establishes how
Android handles Rust outbox records.

**Local policy, offline.** Clearing a chat also suppresses outgoing text
previews for its existing wire IDs. The transaction scans encrypted
outbox entries across namespaces, 256 at a time. Each matching text
intent with a wire ID gets the existing generation-scoped invalidation
marker. This leaves original intents, progress, delivery records and
idempotency entries unchanged. A malformed entry aborts the clear.
Marker writes do not contribute to the count of cleared received rows.

The direct and group reservation checks reject a changed preview.
Subsequent replies keep the target with an empty preview. Tests check
a foreign chat, a group parent from another namespace, journal trimming
and reopening, duplicate enqueue, and rollback on a damaged outbox.

**Limits.** Unassigned wire IDs have no quotable target at clear time.
A later send can become a new parent. Old clear events lack a snapshot
of the outbox, so this policy applies on the next local clear. No saved
intent is erased and no previously committed send is retracted. Handset
behavior and synchronized clears remain unknown.
