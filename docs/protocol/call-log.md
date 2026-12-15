# Received call logs

**Confirmed in Android 2.26.43.72.** [Retained methods](apk/2.26.43.72-call-log/targets.json).
The [DiW field list](apk/2.26.43.72-contact-cards/fields.txt) identifies
callLogMesssage at 69. DfP.dynamicMethod 006e gives the ordered fields
isVideo (1), callOutcome (2), durationSecs (3), callType (4) and repeated
DiX participants (5). FPs.CR7 0030..0064 checks bits 1, 2 and 8 using
DBg.A1K and 2L9.A1M. False and zero can be present. The error branches
at 025e and 026c identify the missing outcome and video flag.

DiX.dynamicMethod and BMl/BLx require jid (1) and outcome (2) for every
participant. FPs.CR7 0090..0116 processes the list in order. ECC.forNumber
and its initializer map 0 through 7 to connected, missed, failed, rejected,
accepted elsewhere, ongoing, silenced by Do Not Disturb and silenced unknown
caller. FPs.CR7 0074 and DiX.AZv default unmapped integers to ECC.A02
(connected). EAL.forNumber maps 0 through 2 to regular, scheduled call
and voice chat. FPs.CR7 01a0 falls back to EAL.A01 (regular). These are
getter fallbacks. Whether an unknown wire enum survives parsing with its
presence bit set remains unknown.

**Inferred local policy.** Rust reports the decoded sender claims privately
in the event journal. It accepts bare numeric user and LID participants
and rejects the entire log if any participant is malformed. FPs.AET writes
durationSecs at 00f2. FPs.CR7 does not read it, so Rust exposes the signed
wire value separately without using it to update local history. A reported
connected outcome is insufficient to establish that a call took place.

**Unknown.** Live behavior, server routing, eligibility and Android call
history reconciliation (FPs.CR7 017e and 01ee). The offline fixtures cover
direct and group envelopes and an encrypted own-device copy. No call
signaling, call placement or log transmission is implemented here.

## History candidates

**Confirmed in Android 2.26.43.72.** [FPs.CR7](apk/2.26.43.72-call-log/FPs-CR7.txt)
0116–0158 uses a user chat or the user fallback at 01cc. [0Nv.A0B](apk/2.26.43.72-call-history/id.txt)
prefixes the message ID with `call:`. [F5A](apk/2.26.43.72-call-history/key.txt)
holds user, prefixed ID, transaction ID −1 and direction. [0kd.A07](apk/2.26.43.72-call-history/lookup.txt)
binds ID, resolved user row, direction and transaction in that order and
moves to the last matching record. Group context is [set separately](apk/2.26.43.72-call-history/A0N.txt).

[EGQ.A00](apk/2.26.43.72-call-log/EGQ-A00.txt) switches on
[ordinal](apk/2.26.43.72-call-history/ordinal.txt) for participants and the
[overall result](apk/2.26.43.72-call-history/A0J.txt). Wire values 0–7
become 5, 2, 3, 4, 6, 0, 2, 2. CR7 01ae–01e8 supplies
[call types](apk/2.26.43.72-call-history/A0K.txt) 0, 1 and 2.
At 01ee–0202 a hit copies the prior [offerSilenceReason](apk/2.26.43.72-call-history/labels.txt)
after [invariant checks](apk/2.26.43.72-call-history/A02.txt). A miss goes to
0236 and supplies [zero](apk/2.26.43.72-call-history/A0M.txt). At 0222–0248
F2D.A0X selects the candidate when true, otherwise the prior row or null.

**Inferred Rust mapping, offline tested.** `CallHistoryRow::from_message`
projects the candidate before that choice. Direct chats use the contact.
Groups require a sender contact. Broadcasts are excluded. Use one prior row
from the same account with an already validated reason. Tests vary each key
column independently and check ordered participant results, outgoing direction,
missing group sender and omission of sender duration.

`events --call-history` counts candidates in the consumer's next bounded batch.
Add `--json` for private details. A matching local row supplies the silence reason, otherwise zero.
The CLI rejects `--summary` and `--ack` with this flag. It writes no call history.

**Unknown.** Full identity resolution and live persistence. The flag is traced below.
Rust uses the available server timestamp and leaves a missing timestamp null.

## Quoted call reconciliation

**Confirmed in Android 2.26.43.72.** [F2D.toString](apk/2.26.43.72-call-quote/names.txt)
0054–005c and 0198–01ac links A0X through v26 to `isQuotedMessage`.
The [constructor](apk/2.26.43.72-call-context/context.txt) copies v34.
[Edb.A00](apk/2.26.43.72-call-context/builder.txt) passes A0P in v48
of the v16–v51 range. [Edb initialization](apk/2.26.43.72-call-context/default.txt)
sets it false. [F2g.A05](apk/2.26.43.72-call-context/parse.txt) at
2330–2346 builds the target key from the quoted stanza ID. At 23ae–23c4
it passes a zero timestamp to [EI8.A00](apk/2.26.43.72-call-context/factory.txt)
and sets A0P true. [DtX.CR1](apk/2.26.43.72-call-context/stored.txt)
also uses [true](apk/2.26.43.72-call-quote/one.txt) for quoted status.
The remaining constructor paths propagate A0X through
[F2D.A05](apk/2.26.43.72-call-context/nested.txt),
[FQD.C9J](apk/2.26.43.72-call-context/nested2.txt),
[FQJ.C9d](apk/2.26.43.72-call-context/nested3.txt) and both
[FQK.C9d](apk/2.26.43.72-call-context/nested4.txt) calls.

[FPs.CR7](apk/2.26.43.72-call-log/FPs-CR7.txt) 0222–0248 and 027a
therefore returns the newly built candidate for a quote. An ordinary
call log returns the local row unchanged on a hit and null on a miss.

**Inferred Rust mapping, offline tested.** Supported text and question
replies retain an optional private `quoted_call` claim. The quote must
decode independently as a call log. `CallHistoryRow::reconcile` uses the
existing reply target for identity. A matching prior row supplies only the
validated local silence reason to a quote. Ordinary reports require an
exact prior key. The separate `from_message` method still exposes the
pre-decision candidate for inspection.

Use `events --quoted-calls` to count snapshots in the next batch or add
`--json` for private rows. Matching local history supplies the silence reason. This read does
not advance the cursor or modify history. Tests cover direct and group
quotes, unrelated prior rows, mixed and truncated payloads, and loading
older events without the new field.

**Unknown.** Live rendering, complete sender attribution for own group
quotes, nested status paths, and durable Android history parity.

## Media call quotes

**Confirmed.** The [2.26.37.71 media descriptors](quoted-media.md#evidence-reused)
place context at field 17. In Android 2.26.43.72
[F2g.A05](apk/2.26.43.72-call-context/parse.txt) at 2330–2346 reads
the embedded message and target ID from the shared context. The
[quoted branch](#quoted-call-reconciliation) receives the target key.
See [question wrappers](questions.md) for the outer media roles.

**Inferred Rust mapping.** After ordinary attachment admission, inspect
only the unique outer context. Require one field 1 matching the resolved
quote ID and one field 3 containing an independently valid call log.
The same checks apply to text. The existing quote reference supplies chat,
author and direction. The original attachment stays on the reply.
A malformed embedded call adds no call metadata. The optional
`quoted_call` is a sender claim. `events --quoted-calls` reconciles it
without fetching attachments, acknowledging events or writing history.
Spoilers expose no separate call snapshot.

**Offline tests.** Reopen the encrypted journal and inspect direct and
group image replies, third-party attribution, own direction, wrapped
questions and replies, concealed images, truncated calls and missing IDs.
**Unknown.** Native rendering, live media traffic and complete wrapper parity.

## History lookup and privacy silence

**Confirmed, Android 2.26.43.72.** [0kd.A07](apk/2.26.43.72-call-history/lookup.txt)
0082..0088 uses moveToLast after the four-column lookup.
[DxN.A02](apk/2.26.43.72-call-history/A02.txt) 0000..0038 checks reason
2. Result 0 passes. Otherwise the row must be incoming and either a
group call or missed. [A0W](apk/2.26.43.72-call-silence/A0W.txt)
0000..001c tests incoming result 2. [A0V](apk/2.26.43.72-call-silence/A0V.txt)
0000..0028 checks for two or more participant map entries, call-link
data or a group JID. [DxN labels](apk/2.26.43.72-call-history/labels.txt)
00e6..00f4 and 0158..0166 identify the map and call-link fields.
A02 passes its boolean to 00L.A0C at 0082.

**Inferred Rust mapping.** CallHistoryRow::reconcile_history takes one
account's rows in cursor order and selects the last exact key match.
An ordinary report returns that row unchanged. A quote inherits only the
silence reason and retains its own display metadata. The one-row API
uses the same lookup. CallHistoryRow::silence_invariant_holds evaluates
the diagnostic separately on local history with saved or caller-supplied link
presence and distinct normalized participant addresses. No check changes
history or suppresses a quote.

**Verified offline.** Fixtures cover a newer timestamp earlier in cursor
order, unrelated transactions, duplicate participant addresses, link and
group context, direction, missed and ongoing results, and quote metadata.
**Unknown** native assertion handling, account alias resolution and live
database ordering. See [encrypted history](#encrypted-history) for CLI lookup.

## Encrypted history

**Confirmed, Android 2.26.43.72.** [0kd.A07](apk/2.26.43.72-call-history/lookup.txt)
001a..0088 selects by call ID, user row, direction and transaction ID.
[FPs.CR7](apk/2.26.43.72-call-log/FPs-CR7.txt) 01ee..0202 copies a local
silence reason. At 0222..0248 the quote and ordinary branches diverge.

**Inferred Rust storage.** CallHistoryRow::save_local explicitly saves a
trusted local row under a blinded key in the encrypted account store.
CallHistoryKey::read_local and delete_local use the current generation and
the same four columns. The latest committed write wins. The caller owns
the local data source. Receiving or inspecting a report never saves it.

CallHistoryView::read joins one bounded journal page and local rows in
one snapshot. Candidates (events --call-history) and Quotes (events
--quoted-calls) inherit only the matching silence reason. Matched returns
the local row for ordinary hits and omits misses. Only the library exposes the full row.
The limit counts events before filtering. No view advances a cursor.
Deleting a local row leaves the original journal event unchanged.

**Verified offline.** Tests cover restart, replacement, direction,
quote separation, cursor bounds, rollback, deletion and generation change.
**Unknown** live native writes and full database parity. Rust does not
import the phone database or place calls.

## Local call columns

**Confirmed, Android 2.26.43.72.** [0kd.A07](apk/2.26.43.72-call-history/lookup.txt)
0090..00f2 selects participants for one call_log._id in ascending participant
_id order. [F1o.A02](apk/2.26.43.72-call-columns/read-participant.txt)
0000..006e reads a signed integer jid_row_id and resolves the user.
[0Dn.A0k](apk/2.26.43.72-call-columns/user-types.txt) accepts Android JID
types 0, 7, 11, 18, 22 and 26. [F1o.A03](apk/2.26.43.72-call-columns/iterate-participants.txt)
000e..002e skips null participants. [DxN constructor](apk/2.26.43.72-call-columns/constructor.txt)
000e..001a and 006c..0098 stores participants in a LinkedHashMap keyed
by user. A later value replaces the result without moving the key.

[F1o.A00](apk/2.26.43.72-call-columns/read-call.txt) 0000..011c reads
duration as an integer, timestamp and bytes_transferred as longs, and
defaults null call_type and offer_silence_reason to zero. Video, joinable
group call and device-switch termination use [2L9.A1N](apk/2.26.43.72-call-columns/positive.txt),
which returns true only for positive values.

**Inferred Rust mapping.** CallHistoryColumns::project accepts typed local
columns and an account-specific user resolver. It returns a row for
explicit save_local. Optional local details survive encrypted storage and
Matched reads. Older records deserialize without them. Neither candidates
nor quote snapshots copy these details. Received participant reports
continue to preserve wire order. Direct Rust struct literals for
CallHistoryRow now need a local field, normally None.

**Verified offline.** The restart fixture supplies shuffled, duplicate,
foreign and unresolved participants, a negative video flag and a transfer
count above 32 bits. **Unknown** full phone database import and joining calls.
See [notification columns](#notification-columns) for DND and reminders.

## Notification columns

**Confirmed, Android 2.26.43.72.** [F1o.A00](apk/2.26.43.72-call-columns/read-call.txt)
0040..004c and 00e8..0122 compare is_dnd_mode_on with the
[E8d database value](apk/2.26.43.72-call-notifications/value.txt).
Unknown integers use A07, the zero entry in the
[initializer](apk/2.26.43.72-call-notifications/modes.txt).
Each subclass constructor passes the value at 0004..000c.

| Column | Android meaning |
|---|---|
| 0 | None |
| 1 | [Do Not Disturb](apk/2.26.43.72-call-notifications/mode-1.txt) |
| 2 | [Disabled call notifications](apk/2.26.43.72-call-notifications/mode-2.txt) |
| 3 | [Disabled app notifications](apk/2.26.43.72-call-notifications/mode-3.txt) |
| 4 | [Disabled group notifications](apk/2.26.43.72-call-notifications/mode-4.txt) |
| 5 | [Vibrate](apk/2.26.43.72-call-notifications/mode-5.txt) |
| 6 | [Silent](apk/2.26.43.72-call-notifications/mode-6.txt) |
| 7 | [Group chat add](apk/2.26.43.72-call-notifications/mode-7.txt) |

F1o.A00 01f4..0266 skips a missing or null reminder_id. An empty
string reaches [ElD](apk/2.26.43.72-call-notifications/reminder.txt).
The message row and timestamp are signed longs. The
[notified conversion](apk/2.26.43.72-call-columns/positive.txt) tests
for a positive integer. The [ordinary key lookup](apk/2.26.43.72-call-history/lookup.txt)
does not select these optional reminder columns.

**Inferred Rust mapping.** Apply the supplied columns to LocalCallDetails
before saving. Omitted notification_mode distinguishes older records from
an explicitly decoded None mode. A missing reminder ID clears an earlier
reminder. Matched reads preserve both fields. Candidates and quotes
expose neither. This does not schedule notifications.

**Verified offline.** Tests cover all modes, unknown values, legacy JSON,
empty and absent IDs, signed extremes, debug redaction and encrypted reopen.
**Unknown** live scheduling and phone database import.

## Joined link metadata

**Confirmed, Android 2.26.43.72.** [F1o.A00](apk/2.26.43.72-call-columns/read-call.txt)
0192..01c4 skips an absent call_link_id column, a zero integer or a null
token. The branch tests nullness without a length check. At 01c4..01f2
it widens creator_jid_row_id from signed int to long for 0Wv.A09, passes
the result through 2L6.A0n and constructs Ejw with the resulting user,
token and widened link ID. [Ejw](apk/2.26.43.72-call-link/link.txt)
0006..0012 stores the user without a null check. [A0V](apk/2.26.43.72-call-silence/A0V.txt)
uses the presence of that object for the group-call diagnostic.

**Inferred Rust mapping.** LocalCallDetails::apply_link_columns receives
only token presence. It resolves the creator lazily and clears any prior
link on a skipped join. The encrypted record keeps the ID and optional
creator. A saved link satisfies the same branch as an explicit link hint
in silence_invariant_holds. The incoming direction check still applies.

**Verified offline.** The restart fixture checks creator persistence,
redaction, skipped lookups, signed IDs and privacy checks in both directions.
**Unknown** which unresolved rows reach Ejw through 2L6.A0n. Rust
retains link presence in that case. This projection cannot join a call.

## Creator device and identifiers

**Confirmed, Android 2.26.43.72.** [F1o.A00](apk/2.26.43.72-call-columns/read-call.txt)
0094..00a0 reads call_creator_device_jid_row_id as a long. At 014c..0168
the resolved JID passes through [0EB.A00](apk/2.26.43.72-receipt-null-fact-actor/device-converter.txt).
Existing devices pass through. [0Dn.A0k](apk/2.26.43.72-call-columns/user-types.txt)
admits types 0, 7, 11, 18, 22 and 26 for user conversion.
[UserJid.getPrimaryDevice](apk/2.26.43.72-presence-targets/user-primary.txt)
passes index zero. The [self-user overrides](apk/2.26.43.72-self-user-ack-conversion/README.md)
throw for bare status_me and lid_me.

F1o.A00 00bc..00c8 reads telecom_uuid into v17 and 00dc..00e8 reads
call_random_id into v16. Despite the read order, the range invocation
at 027c passes v16 first. In the 30-register [DxN constructor](apk/2.26.43.72-call-columns/constructor.txt)
the receiver is v4. Offsets 00a0..00a8 and 00d0..00d4 store the device
(v5) in A02, random ID (v13) in A0G and telecom UUID (v14) in A0I.

**Inferred Rust mapping.** LocalCallDetails::apply_identifier_columns
accepts the account's resolver and two opaque strings. Missing and unrelated
rows have no creator device. Resolver errors and unsupported self users
leave all three values untouched. The resolver distinguishes bare self
users from ordinary type 11 contacts. Older records omit identifiers.
Rust struct literals need identifiers set to None until projected.

**Verified offline.** Fixtures exercise all six user types, a rejected
type, self-user errors, missing rows, empty strings and nulls. A row ID
above 32 bits resolves to device seven. The encrypted restart test checks
both strings independently and keeps local details out of quotes and
candidates. **Unknown** which exceptional user subclasses occur in phone
call history. The resolver remains caller supplied.

## Joined call flags

**Confirmed, Android 2.26.43.72.** [F1o.A00](apk/2.26.43.72-call-columns/read-call.txt)
0168..0180 obtains DxL from [0kf.A01](apk/2.26.43.72-call-extra/reader.txt).
At 0000..0040 a missing or null call_log_row_id skips the join. Zero
continues. The reader passes call_id to 00L.A05. At 0040..00de it
resolves the long group_jid_row_id, reads nullable phash_identifier and
tests each of joinable_video_call, self_other_device_connected and
is_lgc_add for positivity. [DxL](apk/2.26.43.72-call-extra/extra.txt)
0006..0022 stores these flags in A05, A04 and A03 respectively.
[DxN](apk/2.26.43.72-call-columns/constructor.txt) 00b0..00c0 keeps
the full object and copies its A02 identifier into A0H.

**Inferred Rust mapping.** LocalCallDetails::apply_extra_columns projects
a supplied join into extra. It treats a null call_id as invalid and
keeps one copy of phash_identifier. The joined group and video flag
remain separate from the parent group and joinable flag. Direct struct
literals need extra set to None for an absent join.

**Verified offline.** The encrypted restart fixture covers 64-bit group
lookup, mixed flags, redaction, null and zero row IDs, missing and empty
call IDs and clearing a prior join. **Unknown** runtime use of is_lgc_add.

## Matched call inspection

**Confirmed, Android 2.26.43.72.** The [history lookup](#history-lookup-and-privacy-silence)
and [encrypted history](#encrypted-history) traces cover 0kd.A07,
FPs.CR7 and the separate DxN.A02 diagnostic.

**Rust inspection interface.** `events --matched-calls` counts ordinary
call reports with a saved match in the next journal page. The limit
counts all events before filtering. Repeated reports can match the same
row. Zero matches says nothing about other pages or unreferenced history.
The command never acknowledges events. It rejects other event views and
`--ack`.

With `--json`, MatchedCallSummary::read returns one diagnostic per match
in journal order. Direction, video, result, participant count, silence
reason and the privacy check come from the saved row. The check uses
the saved link without an external hint. Presence flags identify local
details, reminders, links and resolved creator devices. Missing joined
video and device flags are null. Missing notification data is null while
an explicit unrestricted mode is the string `None`. No IDs, addresses,
timestamps or private strings are copied. These diagnostics still
describe call activity.

**Verified offline.** The encrypted restart fixture compares the entire
JSON shape, checks repeated reads, excludes quotes and tests cursor and
limit handling. The CLI parser checks incompatible flags.

## Joined lookup

**Confirmed, Android 2.26.43.72.** [0kd.A07](apk/2.26.43.72-call-history/lookup.txt)
001a..0088 filters by call ID, user row, direction and transaction, then
moves to the last cursor row. There is no timestamp ordering. The query
selects call_log.call_id and call_log.group_jid_row_id once. The left
join requires joinable_call_log.call_log_row_id to equal call_log._id.
A second left join supplies link data. At 0090..00f2 the selected parent
ID scopes the participant query before F1o.A03 and F1o.A00 run.

[F1o.A00](apk/2.26.43.72-call-columns/read-call.txt) 0058..0064 and
013a..014c reads the group column as an int and widens it for resolution.
[0kf.A01](apk/2.26.43.72-call-extra/reader.txt) 001e..0088 reads the
same column as a long when the joined row is present. The two lookups
can therefore receive different numeric values. The query omits reminder_id.

**Inferred Rust mapping.** CallHistoryKey::project_lookup takes supplied
CallLookupRow values in cursor order and uses the account's resolved key
for equality. A joined child inherits its parent's row ID and call ID.
The parent group lookup uses the low signed 32 bits and the child uses
the full signed 64 bits. A resolver error returns no partial row.
The caller can use save_local on success. This method performs no I/O
of its own.

**Verified offline.** Duplicate matches with decreasing timestamps,
a trailing different transaction, participant scoping, absent joins,
zero parent ID, signed narrowing, lazy lookup on misses and device
resolution failure are covered by the joined cursor fixture.
**Unknown** actual phone cursor order across duplicate keys and whether
group row IDs outside signed 32-bit range occur in practice.

## Saved call previews

**Confirmed static in Android 2.26.43.72.** DfP.dynamicMethod at 006e and
[FPs.CR7](apk/2.26.43.72-call-log/FPs-CR7.txt) at 0030..0064 distinguish
absent video, outcome and type from zero-valued fields. The participant
list is independent at field 5.

**Inferred local policy.** When replying to a saved incoming call log,
keep the reported video flag, outcome, optional duration and call type.
Discard participant identities and unknown extensions. Reject duplicate
scalars and unknown outcomes or types to avoid asserting a different call
result. Tests cover direct previews and prior replies with explicit zeros.
**Unknown** whether Android retains the same subset. This does not place
a call or change local history.

## Current call views

**Confirmed static, Android 2.26.43.72.** [FPs.CR7](#encrypted-history)
distinguishes ordinary reports and saved local matches. The following
visibility rules are local policy.

**Offline.** Candidates, quoted call snapshots and matched summaries
share the [current journal display](status-context.md#current-journal-display)
filter. A later chat clear, deletion, revocation or edit hides the
original source message even beyond the requested page. For quotes this
is the message containing the snapshot. Incoming group removals match
the author across devices. The filter also excludes view-once sources
and older account generations. It changes neither the local history row
nor the journal. No additional reports fill a filtered page. Handset
behavior and independent expiration of call snapshots remain unknown.

### Timed call reports and quotes

**Local policy, offline.** Android 2.26.43.72 [FPs.CR7](#encrypted-history)
selects prior rows. That selection alone gives no evidence for how long a
report stays visible. Rust rechecks the inbox timer before joining each
report or quote to local history. A message can expire after admission.

One local clock reading applies to the page. A timed message needs a
positive server timestamp no later than that clock. The deadline is the
timestamp in milliseconds plus the duration in seconds converted to
milliseconds. At equality the host disappears from all three projections.
For a quote, the host is the reply containing the snapshot. A missing
timer leaves the ordinary call view unchanged. Neither the local call time
nor the time the journal was read can restart the timer.

**Verified offline.** `local_call_history_survives_restart_without_importing_reports`
checks different report and reply deadlines, missing and future timestamps,
redacted matches, and survival of the local row. This filter does not
erase stored events. Native call-specific expiry behavior remains unknown.

## Saved call display values

**Confirmed, Android 2.26.43.72.** [DxN.toString](apk/2.26.43.72-call-display/labels.txt)
0042..0050 reads A0N for video and 016c..0184 invokes
[DxN.A09](apk/2.26.43.72-call-display/display.txt) for callType.
The [constructor](apk/2.26.43.72-call-columns/constructor.txt) stores
the raw type in A08 at 00c8. A09 returns zero for video calls of type
2 or 3. Audio calls and other values retain the raw type.

[DxN.A01](apk/2.26.43.72-call-display/iterator.txt) iterates
[A0G](apk/2.26.43.72-call-display/values.txt), which takes a synchronized
[copy](apk/2.26.43.72-call-display/copy.txt) of the participant map values.
Each [entry](apk/2.26.43.72-call-display/next.txt) exposes
[DxM.A01](apk/2.26.43.72-call-display/participant.txt) as callResult.
[DxN.A08](apk/2.26.43.72-call-display/connected.txt) counts result 5.
[DxN.A0A](apk/2.26.43.72-call-display/inclusive.txt) counts 5 or 100.
The constructor's map puts at 0088..0096 replace earlier values for the
same user. [History mapping](#history-candidates) associates 5 with connected.

**Offline Rust.** On each saved match, `events --matched-calls --json`
includes `display_call_type`, `connected_participants` and
`participants_result_5_or_100`. The two result counts use the last value
per normalized participant ID. The existing `participant_count` continues
to count stored entries. Reading preserves raw types and IDs in storage,
and only aggregate numbers reach this output. The encrypted restart test
checks the full JSON shape. **Unknown** are the meaning of result 100,
cross-alias equality and which handset screens use these helpers.

## Saved missed call checks

**Confirmed, Android 2.26.43.72.** [DxN.A0W](apk/2.26.43.72-call-silence/A0W.txt)
requires incoming result 2. [A0b](apk/2.26.43.72-call-missed/rejected.txt)
checks incoming result 4. [A0c](apk/2.26.43.72-call-missed/results.txt)
returns true for incoming results other than 5, 6 and 9. Its broader
predicate includes result 0. [A0X](apk/2.26.43.72-call-missed/privacy.txt)
calls the [offer invariant](#history-lookup-and-privacy-silence) then
requires A0W and [equality](apk/2.26.43.72-call-missed/equal.txt) with
offer reason 2.

[A0Y](apk/2.26.43.72-call-missed/dnd.txt),
[A0Z](apk/2.26.43.72-call-missed/group.txt) and
[A0a](apk/2.26.43.72-call-missed/disabled.txt) first check A0W.
For missed calls they compare the [mode](apk/2.26.43.72-call-notifications/modes.txt)
with A05 (DND), A04 (group notifications disabled), or A03/A02 (call or
app notifications disabled), respectively. See [notification columns](#notification-columns).
[A0F](apk/2.26.43.72-call-missed/mode.txt) checks that DxI and DxG have
an incoming key and group JID. Other non-default modes use
[E8d.A00](apk/2.26.43.72-call-missed/incoming.txt) to require an incoming
key. The base mode bypasses this check.

**Offline Rust.** The notification_checks object in `events --matched-calls --json`
reports these predicates independently. An older row missing the mode
has a null mode invariant. Its three mode-dependent missed checks are
null on a miss and false otherwise because the early return needs no mode.
A supplied unrestricted mode passes the invariant. A failed diagnostic
does not rewrite or suppress a saved row. The encrypted restart fixture
checks that an incoming privacy miss with a silent ringer has false DND.
**Unknown** are Android assertion handling, live notification delivery and
the UI label for A0c.

## Saved group call checks

**Confirmed, Android 2.26.43.72.** [DxN.A0V](apk/2.26.43.72-call-participants/group.txt)
accepts two or more distinct participant map entries, a saved call link or
a group JID. [A0U](apk/2.26.43.72-call-participants/unscoped.txt) requires
A0V, no group JID and a false [A0d](apk/2.26.43.72-call-participants/types.txt)
(raw type outside 2 and 3). [A0T](apk/2.26.43.72-call-participants/small.txt)
requires at most two keys, raw type 3 and no group JID. It does not call
A0V. Like [A0e](apk/2.26.43.72-call-participants/three.txt), it tests A08
before the [video display mapping](#saved-call-display-values).

[A0B](apk/2.26.43.72-call-participants/lookup.txt) returns 2 on a map miss.
[A0g](apk/2.26.43.72-call-participants/key.txt) compares the key user for
incoming calls and delegates outgoing matches to 09F.BVC.
[A0C](apk/2.26.43.72-call-participants/result.txt) and
[A0h](apk/2.26.43.72-call-participants/selected.txt) both require A0V and
a joined DxL row. Both stop at the first [participant user](apk/2.26.43.72-call-participants/user.txt)
accepted by BVC. A0C returns that result, A0h uses
[A0f](apk/2.26.43.72-call-participants/inclusive.txt) for 5 or 100.
Missing prerequisites or no accepted user yield -1 and false respectively.

**Offline Rust.** `events --matched-calls --json` reports group_checks
without exposing participant identities. The saved map preserves first
position and final result for each supplied normalized ID. The library
takes a caller-supplied identity predicate for selected participant and
key checks. The CLI does not infer the local user's aliases. The offer
silence diagnostic shares the A0V group rule. **Unknown** are handset
alias resolution and where these predicates affect live presentation.

## Call info queries

**Confirmed, Android 2.26.43.72.** [0kd.A09](apk/2.26.43.72-call-info/group.txt)
0032, [0kd.A0A](apk/2.26.43.72-call-info/user.txt) 002e and
[0kd.A0B](apk/2.26.43.72-call-info/received.txt) 0034 join message to
message_call_log to call_log. Each requires message type 90 and the
requested chat row, excludes a joined joinable_call_log row, and orders
by descending message sort_id before applying LIMIT. A09 binds 100 and
does not require a group JID. A0A and A0B take a caller limit and require
group_jid_row_id equal to zero with no participant row. A0B also requires
from_me equal to zero. A null group column does not match zero.

[0kd.A01](apk/2.26.43.72-call-info/read.txt) iterates the selected rows.
A09 enables the separate participant query ordered by participant _id.
The two user queries pass a null participant cursor. [F1o.A04](apk/2.26.43.72-call-info/project.txt)
0010..0020 returns null if [F1o.A01](apk/2.26.43.72-call-info/key.txt)
cannot resolve an eligible user. The cursor limit has already applied.
The key uses a positive test for from_me, distinct from A0B's SQL equality.

**Offline Rust mapping.** CallInfoQuery::read accepts a single account's
trusted message links as CallInfoRow values and looks up encrypted local
records in one ReadTx. Include unresolved keys as None. A missing key,
changed row ID, direction mismatch or inconsistent saved join skips the
row without filling the page. Raw participant presence matters even if
all participant users failed resolution. Negative caller limits are
unbounded. Equal sort IDs keep caller order. Duplicate links stay distinct.
Tests cover nulls, signed extremes, the 100-row cutoff, replacement,
deletion and a store with no journal reports.

**Unknown.** Native SQL tie order and live database contents. The library
does not import a phone database. The local journal lacks Android message
row IDs and sort IDs, so the CLI's matched-call view remains a separate
report-based query. Returned local records contain private call details.

## Participant sheet classification

**Confirmed in Android 2.26.43.72.** [CallLogMessageParticipantBottomSheetViewModel.A00](apk/2.26.43.72-call-participant-sheet/participant_sheet.txt)
returns 45 when [DxN.A0W](apk/2.26.43.72-call-silence/A0W.txt) succeeds
for an incoming call with local result 2. At 0012 it reads F5A.A03
(direction) and then DxN.A07 (local result). Only an outgoing call with
result 7 returns 47. All other combinations return 46.

`events --matched-calls --json` includes `participant_sheet_code` in each
matched history summary. The calculation uses the existing saved row,
preserves its result and needs no participant identifiers. **Unknown** how
the handset presents these three codes. This check does not place calls.

## Saved call duration

**Confirmed in Android 2.26.43.72.** [CallLogActivityViewModel.A05](apk/2.26.43.72-call-duration/duration.txt)
at 00fc–0116 routes local results 5, 8 and 100 to 02f0. There it reads
[DxN.A09](apk/2.26.43.72-call-display/labels.txt), widens the integer to a long
and multiplies by 1,000. This is the saved duration in seconds. The
[nonnegative check](apk/2.26.43.72-call-duration/positive.txt) precedes the
division into hours, minutes and seconds.

[A03](apk/2.26.43.72-call-duration/unit.txt) selects quantity resources
0x118 for hours, 0x11d for minutes and 0x123 for seconds. At 034e the
hour branch [pairs](apk/2.26.43.72-call-duration/pair.txt) minutes with
seconds before adding hours. At 0396 the shorter branch skips a zero
minute component. Thus one hour has all three fields even when the
last two are zero. Hours do not wrap at 24.

`events --matched-calls --json` includes `display_duration` for each match.
The value is null outside the duration branch, with no saved local details,
or when a negative duration fails the check. Rust leaves those rows readable.
The diagnostic uses the local duration only and never substitutes a sender's
reported duration. **Unknown on device.** Localized unit wording and whether
the device rejects a corrupt negative row remain unverified.

## Outgoing call details

**Confirmed, Android 2.26.43.72.** In [CallLogActivityViewModel.A05](apk/2.26.43.72-call-duration/duration.txt)
00fc–014c, results 5, 8 and 100 jump to duration before the direction check.
For other results an incoming row jumps to null at 02ea. The outgoing branch
selects the following default strings, checked with Android aapt2 dump resources.

| Result | Resource | Text |
|---|---|---|
| 2 | 0x7f125333 | Not answered |
| 3 | 0x7f125358 | Unavailable |
| 4, property 0x4515 off | 0x7f1252b4 | Call declined |
| 4, property 0x4515 on | 0x7f125333 | Not answered |
| 7 | 0x7f120bb6 | Call failed |
| Other outgoing without duration | 0x7f120b47 | Canceled |

At 02ca–02e6 the property controls whether result 4 keeps the decline
resource or falls through to the same resource as result 2.
**Unknown.** The saved row does not establish the current property or visible
handset text. The matched call JSON exposes both alternatives in
`outcome_4515_off` and `outcome_4515_on`. Null applies only to this detail line.

## Saved call headings

**Confirmed in Android 2.26.43.72.** [CallLogActivityViewModel.A05](apk/2.26.43.72-call-duration/duration.txt)
00ba–00d6 uses a saved call link before the notification tests. Its video flag
selects Video call link or Voice call link. Otherwise 03c4–0466 checks the
incoming missed-call predicates in this order.

1. Privacy silence (DxN.A0X) selects Silenced immediately.
2. Disabled app or call notifications (A0a) with property 0x18a3 select Missed.
3. Do not disturb (A0Y) selects Silenced. The disabled and do-not-disturb modes are mutually exclusive.

Incoming results 6 and 9 select Accepted on another device. In the remaining
cases the direction and local result determine the [F2J.A00](apk/2.26.43.72-call-heading/heading.txt)
argument. The [02X initializer](apk/2.26.43.72-annotation-music/annotation-02x-init.txt)
maps A00, A01, A0C and A0N to 0, 1, 2 and 3. The default resource strings
were checked with aapt2 dump resources.

| Direction and result | Compact | Expanded voice | Expanded video |
|---|---|---|---|
| Outgoing | Outgoing | Outgoing voice call | Outgoing video call |
| Incoming 5 | Incoming | Incoming voice call | Incoming video call |
| Other incoming after earlier checks | Missed | Missed voice call | Missed video call |

[1vA.A01](apk/2.26.43.72-call-heading/category.txt) checks
[DxN.A0U](apk/2.26.43.72-call-heading/group.txt) before
[DxN.A0V](apk/2.26.43.72-call-heading/multiple.txt).
[1vA.A0I](apk/2.26.43.72-call-heading/property.txt) therefore uses 0x7978
for a group without a group JID and raw type outside 2 and 3, 0x7976 for
remaining groups and 0x7977 for direct calls. When enabled, the applicable
property selects expanded text unless the earlier disabled-notification rule wins.

**Unknown on device.** The current properties, active translation and final
rendering have not been observed. The matched call JSON reports the alternatives.
Rust returns null for a missed call without a mode when neither a link nor privacy
has settled the heading. This preserves uncertainty about which label applies.

## Missed call explanations

**Confirmed, Android 2.26.43.72.** [CallLogActivityViewModel.A05](apk/2.26.43.72-call-duration/duration.txt)
writes a separate pair into v32 at 01fa. The heading is already in v25.
At 0232 both reach the FCa constructor. The branch at 01d4 checks A0X even
for a link heading. Default strings were checked with aapt2 dump resources.

| Predicate in order | Text | String | Drawable |
|---|---|---|---|
| A0X | Unknown caller | 0x7f120c5d | 0x7f080df7 |
| A0a and property 0x18a3 | Notifications off | 0x7f120c59 | 0x7f080df7 |
| A0Y | While in "Do Not Disturb" | 0x7f120c5b | 0x7f080d86 |
| A0Z | Muted by group setting | 0x7f120bdc | 0x7f080df7 |

The backward jumps at 0264 and 0292 share the icon load at 01e6.
At 0294 the fallback clears the pair. **Unknown on device.** The active
property and icon rendering remain unverified. A conditional candidate
has `requires_18a3` set. A null candidate with missing mode leaves the
explanation unresolved unless the earlier privacy predicate settled it.

## Saved call appearance

**Confirmed in Android 2.26.43.72.** [CallLogActivityViewModel.A05](apk/2.26.43.72-call-duration/duration.txt)
001e–003c and 052c–053c map EN5.A1A values 1 and 2 to the same visual branches.
Every other value uses the default branch. Property 0x40cd goes into v15.
The FCa constructor at 0232 takes the drawable and color from v33 and v34.
The additional color in v22 is boxed into v29 at 01fc.

A saved link wins at 0086. Otherwise 0490–052c tests
[DxN.A0d](apk/2.26.43.72-call-appearance/special.txt) on raw call types 2 and 3
before applying the alternate icon for incoming missed or rejected calls.
The remaining icons depend on direction and video.

| First matching row | Voice drawable | Video drawable |
|---|---|---|
| Link | 0x7f080f35 | 0x7f080f35 |
| Type 2 or 3 | 0x7f0802b5 | 0x7f0802b5 |
| Alternate incoming result 2 or 4 | 0x7f080b12 | 0x7f080a05 |
| Outgoing | 0x7f0802b4 | 0x7f0802b1 |
| Incoming | 0x7f0802b2 | 0x7f0802b0 |

[EGl.A00](apk/2.26.43.72-call-appearance/highlight.txt) receives false in v4.
[2L9.A1W](apk/2.26.43.72-call-appearance/present.txt) checks link presence.
A link highlights except for result 5 and, with 0x40cd enabled, result 8.
Without a link only incoming results outside 5, 6 and 9 highlight.
A05 assigns default links 0x7f060215 and alternate unhighlighted rows
0x7f0608bd. [F3U.A03](apk/2.26.43.72-call-appearance/tint.txt) supplies
0x7f0607c9 for remaining highlights and 0x7f0607ca or 0x7f0607c7 for
ordinary outgoing or incoming rows. A05 fixes link detail color to 0x7f060371.
For other rows [F3U.A02](apk/2.26.43.72-call-appearance/detail.txt) receives
false and switches to 0x7f0607c9 on highlights.

**Inferred.** The tint and detail color names describe the FCa constructor
slots. **Unknown.** The active settings and final themed rendering have
not been checked on a handset. Matched call JSON reports all three branches.

**Observed offline, 2026-12-13.** A separate comparison stepped the retained
A05 display branches from 0072, skipping text construction, and the five
helpers linked above. The harness supplied A0W and A0b from their incoming
result checks and used the Rust appearance method with synthetic rows.
All 3,840 drawable, tint and detail triples matched. The Cartesian inputs
were both directions, link and video booleans, results −1, 0 through 9 and
100, raw types 0, 2, 3 and 4, modes −1 through 3 and both 0x40cd values.
This checks branch translation with those inputs. It does not exercise the
Android runtime or the selection of live properties.

## Saved call data usage

**Confirmed in Android 2.26.43.72.** [CallLogActivityViewModel.A05](apk/2.26.43.72-call-duration/duration.txt)
014e–016c reaches 02a0 only for results 5, 8 and 100. A positive local
DxN.A0B counter goes to [CPG.A06](apk/2.26.43.72-call-volume/label.txt).
A missing row detail, nonpositive counter or different result yields null
in the matched call JSON. The label uses the local transfer count only.

[CPG.A01](apk/2.26.43.72-call-volume/quantity.txt) converts the signed long
to double and divides by 1000 while the value exceeds 1000, at most three
times. At 0162 a value with no prior division is divided once. At 015c the
one-division branch uses zero decimal places. All other positive branches
use one. [CPG.A07](apk/2.26.43.72-call-volume/format.txt) uses Java formatting.
[0Pj.A03](apk/2.26.43.72-call-volume/template.txt) delegates quantity lookup
to [0Pq.A01](apk/2.26.43.72-call-volume/reader.txt), which reads a count and
seven-byte variant records. In assets/cldr_strings.pack the en variants for
0x11a, 0x11b and 0x116 contain `%1$s kB`, `%1$s MB` and `%1$s GB`.
[The C4S constructor](apk/2.26.43.72-call-volume/parts.txt) stores the prefix,
number and suffix as A01, A02 and A00, the order used by A06.

| Bytes | Default English |
|---:|---|
| 1,000 | 1.0 kB |
| 1,001 | 1 kB |
| 1,000,000 | 1000 kB |
| 1,000,001 | 1.0 MB |
| 1,000,000,000 | 1000.0 MB |
| 1,000,000,001 | 1.0 GB |

**Observed offline.** The Rust formatter matched a separate OpenJDK 27
String.format implementation of these branches on 39,917 positive counts.
Cases included consecutive small values, decimal half steps and adjacent
bytes, seeded samples through 10^18 and the signed 64-bit maximum.
**Unknown.** This comparison does not establish handset rendering, every
possible floating-point rounding case or non-English quantity labels.

## Incoming group caller line

**Confirmed, Android 2.26.43.72.** [CallLogActivityViewModel.A05](apk/2.26.43.72-call-duration/duration.txt)
016c–01d4 skips the lookup for links, rows failing DxN.A0V and outgoing calls.
For the remaining incoming calls [A00](apk/2.26.43.72-call-caller/caller.txt)
uses the mapped F5A.A01 user when available and otherwise keeps the original.
[F2L.A00](apk/2.26.43.72-call-caller/mode.txt) returns mode 1 when DxN.A0U
is false. Otherwise it returns 7 with property 0x3d76 disabled and −1 with it
enabled. [0cL.A0Y](apk/2.26.43.72-call-caller/name.txt) returns the name field.
A null result jumps to 029a. A non-null result supplies the single argument
to resource 0x7f1226d0, whose default text is `%s called` in aapt2 output.

**Unknown.** The active property, exact contact resolution and final handset
presentation remain unverified. The library delegates mapping and display-name
lookup to the supplied resolver. The matched call JSON exposes only the two
possible mode values. Null means the lookup is skipped.

## English duration labels

**Confirmed, Android 2.26.43.72.** [CallLogActivityViewModel.A03](apk/2.26.43.72-call-duration/unit.txt)
formats the number with %d and supplies the count and formatted value to
[0Fc.A0T](apk/2.26.43.72-call-time-text/quantity.txt).
[A05](apk/2.26.43.72-call-duration/duration.txt) 0340–03a4 uses key 0xef with
[0Fc.A0L](apk/2.26.43.72-call-time-text/combine.txt). It joins minutes and
seconds before adding the hour component. The English pair template is
`%1$s %2$s`. [0Pr](apk/2.26.43.72-calendar-dates/index.txt) at 019e–01a8
overlays quantity keys separately from ordinary strings. The
[parent order](apk/2.26.43.72-calendar-inheritance/parents.txt) allows an
English region to replace only the keys it defines.

| English row | Hours 0x118 | Minutes 0x11d | Seconds 0x123 | One hour |
|---|---|---|---|---|
| en | h | m | s | 1h 0m 0s |
| en-AU | inherited | min. | s. | 1h 0min. 0s. |
| en-CA | inherited | min | inherited | 1h 0min 0s |

**Observed offline.** A separate reader of assets/cldr_strings.pack applied
the base and regional templates to ten duration samples for each of 91 English
rows. All 910 labels matched the Rust formatter. Samples included zero,
59/60 seconds, 3599/3600 seconds, 25 hours and the signed 32-bit maximum.
The matched summary returns null when the numeric duration is absent.
**Unknown.** Handset rendering and other languages remain unverified.

## Saved call clock

**Confirmed, Android 2.26.43.72.** [CallLogActivityViewModel.A05](apk/2.26.43.72-call-duration/duration.txt)
00ec–00fc reads DxN.A01 into v20 when a link is present. With no link,
the branch at 00f0 reaches 03a4–03b4 and passes the same column through
[08q.A06](apk/2.26.43.72-call-clock/adjust.txt). Both paths supply the
long argument at v35 to the FCa constructor at 0232.

A06 adds the first wall reading to the saved timestamp and subtracts
[08q.A00](apk/2.26.43.72-call-clock/clock.txt). A00 reads elapsedRealtime
and adds A03 if nonzero, then tries A04 if A03 was zero. With both bases
zero it samples currentTimeMillis again and subtracts A02. The two wall
readings may differ. Negative bases qualify and signed long arithmetic wraps.

**Unknown.** Actual clock samples and the handset time-zone rendering are
unverified. Rust takes explicit samples to reproduce the computation. It
leaves missing time or a required missing clock unresolved. Matched call JSON
reports only the source choice and omits timestamps and samples.

## Participant map comparison

**Confirmed in Android 2.26.43.72.** [DxN.equals](apk/2.26.43.72-call-participant-equality/row.txt)
00ec–00fa compares participant maps with Map.equals. Each
[DxM.equals](apk/2.26.43.72-call-participant-equality/participant.txt) at
0024–005c checks the user, [Fbk.A05](apk/2.26.43.72-call-participant-equality/identifier.txt)
and result. [F1o.A02](apk/2.26.43.72-call-columns/read-participant.txt)
reads _id into v1 and passes it to the [DxM constructor](apk/2.26.43.72-call-participant-equality/construct.txt),
which saves the signed long in Fbk.A00. Repeated normalized users retain
the final ID and result. Map equality ignores iteration order.

The private projection records participant_row_ids. The matched summary
reports only participant_ids_complete. For two local rows in the same
account, differing users, known IDs or results settle inequality. Missing
IDs on otherwise matching legacy rows leave comparison unresolved. Empty
local maps match. Wire candidates do not establish a local comparison.

**Unknown.** This covers only the map component. Android also checks
other row fields and includes link metadata that the local projection omits.

## Local call row comparison

**Confirmed in Android 2.26.43.72.** [DxN.equals](apk/2.26.43.72-call-participant-equality/row.txt)
0024–0094 compares the local row ID, [four-part key](apk/2.26.43.72-call-row-equality/key.txt),
timestamp, video flag, duration, transfer count and result. At 0094–0100
it checks A0F notification mode, A06, group, A0L, offer silence reason and
the participant map. [F1o.A00](apk/2.26.43.72-call-columns/read-call.txt)
passes the final booleans as v29 through v32. The
[DxN constructor](apk/2.26.43.72-call-columns/constructor.txt) receives
those in v26 through v29. They represent video, constant false in A06,
joinable and terminated by device switch.

At 0100–0184 the comparison uses creator device, random ID,
[link](apk/2.26.43.72-call-row-equality/link.txt), A09 display type,
[reminder](apk/2.26.43.72-call-row-equality/reminder.txt), telecom UUID and
the device-switch flag. The extra DxL join does not appear. Raw types 2
and 3 can compare equal to 0 for video rows. The invitation string checked
by Ejw.equals is absent from saved link metadata.

**Inferred boundary.** The library compares independent snapshots from the
same account. Rust structural equality and the database key keep their
existing meanings. A known field mismatch can settle inequality even when
some columns are missing. With no known difference, absent clock values,
notification modes, identifier columns or required participant IDs leave
the result unknown. Two links with matching retained fields also remain
unresolved. Rust returns no verdict for wire candidates and stops at an
invalid Android notification or silence assertion prerequisite.
**Unknown.** Handset selection and refresh behavior have not been observed.

## Local selection refresh

**Confirmed, Android 2.26.43.72.** [CallLogActivityViewModel.A0B](apk/2.26.43.72-call-selection/publish.txt)
reads the A0g set. [B1x.A1b](apk/2.26.43.72-call-selection/active.txt)
negates isEmpty, [2LB.A1a](apk/2.26.43.72-call-selection/write.txt) stores
that boolean in A0n and [DBe.A0x](apk/2.26.43.72-call-selection/count.txt)
supplies its size to A0p. [A0z](apk/2.26.43.72-call-selection/flag.txt)
[reads A0n](apk/2.26.43.72-call-selection/read.txt) and returns true for a
nonempty set. With no selection it negates the
[EN5.A06 property](apk/2.26.43.72-call-selection/setting.txt).

[A05](apk/2.26.43.72-call-duration/duration.txt) supplies set membership in
v38 and the A0z result in v39 to [FCa](apk/2.26.43.72-call-selection/display.txt),
which stores them in A0D and A0C. A0B selects case zero of
[FgL.invoke](apk/2.26.43.72-call-selection/refresh.txt). At 00be–00e6
it reuses a displayed row only when both flags agree. Otherwise it copies
the row with the new flags. Selecting the first row can therefore change
other rows even when their membership stays false.

**Inferred implementation boundary.** CallSelection borrows snapshots from
one account. It indexes by local row ID and checks identity before comparing
other snapshots with same_android_row. This follows the identity and ID
checks at the start of [DxN.equals](apk/2.26.43.72-call-participant-equality/row.txt).
Unknown comparisons leave selection and prior flags untouched. No database
changes are made. **Unknown.** The visual effect of A0C and current property
value have not been checked on a handset.

## Removing calls from the displayed list

**Confirmed, Android 2.26.43.72.** [CallLogActivityViewModel.A0G](apk/2.26.43.72-call-removals/remove.txt)
0000–0094 gathers DxN.A04 into a set. This is the four-part
[F5A key](apk/2.26.43.72-call-row-equality/key.txt). [6oj.A1O](apk/2.26.43.72-call-removals/keep.txt)
appends only rows whose keys are absent. [Fgi.invoke](apk/2.26.43.72-call-removals/match_key.txt)
case 28 returns this ordered list. Case 29 tests the selected row’s key
at 093c–0966. [07W.A0Q](apk/2.26.43.72-call-removals/filter.txt) passes true
to [A0R](apk/2.26.43.72-call-removals/iterate.txt), which removes every
matching selection and reports whether anything changed. A0B runs only
when the selected set shrinks. Separate revisions with the same key
therefore leave the display together.

A0G 0094–0120 obtains the [first remaining row](apk/2.26.43.72-call-removals/first.txt)
or null. The current key A00 changes to that row’s key if the previous key
was removed. A matching A13 clears. A matching A12 takes the first survivor
only when that row passes DxN.A0U or has a link. It never scans later rows.

| Transition | Requested effect |
|---|---|
| Last visible row removed | Post A0X only if the supplied boolean is true, then return |
| Other visible count change or matching A12 or A13 | Update A0k and invoke A0A |
| Only selected rows outside the list removed | Republish selection without refreshing details |

**Inferred.** The library models these effects as flags and keeps the
borrowed list separate from persistent history. **Unknown.** The meaning
of A12 and A13 in the handset UI and the rendering of A0X remain unverified.

**Observed offline.** A separate bit-mask check used four distinct local rows,
two per key. All 2,048 combinations of visible rows (16), selected rows (16),
key sets (4) and notification choices (2) matched expected survivor order,
selection count and the four removal effects with empty reference slots.
The focused tests also cover A00, A12 and A13 replacement.

### Publishing a refreshed list

**Confirmed, Android 2.26.43.72.** [CallLogActivityViewModel.A0H](apk/2.26.43.72-call-refresh/refresh.txt)
reads A0j, passes the current A00 list through a transform, and constructs a new
[Evb](apk/2.26.43.72-call-refresh/snapshot.txt) with the original A01 flag.
The failed AHp branch at 0040 jumps back to getValue at 0004. A retry therefore
takes both entries and flag from the newer snapshot. [Evb.equals](apk/2.26.43.72-call-refresh/compare.txt)
compares the list and the boolean.

**Inferred, offline Rust model.** `refresh_call_list` uses a shared immutable
`CallListSnapshot<T>` behind an RwLock. Callers supply rendered entries with
equality and a repeatable transformation. The local publisher retains equal
snapshots and retries on a changed Arc, including distinct equal replacements.
That can run the transform more often than a value-based compare-and-set.
The removal caller A0G invokes A0H at 008e. Local tests inject a competing
removal, a flag change alone, and exercise reordering and empty output.

**Unknown.** The concrete AHp implementation's comparison
rules and Android observer scheduling remain unresolved. This helper operates
in memory without writing saved history.

### Call detail date sections

**Confirmed, Android 2.26.43.72.** [Evb.toString](apk/2.26.43.72-call-sections/label.txt)
names A01 `collapseExtraCallLogs`. [Fil.emit](apk/2.26.43.72-call-sections/display.txt)
06bc–0742 takes the first entry with the greatest signed
[DxN.A01 timestamp](apk/2.26.43.72-call-sections/timestamp.txt) only when
the flag is set and the list has more than one entry. The running maximum
changes on strict increase, so equal timestamps keep their input order.
Otherwise the full list passes through and the local show-more flag is false.

At 0774–07cc Android checks DateUtils.isToday on the timestamp, then on the
timestamp plus 86,400,000 milliseconds using signed long arithmetic. The
second check can differ from calendar subtraction around clock changes.
The labels from 0Fe.A00, A02 and A0K become keys in a
[LinkedHashMap](apk/2.26.43.72-call-sections/groups.txt) with
[one list per label](apk/2.26.43.72-call-sections/group.txt). Equal labels
merge even when separated by other entries. At 0808–0880 a single row with
non-null DxN.A0D (callLinkData) skips its header. Other groups prepend
[FCX](apk/2.26.43.72-call-section-header/make.txt) with the
[showMoreButton](apk/2.26.43.72-call-sections/header.txt) flag. This means a
collapsed link can appear without a show-more header.

**Inferred integration.** `CallListSnapshot::sections` returns source indexes
and headings for locally joined rows. The caller supplies the local date
predicate and rendered strings. Missing timestamps or required local details
return None. Use rows with completed link joins because older stored rows
can lack that metadata. The display projection leaves the input intact.

**Unknown.** Exact localized text, device timezone configuration, and the
active device feature value remain unverified. See the loading paths below.

### Loading local call details

**Confirmed, Android 2.26.43.72.** The [view model constructor](apk/2.26.43.72-call-sources/initial.txt)
02a0–02bc reads full_history_mode. [B20.A1V](apk/2.26.43.72-call-sources/flag.txt)
maps null to false. Both loading paths consult [1vA.A0J](apk/2.26.43.72-call-sources/gate.txt)
with 02X.A01, which reads feature 0x7976. The constructor starts with an
empty expanded snapshot. The following rules apply once local results arrive.

| Loading path | When a new list is published | Collapse setting |
| --- | --- | --- |
| [FmN.invokeSuspend](apk/2.26.43.72-call-sources/history.txt) 0258–02d4 | After the resolved history query | Enabled only outside full history with 0x7976 on |
| [FmR.invokeSuspend](apk/2.26.43.72-call-sources/selection.txt) 0d04–0dc8 | Outside full history with 0x7976 on, when the first resolved call passes A0V, fails A0U and has no call link | Always enabled when published |

FmR skips unresolved keys before examining the first result. Both paths take
the current key from the first original result, or null on empty input.
The FmR branch to 0da8 skips publication but still updates that key.
The [group checks](apk/2.26.43.72-call-participants/unscoped.txt) use the
normalized participant map, group JID and raw call type.
[2L9.A1W](apk/2.26.43.72-call-sources/present.txt) tests link presence.

**Confirmed filtering.** [CallLogActivityViewModel.A08](apk/2.26.43.72-call-sources/filter.txt)
0036–008a removes raw type 3, even for video. For raw type 2 it removes
[incoming missed calls](apk/2.26.43.72-call-sources/incoming.txt) with
offer silence reason 3. A separate F5A key equality check removes every match
with the key returned by FvZ. Survivors stay in input order.

**Inferred integration.** CallListSource::load takes already resolved local
rows with completed participant and link joins, and an optional excluded key.
Its optional replacement distinguishes skipping publication from publishing
an empty snapshot. Pass that snapshot to sections for date grouping.
The Rust projection stops at the row and collapse choices. It does not
perform database reads or build every visual attribute in A05.

**Unknown.** The live feature value, excluded key source at runtime and
device observer timing have not been observed.

### Reading the call detail list from local storage

**Confirmed, Android 2.26.43.72.** [FmN.invokeSuspend](apk/2.26.43.72-call-sources/history.txt)
0234–0258 and 02e2–0310 select the query by
[0Dn.A0l](apk/2.26.43.72-call-detail-store/route.txt). Types 1 and 2
take 0kd.A09 with the original JID. The early branch for
[type 28](apk/2.26.43.72-call-detail-store/excluded.txt) returns false.
Other types, including 28, use the mapped 0f5.A08 value if present, otherwise
the original JID, with 0kd.A0A and 100. Both paths limit the message join
before resolving the cursor rows. See [the group query](apk/2.26.43.72-call-info/group.txt)
and [user query](apk/2.26.43.72-call-info/user.txt).

[FmR.invokeSuspend](apk/2.26.43.72-call-sources/selection.txt) 0cce–0d18
reconstructs the four key fields in input order and adds each non-null
[0ka.A08](apk/2.26.43.72-call-detail-store/cached.txt) result. A cache miss
calls 0kd.A07. Successful results go through
[0kb.A00](apk/2.26.43.72-call-detail-store/remember.txt), which indexes
by row ID and F5A. Repeated keys still produce repeated entries.

**Inferred Rust integration.** CallDetailRows::history takes a resolved
numeric JID type, original and optional mapped chat row IDs, and trusted
message links for one account. CallDetailRows::selected reads ordered keys
from the same encrypted read transaction and caches successful key hits
within the call. Each result owns a snapshot. Its load method borrows
that snapshot and applies the corresponding [loading rules](#loading-local-call-details).
A second read after deletion skips the removed key while the old snapshot
retains its original rows. These reads leave the event journal untouched.

**Unknown.** The device cache eviction policy and the runtime chat mapping
remain unverified. The Rust key lookup has no persistent cache or row-ID
index. Callers provide the mapping and join facts.

### Assembling call log items

**Confirmed, Android 2.26.43.72.** [FCa.toString](apk/2.26.43.72-call-list-items/labels.txt)
reads A0B, A0D and A0C into v6, v5 and v4 at 0030–003c. At 00e8–010c
it labels those values isPlatformManagedBackground, isSelected and
isRowClickable. The [constructor](apk/2.26.43.72-call-list-items/fields.txt)
stores the last three arguments in that order. [CallLogActivityViewModel.A05](apk/2.26.43.72-call-list-items/build.txt)
sets v30 to null at 006c and v37 to false at 021a, then passes v24–v39
at 0232. The constructor and label order identify v30 as avIcon and v37
as the platform background flag. The other fields include separate icon
and label colors, a call time, duration, data usage, caller and notice.
[FgL.invoke](apk/2.26.43.72-call-list-items/update.txt) 00ce–0160
reuses an item with equal clickability and selection. For changed items it
copies every other field, including the original platform background flag.

**Offline Rust integration.** CallListSnapshot::items_en builds a row for
each source entry before date grouping. CallListItem::Row indexes this
array. Supply a clock sample, English duration locale, feature lookup and
account-local name resolver. The resolver is used only for applicable
incoming group calls. Debug output hides caller and call details.
CallSelectionFlags.display_flag represents row clickability.
CallListSnapshot::refresh_selection stages changes to those flags before
applying them. An unresolved equality comparison leaves all items intact.
Existing text allocations survive selection changes.

**Unknown.** The final theme colors, localized resources beyond the
available English labels, and click handling on a handset remain unverified.

### Binding call details to a row

**Confirmed, Android 2.26.43.72.** [DlC.A0O](apk/2.26.43.72-call-row-binding/bind.txt)
021e–027c formats FCa.A02 with DateUtils.formatDateTime flag 1. With a
nonempty caller, the time precedes the caller. Otherwise 0372–040e checks
for a link and property 0x40cd. When both hold, a day label precedes the
time. The label uses DxN.A01 and the same fixed-day addition as the
[date sections](#call-detail-date-sections). Other rows show only the time.
This matters around midnight because a non-link row can have an adjusted
FCa.A02 even though its section uses the original timestamp.

[CGY.A01](apk/2.26.43.72-call-row-binding/join.txt) calls
[CGY.A00](apk/2.26.43.72-call-row-binding/separator.txt) with a spaced
bullet. The language strings ar, fa and ur substitute a spaced em dash.
[0Fc.A0P](apk/2.26.43.72-call-row-binding/wrap.txt) runs on each component
before joining. It delegates to [0PY.A04](apk/2.26.43.72-call-row-style/bidi.txt)
and [A03](apk/2.26.43.72-call-row-style/direction.txt).

At 010c–020a a duration moves from A04 to A06 only for outgoing calls
with a duration, result other than 5 and fontScale strictly greater than
1.0. [3q3.A07](apk/2.26.43.72-call-row-binding/visibility.txt) maps a
missing value to GONE (8). At 027c–0372 the notice views update together.
A0C controls the short click listener. Both paths install the long-click
listener. [DlC.A01](apk/2.26.43.72-call-row-binding/check.txt) skips a
deselected [uninflated view](apk/2.26.43.72-call-row-style/is_inflated.txt)
and updates an existing check only when its value differs.
[DlC.A00](apk/2.26.43.72-call-row-style/background.txt) clears an
unselected nonclickable background first, then checks platform styling,
selection color and the [theme default](apk/2.26.43.72-call-row-style/default.txt).
The normal bind passes false for animation.

**Inferred Rust integration.** CallLogItem::bind returns decisions for an
ordinary bind. CallLogItem::secondary_line accepts the device time formatter,
calendar predicate, date labels and direction wrapper as inputs. A missing
clock leaves the line unresolved. The composed text can contain private
names and is never added to the redacted Debug output.

**Unknown.** Device-local time text, directional wrapping, theme resolution,
animation timing and actual click actions remain unverified.

### Call row gestures

**Confirmed, Android 2.26.43.72.** [CallLogActivityV2.onCreate](apk/2.26.43.72-call-gesture-routing/activity.txt)
01e8–028e passes FnB case 5, [Fn2 case 11](apk/2.26.43.72-call-gesture-routing/make_hold.txt)
and [Fmt case 15](apk/2.26.43.72-call-gesture-routing/make_state.txt)
through [DH2](apk/2.26.43.72-call-gesture-routing/adapter.txt).
[Brc](apk/2.26.43.72-call-gesture-routing/create.txt) 0012–0044 builds
[DlC](apk/2.26.43.72-call-row-gestures/holder.txt) for layout 0x7f0e034c.
[DlC.A0O](apk/2.26.43.72-call-row-binding/bind.txt) installs the tap
listener only for clickable rows and the long-press listener for both paths.

[Fn2.invoke](apk/2.26.43.72-call-gesture-routing/hold.txt) 066a–06a6
toggles membership, publishes the count via A0B and returns the new
membership. [FnB.invoke](apk/2.26.43.72-call-gesture-routing/tap.txt)
0dd6–0e0e performs the same toggle only when A0n is already true.
Otherwise it branches to 0e68 outside the selection flow.

[F5S.onClick](apk/2.26.43.72-call-row-gestures/tap.txt) 03d0–0436 and
[F5Z.onLongClick](apk/2.26.43.72-call-row-gestures/hold.txt) 008c–00e2
compare the result with the actual holder check through DlC.A01. A match
skips both background and check writes. The long press still returns true.
Otherwise [Fmt.invoke](apk/2.26.43.72-call-gesture-routing/state.txt)
0518–0530 rechecks clickability after the toggle.
[DlC.A00](apk/2.26.43.72-call-row-style/background.txt) first cancels a
pending restore. In animated deselection the selectable branch clears the
background and posts [FeY.run case 26](apk/2.26.43.72-call-row-gestures/restore.txt)
with a 1 ms delay. The runnable reapplies the theme at 080c.
[SelectionCheckView.A06](apk/2.26.43.72-call-row-gestures/check.txt)
starts animation set A02 or A03 and writes A0D at 0092.

**Offline Rust integration.** CallSelection::gesture acts on a bound item.
The holder check is separate from model membership, so a toggle can change
the count without an animation. Refresh the list after selection changes.
The transition describes the requested delay. Rust does not schedule a
handset callback. Unknown membership leaves selection intact. A primary tap
returns a distinct outcome without invoking an action.

**Unknown.** The final primary action, actual animation timing and physical
device response remain unverified.

### Primary call-row tap preview

**Confirmed, Android 2.26.43.72.** Outside selection mode
[FnB.invoke](apk/2.26.43.72-call-gesture-routing/tap.txt) 0e68–0ef8
returns without an action when EN5.A06 is true or property 0x234a is false.
With both checks passed, DxN.A0U and an absent call link select the ad hoc
key with an empty contact list. Otherwise the handler wraps the current
A0l contact in a singleton and returns early if it is missing.
[1Xl.A1Y](apk/2.26.43.72-call-primary-action/origin.txt) sets v11 to true.
[A0x](apk/2.26.43.72-call-primary-action/route.txt) and the
[coroutine constructor](apk/2.26.43.72-call-primary-action/inputs.txt)
identify that argument as fromCallLog. Video uses DxN.A0N. Voice chat uses
DxN.A0d for the contact path and false for the ad hoc path.

[onCallClick.invokeSuspend](apk/2.26.43.72-call-primary-action/decide.txt)
003c–00b4 separates a singleton group from an individual and re-reads a
supplied ad hoc key via 0kd.A07. The one-contact non-group path at
0172–01d4 requires a UserJid to build the
[one-to-one confirmation sheet](apk/2.26.43.72-call-primary-action/sheet.txt).
The sheet receives the video flag and call_from_ui. The source depends on
[call_size_type](apk/2.26.43.72-call-sources/initial.txt) at 02bc–02d0.
Values 2 and 4 select 80 and 86 respectively. Other values select 78.

The two branches at 01d8 and 01dc have different destinations. A missing
key argument goes to 01f2 for the size-based source. A supplied key whose
record has disappeared goes to 01ec, retaining 79 just like a non-link
record. A newly linked record selects 85. The jump offsets are in 16-bit
code units and the displayed addresses are bytes.

**Inferred Rust integration.** CallGestureEffect::primary_preview reports
the local UI decision only for a Primary result. It needs the contact
classification and, for an ad hoc key, a current same-account lookup.
A mismatched key or missing local projection leaves the result unresolved.
The preview contains no contact ID. It does not execute a device action.

**Unknown.** Device property values, subsequent group and ad hoc call flow,
and handset confirmation are unverified.

### One-to-one call confirmation

**Confirmed in Android 2.26.43.72.** [EGW caller](apk/2.26.43.72-call-primary-action/decide.txt)
at 01b8–01d4 passes no row ID. [DGW constructor](apk/2.26.43.72-call-confirmation/model.txt)
reads the video flag, user, optional row and source. [FmW.invokeSuspend](apk/2.26.43.72-call-confirmation/produce.txt)
at 0472–0578 resolves the current contact with DBd.A1H (name mode −1), using
an empty title if unavailable. It builds Elm with button 0x7f120b3d (Call),
video icon 0x7f0804be or voice icon 0x7f080f15.

[EgU.A01](apk/2.26.43.72-call-confirmation/disclosure.txt) first checks
[A02](apk/2.26.43.72-call-confirmation/eligible.txt). A positive first integer
read and an existing contact record permit the profile check. Profile kind 1
and a positive second read select AI disclosure 2. Otherwise [A00](apk/2.26.43.72-call-confirmation/fallback.txt)
selects service disclosure 1 only for contact kind 2 with the service flag enabled.
[OneOnOneCallConfirmationSheet.A2j](apk/2.26.43.72-call-confirmation/render.txt)
shows 0x7f1228b9 for AI or 0x7f120ce5 for service as focusable HTML with
gravity (prior & 7) | 16 and title style 0x7f15066e. Otherwise it hides the
disclosure, clears focusability and the click listener and uses 0x7f15066c.
The default strings and minimum height (0x7f0712af, 48dp) come from
`aapt2 dump resources` on this build.

[EpF.A00](apk/2.26.43.72-call-confirmation/mode.txt) chooses mode 4 for
45, 47 and 46 (B1w.A14 returns 47), otherwise 15. The null row branches
from 009a to 015e in [CallConfirmationSheetReminderButtonUseCase.A00](apk/2.26.43.72-call-confirmation/reminder.txt).
[PreCallSheet](apk/2.26.43.72-call-confirmation-style/button.txt) hides the null button.

**Inferred for primary taps.** Sources 78, 80 and 86 therefore use mode 15
with no reminder. Rust previews English resources from supplied local values.
**Unknown** on a handset are the current profile, feature values and resource
overrides. This preview neither renders Android views nor starts calls.

### Confirmation sheet height

**Confirmed in Android 2.26.43.72.** Both [PreCallSheet.A2A](apk/2.26.43.72-call-confirmation-layout/attach.txt)
and [onConfigurationChanged](apk/2.26.43.72-call-confirmation-layout/rotate.txt)
call [A03](apk/2.26.43.72-call-confirmation-layout/resize.txt). With no activity
the old maximum survives. With an activity, [F3U.A00](apk/2.26.43.72-call-confirmation-layout/height.txt)
returns zero for a missing window or subtracts the visible frame top from
Display.getSize().y. [A2b](apk/2.26.43.72-call-confirmation-layout/limit.txt)
multiplies that signed difference in single precision by 1 for orientation 2
and 0.85 otherwise, then truncates to an integer.

[MaxHeightLinearLayout.setMaxHeight](apk/2.26.43.72-call-confirmation-layout/set.txt)
only requests layout when the maximum changes. [onMeasure](apk/2.26.43.72-call-confirmation-layout/measure.txt)
leaves nonpositive limits and unknown modes alone. A positive limit becomes
an AT_MOST constraint for UNSPECIFIED. EXACTLY and AT_MOST keep their modes
and use the smaller of the incoming size and maximum. Width passes through.

**Inferred** for the one-to-one sheet from the inherited methods. The local
model accepts pixel inputs and returns the packed height constraint passed to
LinearLayout. Actual content height and handset insets remain **unknown**.

### Reminder button selection

**Confirmed in Android 2.26.43.72.** [CallConfirmationSheetReminderButtonUseCase.A00](apk/2.26.43.72-call-confirmation/reminder.txt)
at 009a–00ae skips the lookup for a null row ID or membership in
[EGY.A00](apk/2.26.43.72-call-confirmation-reminder/sources.txt).
Its twelve entries are 4, 71–72, 78–83 and 85–87. The
[array helpers](apk/2.26.43.72-call-confirmation-flags/targets.json) fill
slots 0–3, 5–6 and 8–10 before the final set conversion. In particular 84
does permit a lookup. [FmW.invokeSuspend](apk/2.26.43.72-call-confirmation/produce.txt)
04e8–0514 passes DGW.A09 and a null source. Substituting the sheet's
call_from_ui here would wrongly suppress some lookups.

| Lookup result | Required bits of 0x3da5 | Default button if enabled |
|---|---|---|
| Record with 5UX.A05 false | 0x20 | Cancel reminder (0x7f120cc7) |
| Missing record or 5UX.A05 true | 0x04 | Remind me later (0x7f123dca) |

At 0052 and 005a the missing and true branches both land at 010a. A false
record instead reaches [3Bb.A00](apk/2.26.43.72-call-confirmation-reminder/gate.txt),
where [2L9.A1M](apk/2.26.43.72-call-confirmation-flags/bit.txt) tests for
a nonzero mask. A disabled cancel action jumps to 015e without trying creation.
[PreCallSheet.A2g](apk/2.26.43.72-call-confirmation-style/button.txt) hides
a null result and binds resource text otherwise. Labels were checked with
`aapt2 dump resources` on this APK.

**Confirmed in 2.26.43.72.** [5UX.toString](apk/2.26.43.72-call-confirmation-record/record.txt)
loads A05 into v4 at 0014. [1Xl.A12](apk/2.26.43.72-call-confirmation-record/append.txt)
appends the label notified and then v4 as a boolean. The individual sheet
therefore accepts a lookup returning a borrowed CallReminder and reads its
notified field. A row ID of 78 remains valid even though source 78 is excluded.
A complete lookup is required because ordinary history can omit the reminder
join. Whether a cached snapshot still matches the current record is **unknown**.
The preview performs no scheduling or cancellation.

### Reminder clicks and duration

**Confirmed in Android 2.26.43.72.** [CVv.onClick](apk/2.26.43.72-call-reminder-action/click.txt)
0240–02a0 passes true for CZt and dismisses after dispatch.
[OneOnOneCallConfirmationSheet.A2h](apk/2.26.43.72-call-reminder-action/route.txt)
requires a non-null DGW.A09 on either path. [JuZ.A00](apk/2.26.43.72-call-reminder-action/open.txt)
puts the signed call_log_row_id and surface CALL_CONFIRMATION_SHEET into the picker.
The false path instead [launches ArY](apk/2.26.43.72-call-reminder-action/cancel.txt).
[ReminderRepository.A02](apk/2.26.43.72-call-reminder-time/delete.txt)
can find no reminder at cancellation time, so a request alone cannot prove removal.

[ReminderDurationBottomSheet.A2A](apk/2.26.43.72-call-reminder-action/duration.txt)
stores the call ID in JyE.A01, selecting 0x7f123dd6 over message text
0x7f123dd7. The default title (0x7f123dc9), notice and plural (0x7f100276)
were read with aapt2 dump resources. Buttons at 017a–023a show 2, 8 and 24
hours. [KWr.invoke](apk/2.26.43.72-call-reminder-time/apply.txt) supplies
those same values at 0268, 0240 and 0380. [JyE.A02](apk/2.26.43.72-call-reminder-time/offset.txt)
sets the calendar from the clock and adds hours times 3,600,000 in field 14.

**Inferred** for ordinary Unix timestamps, this is an elapsed interval even
across daylight-saving transitions. The library returns the action and preset
target locally. Custom date selection, alarm scheduling, persistence and
actual cancellation remain **unverified**.

### Custom reminder time

**Confirmed in Android 2.26.43.72.** [KWr.invoke](apk/2.26.43.72-call-reminder-time/apply.txt)
017e–021c sets the clock, clears calendar fields 13 and 14 (seconds and
milliseconds) and builds [KRl](apk/2.26.43.72-call-reminder-custom/bounds.txt)
with that instant and another 2,419,200,000 ms later. The difference is
28 elapsed days. [K4W.onDateSet](apk/2.26.43.72-call-reminder-custom/date.txt)
sets the selected date while retaining the clock fields. It adds ten minutes
only when DateUtils.isToday succeeds for both that instant and the instant
600,000 ms later. Thus 23:49 suggests 23:59 on an ordinary day, while 23:50
stays 23:50. Future dates retain their time.

[K4Y.onTimeSet](apk/2.26.43.72-call-reminder-custom/time.txt) sets hour and
minute before passing true to [JyE.A00](apk/2.26.43.72-call-reminder-custom/submit.txt).
[Presets](apk/2.26.43.72-call-reminder-time/offset.txt) pass false.
The signed difference between target and a fresh clock read must be zero
or positive. A negative result triggers the custom time error (default
0x7f124ae6 from aapt2 dump resources). The valid call path passes the call
row ID, delay and custom flag into the asynchronous repository task.
There is no second date limit check in this method.

**Inferred** for modern time zones with whole-minute offsets, clearing
seconds and milliseconds corresponds to flooring Unix milliseconds to a
minute. The library accepts a date already resolved by a local calendar,
a local today predicate and a wall-time resolver for the selected day.
**Unknown** on a device are the exact choices at ambiguous or skipped local
times. A returned request does not establish persistence or alarm delivery.

### Stored call reminder results

**Confirmed in Android 2.26.43.72.** [ReminderRepository$setReminderForCall$1.invokeSuspend](apk/2.26.43.72-call-reminder-store/select.txt)
0024–0096 returns early for an empty call message list. It compares each
18U.A0k with the optional messageRowId and takes the first match. On a miss
[07Z.A0u](apk/2.26.43.72-call-reminder-store/fallback.txt) reads index zero.
Supply the original query order. Sorting by row ID would change the fallback.

[ReminderRepository$setReminderInternal$1.invokeSuspend](apk/2.26.43.72-call-reminder-store/save.txt)
0352–037e computes two timestamps. The one in v14 comes from
[2LC.A09](apk/2.26.43.72-call-reminder-store/localclock.txt), which calls
System.currentTimeMillis, plus the relative delay. At 03da–0454 a null result
string stops the save. A non-null ID, selected message row, call row, surface,
v14 and notified=false form the [5UX record](apk/2.26.43.72-call-confirmation-record/fields.txt).
The Rust projection retains the joined call columns, without a separate surface field.

[ReminderRepository.A02](apk/2.26.43.72-call-reminder-time/delete.txt)
00c4–0118 checks for a record before [A01](apk/2.26.43.72-call-reminder-clear/cancel.txt)
uses its ID. Only a true Boolean reaches [A03](apk/2.26.43.72-call-reminder-clear/clear.txt),
which clears message flag 0x02000000 on matching rows.

**Inferred local projection.** The Rust write transaction accepts a completed
result, rechecks the current account's exact call key, row ID and prior reminder,
then changes only the reminder in the current encrypted history row. A stale
result, absent row, unchanged record or failed operation returns false. This
comparison protects newer local edits. Cancellation clears the joined reminder
after reported success. Cross-device effects, message flag synchronization,
alarm delivery and native transaction ordering remain **unknown**.

### Reminder notification state

**Confirmed in Android 2.26.43.72.** [ReminderNotificationHandler$handleNotification$1.invokeSuspend](apk/2.26.43.72-call-reminder-notified/handler.txt)
0192–01d8 calls Bhc before launching the reminderNotified operation. Missing
messages at 0278 and the revoked path at 0302 return through 0282 without
this update. [6SI.invokeSuspend](apk/2.26.43.72-call-reminder-notified/repository.txt)
0b6a–0bbe stops for a missing reminder. [8iA.invokeSuspend](apk/2.26.43.72-call-reminder-notified/update.txt)
0f10–0f48 writes notified=true through [6og.A1I](apk/2.26.43.72-call-reminder-notified/boolean.txt)
with a reminder_id equality predicate. For a call row, 6SI at 0bd6–0bfe
then calls [ReminderRepository.A03](apk/2.26.43.72-call-reminder-clear/clear.txt).

The latter clears bit 25 of each associated message through
[18U.A0M](apk/2.26.43.72-call-reminder-clear/remove.txt), reversing the
[18U.A0K](apk/2.26.43.72-call-reminder-notified/set_bit.txt) operation at
[creation](apk/2.26.43.72-call-reminder-store/save.txt) 04ce–0500.
Both loops pass reason 0x36 to 0wZ.A0W even when the bit already matches.

**Inferred local projection.** The Rust store takes an explicit post-dispatch
event, retains the reminder and marks only the matching current snapshot.
False means no local change, including repeated events. The caller supplies
the associated message flags separately for in-memory updates. The ordinary
history projection does not contain these flag words. No timer advances
notification state. Native scheduling, handset display and user observation
remain **unknown**.

### Reminder dispatch decisions

**Confirmed in Android 2.26.43.72.** [ReminderNotificationHandler$handleNotification$1.invokeSuspend](apk/2.26.43.72-call-reminder-notified/handler.txt)
0274–0308 exits for a missing message. If [3Bb.A00](apk/2.26.43.72-call-confirmation-reminder/gate.txt)
finds bit 0x20 clear in setting 0x3da5, the sole exception requires BUW,
the exact action payment_reminder and setting 0x5fd9 enabled.
[CVV.A00](apk/2.26.43.72-call-reminder-dispatch/action.txt) reads the
[first action only](apk/2.26.43.72-call-reminder-dispatch/first.txt).
[1dX.A0Q](apk/2.26.43.72-call-reminder-dispatch/revoked.txt) then excludes
18U.A0i values 15 and 64. These exits bypass reminderNotified.

At 0318–039c the Java hash of the reminder ID becomes the
[request code](apk/2.26.43.72-call-reminder-dispatch/intent.txt).
Bit 0x10 controls extra_center_initial_message. The handler sets
extra_is_from_reminder_notification true and attaches a separate logging ID.
At 03ea [F3q.A08](apk/2.26.43.72-call-reminder-dispatch/title.txt) reads
0x7f123de5 (default 🔔 Reminder in aapt2 dump resources). The notification
group at 0494 is group_reminders.

**Inferred local integration.** Rust filters unmatched and already notified
records before lookup, then lets the caller supply the message kind and BUW
action names. A ready notice retains the original snapshot and full ID so a
colliding request code cannot mark a replacement. Only an explicit dispatch
completion changes the store. Platform presentation and delivery remain **unknown**.

### Reminder preview text

**Confirmed in Android 2.26.43.72.** The [notification handler](apk/2.26.43.72-call-reminder-notified/handler.txt)
03a2–0428 supplies the result of [0Fy.A0b](apk/2.26.43.72-call-reminder-privacy/generic.txt)
for the chat (0i4.A0v when present). [ReminderNotificationHandler.A00](apk/2.26.43.72-call-reminder-body/compose.txt)
00a0–00be immediately returns 0x7f12280e (Message) when true. This branch
does not resolve a name or format message content.

Otherwise 00cc–0122 uses 0x7f12564b (You) for outgoing messages. Incoming
messages prefer B6q and fall back to the chat only when that identifier is
null. [FmT.invokeSuspend](apk/2.26.43.72-call-reminder-body/name.txt)
2012–2070 resolves the contact and requests its chat-specific display name.
A missing contact can yield null.

At 014c–019c a call message without a local call log yields no content.
[FmQ.invokeSuspend](apk/2.26.43.72-call-reminder-body/content.txt)
1a94–1b24 selects [1bD.A07](apk/2.26.43.72-call-reminder-body/call.txt)
for a call with a log and 1xU.A0N for ordinary messages. The resumed handler
at 005c–0098 returns content alone for a missing or zero-length name, and
name alone for missing or zero-length content. Otherwise [2L7.A1V](apk/2.26.43.72-call-reminder-body/args.txt)
orders the arguments for 0x7f123de4 (%1$s: %2$s). Default strings were read
with aapt2 dump resources. Spaces count toward length.

**Inferred local integration.** The Rust notice takes the generic setting
and lazy resolvers for contact and content. Its output precedes the
[notification builder](apk/2.26.43.72-call-reminder-privacy/format.txt).
Exact formatter output, localized resources and handset display remain
**unknown** for a given stored message.

### Direct call reminder labels

**Confirmed in Android 2.26.43.72.** [1bD.A07](apk/2.26.43.72-call-reminder-body/call.txt)
000e–003a routes group JIDs, non-video raw types 2 and 3 and DxN.A0U
to separate formatters. On the remaining path 028e–02ae selects
0x7f120bd1 for display type 4 and an outgoing message before checking
[F2B.A01](apk/2.26.43.72-call-reminder-direct/check01.txt) for an outgoing
call key with result 7 (0x7f120bb6). The message direction and call key
come from separate objects.

At 03c8–04ac the [A04](apk/2.26.43.72-call-reminder-direct/check04.txt)
outgoing branch maps null or −1 to Calling, 0 to Requesting, 1 to Reaching,
2 to Connecting and 3 to Dialing. The next branches select
[A08](apk/2.26.43.72-call-reminder-direct/check08.txt) Ringing or
[A06](apk/2.26.43.72-call-reminder-direct/check06.txt) In call.
[A07](apk/2.26.43.72-call-reminder-direct/check07.txt) requires a voice chat,
so A04 and A08 require result zero here. The default resources from
aapt2 dump resources combine the voice or video label with a bullet and status.

At 04e8–0540, [A05](apk/2.26.43.72-call-reminder-direct/check05.txt)
accepts results 0 through 4 for the inactive direct branch. Incoming messages
then use Missed or Silenced according to [1bD.A01](apk/2.26.43.72-call-reminder-direct/silenced.txt).
DND and privacy apply directly. Disabled app or call notifications also need
setting 0x18a3. Other cases retain Voice call or Video call.

**Inferred local integration.** Pass the resolved activity, message direction
and setting to direct_preview_en inside the lazy call formatter of body_en.
The Rust result is plain English, as FmQ converts the formatted span to text.
**Unknown** live activity and localized resources require external inputs.
Other call surfaces, unsupported outgoing stages and unresolved required
notification modes return None.

### Group call reminder labels

**Confirmed in Android 2.26.43.72.** [1bD.A07](apk/2.26.43.72-call-reminder-body/call.txt)
000e–003a routes group JIDs and non-video types 2 and 3 before testing
DxN.A0U for other multi-person calls. Both branches check F2B.A01
(outgoing call key and result 7) before choosing a live status.

For a group JID or voice chat, 0300–039e checks ringing before active state,
except for an outgoing voice chat. [DxN.A0C](apk/2.26.43.72-call-reminder-groups/selected.txt)
selects the first account match in joined data. Result 5 gives In call
or In voice chat. Otherwise 04ae–04c6 formats plural 0x7f10004d with
[DxN.A08](apk/2.26.43.72-call-reminder-groups/joined.txt), counting only
result 5 after collapsing duplicate participant keys. Both English plural
forms use %1$s • %2$d joined. Inactive rows check silence before F2B.A05.

For the multi-person branch without a group JID, 00c4–0116 and 01de–0262
check active state before ringing. [1bD.A04](apk/2.26.43.72-call-reminder-groups/peer.txt)
uses a normalized message peer. A missing identifier yields −1 and a missing
participant yields 2. Peer results 2 and 100 take priority over the account
participant's result. Otherwise account results 100 and 5 give You left
and In call. Incoming calls with neither result show You're invited because
[DxN.A0h](apk/2.26.43.72-call-reminder-groups/included.txt) checks
[exactly those two values](apk/2.26.43.72-call-reminder-groups/result.txt).
The inactive branch at 0614 checks eligibility before silence.

**Inferred local integration.** Rust accepts the normalized peer, account
predicate and live activity values. Default strings were checked with aapt2
dump resources. The output is plain text for FmQ's string conversion.
Live activity discovery, other locales and handset appearance remain **unknown**.

### Call preview activity

**Confirmed in Android 2.26.43.72.** [0Nv.A0A](apk/2.26.43.72-call-reminder-activity/key.txt)
0000–001e strips one leading `call:` from the message key ID.
[Edu.A01](apk/2.26.43.72-call-reminder-activity/ringing.txt) 0024–0046
recognizes [CallState](apk/2.26.43.72-call-reminder-activity/states.txt)
ordinals 1–3 (CALLING, PRE_ACCEPT_RECEIVED and RECEIVED_CALL).
[Edu.A00](apk/2.26.43.72-call-reminder-activity/active.txt) 0002–003a
rejects absent keys, absent values, NONE and LINK.
[F2B.A06](apk/2.26.43.72-call-reminder-direct/check06.txt) 002c–006e uses
[2LC.A1X](apk/2.26.43.72-call-reminder-activity/equal.txt) for Boolean equality.
Group activity depends on the presence of DxN.A0F even with no map entry.
Other rows require result zero and an active map entry.

[1bD.A07](apk/2.26.43.72-call-reminder-body/call.txt) 03d0–03e8 tests
F2B.A04 before A08. For CALLING, an incoming message jumps from 03e4
to 0466 (resource 0x7f120bb3, “%1$s • Calling” in aapt2 default resources).
Only outgoing messages consult the label setting. A08 shares A04's
exception for unsilenced voice chats with nonzero results.

**Inferred.** Rust uses one consistent snapshot and treats ordinals outside
this build as absent. **Unknown.** Live map updates, setting values and device
rendering remain unverified.

### Call reminder settings

**Confirmed in Android 2.26.43.72.** [EKJ static initialization](apk/2.26.43.72-call-reminder-stage/setting.txt)
0000–0014 passes 0x936b and zero to [6oe.A0m](apk/2.26.43.72-call-reminder-stage/property.txt),
which constructs 0AB(0x936b, 0, 0). [EGR.A00](apk/2.26.43.72-call-reminder-stage/stage.txt)
0012–004e reads the integer and returns one of four boxed values or null.
[02X static initialization](apk/2.26.43.72-call-reminder-stage/values.txt) 0008–004c
identifies these fields. [1bD.A07](apk/2.26.43.72-call-reminder-body/call.txt)
03dc–046c uses them only for outgoing CALLING messages on the direct path.

| Setting | Boxed field | Selector | English suffix |
|---|---|---:|---|
| 1 | A00 | 0 | Requesting |
| 2 | A01 | 1 | Reaching |
| 3 | A0C | 2 | Connecting |
| 4 | A0N | 3 | Dialing |
| Other | null | absent | Calling |

[1bD.A01](apk/2.26.43.72-call-reminder-direct/silenced.txt) 0018–0048
consults Boolean 0x18a3 for calls missed because calls or the app were
disabled. Rust reads both settings once when constructing a local snapshot.
[ReminderNotificationHandler.A00](apk/2.26.43.72-call-reminder-body/compose.txt)
00a0–00be bypasses private resolution in generic mode. At 014c–017a
the handler checks the referenced message's call row. The Rust call
resolver therefore supplies that row separately from the dispatch record.
The notification direction drives both the name and the call wording.

**Inferred.** A different label alone provides no evidence of a network
transition. **Unknown.** Values assigned on a particular installation and
the rendered Android notification remain unverified.

### Ordinary reminder text

**Confirmed in Android 2.26.43.72.** [FmQ.invokeSuspend](apk/2.26.43.72-call-reminder-body/content.txt)
1b10–1b18 passes false to [1xU.A0N](apk/2.26.43.72-call-reminder-message/compose.txt).
[C9s.A00](apk/2.26.43.72-call-reminder-message/content.txt) 0028–00dc collects
DBZ.CTo results in order before selecting the first result other than 6Ek.
With no selection, false routes to 1dp.B0g at 019c. An empty 6Ej is a
selection. A non-text result takes 1xU.A0N 001c to 03ac and produces an
empty string. The outer reminder may still contain the sender name.

For 6Ej, C9s 0104–019a tests direction and [0x9.A03](apk/2.26.43.72-call-reminder-message/predicate.txt)
on the chat and sender. Only incoming messages with either match select
[Ici.A09](apk/2.26.43.72-call-reminder-text/special.txt). All others select
[Ici.A0A](apk/2.26.43.72-call-reminder-text/normal.txt). Null becomes empty.
[0Vz.A00](apk/2.26.43.72-call-reminder-message/decorate.txt) then dispatches
to [1aZ.A03](apk/2.26.43.72-call-reminder-message/format.txt) for mentions.

[StringUtils.A02](apk/2.26.43.72-call-reminder-message/spaces.txt) 000c–0096
only on SDK 26 through 29 replaces runs of U+1680, U+2000–U+200A, U+205F
and U+3000 followed by U+0020 with one U+0020. The implementation retains
unmatched runs, repeated ordinary spaces and unpaired UTF-16 surrogates.

[CMU.A01](apk/2.26.43.72-call-reminder-text/limit.txt) 0008–003e applies
before Ici and again after context decoration at 1xU.A0N 0118. Lengths
above 1,024 Java units keep the first 1,020 units and append U+2026.
The calendar label shares this cut. Rust preserves a split surrogate
through the formatting steps and uses U+FFFD at the final string boundary.

**Inferred.** The Rust interface accepts ordered candidate values and lazy
fallback, formatting and name callbacks so a generic reminder can bypass
them. **Unknown.** Installed formatter order, message-type fallbacks, span
styling, mention data, context-specific decorations and handset display
remain caller supplied or unverified.

### Reminder context labels

**Confirmed in Android 2.26.43.72.** [1xU.A0N](apk/2.26.43.72-call-reminder-message/compose.txt)
0020–008e reads the [resolved quote](apk/2.26.43.72-call-reminder-context/quote.txt)
and tests [chat type 5](apk/2.26.43.72-call-reminder-context/status.txt).
For message types other than 103 with setting 0x24c5, default resource
0x7f1247ca wraps the formatted text in a quoted status reply. This path
skips link decoration.

At 0122–01c4 a 1e2 message with 0x273a enabled needs a
[nonblank title](apk/2.26.43.72-call-reminder-context/blank.txt), a
[detected link](apk/2.26.43.72-call-reminder-invite/link.txt) and
[EcS.A00](apk/2.26.43.72-call-reminder-context/suppress.txt) false.
A0J treats U+200B and Java whitespace as blank.
[EMi.A04](apk/2.26.43.72-call-reminder-context/settings.txt) identifies
0x8c86. Positive limits call [StringUtils.A0H](apk/2.26.43.72-call-reminder-context/title.txt),
which walks the default locale character iterator. It adds an ellipsis
only when another character exists beyond the limit.

For a standalone link, 01d0–026c checks [Hc5.A02](apk/2.26.43.72-call-reminder-context/invite.txt)
and [HOD.A00](apk/2.26.43.72-call-reminder-invite/inviteCode.txt). Both
[scheme](apk/2.26.43.72-call-reminder-invite/scheme.txt) and
[host](apk/2.26.43.72-call-reminder-invite/host.txt) comparisons are exact.
A nonempty result and [EN3.A04](apk/2.26.43.72-call-reminder-invite/inviteSetting.txt)
0x9455 through [CAS.A01](apk/2.26.43.72-call-reminder-context/policy.txt)
select the group label, or the community label for 1e2.A01 equal to 1.
Default strings from aapt2 dump resources on this build are 0x7f123024
and 0x7f123018 respectively. The display includes the original URL.

At 0270–036c, [1xV.A00](apk/2.26.43.72-call-reminder-context/domain.txt)
lowercases ASCII hosts for exact membership in [nine lists](apk/2.26.43.72-call-reminder-context/domains.txt).
With 0x2838 and a standalone match, the title includes the host in its
original case. Otherwise 0370–03ac prefixes the formatted body with the
link title. ReminderContext.plain_formatter applies these branches at the
Context step before the final CMU.A01 cut.

**Inferred.** The Rust parser covers ordinary hierarchical URLs. Non-ASCII
or CRLF titles needing shortening require supplied UTF-16 character ends.
Missing or inconsistent ends preserve the undecorated body.
**Unknown.** Android URI decoding and malformed input equivalence, local
settings, link detection, suppression policy inputs, subsequent rich text
processing and handset rendering remain unverified. No link is fetched.

### Reminder headings and spoiler masking

**Confirmed in Android 2.26.43.72.** [1xU.A0N](apk/2.26.43.72-call-reminder-message/compose.txt)
008e–011e processes context labels, headings, spoiler ranges and the final
CMU.A01 length limit in that order. Use ReminderPreview.android_formatter
as the transform for message_body_en on the same preview. It leaves earlier
plain text and mention steps unchanged. Generic mode bypasses the formatter.

[1eC.A0A](apk/2.26.43.72-call-reminder-headings/identity.txt) 0000–003e
requires an incoming message and a special chat or B6q author. The B6q
check is independent of the B6v value used earlier. [DD4.A08](apk/2.26.43.72-call-reminder-headings/enabled.txt)
requires 0x30fb and 0x2aea. [A0D](apk/2.26.43.72-call-reminder-headings/extra.txt)
also checks 0x34da. [Ici.A01](apk/2.26.43.72-call-reminder-headings/headings.txt)
removes the matched prefix and one space. [Ick.A02](apk/2.26.43.72-call-reminder-headings/match.txt)
accepts a single hash at line start, or one through four with 0x34da
([JQ6](apk/2.26.43.72-call-reminder-headings/styles.txt)). The separator
must be U+0020 and the next character must exist and differ from LF.

[27O.A00](apk/2.26.43.72-call-reminder-mask/flag.txt) passes bit 47 to
[18U.A0h](apk/2.26.43.72-call-reminder-mask/test.txt). When present and
0x56cd is enabled, [K3b.A05](apk/2.26.43.72-call-reminder-mask/ranges.txt)
scans UTF-16 pipe pairs. [A06](apk/2.26.43.72-call-reminder-mask/open.txt)
checks opening whitespace and the preceding boundary.
[A02](apk/2.26.43.72-call-reminder-mask/close.txt) rejects a following pipe
and overlap. [A04](apk/2.26.43.72-call-reminder-mask/openCheck.txt) rejects
empty content and whitespace edges. [A03](apk/2.26.43.72-call-reminder-mask/boundary.txt)
rejects slash, letters, decimal digits and combining marks, with exceptions
for variation selector 16 and the keycap mark. It recognizes surrogate pairs
from either side. [A00](apk/2.26.43.72-call-reminder-mask/mask.txt) 006a–008e
replaces each matched span including its delimiters with ⠁⠂⠃⠄⠅⠆⠇.
This operation covers matched inline formatting only. An unmatched opening
delimiter, including one left by an earlier length cut, can remain visible.

**Inferred.** Settings are a stable snapshot across DD4 calls. ICU properties
supply character categories in default builds as well as transport builds.
The [dependency report](dependency-report.md) records this change.
**Unknown.** Installed Unicode data versions, live flag values, earlier rich
text transformations and handset rendering remain unverified.

### Reminder formatter selection

**Confirmed in Android 2.26.43.72.** [C9s construction](apk/2.26.43.72-call-reminder-registry/source.txt)
004a–005a sets the A06 lazy provider to [CwN.invoke](apk/2.26.43.72-call-reminder-registry/lazy.txt)
case 43. At 0154–0180 it requests the 1dp integration point from
[1dZ.A00](apk/2.26.43.72-call-reminder-registry/registry.txt), which creates
a 1dd registry for that class. [C9s.A00](apk/2.26.43.72-call-reminder-message/content.txt)
00ac–00dc resolves the message type. It uses B0g at 019c only when no
earlier DBZ candidate was selected and the formatting flag is false, as
it is for reminders.

[1dd construction](apk/2.26.43.72-call-reminder-providers/bounds.txt)
0018–005c and [0HS.A09](apk/2.26.43.72-call-reminder-providers/range.txt)
give indices 0 through 153. [2Jd.invoke](apk/2.26.43.72-call-reminder-providers/default.txt)
case 48 resolves 1dp to 0x183de at 0122–0132. Case 49 loads the array.
[1dd.A00](apk/2.26.43.72-call-reminder-providers/lookup.txt) 0044–0064
uses the default when a slot is empty or the provider returns null.
Out-of-range types use the same default at 009c.

[1dc.A00](apk/2.26.43.72-call-reminder-providers/cache.txt) 0050–0064
and [2Jl.invoke](apk/2.26.43.72-call-reminder-registry/slots.txt) 0470–0484
both populate the array in this order.

1. [272.A0l](apk/2.26.43.72-call-reminder-providers/primary.txt) 1c44–1f56
   assigns 67 slots using direct stores and [index helpers](apk/2.26.43.72-call-reminder-slots/targets.json).
   A0k fills 25–30. [A0m](apk/2.26.43.72-call-reminder-slots/A0m.txt)
   also sets 52, 54 and 55. The jump at 1f52 reaches 0a4a, then 0514
   stores slot 150. [05Z](apk/2.26.43.72-call-reminder-registry/constructor.txt)
   retains the ID in A03 for [get](apk/2.26.43.72-call-reminder-registry/instance.txt).
2. [Kly.A0J](apk/2.26.43.72-call-reminder-providers/extra.txt) 31b0–3602
   assigns another 60, with the last store at 0a72. Resolve constructor
   arguments through [N4a](apk/2.26.43.72-call-reminder-providers/N4a.txt),
   [N4W](apk/2.26.43.72-call-reminder-providers/N4W.txt) and
   [N4X](apk/2.26.43.72-call-reminder-providers/N4X.txt) switch cases.
   [Kly.A09](apk/2.26.43.72-call-reminder-providers/wstore.txt) stores the
   previous provider before creating the next one.

Of 154 slots, 27 are empty and 55 explicitly select the default. The 127
assignments reference 56 distinct IDs including the default. These IDs are
build-specific. They do not count verified message renderers.

**Inferred.** Supply context.message_fallback(render) to message_body_en.
Rust defers the static lookup until needed and shares no live Java objects.
A missing provider tries the default once. A missing default becomes Other
and keeps the outer name fallback. An empty text result is final.
For local English formatting, use `context.builtin_fallback(preview, input, other)`
with the same preview used by `message_body_en`. The callback handles
unresolved inputs. See [renderer bindings](#reminder-renderer-bindings).
**Unknown** runtime provider availability and device output.

### Reminder renderer bindings

**Confirmed** for Android 2.26.43.72. [00T.A03](apk/2.26.43.72-call-reminder-factory0/entry.txt)
calls [00T.A04](apk/2.26.43.72-call-reminder-factory0/factory.txt), which reaches
[1Uw.A00](apk/2.26.43.72-call-reminder-factory0/router.txt) at 0062. The upper
seven bits after shifting right 14 choose a factory. The low 14 bits select a
case. Bucket zero splits again in [1Uw.A01](apk/2.26.43.72-call-reminder-factory2/factoryA01.txt).
Offsets below identify the construction or helper call. Follow the latter into
[constructor helpers](apk/2.26.43.72-call-reminder-constructors/). BWu and BWv
inherit Cqn.B0g, BWy and BWz inherit Cqy.B0g. This gives 54 distinct bodies.

**Confirmed** in Cqk.B0g (0008..00c2). When [COt.A04](apk/2.26.43.72-call-reminder-labels/extra.txt)
matches, join A0m and Avq with a newline and trim using 0Fv.A01. Otherwise
prefer nonempty A0W over A0m. Apply the question prefix last. For 6Er and
6Es the expanded label wins over the sent label. English labels use the
default resources for the IDs loaded by each linked B0g, extracted with
`aapt2 dump resources`. Cqf returns a non-text result.

**Inferred** offline integration. The 54 bodies now have local formatting
branches for all 154 slots. 72 can produce text, 82 default to skip.
A missing required input still delegates. The table records dispatcher
coverage with supplied inputs. **Unknown** live availability of inputs,
localized output, platform-specific text boundaries and handset display.

| Provider | Factory and offset | Class | B0g owner | Built in |
|---|---|---|---|---|
| 0x797 | [1Uw.A0O 08b8](apk/2.26.43.72-call-reminder-factory2/factoryA0O.txt) | 2It | [2It](apk/2.26.43.72-call-reminder-renderers/body2It.txt) | yes |
| 0x798 | [1Uw.A0O 08c2](apk/2.26.43.72-call-reminder-factory2/factoryA0O.txt) | 2Iu | [2Iu](apk/2.26.43.72-call-reminder-renderers/body2Iu.txt) | yes |
| 0x799 | [1Uw.A0O 08cc](apk/2.26.43.72-call-reminder-factory2/factoryA0O.txt) | 2Iv | [2Iv](apk/2.26.43.72-call-reminder-renderers/body2Iv.txt) | yes |
| 0xfcc | [1Uw.A07 03ea](apk/2.26.43.72-call-reminder-factory2/factoryA07.txt) | 2Ir | [2Ir](apk/2.26.43.72-call-reminder-renderers/body2Ir.txt) | yes |
| 0x12e4 | [1Uw.A0A 01ec](apk/2.26.43.72-call-reminder-factory2/factoryA0A.txt) | 2Im | [2Im](apk/2.26.43.72-call-reminder-renderers/body2Im.txt) | yes |
| 0x13ed | [1Uw.A0B 01ec](apk/2.26.43.72-call-reminder-factory2/factoryA0B.txt) | 6Et | [6Et](apk/2.26.43.72-call-reminder-renderers/body6Et.txt) | yes |
| 0x18f2 | [1Uw.A0G 06e0](apk/2.26.43.72-call-reminder-factory2/factoryA0G.txt) | Cqr | [Cqr](apk/2.26.43.72-call-reminder-renderers/bodyCqr.txt) | yes |
| 0x18f3 | [1Uw.A0G 06ea](apk/2.26.43.72-call-reminder-factory2/factoryA0G.txt) | Cqh | [Cqh](apk/2.26.43.72-call-reminder-renderers/bodyCqh.txt) | yes |
| 0x18f4 | [1Uw.A0G 06f4](apk/2.26.43.72-call-reminder-factory2/factoryA0G.txt) | BWu | [Cqn](apk/2.26.43.72-call-reminder-renderers/bodyCqn.txt) | yes |
| 0x18f5 | [1Uw.A0G 06fe](apk/2.26.43.72-call-reminder-factory2/factoryA0G.txt) | Cql | [Cql](apk/2.26.43.72-call-reminder-renderers/bodyCql.txt) | yes |
| 0x196e | [1Uw.A0H 01c4](apk/2.26.43.72-call-reminder-factory2/factoryA0H.txt) | Cqv | [Cqv](apk/2.26.43.72-call-reminder-renderers/bodyCqv.txt) | yes |
| 0x196f | [1Uw.A0H 01ce](apk/2.26.43.72-call-reminder-factory2/factoryA0H.txt) | BWv | [Cqn](apk/2.26.43.72-call-reminder-renderers/bodyCqn.txt) | yes |
| 0x1cc8 | [1Uw.A0K 02a0](apk/2.26.43.72-call-reminder-factory2/factoryA0K.txt) | 2Iz | [2Iz](apk/2.26.43.72-call-reminder-renderers/body2Iz.txt) | yes |
| 0x404d | [270.A00 03d4](apk/2.26.43.72-call-reminder-factory0/factory270.txt) | 2In | [2In](apk/2.26.43.72-call-reminder-renderers/body2In.txt) | yes |
| 0x411e | [270.A00 0dba](apk/2.26.43.72-call-reminder-factory0/factory270.txt) | Cqx | [Cqx](apk/2.26.43.72-call-reminder-renderers/bodyCqx.txt) | yes |
| 0x411f | [270.A00 0dc6](apk/2.26.43.72-call-reminder-factory0/factory270.txt) | 2Io | [2Io](apk/2.26.43.72-call-reminder-renderers/body2Io.txt) | yes |
| 0x4120 | [270.A00 0dd2](apk/2.26.43.72-call-reminder-factory0/factory270.txt) | 2Ip | [2Ip](apk/2.26.43.72-call-reminder-renderers/body2Ip.txt) | yes |
| 0x4121 | [270.A00 0dde](apk/2.26.43.72-call-reminder-factory0/factory270.txt) | 2Iq | [2Iq](apk/2.26.43.72-call-reminder-renderers/body2Iq.txt) | yes |
| 0x419c | [270.A00 13a6](apk/2.26.43.72-call-reminder-factory0/factory270.txt) | 2J1 | [2J1](apk/2.26.43.72-call-reminder-renderers/body2J1.txt) | yes |
| 0x41a9 | [270.A00 1450](apk/2.26.43.72-call-reminder-factory0/factory270.txt) | Cqw | [Cqw](apk/2.26.43.72-call-reminder-renderers/bodyCqw.txt) | yes |
| 0x43b9 | [270.A00 2d70](apk/2.26.43.72-call-reminder-factory0/factory270.txt) | 2J0 | [2J0](apk/2.26.43.72-call-reminder-renderers/body2J0.txt) | yes |
| 0xc212 | [3q9.A00 1bfa](apk/2.26.43.72-call-reminder-factory0/factory3q9.txt) | Cqq | [Cqq](apk/2.26.43.72-call-reminder-renderers/bodyCqq.txt) | yes |
| 0xc213 | [3q9.A00 1c06](apk/2.26.43.72-call-reminder-factory0/factory3q9.txt) | Adl | [Adl](apk/2.26.43.72-call-reminder-renderers/bodyAdl.txt) | yes |
| 0xc214 | [3q9.A00 1c12](apk/2.26.43.72-call-reminder-factory0/factory3q9.txt) | 4Or | [4Or](apk/2.26.43.72-call-reminder-renderers/body4Or.txt) | yes |
| 0xc215 | [3q9.A00 0972](apk/2.26.43.72-call-reminder-factory0/factory3q9.txt) | 6El | [6El](apk/2.26.43.72-call-reminder-renderers/body6El.txt) | yes |
| 0xc216 | [3q9.A00 1c1e](apk/2.26.43.72-call-reminder-factory0/factory3q9.txt) | Cqk | [Cqk](apk/2.26.43.72-call-reminder-renderers/bodyCqk.txt) | yes |
| 0xc26c | [3q9.A00 1fe2](apk/2.26.43.72-call-reminder-factory0/factory3q9.txt) | 6Eq | [6Eq](apk/2.26.43.72-call-reminder-renderers/body6Eq.txt) | yes |
| 0xc26d | [3q9.A00 1fee](apk/2.26.43.72-call-reminder-factory0/factory3q9.txt) | 6Er | [6Er](apk/2.26.43.72-call-reminder-renderers/body6Er.txt) | yes |
| 0xc26e | [3q9.A00 1ffa](apk/2.26.43.72-call-reminder-factory0/factory3q9.txt) | 6Eo | [6Eo](apk/2.26.43.72-call-reminder-renderers/body6Eo.txt) | yes |
| 0xc26f | [3q9.A00 2006](apk/2.26.43.72-call-reminder-factory0/factory3q9.txt) | 6Es | [6Es](apk/2.26.43.72-call-reminder-renderers/body6Es.txt) | yes |
| 0xc279 | [3q9.A00 2072](apk/2.26.43.72-call-reminder-factory0/factory3q9.txt) | 6Ep | [6Ep](apk/2.26.43.72-call-reminder-renderers/body6Ep.txt) | yes |
| 0xc27a | [3q9.A00 207e](apk/2.26.43.72-call-reminder-factory0/factory3q9.txt) | 6Em | [6Em](apk/2.26.43.72-call-reminder-renderers/body6Em.txt) | yes |
| 0x10174 | [6on.A00 1204](apk/2.26.43.72-call-reminder-factory0/factory6on.txt) | 6En | [6En](apk/2.26.43.72-call-reminder-renderers/body6En.txt) | yes |
| 0x1028e | [6on.A00 1f80](apk/2.26.43.72-call-reminder-factory0/factory6on.txt) | 2Il | [2Il](apk/2.26.43.72-call-reminder-renderers/body2Il.txt) | yes |
| 0x141d0 | [8t8.A00 172e](apk/2.26.43.72-call-reminder-factory0/factory8t8.txt) | Adj | [Adj](apk/2.26.43.72-call-reminder-renderers/bodyAdj.txt) | yes |
| 0x183c4 | [B24.A00 09c6](apk/2.26.43.72-call-reminder-factory1/factoryB24.txt) | Cqg | [Cqg](apk/2.26.43.72-call-reminder-renderers/bodyCqg.txt) | yes |
| 0x183c5 | [B24.A00 347a](apk/2.26.43.72-call-reminder-factory1/factoryB24.txt) | 2Ix | [2Ix](apk/2.26.43.72-call-reminder-renderers/body2Ix.txt) | yes |
| 0x183d1 | [B24.A00 34fe](apk/2.26.43.72-call-reminder-factory1/factoryB24.txt) | BWy | [Cqy](apk/2.26.43.72-call-reminder-renderers/bodyCqy.txt) | yes |
| 0x183d2 | [B24.A00 350a](apk/2.26.43.72-call-reminder-factory1/factoryB24.txt) | BWz | [Cqy](apk/2.26.43.72-call-reminder-renderers/bodyCqy.txt) | yes |
| 0x183d3 | [B24.A00 3516](apk/2.26.43.72-call-reminder-factory1/factoryB24.txt) | Cqs | [Cqs](apk/2.26.43.72-call-reminder-renderers/bodyCqs.txt) | yes |
| 0x183d4 | [B24.A00 3522](apk/2.26.43.72-call-reminder-factory1/factoryB24.txt) | Cqo | [Cqo](apk/2.26.43.72-call-reminder-renderers/bodyCqo.txt) | yes |
| 0x183d5 | [B24.A00 352e](apk/2.26.43.72-call-reminder-factory1/factoryB24.txt) | Adh | [Adh](apk/2.26.43.72-call-reminder-renderers/bodyAdh.txt) | yes |
| 0x183d6 | [B24.A00 353a](apk/2.26.43.72-call-reminder-factory1/factoryB24.txt) | Adk | [Adk](apk/2.26.43.72-call-reminder-renderers/bodyAdk.txt) | yes |
| 0x183d7 | [B24.A00 3546](apk/2.26.43.72-call-reminder-factory1/factoryB24.txt) | Cqm | [Cqm](apk/2.26.43.72-call-reminder-renderers/bodyCqm.txt) | yes |
| 0x183d8 | [B24.A00 3552](apk/2.26.43.72-call-reminder-factory1/factoryB24.txt) | Cqt | [Cqt](apk/2.26.43.72-call-reminder-renderers/bodyCqt.txt) | yes |
| 0x183d9 | [B24.A00 355e](apk/2.26.43.72-call-reminder-factory1/factoryB24.txt) | BTC | [BTC](apk/2.26.43.72-call-reminder-renderers/bodyBTC.txt) | yes |
| 0x183db | [B24.A00 3576](apk/2.26.43.72-call-reminder-factory1/factoryB24.txt) | Cqi | [Cqi](apk/2.26.43.72-call-reminder-renderers/bodyCqi.txt) | yes |
| 0x183de | [B24.A00 09de](apk/2.26.43.72-call-reminder-factory1/factoryB24.txt) | Cqf | [Cqf](apk/2.26.43.72-call-reminder-renderers/bodyCqf.txt) | yes |
| 0x183e0 | [B24.A00 35ac](apk/2.26.43.72-call-reminder-factory1/factoryB24.txt) | Adi | [Adi](apk/2.26.43.72-call-reminder-renderers/bodyAdi.txt) | yes |
| 0x183e2 | [B24.A00 35c4](apk/2.26.43.72-call-reminder-factory1/factoryB24.txt) | Cqj | [Cqj](apk/2.26.43.72-call-reminder-renderers/bodyCqj.txt) | yes |
| 0x183e3 | [B24.A00 35d0](apk/2.26.43.72-call-reminder-factory1/factoryB24.txt) | Cqp | [Cqp](apk/2.26.43.72-call-reminder-renderers/bodyCqp.txt) | yes |
| 0x1c123 | [DBj.A00 0e22](apk/2.26.43.72-call-reminder-factory1/factoryDBj.txt) | 2Iw | [2Iw](apk/2.26.43.72-call-reminder-renderers/body2Iw.txt) | yes |
| 0x1c1c8 | [DBj.A00 15e2](apk/2.26.43.72-call-reminder-factory1/factoryDBj.txt) | 2Is | [2Is](apk/2.26.43.72-call-reminder-renderers/body2Is.txt) | yes |
| 0x1c29e | [DBj.A00 200c](apk/2.26.43.72-call-reminder-factory1/factoryDBj.txt) | 2Ik | [2Ik](apk/2.26.43.72-call-reminder-renderers/body2Ik.txt) | yes |
| 0x1c29f | [DBj.A00 2018](apk/2.26.43.72-call-reminder-factory1/factoryDBj.txt) | 2Iy | [2Iy](apk/2.26.43.72-call-reminder-renderers/body2Iy.txt) | yes |
| 0x24252 | [IWW.A00 1d52](apk/2.26.43.72-call-reminder-factory1/factoryIWW.txt) | Cqu | [Cqu](apk/2.26.43.72-call-reminder-renderers/bodyCqu.txt) | yes |

### Media reminder captions

**Confirmed** in Android 2.26.43.72. The B0g methods linked above call
[media helpers](apk/2.26.43.72-call-reminder-media/).
[CMU.A02](apk/2.26.43.72-call-reminder-captions/previewCMUA02.txt)
uses the label for null or empty captions, places one space after the icon
and places the question mark directly before the icon. Only the caption
passes through [CMU.A01](apk/2.26.43.72-call-reminder-caption-format/previewCMUA01.txt)
before composition. Above 1024 UTF-16 units it keeps 1020 and appends an
ellipsis. A split surrogate becomes U+FFFD at the Rust String boundary.
Cqp.A00 instead calls [StringUtils.A0F](apk/2.26.43.72-call-reminder-media-text/previewStringUtilsA0F.txt)
with 128 code points, preserving an empty name in compact mode.

| Method | Source and precedence |
|---|---|
| Cqq.A00, Cqt.A00 | COt.A04 selects Cqz.Avq exclusively. Otherwise use nonempty A0W or 1eQ.Ase. |
| Cqo.A00, Cqs.A00 | Use nonempty A0W or Ase. Cqs first accepts any non-null Cr0.A01. |
| Cqh, Cql, Cqm B0g and Cqr.A00 | Resolved Cr0.A01 for plain, product, video and photo. Cqr order_status returns plain text. |
| Cqn.A00, Cqv.A00 | D6w.Avq before J9y.A01 for location, 28v.A03 for live location. Flag 0x722a selects the pin. |
| 2Il.B0g | A0W is eligible only for 7M1. Otherwise use resource 0x7f121501. |
| Cqx.A00, [C8j.A00](apk/2.26.43.72-call-reminder-captions/previewC8jA00.txt) | Video notes interpolate a duration suffix. Video joins with a space then trims via 2LC.A0z and 0Cf.A0R. |
| Adj.A00, 6Ep.B0g | Music requires ADc.A05. Event levels below 2 for 0x67fa return 6Ek. |

**Inferred** offline integration uses caller-supplied local values including
CAS.A00 and CAS.A01 and resolved captions. Supply raw Asl seconds or
a formatted 6qC.A07 duration. See [audio sources](#audio-reminder-sources). [6qC.A0M](apk/2.26.43.72-call-reminder-media-text/preview6qCA0M.txt)
selects a locale pattern. **Unknown** active locale patterns, live feature
values and handset display. These helpers perform no media download.

### Type-specific reminder details

**Confirmed** in Android 2.26.43.72 from the B0g methods in the binding
table and their linked helpers. Resource IDs below use the default strings
and plural forms in the same APK, extracted with `aapt2 dump resources`.

| Method | Evidence and effect |
|---|---|
| 2Ik and 2Iy | [0Cf.A0q](apk/2.26.43.72-call-reminder-more-labels/preview0CfA0q.txt) checks every unit with 0Fv.A01. Blank DwA.A03 selects 4681, otherwise 4682 preserves the title. The payee test at 0058 checks only length. Empty selects 6Ek, otherwise 469e. |
| 2Is | Chat and [F3J.A09](apk/2.26.43.72-call-reminder-more-labels/previewF3JA09.txt) date are checked before mode. Missing either yields empty text. [F3J.A01](apk/2.26.43.72-call-reminder-more-labels/previewF3JA01.txt) mode 2 selects theme only, 1 adds history, others select history only. |
| Adi | [E5l static initializer](apk/2.26.43.72-call-reminder-commerce/previewE5lclinit.txt) assigns poll ordinal 0 and quiz 1. Expanded titles use 3025 or 3028 only for those subtypes. |
| BTC | When [1gA.A12](apk/2.26.43.72-call-reminder-contact-list/preview1gAA12.txt) selects the alternate path, a missing D7S.Avv becomes empty. Otherwise execution reaches Cqk.B0g. |
| Adk.A00 | The first space cuts 9JS.A09 only at a positive index. [8vB.A04](apk/2.26.43.72-call-reminder-more-labels/preview8vBA04.txt) and 0x236d must both allow this token before it replaces the heart. |
| Cqu.A00 | Trim A02 joined to A05, prefix A0A via [3q7.A0O](apk/2.26.43.72-call-reminder-commerce/preview3q7A0O.txt), then trim again. Expanded output uses 3026 or 3027 before CMU.A00. |
| Cqw.A00 | [Bw6.A00](apk/2.26.43.72-call-reminder-commerce/previewBw6A00.txt) returns 3163 immediately for 0x131d. Otherwise compact and expanded counts use 0x7f10031f and 0x7f1001fc. A nonempty note follows the count. |
| Cqj | [CLr.A02](apk/2.26.43.72-call-reminder-contact-list/previewCLrA02.txt) and B0g search up to 100 [HfJ.A08](apk/2.26.43.72-call-reminder-contact-list/previewHfJA08.txt) results. [1Xl.A1Y](apk/2.26.43.72-call-reminder-list-format/preview1XlA1Y.txt) returns one, so 6of.A00 subtracts one from the full size for a named contact. Compact forms use 0x7f10008b and 0x7f1001bb. Expanded forms use 3019, 301a, 0x7f1001fd and 0x7f1001fe. |

**Inferred** offline integration accepts resolved local inputs as
`ReminderDetail`. A missing or mismatched detail delegates. An explicitly
absent field follows its Android branch. The input debug representation
hides all values. **Unknown** live values and handset display. This layer
does not parse contact cards, look up names or determine feature availability.

### Attachment and event reminder branches

**Confirmed** for Android 2.26.43.72. B0g links appear in the provider
table. Default English resource strings and plurals were inspected using
`aapt2 dump resources` on that build.

- Kind 2 uses [Adl.A00](apk/2.26.43.72-call-reminder-media/previewAdlA00.txt).
  Expanded wording checks Jzu.A02 and selects 3017 or 302e. Compact
  wording uses 51b0 even with a music icon. A duration precedes any
  eligible transcript. [StringUtils.A0H](apk/2.26.43.72-call-reminder-audio-documents/previewStringUtilsA0H.txt)
  probes one character past the configured limit before adding an ellipsis.
- Kind 7 uses 2J0.B0g. A legacy result ends formatting directly.
  Flag 0x722a controls the pin icon on the detailed path. A missing,
  hidden or expiring target uses 391a. [F3O.A06](apk/2.26.43.72-call-reminder-pin-labels/previewF3OA06.txt)
  and [A05](apk/2.26.43.72-call-reminder-document-types/previewF3OA05.txt)
  suppress view-once text. Polls and events select 391b and 3919.
  Only nonblank 1e2 text reaches quoted resource 391c.
- Kinds 9 and 63 inherit [Cqy.A01](apk/2.26.43.72-call-reminder-media/previewCqyA01.txt).
  Exc.A02 selects contact wording only for subtype 7 with a positive count.
  A0W overrides the caption. An explicit caption bypasses unit suffixes.
  [Cqy.A00](apk/2.26.43.72-call-reminder-audio-documents/previewCqyA00.txt)
  checks MIME and extension agreement. See the [MIME sets](apk/2.26.43.72-call-reminder-document-types/preview5iNclinit.txt),
  [type selection](apk/2.26.43.72-call-reminder-file-labels/preview5iNA01.txt),
  [APK extension map](apk/2.26.43.72-call-reminder-file-extensions/preview5mpclinit.txt)
  and [category fallback](apk/2.26.43.72-call-reminder-file-mime/preview5aHA00.txt).
  [Cqy.A02](apk/2.26.43.72-call-reminder-album-format/previewCqyA02.txt)
  removes a final extension for a recognized type and reserves two UTF-16
  units for FSI and PDI. The ellipsis consumes another unit on overflow.
  9fn.A00 selects page, sheet, slide and row counts by original MIME.
- Kind 92 passes [02X.A00](apk/2.26.43.72-call-reminder-file-labels/preview02Xclinit.txt)
  twice to [1ac.A00](apk/2.26.43.72-call-reminder-more-labels/preview1acA00.txt).
  Mode zero selects 19b7 or 19b8 at 0178, with local
  [date](apk/2.26.43.72-call-reminder-event-date/preview0FeA04.txt) and h:mma
  time. The second zero selects initial capitalization and calendar prefix.
- Kind 99 uses 2J1.B0g to find a first nonblank caption only with CAS.A01.
  A selected caption forces sent wording. Otherwise CAS.A00 controls it in
  [2J1.A00](apk/2.26.43.72-call-reminder-audio-documents/preview2J1A00.txt).
  [2AV.A00](apk/2.26.43.72-call-reminder-album-format/preview2AVA00.txt)
  supplies the compact counts. See [album caption sources](#album-and-interactive-caption-sources).
- Kind 110 uses 6Et.B0g. The warning precedes line handling and typed media.
  [5ZX.A00](apk/2.26.43.72-call-reminder-pin-labels/preview5ZXA00.txt)
  drops blank outer lines. [4Yr](apk/2.26.43.72-call-reminder-pin-labels/preview4Yrclinit.txt)
  assigns five media ordinals. A null caption uses 5mF.A00, while an empty
  caption is explicit.

**Inferred** Rust uses Unicode grapheme segmentation as an approximation
of Android BreakIterator. UTF-16 cuts use replacement characters for lone
surrogates. Local callers resolve message lookups, eligibility, feature
values, calendar strings, system extension MIME and the 6Et source.
**Unknown** exact platform and locale differences, availability of these
values on live rows, and output on a handset. No contact, transcript or file
content is needed in logs. Debug output for these inputs is redacted.

### Audio reminder sources

**Confirmed** in Android 2.26.43.72. [Adl.A00](apk/2.26.43.72-call-reminder-media/previewAdlA00.txt)
uses 18U.A05 == 1 for compact previews. Expanded wording calls
[Jzu.A02](apk/2.26.43.72-call-reminder-audio-documents/previewJzuA02.txt),
which accepts subtype 1 immediately. For other subtypes with the exact MIME
`audio/ogg; codecs=opus`, [Jzu.A01](apk/2.26.43.72-call-reminder-audio-source/previewJzuA01.txt)
accepts a false 1dX.A0a result, and otherwise calls
[Jzu.A00](apk/2.26.43.72-call-reminder-voice-mode/previewJzuA00.txt)
which accepts a true result. With a stable message these exhaust both branches.

**Confirmed** transcript selection, in order, for an existing nonempty 8tC.A0m.

1. [IXK.A0M](apk/2.26.43.72-call-reminder-voice-mode/previewIXKA0M.txt)
   checks 0xb4a and the enabled preference.
   [IXK.A07](apk/2.26.43.72-call-reminder-voice-language/previewIXKA07.txt)
   reads 0x1b73. Engine zero selects the speech recognizer. An unavailable
   recognizer or a callback count above a positive Ja2.A09 limit causes a
   Unity fallback. [Jpb](apk/2.26.43.72-call-reminder-voice-engine/previewJpbinit.txt)
   stores the effective engine in A01. Only the speech recognizer has
   [ordinal zero](apk/2.26.43.72-call-reminder-voice-engine/previewJQAclinit.txt)
   and maps to [02X.A00](apk/2.26.43.72-call-reminder-voice-language/previewJXwA00.txt).
   This reaches true directly at 004e. With stable settings, the remaining
   engines cannot pass [IXK.A0G](apk/2.26.43.72-call-reminder-voice-language/previewIXKA0G.txt),
   which requires that same ordinal. They check for a non-null
   [global language preference](apk/2.26.43.72-call-reminder-voice-language/previewIXKA09.txt).
2. [IXK.A08](apk/2.26.43.72-call-reminder-audio-source/previewIXKA08.txt)
   returns NONE if unavailable, MANUAL without 0x1a98 and AUTOMATIC with
   0x1a98 but without 0x367d. With both enabled, saved mode 2 is automatic,
   mode 0 uses 0x367c and all other values are manual. See
   [BrC](apk/2.26.43.72-call-reminder-audio-source/previewBrCclinit.txt).
3. Adl.A00 0096..010e requires AUTOMATIC, Ja2.A07 and a clear 0x8f57.
   A positive 0x8f58 caps the transcript before the existing grapheme formatter.

**Observed offline** in `assets/cldr_strings.pack` (SHA-256
`e731f6ad7a19bdd5fe9a8a94a87c612ef8240bb54615976779f811563d768c9b`).
[6qC.A07](apk/2.26.43.72-call-reminder-voice-mode/preview6qCA07.txt)
passes false for colon substitution. [6qC.A0M](apk/2.26.43.72-call-reminder-voice-mode/preview6qCA0M.txt)
uses [0Fc.A0I](apk/2.26.43.72-call-reminder-audio-source/preview0FcA0I.txt)
keys 0xdd and 0xde. English records at byte offsets 32889 and 32897 point
to `h:mm:ss` and `m:ss` at 180033 and 180036. English AU and GB agree.
Adl omits zero. C8j and Cqx require a positive duration.

**Inferred** local integration uses one stable settings snapshot.
`ReminderDetail::AudioSource` applies the checks during formatting.
`ReminderDetail::Audio` still accepts resolved values. Explicit duration
text takes precedence over raw seconds. **Unknown** actual device settings,
changes between consecutive reads, non-English patterns and live rendering.
These paths neither start transcription nor persist any text.

### Reminder mention rendering

**Confirmed in Android 2.26.43.72.** [1aZ.A03](apk/2.26.43.72-call-reminder-mentions/preview1aZA03.txt)
skips absent or empty lists. [1aZ.A02](apk/2.26.43.72-call-reminder-mention-map/preview1aZA02.txt)
inserts entries in order, so the last entry wins for duplicate keys.
[DDc.A01](apk/2.26.43.72-call-reminder-mention-keys/previewDDcA01.txt)
uses a raw group address or the user part. [DDc's pattern](apk/2.26.43.72-call-reminder-mention-map/previewDDcclinit.txt)
matches @ followed by digits, an optional group suffix, or the all token.
[1aZ.A05](apk/2.26.43.72-call-reminder-mention-text/preview1aZA05.txt)
uses original match offsets adjusted for earlier substitutions. Consequently
an unlisted full group token stays intact even when its numeric prefix is
listed. Inserted text cannot produce new matches.

[1aZ.A00](apk/2.26.43.72-call-reminder-mention-map/preview1aZA00.txt)
uses @all (0x7f121ae8) or @ plus the isolated name.
[1aZ.A01](apk/2.26.43.72-call-reminder-mention-names/preview1aZA01.txt)
checks an eligible trimmed subject, a special identity, then a local contact.
A missing group name uses “unknown subject” (0x7f122107). Setting 0x128a
changes display, formatted name, push name and handle priority. Other users'
push names get a tilde (0x7f1257ad). Supply contact predicate results and
helper output such as [GnB.A00](apk/2.26.43.72-call-reminder-mention-contacts/previewGnBA00.txt)
locally. [StringUtils.A0G](apk/2.26.43.72-call-reminder-mention-map/previewStringUtilsA0G.txt)
cuts each replacement at setting 0x39d1 in code points, appending an
ellipsis on overflow. The later whole-preview limit counts UTF-16 units.

**Inferred.** With stable inputs, caching replacements and copying original
UTF-16 slices yields the same visible text. Wrap the plain or Android
formatter with ReminderMentions::formatter before passing it to
message_body_en. Supply numeric ASCII identifiers without the initial @.
**Unknown.** Non-ASCII digit matching, device Unicode support, live settings,
contact values, styled spans and handset output remain unverified.


### Album and interactive caption sources

**Confirmed in Android 2.26.43.72.** [2J1.B0g](apk/2.26.43.72-call-reminder-renderers/body2J1.txt)
001c–006e loads children only for CAS.A01. A SQLite load failure takes the
no-caption path. At 008a–0126 the loop reads 1eQ.Ase in child order, skips
null and blank values and calls 0Vz.A00 with that child. It applies K3b.A00
after mention formatting only when the child's 27O.A00 and setting 0x56cd
both pass. The first result ends the search. At 0112 it passes true to
[2J1.A00](apk/2.26.43.72-call-reminder-audio-documents/preview2J1A00.txt)
when a caption survives. Only paths with no caption consult CAS.A00 at
007a. This corrects the earlier assumption that count wording was independent.
A00 at 00ec selects the sent branch for true, and 0112–0140 combines
count and caption with resource 0x7f123016 before the CMU.A02 length cut.

[Cr0.Avq](apk/2.26.43.72-call-reminder-caption-source/previewCr0Avq.txt)
uses [1aj.A01](apk/2.26.43.72-call-reminder-interactive-caption/preview1ajA01.txt).
An absent interactive object produces null. When present,
[1aj.A00](apk/2.26.43.72-call-reminder-caption-types/preview1ajA00.txt)
dispatches by type. The base [COR.A0L](apk/2.26.43.72-call-reminder-interactive-caption/previewCORA0L.txt)
uses [A0G](apk/2.26.43.72-call-reminder-caption-parts/previewCORA0G.txt)
for CUw.A02, then [A02](apk/2.26.43.72-call-reminder-caption-parts/previewCORA02.txt)
adds CVV.A0I and CVV.A0J. [A04](apk/2.26.43.72-call-reminder-caption-parts/previewCORA04.txt)
inserts one space between nonempty parts. Whitespace counts. All empty parts
yield an empty string, which suppresses the Cqs fallback.

**Inferred.** Use ReminderDetail::AlbumSource for locally loaded items
or Album for previously formatted captions. Use Interactive for the base
formatter on kinds 45, 52, 54, 55, 57, 62, 97 and 111. An explicit resolved
string wins for custom formatters. **Unknown.** Live child order, settings, localized output and handset display remain unverified. See [specialized captions](#specialized-interactive-captions).


### Specialized interactive captions

**Confirmed in Android 2.26.43.72.** [1aj.A00](apk/2.26.43.72-call-reminder-caption-types/preview1ajA00.txt)
switches on CVV.A00, distinct from the outer message kind.
[CVV.A00()](apk/2.26.43.72-call-reminder-interactive-selector/previewCVVA00.txt)
reads the [first action](apk/2.26.43.72-call-reminder-interactive-body/preview07ZA0v.txt).
The constructor calls and [subclass constructors](apk/2.26.43.72-call-reminder-interactive-inheritance/)
show which classes reuse BWc or COR. The [A0L overrides](apk/2.26.43.72-call-reminder-interactive-overrides/)
and [helper methods](apk/2.26.43.72-call-reminder-interactive-helpers/) supply the following English previews.

| CVV type | Selection and visible result |
|---|---|
| 1, 2, 6 | Base COR composition. |
| 3 | BWZ uses “Asked to split a payment” for split_payment. BWd uses “Account details” for upr in region ID, “Payment request” for other upr, otherwise the eligible formatted amount or base text. |
| 5, 9 | Call permission wins first (298, “Call request”). CVU.A04 values 2, 3 and 5 then select BWc behavior ahead of order, reminder and passkey labels. |
| 7 | BWa returns null unless setting 0x123c enables the base caption. This permits Cqs to use its fallback even though an empty base string would suppress it. |
| 10 | BWb uses the first supported nonempty key or falls back to the base. [CP3.A05](apk/2.26.43.72-call-reminder-interactive-parts/previewCP3A05.txt) removes one leading +55 for PHONE only. |

With the ordinary flow subtype, 296 replaces the header with “Verify it’s
you with a passkey”. BWj joins a payment reminder title and body with one
space and replaces LF with spaces. Only a present reminder with a missing
title uses “Payment due”. [08w.A0b](apk/2.26.43.72-call-reminder-interactive-parts/preview08wA0b.txt)
filters nulls while retaining empty parts. BWk joins the [order status](apk/2.26.43.72-call-reminder-interactive-labels/previewCPTclinit.txt)
and [order body](apk/2.26.43.72-call-reminder-interactive-body/previewBWkA0J.txt)
on LF. Setting 0x401c suppresses the reference. [BWc.A00](apk/2.26.43.72-call-reminder-interactive-helpers/previewBWcA00.txt)
selects choices text only for an empty base caption with both 0x61ef and
0x8bde enabled. Message state and 0x8614 decide which text has priority.
[B3u.A0I](apk/2.26.43.72-call-reminder-interactive-body/previewB3uA0I.txt)
handles checkout labels separately from the ordinary header and footer.

**Confirmed in the same build.** [COZ tables](apk/2.26.43.72-call-reminder-interactive-resources/previewCOZclinit.txt)
use CJC.A00 for shorter review labels and a separate payment method table.
[B3u.A0I](apk/2.26.43.72-call-reminder-interactive-body/previewB3uA0I.txt)
uses the 0x109c content update setting for payment status. Unknown keys
leave the body alone. [CPT.A06](apk/2.26.43.72-call-reminder-interactive-inheritance/previewCPTA06.txt)
matches order status names case-insensitively. Rust folds ASCII for the
eleven English keys.

**Inferred.** ReminderDetail::InteractiveSource accepts a local snapshot.
An explicit resolved value wins. Unsupported types delegate in Rust where
Android throws. Supply region, [amount data](#interactive-currency-formatting), parsed choices,
order data and the checkout lookup key from local sources. An explicit checkout label overrides lookup. No payment is made.
**Unknown.** Actual settings, upstream data availability, non-English
resources and handset output remain unverified.


### Interactive currency formatting

**Confirmed in Android 2.26.43.72.** [BWd.A01](apk/2.26.43.72-call-reminder-interactive-helpers/previewBWdA01.txt)
selects [CV4.A04](apk/2.26.43.72-call-reminder-interactive-labels/previewCV4A04.txt)
after the detail and amount checks. [CV4.A05](apk/2.26.43.72-call-reminder-currency/previewCV4A05.txt)
requires nonzero CUG.A01. [CV4.A01](apk/2.26.43.72-call-reminder-currency/previewCV4A01.txt)
takes Java long absolute value and replaces a nonpositive CUG.A00 offset
with one. [CH1.A00](apk/2.26.43.72-call-reminder-currency-format/previewCH1A00.txt)
converts both operands to double, divides, then constructs BigDecimal
directly from the binary result. [0wq constructor](apk/2.26.43.72-call-reminder-currency-scale/preview0wqinit.txt)
rounds half even at 0wi.A01 places. Thus 2675 divided by 1000 at scale two
gives 2.67. The scale comes from the currency object. [5gc.A03](apk/2.26.43.72-call-reminder-currency-scale/preview5gcA03.txt)
sets both fraction digit limits to that scale.

[B1z.A0u](apk/2.26.43.72-call-reminder-currency/previewB1zA0u.txt)
passes the decimal to [0wi.ATG](apk/2.26.43.72-call-reminder-currency/preview0wiATG.txt).
The [MXN profile](apk/2.26.43.72-call-reminder-currency-display/preview0wlclinit.txt)
retains the dollar symbol. At 0094–00ea it prefixes the number and appends
a nonbreaking space and MXN. [COX.A03](apk/2.26.43.72-call-reminder-currency-display/previewCOXA03.txt)
and [the GTQ set](apk/2.26.43.72-call-reminder-currency-format/previewCOXclinit.txt)
remove hard spaces and replace GTQ with the supplied symbol.
[14T.A02](apk/2.26.43.72-call-reminder-currency-format/preview14TA02.txt)
falls back to the code for missing symbols.

**Observed offline.** The English rows of assets/cldr_strings.pack (SHA-256
e731f6ad7a19bdd5fe9a8a94a87c612ef8240bb54615976779f811563d768c9b)
use key 5 for the Latin currency pattern, keys 6–11 for spacing and
[14U keys 12–166](apk/2.26.43.72-call-reminder-currency-profiles/preview14Uclinit.txt)
for symbols. The pack has 91 English rows including the generic row.
[0Pq.A00](apk/2.26.43.72-call-reminder-currency-lookup/preview0PqA00.txt)
reads individual strings. [Jgf](apk/2.26.43.72-call-reminder-currency-pattern/previewJgfinit.txt)
splits the pattern and [K0T.A00](apk/2.26.43.72-call-reminder-currency-format/previewK0TA00.txt)
checks boundaries. For example US English uses $ and generic English uses US$.

**Inferred.** ReminderAmount::us sets US separators and region. The English
formatter overlays a regional record on the generic row. Supply the actual
decimal and grouping separators. [Currency profiles](#reminder-currency-profiles) can supply the scale and GTQ symbol. Raw
amounts are used only after split-payment and upr branches and explicit
amount text. Invalid codes delegate to the base caption. **Unknown.**
Device locale selection, font substitution, legacy grouping, non-English
patterns and handset rendering are unverified.


### Reminder currency profiles

**Confirmed in Android 2.26.43.72.** [0wd.A01](apk/2.26.43.72-call-reminder-currency-provider/preview0wdA01.txt)
0000–0030 tests six codes with exact string equality in
[0wd's array](apk/2.26.43.72-call-reminder-currency-provider/preview0wdclinit.txt).
[0wl initialization](apk/2.26.43.72-call-reminder-currency-display/preview0wlclinit.txt)
uses XXX with offset 10 and scale one. INR, BRL, USD, MXN and IDR use
offset 100 and scale two. The [constructors](apk/2.26.43.72-call-reminder-currency-profiles/preview0wlinit.txt)
pass the third integer to [0wi.A01](apk/2.26.43.72-call-reminder-currency-scale/preview0wiinit.txt).
The message divisor CUG.A00 is independent of the profile offset.

At 0080–021c the provider loads currency_metadata.json and iterates
fiat_currencies. A row requires code, symbol, offset, displayExponent and
weight. Missing icons have a separate handler. Each successful put replaces
a prior entry, so rows before a required-field failure survive. At 02bc–02fe
a metadata miss falls through to [14M.A04](apk/2.26.43.72-call-reminder-currency-provider/preview14MA04.txt).
Its 48 entries use [14M.A02](apk/2.26.43.72-call-reminder-currency-provider/preview14MA02.txt)
with offset 100 even for CLP (zero places) and KWD (three). A null code
or final miss selects XXX.

[14M.A00](apk/2.26.43.72-call-reminder-currency-provider/preview14MA00.txt)
handles PA and SL case-insensitively as USD and SLE. Otherwise
[0PU.A00](apk/2.26.43.72-call-reminder-currency-country/preview0PUA00.txt)
requires two uppercase ASCII letters. Only the first of the
[14U currency entries](apk/2.26.43.72-call-reminder-currency-profiles/preview14Uclinit.txt)
for each of 255 countries or territories reaches
[14M.A01](apk/2.26.43.72-call-reminder-currency-provider/preview14MA01.txt).
That branch consults the 48-entry table alone. A miss uses
[13S.A0H](apk/2.26.43.72-call-reminder-currency-regions/preview13Sclinit.txt)
with the XXX object. Consequently code lookup for BRL works while country
lookup for BR returns the unset profile.

[14Q.A00](apk/2.26.43.72-call-reminder-currency-area/preview14QA00.txt)
uses [13j.A01](apk/2.26.43.72-call-reminder-currency-areas/preview13jclinit.txt)
for 207 calling codes. Nine ZZ values use the corresponding 13j.A00 default.
[14M.A03](apk/2.26.43.72-call-reminder-currency-country/preview14MA03.txt)
considers a non-ZZ hint only for literal calling code 1 and only when
its first currency is supported and differs from the default country's.

**Observed offline.** The comparison APK has no ZIP entry named
assets/currency_metadata.json. **Inferred.** ReminderCurrency::lookup
accepts optional parsed local JSON. Call amount_us with the actual message
units and divisor, then set ReminderInteractive.raw_amount. The country
helper does not change the display locale. Invalid country syntax returns
None instead of raising the Java exception. Rust accepts integer metadata
or integer strings within i32 range and display exponents from 0 through 255.
**Unknown.** Runtime asset availability, invalid JSON coercions outside that
subset, non-ASCII calling digits and handset display remain unverified.


### Reminder rich text

**Confirmed in Android 2.26.43.72.** [Ici.A0A](apk/2.26.43.72-call-reminder-text/normal.txt)
passes false to [Ici.A0B](apk/2.26.43.72-call-reminder-rich-markers/previewIciA0B.txt).
An empty [Ici.A0C](apk/2.26.43.72-call-reminder-rich-parser/previewIciA0C.txt)
result leaves text alone. Otherwise the same false argument selects offset 004a in
[Icg.A05](apk/2.26.43.72-call-reminder-rich-markers/previewIcgA05.txt).
When Icg.A01 resolves true, 0076–0120 marks both sides of each JzD in a boolean
array before copying surviving UTF-16 units. Each side must fit independently.
Shared positions disappear once. The alternate branch at 022e calls
[K00.A00](apk/2.26.43.72-call-reminder-rich-markers/previewK00A00.txt)
in list order. It reads the end again after opening removal because
[K00.A02](apk/2.26.43.72-call-reminder-rich-markers/previewK00A02.txt)
subtracts width from every endpoint strictly past the deletion origin.

**Inferred.** For plain previews the surviving units suffice. Wrap the mention
formatter with ReminderMarkup::formatter and supply ordered content ranges
and the runtime choice. Rust rejects invalid bounds and arithmetic underflow.
**Unknown.** Automatic range discovery, runtime flag selection, Android span
display and handset parity remain open.


### Special reminder formatting

**Confirmed in Android 2.26.43.72.** [JzD constructor](apk/2.26.43.72-call-reminder-rich-range/previewJzDinit.txt)
assigns its four integers to start, end, width and kind.
[Ici.A0C](apk/2.26.43.72-call-reminder-rich-parser/previewIciA0C.txt)
writes kind 8 at 0770 and kind 9 at 057e.
[Ici.A09](apk/2.26.43.72-call-reminder-text/special.txt) walks the result
in order. Kind 8 deletes the content interval and calls K00.A02 with its
current length. Kind 9 checks Ich.A0L. The [Ich constructor](apk/2.26.43.72-call-reminder-rich-options/previewIchinit.txt)
writes this field from v16, corresponding to v24 in the v9–v34 call.
A09 sets v24 only when both 0x30fb and 0x2aea are enabled. This branch
sets an AbsoluteSizeSpan over two units starting at the current start.
The other cases use [sequential marker removal](#reminder-rich-text).

**Inferred.** SpecialReminderMarkup retains the underlying units for the size
span because setSpan leaves the string intact. Supply ranges and both flags
and wrap the ordinary formatter to handle either branch before mentions.
**Unknown.** Actual flag values, automatic range recognition, rendered
appearance and live handset agreement remain unverified.


### Special spoiler detection

**Confirmed in Android 2.26.43.72.** [Ici.A09](apk/2.26.43.72-call-reminder-text/special.txt)
passes false in v27 and null in v10. [Ich](apk/2.26.43.72-call-reminder-rich-options/previewIchinit.txt)
stores these as A0E and A04. [Ici.A0C](apk/2.26.43.72-call-reminder-rich-parser/previewIciA0C.txt)
at 01ca–021a consequently consults 0x56cd for the paired-bar branch.
At 0990–0a88 the scanner rejects a third preceding bar when opening, checks
the previous completed pair and calls the same K3b boundary helpers as
[K3b.A05](apk/2.26.43.72-call-reminder-mask/ranges.txt). A failed close
may become an opener. It records content offsets, width 2 and kind 15.
[Ici.A00](apk/2.26.43.72-call-reminder-rich-parser/previewIciA00.txt)
returns 512 below 2011 and 1024 otherwise. The parser checks after appending.

**Inferred.** SpecialReminderRange::detect_spoilers shares the scanner with
concealment for standalone paired bars. Feed original text to concealment.
Stripping markers first would expose the content. The notification mask keeps
its own uncapped behavior.
**Unknown.** Other syntax can compete for the same budget or skip a candidate.
Mixed styles, device Unicode data and live flag values remain unverified.


### Ordinary reminder style detection

**Confirmed in Android 2.26.43.72.** With null Ich and 0x5d63 enabled,
[Ici.A0C](apk/2.26.43.72-call-reminder-rich-parser/previewIciA0C.txt)
0084–00ee calls Icn.A02. The [Ico constructor](apk/2.26.43.72-call-reminder-rich-styles/previewIcoinit.txt)
sets both code switches and leaves the paired-bar switch false.
[Icw.A00](apk/2.26.43.72-call-reminder-rich-styles/previewIcwA00.txt)
gets exclusions from Spanned inputs. Plain strings have none.

[Icn.A02](apk/2.26.43.72-call-reminder-rich-styles/previewIcnA02.txt)
0118–01a8 tracks four openers. Closing a style cancels later openers
(00e8–0116). Even an empty pair jumps to this cleanup at 019e.
Inline code first removes completed children (01a8–01ec,
052c). Triple backticks close only around nonblank content, discard
contained styles and clear the four slots (025a–0358). LF clears those
slots without losing the open fence. [Icn.A00](apk/2.26.43.72-call-reminder-rich-styles/previewIcnA00.txt)
checks UTF-16 character categories and keycap exceptions.
[0Fv.A01](apk/2.26.43.72-call-reminder-rich-styles/preview0FvA01.txt)
includes Java space characters. The two [shrug offsets](apk/2.26.43.72-call-reminder-rich-styles/previewIcnclinit.txt)
protect its underscores. [Jz2](apk/2.26.43.72-call-reminder-rich-styles/previewJz2init.txt)
stores inclusive marker positions. Ici.A0C adds width to start and
subtracts width from end before adding one.

**Inferred.** OrdinaryReminderStyles keeps completion order and projects
plain content through the existing removal strategies. Wrap the mention
formatter to scan before mention substitution.
**Unknown.** Device Unicode
version and handset output remain unverified.


### Reminder span exclusions

**Confirmed in Android 2.26.43.72.** [Icw.A00](apk/2.26.43.72-call-reminder-rich-styles/previewIcwA00.txt)
requests LX/Key spans and skips a pair when either endpoint is -1.
[Icn.A02](apk/2.26.43.72-call-reminder-rich-styles/previewIcnA02.txt)
0042–00a2 skips a unit if any interval contains it, including the start
and excluding the end. It sets both history registers to U+FFFC without
clearing pending openers. Forward lookups still use the underlying text.
[Icg.A05](apk/2.26.43.72-call-reminder-rich-markers/previewIcgA05.txt)
00e2–01d8 snapshots all existing spans, counts retained units before each
original boundary including the final one, and reinstalls the spans with
original flags. [0HS.A02](apk/2.26.43.72-call-reminder-rich-bounds/preview0HSA02.txt)
clamps each endpoint to the original text bounds before mapping.

**Inferred.** Sorting the LX/Key ranges and tracking the furthest end
preserves the membership test for overlapping ranges. Supply all existing
positions separately to OrdinaryReminderStyles::strip_spanned. Their
order is stable so callers can retain flags and object identities.
**Unknown.** Android span callbacks and automatic selection of LX/Key objects
from a handset remain unverified. Sequential edits require [span flags](#sequential-reminder-spans).


### Sequential reminder spans

**Confirmed in Android 2.26.43.72.** [Icg.A05](apk/2.26.43.72-call-reminder-rich-markers/previewIcgA05.txt)
022e calls [K00.A00](apk/2.26.43.72-call-reminder-rich-markers/previewK00A00.txt)
for successive replacements with an empty string. [Ici.A09](apk/2.26.43.72-call-reminder-text/special.txt)
also deletes kind 8 content. These edits operate on the current builder.
K00.A02 updates JzD offsets separately from existing Android spans.

**Confirmed in Android 15 framework source.** In
[SpannableStringBuilder](https://android.googlesource.com/platform/frameworks/base/+/android-15.0.0_r1/core/java/android/text/SpannableStringBuilder.java)
change adjusts paragraph endpoints inside the deletion through the next LF
or end of text. removeSpansForChange detaches fully covered exclusive-exclusive
spans. updatedIntervalBound moves surviving ordinary endpoints to the deletion
origin when covered, and later endpoints shift by the deleted length.

**Inferred.** ReminderSpan tracks existing ordinary and paragraph spans
using these deletion rules. Its position becomes None on detachment.
Caller order and flag metadata survive. Invalid edits commit no span updates.
Use strip_sequential for ordinary styles or resolved ordinary ranges and
SpecialReminderMarkup::strip_with_spans for special text. The older signed
position API lacks flags and stays limited to batch remapping.

**Unknown.** Device framework differences, watcher effects, newly created
display spans and handset rendering have no live verification.


### Alternate ordinary reminder parser

**Confirmed in Android 2.26.43.72.** With null Ich, 0x5d63 off and
[Ici.A0B](apk/2.26.43.72-call-reminder-rich-markers/previewIciA0B.txt)
passing false, [Ici.A0C](apk/2.26.43.72-call-reminder-rich-parser/previewIciA0C.txt)
branches at 00b0 to 022c. At 027a–02ae it checks
[1cd.A00](apk/2.26.43.72-call-reminder-rich-legacy/preview1cdA00.txt)
before span exclusions. [1cc.A03](apk/2.26.43.72-call-reminder-rich-legacy/preview1ccA03.txt)
calls [1cc.A04](apk/2.26.43.72-call-reminder-rich-legacy/preview1ccA04.txt)
to consume the matched count in UTF-16 units, skipping internal variation
selectors and absorbing one trailing U+FE0F. The preceding emoji permits
a marker to close even though the history register holds a space.
Excluded units instead set both history registers to U+2060.

The opening test at 04be–051a accepts Java whitespace and the 19 characters
in [Ici.A09's static set](apk/2.26.43.72-call-reminder-rich-parser/previewIciclinit.txt).
At 07d0–080c a following letter or decimal digit blocks a close. The test
reads a full code point. The final boolean disables single backticks at
0aa6. Triple backticks still delimit nonblank multiline code at 085c–098c.
Closing the fence drops contained styles and resets openers.

**Inferred.** OrdinaryReminderStyles::detect_android and android_formatter
use the same compiled emoji trie as poll labels. The default methods
retain their previous 0x5d63-enabled behavior. Select the alternate branch
explicitly with false.
**Unknown.** The actual setting, device-specific Unicode data and handset rendering remain unverified.


### Mixed special reminder styles

**Confirmed in Android 2.26.43.72.** [Ici.A09](apk/2.26.43.72-call-reminder-text/special.txt)
supplies true in v23, false in v31 and null in v18. [Ich](apk/2.26.43.72-call-reminder-rich-options/previewIchinit.txt)
stores these as A0H, A0J and A0C. Consequently [Ici.A0C](apk/2.26.43.72-call-reminder-rich-parser/previewIciA0C.txt)
001c–0030 and 0094 select the shared scanner. A0H enables the link
state machine at 0520. With A0J false and no callback, 06b0–071c
requires 0x2466. It appends kind 7 for the label excluding brackets
and kind 8 for the destination including parentheses. A09 removes
the brackets and then the entire destination. Only a fresh opening
bracket resets the emitted flag. No URL lookup occurs.

0540–05de uses [Ick.A02](apk/2.26.43.72-call-reminder-headings/match.txt)
with the current hash index. The [prefix length](apk/2.26.43.72-call-reminder-headings/styles.txt)
plus one is subtracted from that index for kind 9. At the beginning of
the string 0560 skips this range. A double LF with 0x34da adds another
zero-width-marker style. Visible prefix removal stays in the context step.
With 0x56cd enabled, bars allow style openers and the same scanner handles
kind 15. Fenced code removes contained ranges. The size checks at 035c,
0966 and 0a66 follow style, fence and spoiler completion. Link pairs and
heading records can take the count past the threshold first.

**Inferred.** SpecialReminderStyles projects the underlying string using
these ordered ranges. Use the original text for masked notifications because
marker stripping exposes spoiler content. The formatter delegates ordinary
and context processing.
**Unknown.** Live switches, malformed crossing ranges, handset display and
the interaction with notification masking on a device remain unverified.


### Notification spoiler masking

**Confirmed in Android 2.26.43.72.** [C9s.A00](apk/2.26.43.72-call-reminder-message/content.txt)
0104–019a applies the first [CMU.A01](apk/2.26.43.72-call-reminder-text/limit.txt)
cut and converts to a string before choosing ordinary or special formatting.
[1xU.A0N](apk/2.26.43.72-call-reminder-message/compose.txt) uses the
returned 6Ej text. After context and headings it checks bit 47 and
0x56cd at 00e4–0110, calls [K3b.A00](apk/2.26.43.72-call-reminder-mask/mask.txt)
and runs the final cut. The mask searches the text it receives.
[Ici.A09](apk/2.26.43.72-call-reminder-text/special.txt) dispatches kind 15
to K00.A00, which removes the paired markers.

**Inferred.** With the same switch snapshot, the original closing bars
can disappear at the first length cut or during special formatting.
ReminderNotificationText::android_formatter preserves this order for
comparison via message_body_en. Its output may include spoiler content.
Use the same preview and settings for both calls.

**Rust display safeguard.** ReminderNotice::notification_body_en additionally
checks recognized pairs on the full selected source when both mask conditions
hold. It emits the seven mask cells instead of the covered source, including
when the pair straddles the original cut. It never copies source beyond
the original prefix when a replacement is shorter. Expansion still goes
through the length limit. The final context mask remains active. Generic
previews skip private callbacks and unselected candidates are never scanned.
This early step is a local privacy decision.

**Unknown.** Device settings and actual handset notification output have
not been observed. These checks cover recognized pairs in supplied text.
Upstream truncation, unmarked content and malformed delimiters can leave
text outside those pairs.

## Call screen orientation

**Confirmed**, Android 2.26.43.72. [VoipActivityV2.A18](apk/2.26.43.72-call-orientation/orientationVoipActivityV2A18.txt)
011e invokes A0k. [onConfigurationChanged](apk/2.26.43.72-call-orientation/orientationVoipActivityV2onConfigurationChanged.txt)
000c..006a also invokes it when EN5.A0u (8e60) and foldable detection
are true and the prior configuration is absent or the diff intersects
0xd00. [A0k](apk/2.26.43.72-call-orientation/orientationVoipActivityV2A0k.txt)
skips finishing or destroyed activities. It updates A1S before requesting
orientation, skipping repeats only under 8e60. IllegalArgumentException
clears A1S, allowing another attempt.

[Retained helpers](apk/2.26.43.72-call-orientation/targets.json).
LX/16x.A00 uses the smaller point dimension divided by density (DEX c9)
when its float difference from smallestScreenWidthDp is at most 15% of
that configuration value, then truncates. Otherwise it uses the configuration.
LX/0ri.A00 compares against 600 dp. LX/EoL.A02 also accepts at least
500 dp with detect_device_foldable_bookmode. Eligible screens use 644
or the combination of foldable detection and 6fa. LX/00c.A06 and
LX/0ri.A06 require SDK 30 or higher and either a hinge feature or saved
foldable detection. LX/6oe.A00 maps true to request 2 and false to 1.

**Offline example.** Save an array for one activity lifetime in samples.json
and run `cargo run --locked -p xtask -- apk-call-orientation samples.json`.

    [{"sdk":34,"smallest_dp":600,"flag_644":true,"flag_8e60":true},
     {"sdk":34,"smallest_dp":600,"flag_644":true,"flag_8e60":true,"hinge":true,"config_diff":256}]

The first step requests 2. The second keeps it cached. Omit config_diff
for direct entry or use -1 for a first configuration. Inputs represent
one stable screen sample per step. The preview assumes the same width
for the two context reads. **Unknown** actual device metrics, preference
updates, live flags and framework behavior. No call is placed.

## Foldable screen history

**Confirmed**, Android 2.26.43.72. [LX/F62 constructor and accept](apk/2.26.43.72-call-foldable/)
read detect_device_foldable and detect_device_foldable_bookmode with false
defaults. LX/EHx.A00 002e..003e picks the first LX/Fvq in feature order.
LX/F62.accept 0014..0082 sets the first preference for any such feature,
and the second for LX/EtQ.A02 (VERTICAL in its class initializer).
LX/2L7.A1S applies true only on the transition. Neither flag is cleared here.

[VoipActivityV2.A0k and LX/EoL.A02](apk/2.26.43.72-call-orientation/)
reach LX/0ri.A06(true) after width qualification and before duplicate
suppression. A06 0092..01f2 requires detected foldability and an available
point. It sorts the axes by pixel length, updating minimum and maximum
independently. The two preference writes happen even for unchanged bounds.
The configuration gate uses A06(false) and does not itself write dimensions.

**Offline projection.** Supply this object to apk-call-orientation in place
of the sample array. Omit foldable and book_mode inside sample. To resume,
use a previous profile as initial. Recreate resets only activity state.

    {"events":[{"event":"layout","features":["other","vertical"]},
      {"event":"apply","sample":{"sdk":34,"smallest_dp":500,"flag_6fa":true,
        "display":{"width":1000,"height":1800,"density":2}}},
      {"event":"recreate"}]}

**Inferred** the supplied observations share a preference store and each
step reads a stable point. Only complete valid starting bounds are modeled.
Live event timing, actual preference persistence and device behavior remain
**unknown**. The trace makes no device changes.

## Picture-in-picture layout

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-pip/).
VoipActivityV2.A5p skips equal local bounds. Otherwise it reads the global
visible rectangle, ignoring the boolean return. A2L requires SDK 26+, the
PiP feature and A2D's zero AppOps result (caught failure denies). Only then
and with A00 equal to 3 does A5p require the builder and submit this rectangle.
The branch at 0032 jumps to 0062, so even denied callbacks can update DmR.A1D.
LX/2LD.A1K compares width strictly above height. Only a changed flag triggers
DmR.A0C and A08. The model reports those calls as refresh.

Run `cargo run --locked -p xtask -- apk-call-orientation samples.json` with
`{"landscape":false,"pip":[{"old":[0,0,0,0],"new":[0,0,2,4],"visible":[1,2,7,4],"sdk":26,"feature":true,"app_op":0,"mode":3,"builder":true}]}`.
Expect the visible rectangle as source_hint and both booleans true.
**Unknown** on hardware here. This models the callback only, excluding PiP
entry, aspect ratio changes and the rendering effects of refresh.

## Leaving the call screen

**Confirmed** from [2.26.43.72](apk/2.26.43.72-call-minimize/).
VoipActivityV2.onUserLeaveHint skips the attempt with the picker, screen
share A0G equal to true (6oh.A1V), or failed A2L. A2K needs nonzero mode
and a call. A separate waiting-room lookup plus self video jumps from
002c to 006c, bypassing even CallInfo.isEitherSideRequestingUpgrade.
Otherwise require video, no upgrade on either side, and either raw
CONNECTED_LONELY or effective ACTIVE with a connected peer
(CallInfo.isInLonelyState). A0a changes ACTIVE to CALLING or
PRE_ACCEPT_RECEIVED for peer state 2 or 3 via
CallInfo.hasOutgoingParticipantInActiveOneToOneCall and
ParticipantInfo.hasIncomingCall. Its incoming ACCEPT_SENT case cannot
produce ACTIVE. Builder assertion precedes the entry exception handler.

Use the orientation command above with a single object such as
`{"mode":1,"sdk":26,"feature":true,"app_op":0,"picker":false,"share_flag":false,"waiting":false,"builder":true,"entered":true,"call":{"state":"active","connected":true,"video":true,"self_video":false,"self_upgrade":false,"peer_upgrade":false}}`
to get `"entered"`. Null entered models a caught exception.
**Unknown** on hardware. This projects the entry decision from supplied
snapshots only. Fragment operations, A1B and fallback ENa writes are omitted.

## Back dispatch

**Confirmed** from [Android 2.26.43.72](apk/2.26.43.72-call-back/).
VoipActivityV2.onBackPressed returns first for A0O, then the picker,
F3H panel, DmR non-null content, or A0D consuming the press. The panel
path calls A0x whenever DmR exists, even with empty content.
At 00a4 it checks A2L and calls A2K without onUserLeaveHint's A0G check.
Success logs Back. Failure or ineligibility writes zero to CIU.A02
(2LB.A0v) before checking the surface. A visible surface with a snapshot
can consume Back through F3K.A08 if either A0u or A0h is false and
the state is incoming or A01 is 1 through 4. Otherwise, before super,
the pending event requires A2N (0Xe initializer's
SHOW_INCOMING_PENDING_CALL_ON_LOCK_SCREEN action), a fresh call in
RECEIVED_CALL or REJOINING (1Cp.A04), and flag 0x3cea.

Run the orientation command above with
`{"back":{"mode":0,"sdk":26,"feature":true,"picker":false,"share_flag":false,"waiting":false,"builder":false},"ui":{"panel":true,"model":false}}`
for `["hide_panel","reset_model"]`. Missing model means absent.
**Unknown** on hardware. Helper effects are reported as calls, without
rendering, logging or executing the superclass.

## Picture-in-picture aspect ratio

**Confirmed** from [Android 2.26.43.72](apk/2.26.43.72-call-aspect/).
VoipActivityV2.onCreate sets v2 to 2 at 08ea and swaps the display
dimensions only for that orientation at 09ac. DmR.A11 stores this default
and publishes A01 from SDK 26. Missing participant or point uses the default.
F2K.A01 receives a null first argument. For self it prefers current then
cached adjusted preview. For peers, current preview ordered long side first
overrides the video size. Video quarter turns minus requested nonnegative
rotation determine the axis swap. DmR.A01 limits the ratio to 100/239
through 239/100 using exact comparisons. [Android Rational](https://developer.android.com/reference/android/util/Rational)
orders NaN above finite values, so zero denominators reach the upper limit
for nonnegative dimensions. A1I needs A2L and a builder to set the ratio,
then A0t for immediate submission.

Run the orientation command above with
`{"aspect":[1920,1080],"orientation":2,"participant":{"remote":{"video":[640,480],"turns":1,"rotated":false,"rotation":0}},"sdk":26,"feature":true,"app_op":0,"builder":true,"active":false}`
to get ratio [3,4] and a builder update without submission.
**Unknown** on hardware. Application assumes delivery of the published
ratio to A1I. No observer timing or window rendering is simulated.

## Picture-in-picture transitions

**Confirmed** from [Android 2.26.43.72](apk/2.26.43.72-call-mode/).
VoipActivityV2.onPictureInPictureModeChanged calls 0Ui.A05 on SDK 30+
(00c.A06) before asserting the builder exists. Entry sets A0t and clears
A10, exit reverses both. A0C receives service operation 7 or 29 if present.
A1B sets A00 to 1 on entry and 2 on exit. The earlier successful
[A2K request](#leaving-the-call-screen) calls A1B(0) without setting A0t.
A1I uses that flag when a ratio arrives, so trace state overrides nested
Leave.mode and Input.active. Other inputs are supplied per event.

After A1u, video with self requesting rotated video uses A0Y (cached
rotation, display zero's rotation, then zero). Exit or rotation zero calls
DDg.A03. Nonzero rotation on entry calls A05 only if A01 is false.
A fresh video lookup controls A1t independently before processPipModeChange.
Try the orientation command with
`{"mode":0,"active":false,"transitions":[{"change":{"entering":true,"sdk":30,"builder":true,"service":true,"rotated_video":true,"display":1,"running":false,"final_video":false}}]}`
for mode 1, A05 and no relayout.
**Unknown** on device. This projects selected effects and stops on builder
assertion without returning partial results. It omits control animations,
service execution, A1u side effects and A1t layout internals.

## Call grid placement

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-grid/).
VoipActivityV2.A1t requires grid, model and call. Supply a grid snapshot
only when all three are present. It removes rule 3 and clears insets in
PiP or when A0s is false and video has at most two state-1 participants
(ExU.A00). Otherwise bottom uses A02 if A0r, zero if A0s, else A01.
0Nv.A0O accepts flag 0x6257 or DC4.A06. With either flag the top uses
A15 except for lightweight audio or audio group calls without a group JID.
The fallback restores rule 3 targeting 0x7f0b09cc and uses the supplied
pixel dimension for 0x7f070f22. DmR.A0z publishes only changed rectangles.
A11 still updates A0P from visibility zero (2LD.A1I).

Use the orientation command with
`{"mode":2,"active":false,"transitions":[{"grid":{"video":true,"states":[1,1,2]}},{"grid":{"video":true,"states":[1,1,1],"dimension":12}}]}`.
The second top inset is 12. A change event also accepts grid for final_video
relayout. **Unknown** on hardware. The first rectangle assumes an empty
cache. Resource resolution and DmR.A0B rendering remain outside this model.

## Grid participant selection

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-roster/).
After A11, DmR.A0B passes a fresh F0D snapshot to A08. The ordinary
model returns early on A0T. Dl4 checks F0D.A00 first. RECEIVED_CALL
and REJOINING exclude self and prefer connected peers if any exist.
ACCEPT_SENT with selector 22 includes self and connected peers, otherwise
A05 field value 4 selects self alone. These last two branches jump to
020a, bypassing the connected fallback. ParticipantInfo.isConnected
checks state 1.

The default DmR.A05 helper admits self when A0T or A0e holds, or A0r
with non-NONE state, async capture (DBc.A1Q) or disabled EN2.A04.
Connected peers additionally require ACTIVE without A0c. At 0216..0268
maps of at most two lose self unless A0a, A0r or A0T holds. At 026c..02fc
DmR.A0W with neither DmR.A0T nor A0V and F0D.A0r without A0e clears
the map for any non-exempt remote with neither enabled nor paused video.

Use the orientation command with
`{"mode":2,"active":false,"transitions":[{"grid":{"roster":{"states":[1,2,1],"local":0,"dl4":true,"state":"rejoining"}}}]}`.
Remaining index 2 denotes the connected remote. Indices assume one self
and matching participant map keys. **Unknown** on hardware. This covers
membership up to 02fc only. Later tile ordering and rendering remain open.

## Grid frame scheduling

**Confirmed** from [Android 2.26.43.72](apk/2.26.43.72-call-frames/).
DmR.A08 compares F0D.A0r with A1H at 0368. A change clears ETD's map
and both sets. Only A0r runs the frame loop for remaining participants.
F2K.A04 needs a started renderer for peers. Self instead requires a cached
camera frame, no EgR (2L9.A1W), and DmR.A0T false (filter.t). The true
return comes from 1Xl.A1Y on stopped, paused, decode-paused or auto-paused
video, or for self on interruption or before first render.

A08 evicts failures and queues tracked candidates lacking both bitmap and
empty markers. DvR.A0i checks A02 membership before and after fetching.
Supply results by original index to project completed cache writes or
removal. Pending keeps membership alone. Reuse the returned cache only
with the same index mapping. The model assumes consistent ETD collections.

Use the orientation command with
`{"mode":2,"active":false,"transitions":[{"grid":{"roster":{"states":[1],"local":0,"r":true,"frames":{"cached":true,"results":["empty"]}}}}]}`.
Index 0 queues and becomes empty. **Unknown** on hardware. The plan
reports batch membership in input order. It omits bitmap contents, worker
timing, DvR.A0k tile updates and final display order.

## Frame completion and tile refresh

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-tiles/).
DvR.A0i initializes its result false and sets it at 00a6 after a bitmap
write. The empty path preserves the previous result at 00c2..00ca.
A0k skips cancelled or false batches. Otherwise it iterates the current
DmR.A1d in insertion order. Ez9 copies Eob.A09 but A0k overwrites it
at 009a with the current tracked bitmap or null, even for tiles outside
the batch. Ez9.A01 writes this back to the rebuilt tile. DmR.A0D copies
the values, then A00 extracts the first A0K match with its zero-based
position. The original map keeps that entry.

Use the orientation command with
`{"mode":2,"active":false,"transitions":[{"grid":{"roster":{"states":[1],"local":0,"r":true,"frames":{"cached":true,"results":["bitmap"],"tiles":{"order":[1,0],"existing":[1],"focus":0}}}}}]}`.
Expect bitmaps [false,true], position 1 and rest [1]. Use stable indices
and supply current to override the post-worker cache if membership changed.
**Inferred** pending entries defer the callback until all results arrive.
**Unknown** on hardware. Only bitmap presence and the initial working list
are projected. Subsequent tile reinsertion, rendering and timing remain open.

## Call tile ordering

**Confirmed** from [Android 2.26.43.72](apk/2.26.43.72-call-order/).
This event starts at DmR.A0D 0138 with the working list after any
reinsertion. With prior entries, A0I sets the first A06 and rank to
2147483646, maps other nonpositive scores to rank -1, then sorts by
descending rank and ascending JID (Few.compare 7, DBb.A01). Use unique
anonymous keys in JID comparison order. Non-first INT_MAX scores are
rejected when sorting because Java comparator subtraction can overflow.
A0I restores prior slots 1 through 3 only for positive scores still in the
first four. At 016e and 0172 the second write wins for an unchanged slot.

Supply focus from A0w. A00 extracts its match. A0T publishes that tile alone.
Otherwise A0H moves self to the front and retains a separate primary copy
when A0V holds. A0F promotes the first marked tile when A0r holds. Without a
match, A1H plus more than eight map entries splits off six. Input assumes
one tile per map entry. Deferred marks the remaining 0262 path.

Use the orientation command with
`{"mode":2,"active":false,"transitions":[{"order":{"tiles":[{"key":2,"score":0,"rank":0},{"key":1,"score":4,"rank":4}],"previous":[null],"focus":2}}]}`.
Primary contains key 2. **Unknown** on hardware. This models list membership
and ranks, excluding tile styling, A0G processing and final rendering.

## Publishing call tiles

**Confirmed** from [Android 2.26.43.72](apk/2.26.43.72-call-publish/).
Supply order.publish to finish the 0138 branch described above. Without
it the earlier intermediate result remains available. At DmR.A0D 0262
the unsplit list becomes primary and 0426 clears the secondary list.
Only Dl4 with A09 checks Wave. F0D.A0Y and nonzero A05 suppress it,
as does zero A08. 1Cp.A03 requires ACTIVE or CONNECTED_LONELY.
At most two tiles qualify, reduced to one when F0D.A02 holds (no A0G
and either A0T or A0e). Offsets 030c..036c choose the resource by A08,
A0S and A0G in that order. 07Z.A17 appends it after the participants.
Dl4.A1M receives true only when visibility changes.

A0G handles secondary tiles on non-exclusive focus or a six-tile split.
A0H can flag a local duplicate through Ez9.A0R, copied to Eob.A0Q by
Ez9.A01. A0G clears flags with no target. With a target it sets the first
eligible match and preserves existing flags. Its A0L signature compares
ordered identity and score pairs. Equality skips only the signature write.

Use the orientation command with
`{"mode":2,"active":false,"transitions":[{"order":{"tiles":[{"key":2,"score":1,"rank":1}],"publish":{"wave":{"button":1,"active_or_lonely":true}}}}]}`.
Expect primary key 2, wave_changed true and resource 0x7f125585.
**Unknown** on hardware. Keys are anonymous ordinals. Resource text,
drawing and other A0D branches remain outside this projection.

## Localized Wave tiles

**Confirmed** from [Android 2.26.43.72](apk/2.26.43.72-call-wave/).
DmR.A0D passes zero arguments and the selected label ID to 6of.A0f,
which constructs a DvO through DDn.A04. FCT stores the button value and
label. FCT.BGT returns null, so the appended item has no participant.
The APK string defaults for 0x7f125585, 5587, 558a and 558b respectively
are Wave sent, Send again, Notify group and Notify.

Run `cargo run --locked -p xtask -- apk-translation-index APK --decode-text --locale de --call-wave orders.json`
with `[{"publish":{"wave":{"button":1,"active_or_lonely":true}}}]`.
The call_wave array contains one item at position zero with text Gewunken.
Each input is an order object, with the same ranking and publication rules
as above. Hidden items yield null. The reader prefers the selected string
pack and falls back to compiled resources. **Unknown** on hardware.
This previews text without executing the button action.

## Screen sharing lists

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-share/).
DmR.A0D uses A00 to extract A0K. Missing matches or exclusive self
continue through ordinary routing. Exclusive remote keeps the screen
and the first Eob.A0a companion. Otherwise local sharing inserts the
participant at zero. Remote sharing restores the original index and
calls A0H to promote self. A0I at 0572 sorts without previous-slot
restoration, then A0F promotes the first marked key. With A0X, offsets
05c6 and 05d2 both reach the sharer comparison at 0628. Moving a remote
from before self decrements the self index at 05fc before insertion.
A0X also maps decode start and pause predicates through Ez9.A0y/A0z
to Eob.A0x/A0y on the primary remote screen.

Use the orientation command with
`{"mode":2,"active":false,"transitions":[{"share":{"sharer":2,"adjacent":true,"order":{"local":1,"tiles":[{"key":2,"score":1,"rank":1},{"key":1,"score":1,"rank":1}]}}}]}`.
Primary contains key 2 and secondary contains 1 then 2. Supply unique
keys and the local participant when available. **Unknown** on hardware.
Ordinary fallback assumes the existing 0138 ordering branch. Other tile
styling, video port operations and rendering are outside this projection.

## Call participant pinning

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-pin/).
DmR.A0J counts state 1 via ExU.A00, or zero if A09 is absent.
EpD.A01 uses integer 0x52cb. Zero requires 0x4aec and 3 through 8
participants. One requires 1 through 8 (008c returns to 007a).
Larger positive values are lower bounds without that ceiling. Negative
values fail. These rules assume stable configuration during the call.

DmR.A12 stores the pin before testing eligibility. It requests A08 for
an available snapshot even when clearing an already empty pin. That case
skips handleUIViewChange. Otherwise the projected notification is [2,key]
for an eligible pin or [0,null]. Refresh alone produces no notification.
At A0D 0114, A0a or an eligible pin triggers ranking. If neither stored key
exists, the first ranked tile becomes A0G. A0w prefers an eligible A0J,
then A0G under A0a. Use the same ordinal for a participant across steps.
Supply order only for actual ordinary A0D callbacks. Its focus is derived.

Use the orientation command with
`{"mode":2,"active":false,"transitions":[{"pin":{"steps":[{"action":{"set":7},"legacy":true,"states":[1,1]},{"legacy":true,"states":[1,1,1]}]}}]}`.
Pin 7 becomes eligible on the second step. **Unknown** on hardware.
Notifications are reported locally. The model does not run the VoIP
service, asynchronous callbacks or Android rendering.

## Grid departures and automatic pin clearing

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-departures/).
Supply grid on refresh steps with states only when DmR.A08 reaches 05d0.
The candidate count is the size after early filtering. With F0D.A0a,
configuration 0x4a62 must be positive and count at least three. Mode one
also caps it at eight. Otherwise 0628 schedules Fem selector 39 and returns.
Next, A0d with an existing pin checks EpD.A01 against candidate count,
independent of the connected count used for visible focus. Failure calls
A12(null), schedules Fc0 selector 3 and returns. Neither early path
continues through ordinary list placement in this invocation.

At 154a the map may have changed again. Supply final keys as current.
A08 subtracts them from the old A1d keys. El0.A01 and A02 skip FDM.A0A
in the first loop only. At 1614 even an exempt removed key clears its pin.
A key absent from both sets does not count as a departure.

Use the orientation command with
`{"mode":2,"active":false,"transitions":[{"pin":{"pinned":2,"steps":[{"states":[1],"grid":{"candidates":1,"previous":[1,2],"current":[1],"exempt":[2]}}]}}]}`.
Expect removed [2], release [] and cleared true. **Unknown** on hardware.
The release list omits the separate A0N cleanup loop. Nested rebuilds and
scheduled tasks are reported without execution. Supply subsequent snapshots
as separate steps.

### Grid video port cleanup

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-ports/).
DmR.A08 at 15ae..15ee visits old A0N members missing from v23, then
replaces A0N. This loop calls FDM.A0A even for first-pass exemptions and
duplicates. FDM.A0A at 0010..0028 clears the local preview and returns.
The other branch checks membership before releasing and removing a peer
port, so repeated calls cannot release the same entry twice.

Supply grid.ports on a compared step to model both passes. The local set
supplies the result of FDM.A04 for ordinal keys. Sets are sorted for reporting.
For example, run xtask apk-call-orientation with
`{"mode":2,"active":false,"transitions":[{"pin":{"steps":[{"states":[1],"grid":{"candidates":1,"previous":[2,3],"exempt":[2],"ports":{"previous_aux":[2,3],"peers":[2,3]}}}]}}]}`.
Expect release [3], auxiliary_calls [2,3] and released [2,3].
**Unknown** on hardware. Each snapshot supplies ownership independently.

### Render requests and screen ownership

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-render/).
FDM.A05 compares the sharer before allocation. A changed owner releases
A0J before creation. FDM.A0B ignores A04-local keys, then changes A0B
membership before checking the peer surface. The disable branch at 006c
returns to 002a, so a valid surface suppresses either stream call. Repeated
requests with no valid surface still call the stream interface.
FDM.A0A releases a preview or peer independently. FDM.A07 releases all
peer ports, screen and preview and clears A0C, leaving A0B untouched.

Run xtask apk-call-orientation with
`{"mode":2,"active":false,"transitions":[{"render":{"state":{"peers":{"2":true}},"actions":[{"stream":[2,true]},{"screen":2},{"screen":2},{"reset":false},{"stream":[2,false]}]}}]}`.
Expect none, created, reused, reset and stop. Reset reports sorted peer keys,
screen owner, preview presence and whether stopCameraPreview(false) was called.
The boolean input supplies the camera predicate. Each render history is independent.

**Unknown** on hardware. This projection assumes successful creation and
synchronous calls. It excludes handler scheduling, counters, A0C contents,
surface callbacks and actual media rendering.

### Video surface callbacks

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-surfaces/).
FDM.COI and COJ skip requested (A0B) and guarded (A0C) keys.
COI otherwise stops unless call info exists, ExU.A00 returns at most three
and either 0lm.A0f is enabled or a screen sharer exists with 0lm.A0g enabled.
COJ binds before starting except for local keys, which jump to start at 004c.
CPj sets local preview dimensions directly. For peers it checks A0C before
binding and A0B after. BtJ invokes A03 for a present local preview, clearing
the binding, size, camera error listener and handler queue without releasing
the port. For known peers the A0B branch at 004c jumps past both the A0C
check and stop call to unbind. Otherwise only unguarded peers stop and unbind.
A07 clears A0C.

Run xtask apk-call-orientation with
`{"mode":2,"active":false,"transitions":[{"render":{"state":{"requested":[2],"peers":{"2":true}},"actions":[{"size":[2,640,480]},{"resume":2},{"detach":2}]}}]}`.
Expect bind, none, unbind. **Inferred** callback names describe the calls to
CkZ with port or null. **Unknown** native effects and runtime flag values.
Surface validity remains an explicit input independent of these callbacks.

### Video port lookup and attachment

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-attach/).
FDM.A00 returns the camera provider's self port before checking A0K.
For local keys without a preview it still checks the peer cache. A miss
creates a peer via STF.A00 or a preview via STF.A01 with false and
(0x4f0e or VoipNativeImpl.A0D). Only new previews run A09 automatically.
A09 tests bit 2 of 0x3b2c. Missing call state uses BRX, RECEIVED_CALL
forces black and other states use 1Cp.A05. A02 accepts an independently
supplied port. Its local branch returns on virtual camera override before
checking permission. Remote binding checks A0C. Successful submissions
register FJU for local and FJV for remote completion.

Run xtask apk-call-orientation with
`{"mode":2,"active":false,"transitions":[{"render":{"state":{"local":[1]},"actions":[{"lookup":{"key":1,"camera":false,"valid":false,"gate":false,"a0d":true,"pre_render":{"flags":2,"received":null,"classified":true,"fallback":false}}},{"attach":[1,false,false]}]}}]}`.
Expect new_preview [true,false] and attach_preview.
**Unknown** native allocation and completion results. Inputs supply
predicate values. Binding submission does not imply a successful callback.

### Video port completion

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-completion/).
FDM.A08 checks the camera override and preview before readyToNotify.
It calls notifyWhenReady or enters A02. FJU.accept case 0 increments
A0D on every result. Zero registers the camera error listener, reports
the count and resets it. A nonzero result below attempt ten posts FeY(44)
after 500 ms. At ten or above it emits FDI(true) without resetting.
FeY.run case 44 uses the current A0K and enters A02 without a readiness
check. A03 removes listener and callbacks but preserves A0D. A07 has no explicit listener removal. It clears the
queue and counter. FJV.accept case 1 starts the captured peer on zero
and emits FDI(false) otherwise.

Run xtask apk-call-orientation with
`{"mode":2,"active":false,"transitions":[{"render":{"state":{"preview":true},"actions":[{"start_preview":[false,true,false]},{"preview_result":1},{"retry_preview":[false,false]},{"preview_result":0}]}}]}`.
Expect attach_preview, retry_after 500, attach_preview and preview_ready 2.
**Inferred** pending counts assume successful handler posts. Supply results
and due callbacks explicitly in order. **Unknown** native outcomes, timing
and concurrent camera listener changes.

### Camera restart messages

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-camera/).
FDM.CGT and CN5 invoke A01. With 0x4052 enabled it posts message 1 with
Boolean.TRUE even without A0K. Otherwise it posts an empty message only
with a preview. FDM's constructor selects Fg6.invoke case 31, creating
a main looper handler with F4k.handleMessage case 2. At 37ca, 2LC.A1X
compares the payload with true. Only a match increments A00. The previous
value controls the branch. At two or above A03 clears the preview binding
and the handler turns the camera off, even if the port is absent. Otherwise
a present port triggers A03 then A02. A03 cancels later messages and
delayed binding retries. A07 resets both counters. BwF emits FDJ.A00 only
with A0K. A06 selects the provider self port or A0K, unbinds it and
resets its black screen without the A03 queue cleanup.

Run xtask apk-call-orientation with
`{"mode":2,"active":false,"transitions":[{"render":{"state":{"progress":{"restarts":2}},"actions":[{"camera_restart":true},{"camera_dispatch":[false,false]}]}}]}`.
Expect restart_queued true and camera_off.
**Inferred** the FIFO assumes accepted posts and explicit dispatch order.
**Unknown** actual scheduling and hardware state after turnCameraOff.

### Screen port binding

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-screen-binding/).
FDM.A05 reuses A0J for the same owner and replaces it on change.
FDK.BqG and CPj compare the callback port with A0J by reference before
calling CjD and assigning A0I. BtJ compares with A0I instead, then calls
CjD(null) and clears A0I. COI returns immediately. COJ calls CjD even
for an older port and leaves A0I alone. A07 clears A0J without an
explicit A0I write. Supply any release-triggered callbacks separately.

**Inferred** allocation numbers represent object identities within the trace.
An initial screen uses generation zero by default. New allocations increment
the generation, including after reset. Reuse preserves it. A binding snapshot
or any screen_callback enables tracking from the beginning of the history.
Supply the previous binding snapshot when continuing an existing trace.

Run xtask apk-call-orientation with
`{"mode":2,"active":false,"transitions":[{"render":{"actions":[{"screen":7},{"screen_callback":{"connect":1}},{"screen":8},{"screen_callback":{"size":2}},{"screen_callback":{"resume":1}},{"screen_callback":{"disconnect":1}}]}}]}`.
Expect generation 2, bound 2 and target 1. **Unknown** native rendering
and whether a late resume occurs on hardware.

### Video renderer selection

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-renderer/).
FDM.A00 sends preview flags directly to STF.A01. Peer and FDM.A05 screen
allocations use STF.A00, passing 0lm.A0e and false. STF.A01 inverts BVC
for the remote flag and reads 0x4f0e independently of preview lookup.
When enabled it constructs T12, forwarding the final flag to T11.A0M.
Otherwise it reads 1vA.A06 (0x7f31) twice. The first selects provider
0xb22 or new SAF. The second selects provider 0x12e9 or new GlVideoRenderer.
T13 stores both flags, reads 0lm.A0e again through A17 and starts a
HandlerThread for RQQ. Its constructor requests initEgl with message 4.
Both constructors read 0x103e.

Run xtask apk-call-orientation with
`{"mode":2,"active":false,"transitions":[{"render":{"factory":{"t12":false,"peer_flag":true,"flag_103e":false,"inject_saf":false,"inject_renderer":false,"constructor_flag":true},"actions":[{"screen":7},{"screen":7}]}}]}`.
Expect one T13 allocation at index 0. **Inferred** factory inputs and local
membership stay fixed within a history. **Unknown** runtime configuration,
EGL initialization success and displayed frames.

### EGL initialization

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-egl/).
T13 requests message 4. RQQ.handleMessage returns when the weak reference
is gone. Otherwise case 4 constructs MX4(null, MX4.A04). The 13 integers at
MX4 class initializer offset 0028 select RGBA8, renderable type 4 and
surface type 1. The constructor initializes display 0, asks for one config
and uses slot zero without checking the count. It requests context version
2 without sharing. RQQ stores the result with no surface. The exception
path at 016a calls T13.A05 and logs -5, a handler diagnostic.

Supply factory.egl keyed by zero-based action index. Run xtask
apk-call-orientation with
`{"mode":2,"active":false,"transitions":[{"render":{"factory":{"t12":false,"peer_flag":false,"flag_103e":false,"inject_saf":false,"inject_renderer":false,"constructor_flag":false,"egl":{"0":{"alive":true,"display":true,"initialized":true,"chosen":false,"context":true}}},"actions":[{"screen":7}]}}]}`.
Expect config failure and cleanup with no context request.
**Inferred** failed native predicates follow the constructor exception
path. **Unknown** driver behavior and cleanup completion. T12 allocations
and reused ports do not dispatch this initialization.

### EGL window lifecycle

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-egl-surface/).
MX4.A02 rejects unsupported types before checking A01, then rejects an
existing surface before testing Surface.isValid. SurfaceTexture bypasses
that test. The sole window attribute is EGL_NONE. A04 requires a window
to bind. T13.A01 returns 0 or -3 from swap. MX4.A03 detaches without the
A01 guard. A06 destroys a present window and clears the stored handle
regardless of the returned boolean. T13.A06 detaches before destruction.
MX4.A05 destroys first, then detaches, destroys the context, releases the
thread and terminates the display. T13.A05 releases the renderer and calls
A03, A06 and A05, resulting in two detaches on the successful path.

In the EGL initialization example set chosen true and add
`"operations":[{"create":["texture",true]},{"bind":true},{"swap":false},{"remove":false},{"release":true}]`
inside the entry for action 0. Expect swap -3, a retained surface after
failed removal, then release. Each operation is a separate invocation.
**Inferred** calls run serially with a valid stored config. **Unknown**
driver state, concurrent changes and exceptions outside the modeled
driver results. Steps track handles and the first failure within a call.

### Native frame dispatch

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-native-frame/).
T13.A02 returns -8 when both A0J and A0O are set. A03 calls inline
on the handler thread or posts and exchanges the result. Post refusal
returns -100. TBy.call checks A07 (surface and A0E). If unavailable it
increments A01, returning zero until the eighth consecutive miss and -6
thereafter. Otherwise it forwards the original long and five integers,
resets A01 before swapping, and returns 0 or -3. T13.renderNativeFrame
invokes A04 on any zero. A04 sets A0P and visits listeners once, even
when the zero came from the miss branch. clearRendererStarted dispatches
TC2 case 27 through the same gate to clear A0P.

In the successful EGL example supply operations
`[{"frame":{"value":7,"args":[1,2,3,4,5],"ready":true,"swap":true,"dispatch":{"inline":true,"posted":false,"port_released":false}}}]`.
Without a surface expect notify_started and frame 0 with no render request.
**Inferred** successful posts complete synchronously from the caller's
perspective. The trace starts with fresh counters, uses caller-supplied
port release and readiness, and treats values as opaque. **Unknown** native
pixels, thread races, thrown exceptions and actual listener delivery.

### Queued video textures

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-texture/).
T13.renderTexture removes pending message 6 before submitting its replacement
through A00. A rejected submission therefore loses the earlier work. RQQ
case 6 checks A07 before Seu.A02. An unavailable renderer logs -6 and
a released texture (name zero) yields -7 without swapping. Seu reads the
SurfaceTexture matrix and applies 90 times the signed Java remainder
(A05 + A04) % 4 about Z. Only positive turns 1, 2 and 3 translate by
(0,-1), (-1,-1) and (-1,0) respectively. RQQ swaps after rendering.
A failed swap logs -3. Success posts TB2 case 9, which calls the same
T13.A04 notification method as native frames.

Use these operations after successful EGL initialization
`[{"create":["texture",true]},{"texture":[[1,2],true]},{"texture":[[3,4],true]},{"deliver_texture":{"ready":true,"id":7,"turns":[1,0],"swap":true,"posted":true}},"texture_started"]`.
Expect arguments [3,4] and notification only at callback dispatch.
**Inferred** the trace uses explicit serialized delivery and holder snapshots.
**Unknown** native pixels, device floating-point rounding and runtime exceptions.

### Texture holder lifetime

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-texture-holder/).
T13.createSurfaceTexture checks release before A03. TC2.call case 30
reuses A05 or creates it through Seu.A00. MPV.A00 and Klu.A1F bind the
external target with linear filters and clamp-to-edge wrapping. A generated
zero still constructs and releases SurfaceTexture, then returns null.
T13.releaseSurfaceTexture ignores released ports and replaces message 7
independently of message 6. RQQ case 7 ignores null. For a holder it invokes
Seu.A01, then clears A05 even if the cache has changed. Seu releases the
Java surface, deletes a nonzero name and sets it to zero.

Use the following EGL operations with a valid window
`[{"holder":{"create":[9,{"inline":true,"posted":false,"port_released":false}]}},{"holder":{"release":[0,false,true]}},{"holder":{"submit":[0,[3,4],true]}},{"holder":"drain"},{"deliver_texture":{"ready":true,"id":9,"turns":[0,0],"swap":true,"posted":true}}]`.
The captured holder supplies zero at delivery, giving -7. **Inferred**
successful allocations receive consecutive ordinals starting at zero.
Posting release before submission exercises a stale handle. **Unknown** native
timing, GL exceptions and actual allocation outcomes.

### Renderer shutdown

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-port-release/).
T13.release marks A0O and clears listeners before invoking BtJ for an
A08-connected port. False A0F cancels handler work. Both paths replace
message 7 with the current cached holder, then call A03 with TC2 case 31
for A05 cleanup. A03 runs inline or waits for a successfully posted callable.
A0F selects quitSafely when true and quit otherwise, even on a refused post.

Use this operation in a T13 EGL trace
`{"port_release":{"connected":true,"holder_posted":true,"inline":false,"cleanup_posted":true,"detach":[true,true]}}`.
**Inferred** accepted messages on the same renderer queue run in order.
With peer_flag true provide pending Delivery for an outstanding texture
before posted cleanup. Missing delivery leaves the trace unchanged.
For inline cleanup or refused posting, explicitly dispatch remaining safe
queue work. Immediate quit drops outstanding holder deletion. Port release
is separate from successful EGL release. **Unknown** concurrent dispatch,
driver exceptions and thread termination timing.

### Render listener callbacks

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-render-listeners/).
T13.addRenderListener ignores the set insertion result. With A0P set,
either an A0M wrapper or A04 delegate triggers immediate CCg. A04 the
method visits the set once on transition to started. removeRenderListener
removes one member and release clears the set. CKg clears A0P even on
failed setup. Success emits BqG for a first connection or COJ for an
already connected remote, then CKf(true). notifyWhenReady clears A08.
onSurfaceDestroyed and onSurfaceSizeChanged compare the dereferenced
window. A collected referent can therefore still permit immediate CCg.
A matching destroy clears A0M and emits CKf(false), then COI for a remote.

Use successful EGL operations
`[{"listener":{"available":[1,0,true,false]}},{"listener":{"add":3}},{"listener":{"size":[1,320,240]}},{"listener":{"destroy":[1,true,true]}}]`.
Expect connection, availability, size replacement, removal, unavailability
and pause. **Inferred** window and listener ordinals stand for object
identities. Broadcast counts represent set visits. Supply setup results
and validity independently of the low-level EGL actions. Tracked connection
state takes precedence over the release snapshot. **Unknown** thread races,
listener side effects and actual window geometry.

### Window setup and renderer readiness

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-window-setup/).
T13.CKg submits TBm.call. A replacement removes the old window before
the A07 readiness check. A ready window skips setup. Otherwise TBm
removes any remaining window, creates and binds the new surface, then
updates a cached texture if RQQ left A07 the boolean set. The A0E atomic
transition gates Tbe.init(61, A0G or A06). A0G comes from 0x103e and
setScaleTypeForVR sets A06. A successful setup queues background message
8. Failed initialization calls A05 and returns -6. CKg clears the started
flag and routes callbacks using this result.

Use this EGL operation twice, changing the second id to 2
`{"setup":{"id":1,"window":"texture","detach":true,"create":true,"bind":true,"vr":false,"init":true,"cleanup":[true,true]}}`.
Expect two binds and one renderer initialization. Computed readiness
supersedes supplied frame and texture readiness after setup.
**Inferred** serialized execution with a successful handler dispatch and
a fresh renderer. Driver failures follow the caught exception path.
**Unknown** concurrent replacement, actual driver results and pixels.

### Window messages

**Confirmed** in Android 2.26.43.72 [retained methods](apk/2.26.43.72-call-window-messages/). TBm.call (00f8–011e) replaces message 8 after initialization or rebinding. RQQ.handleMessage (0026–0076) checks initialization alone before Tbe.setBackgroundColor with T13.<clinit> A0S (10/255, 16/255, 20/255, 1). It distinguishes rejection from an unready renderer.

T13.onSurfaceSizeChanged replaces message 1 for the current unreleased window. RQQ.handleMessage (01ba–0218) requires both initialization and a surface. RNG.A1E clears the color buffer to opaque black only when requested before rendering starts, otherwise transparent black. The result of T13.A01 does not gate Tbe.setWindow(0,0,width,height). TA1.run (03d8–03f2) passes the posted dimensions to TZl.CPj even if a newer size arrives.

**Inferred** offline scheduling defaults to accepted resize and background posts. After successful setup, try these EGL operations in order.

```json
[{"window_message":{"black":true}},{"listener":{"size":[1,320,240]}},{"window_message":{"dispatch":[true,true,true]}},{"window_message":{"dispatch":[true,true,true]}},{"window_message":"callback"}]
```

Dispatch inputs supply fallback readiness, background acceptance and callback post acceptance. Each dispatch consumes the oldest surviving message of types 1, 2, 3, 8 and 10. Run these turns before a queued safe cleanup or the model returns missing_delivery. Accepted callbacks run independently in posting order.

**Unknown** device scheduling relative to other handler work and actual GPU output. This trace records calls offline.

### Corner radius

**Confirmed** in Android 2.26.43.72 [retained methods](apk/2.26.43.72-call-corner-radius/). T13.BrE forwards to setCornerRadius, which removes message 3 before boxing the float and posting its replacement. A00 returns -100 on rejected submission, but the setter ignores the result. The old value is already gone. RQQ.handleMessage (018a–01b8) unboxes the value and requires T13.A07 (surface and initialization) before calling Tbe.setCornerRadius. A failed check consumes the message and logs -6.

**Inferred** offline representation uses raw binary32 bits so signed zero survives. After setup, enqueue `{"window_message":{"radius_bits":[1082130432,true]}}` for 4.0. Dispatch the pending background then the radius. A replacement moves behind any surviving resize or background. Passing false models rejected submission.

**Unknown** native clipping behavior and device timing.

### Scale type

**Confirmed** in Android 2.26.43.72 [retained methods](apk/2.26.43.72-call-scale-type/). T13.setScaleTypeForVR writes A06 before calling setScaleType. A0G or A06 returns 0 immediately. Otherwise a false A0E returns -6. Both exits precede removeMessages(2), so an earlier post survives. After removal the setter returns A00's send result (0 or -100). RQQ.handleMessage (027c–02c8) checks A07 at dispatch and passes the integer to Tbe.setScaleType only with an initialized renderer and surface. It does not recheck VR.

**Confirmed** TBm.call (00aa–00ce) uses A0G or A06 for initialization. TBm.call and T13.onSurfaceSizeChanged discard A00's result after replacing messages 8 and 1 respectively.

**Inferred** trace input `{"window_message":{"scale":[2,null,true,true]}}` requests scale 2 without changing VR. A boolean instead of null writes VR even on early return. Setup seeds VR only when unknown. The final inputs supply fallback initialization and handler acceptance. Use `"background_posted":false` in setup or `{"listener":{"size_post":[1,320,240,false]}}` to reject a replacement.

**Unknown** native scaling algorithms and visible device output.

### Surface queries

**Confirmed** in Android 2.26.43.72 [retained methods](apk/2.26.43.72-call-surface-queries/). T13.hasValidSurface runs TC2.call case 26 through A03 with a false fallback. A07 requires MX4, a surface and A0E. T13.readyToNotify can also succeed through delegate A04 after a false result, including refused posting. Both methods first return false for A0J and A0O together. T13.usesRenderEngine returns false unconditionally.

T13.resetBlackScreen uses A02, which returns -8 for guarded release and uses -100 for rejected posting. TC2.call case 29 requires A07 or returns -6. RNG.A1E clears with opaque A0Q and T13.A01 returns 0 on swap success or -3 on failure.

**Inferred** offline calls sample state at the explicit trace step. Supply prior handler turns in execution order. Setup and cleanup override fallback initialization. For example, after setup use the following EGL operations.

```json
[{"surface_query":{"ready":[false,{"inline":true,"posted":false,"port_released":false}]}},{"surface_query":{"reset_black":[false,false,{"inline":true,"posted":false,"port_released":false}]}}]
```

**Unknown** scheduling races during exchange and actual display output.

### Video enhancement

**Confirmed** in Android 2.26.43.72 [retained methods](apk/2.26.43.72-call-video-enhancement/). T13.setBrightnessEnhancementThresholds moves the final integer ahead of the boolean for TBw construction. TBw.call restores the public FFIZI order at Tbe. TBx and TBz forward setVideoEnhancement and setEdgeSharpeningConfig arguments in order. TC3.call maps discriminators 6 through 9 to overexposure threshold, Lanczos, composite interval and pixel step. Each callable checks A0E alone and returns -6 before initialization. Through A02 and A03, guarded release yields -8 and refused posting yields -100. Only useLanczosFilter returns the status to its caller.

T13 directly forwards getAverageBrightness, getCompositeBrightnessAvg, getEnhancedBrightnessAvg, getOverexposureAvg, getBrightnessToggleCount, getEnhancedFrameCount and getTotalFrameCount to Tbe. getBrightnessStats instead returns null without consulting Tbe.

**Inferred** offline operations take raw binary32 bits for floats. Supply renderer measurements explicitly. Setup or cleanup overrides fallback initialization. An example EGL sequence follows.

```json
[{"enhance":[{"thresholds":[0,1065353216,3,true,8]},true,{"inline":true,"posted":false,"port_released":false}]},{"measure":{"average":1056964608}},{"measure":"stats"}]
```

**Unknown** native pixel transformations, device measurements and filter quality.

### Passthrough video

**Confirmed** in Android 2.26.43.72 [retained methods](apk/2.26.43.72-call-passthrough/). T13.setPassthroughVideoPortCallback replaces message 10, including a null payload. RQQ.handleMessage posts TAx case 19 to the main handler. TAx.run (08f8–099a) ignores released ports and identical references. A new manager becomes A04 before hasValidSurface. When valid, TC2.call case 25 invokes A06 to remove the EGL surface. A surviving weak window then receives the latest dimensions through the delegate. The branch at 0928 reaches A04 even for an invalid surface, so render-start notification can still occur.

Clearing a manager with a surviving window calls CKg and then onSurfaceSizeChanged. T13 caches dimensions before posting size changes and zeros them on matching destruction.

**Inferred** stable ordinals represent manager identity. Separate render and main queues preserve accepted posts. A size callback uses callback, a manager callback uses handoff. A mismatched turn or missing restore setup for a surviving window returns missing_delivery without consuming the callback. The following operations attach after draining pending setup work.

```json
[{"window_message":{"manager":[7,true]}},{"window_message":{"dispatch":[false,false,true]}},{"window_message":{"handoff":{"checked":true,"removed":true,"detach":true}}}]
```

For removal use null instead of 7 and provide restore with the current window id and resized for the size post. Omitted observations default to false.

**Unknown** actual thread interleaving, native surface behavior and delegate output.

### Surface destruction

**Confirmed** in Android 2.26.43.72 [retained methods](apk/2.26.43.72-call-surface-destruction/). T13.onSurfaceDestroyed ignores released ports and stale references. A matching window loses its cached dimensions before any handler operation. A delegate receives destruction directly. Otherwise hasValidSurface runs TC2 case 26, and only a true result leads to A02 with case 28. Like TAx.run case 19 using TC2 case 25, that callable reaches T13.A06. MX4.A03 detaches before A06 destroys the surface. Detach failure throws before destruction. A refused post instead returns a fallback that lets T13 clear the reference, report unavailable and pause a remote port.

**Inferred** use the following EGL operation after setup for an integrated transition. The listener-only destroy event still accepts a supplied validity observation. Here the constructor supplies remote state, setup overrides fallback readiness and inline calls ignore both post results. The trace stops this operation with current_failed at a detach exception. Successful removal leaves renderer initialization intact.

```json
{"surface_destroyed":[1,{"ready":false,"inline":false,"checked":true,"removed":true,"detach":true}]}
```

**Unknown** runtime thread interleaving and device driver behavior after exceptions.

### Preview dispatch

**Confirmed** in Android 2.26.43.72 [retained methods](apk/2.26.43.72-call-preview-dispatch/). T13.CKg clears A0P immediately after A02 returns, including A03 post refusal (-100). Failure skips weak window replacement and preview posting. On success A0K with no delegate posts TB2 case 8 without cancelling earlier tasks. TB2.run at 0de6 calls T13.createSurfaceTexture on the render thread and ignores the result. TC2.call case 30 reuses A05 when present.

**Inferred** setup_posted defaults to inline. Set it to true or false for accepted or refused cross-thread dispatch. preview_posted defaults to true. For an eligible preview, dispatch the background then run `{"window_message":{"preview_texture":42}}`. The supplied GL name matters only on allocation. A mismatched turn returns missing_delivery with the queue unchanged. The listener-only available event records the post attempt without projecting EGL work.

**Unknown** driver-generated texture names and scheduling across threads.

### Main callback order

**Confirmed** in Android 2.26.43.72 [retained methods](apk/2.26.43.72-call-main-callbacks/). RQQ.<init> stores one handler in A00. RQQ.handleMessage reads that same field for TAx case 19 (00be), TA1 case 1 (020a) and TB2 case 9 (0236). They converge on Handler.post at 0246. Failed swaps skip the texture post. TB2.run (0dd6–0de4) calls T13.A04 on delivery. Its started check happens then, so even repeated successful frames can have separate queued callbacks.

**Inferred** accepted posts from one render handler run in posting order. Use texture_started for TB2, window_message callback for TA1 and window_message handoff for TAx. A mismatched turn returns missing_delivery and preserves the head. A retained frame delivered before posted safe cleanup can append a start behind an earlier size callback. Render shutdown leaves these main-handler posts intact.

**Unknown** device scheduling and interleaving with unrelated main-thread tasks.

### Render handler order

**Confirmed** in Android 2.26.43.72 [retained methods](apk/2.26.43.72-call-render-order/). T13.renderTexture removes message 6 and releaseSurfaceTexture removes 7 before posting replacements on A09. RQQ.handleMessage reads the holder at delivery. T13.release replaces 7 with the cached holder even when earlier work survives safe shutdown.

**Inferred** the Rust trace processes accepted render posts in queue order. Use deliver_texture for 6 and holder drain for 7. Window dispatch and preview creation cannot overtake either. A mismatched turn returns missing_delivery without changing the queue. A failed replacement removes its predecessor. Posting release first can zero the holder before a frame reads it. Posting the frame first leaves its name intact for that delivery. Inline safe cleanup leaves queued turns for explicit delivery. Safe posted cleanup requires earlier window work to be dispatched explicitly and drains a retained frame before the replacement release.

**Unknown** interleaving between separate producer threads on a device.

### Handler exchange

**Confirmed** in Android 2.26.43.72 [retained methods](apk/2.26.43.72-call-handler-exchange/). T13.A03 compares the current thread with the target looper thread. It calls directly on a match. Otherwise it posts TB6 case 47 and waits at 0066 only if accepted. TB6.run (0f4c–0f6a) calls the supplied callable before exchanging its result. A02 checks the release guard before A03. T13.createSurfaceTexture independently checks release before dispatch.

**Inferred** the offline trace represents a synchronous invocation as one completed step. An accepted cross-thread call behind earlier render work needs those turns first. The model returns missing_delivery without consuming a callback or changing the port. Supply the earlier turns and repeat the invocation. This diagnostic belongs to the trace. Android waits for the exchange.

The check covers setup, frame submission through renderNativeFrame, clearRendererStarted, enhancement settings, holder creation, surface queries, matching nondelegated destruction and manager changes requiring a render call. Stale destruction, unchanged managers, direct getters, refused posts and inline calls do not wait. Shutdown retains its explicit cancellation and drain rules.

**Unknown** thread races between a method's entry and the exchange, and runtime interruption behavior.

### T12 render state

**Confirmed** in Android 2.26.43.72 [retained methods](apk/2.26.43.72-call-render-state/). T12.<init> starts with SjQ.A07. SjQ.<clinit> supplies zeros and null configurations. SjQ.toString identifies the seven fields. T12.A01 holds A0D while replacing A01 and passing the new snapshot to TZk.ABh. TE2, TDB case 0 and TDA case 0 replace radius, preview black and Lanczos. TE6, TE7 and TEB build video, brightness and edge configurations while preserving unrelated fields.

T12.setScaleTypeForVR writes A03 before invoking setScaleType. When A03 is true the jump at 004e still updates every nonzero value. Only zero is suppressed. Scale and Lanczos return 0. Composite interval, overexposure threshold and pixel step check T11.A0I and forward directly to Tbe without replacing SjQ.

**Inferred** supply serialized operations by action index. For example, add the following engine map to a T12 factory. The first scale applies and the second is suppressed. Each apply effect records a separate snapshot. The boolean after a setting supplies T11 readiness for the three direct controls. Float inputs use binary32 bits.

```json
{"engine":{"0":[{"scale":[2,true]},{"scale":[0,null]},{"radius_bits":1082130432},{"enhance":[{"interval":4},true]}]}}
```

**Unknown** native pixel output and concurrent setter interleavings. This trace covers configuration only.

### T12 engine switching

**Confirmed** in Android 2.26.43.72 [retained methods](apk/2.26.43.72-call-engine-switch/). T12.connectSecondaryEngine switches only from the default T11 to a different engine. disconnectSecondaryEngine switches to T11 when its argument equals the active engine. A00 removes the old callback, transfers any window via CuL, ADm and Ca9, then applies SjQ even without a window. It clears A0A, publishes the engine and installs A0H. A01 sends subsequent state changes to that engine.

CKg carries forward Sfr dimensions on window replacement. Only matching size and destroy callbacks change Sfr. Matching destruction restores the null, zero-sized Sfr.A03 before choosing CuL for true 0lm.A0d or CuK otherwise.

**Inferred** engine ordinal 0 represents T11 and matching ordinals model equality. Supply route events in a T12 engine sequence. This example restores the primary with scale 2 and the current surface.

```json
[{"route":{"available":1}},{"route":{"size":[1,640,480]}},{"route":{"connect":4}},{"scale":[2,null]},{"route":{"disconnect":4}}]
```

**Unknown** native engine execution and concurrent callback timing.

### T12 port events

**Confirmed** in Android 2.26.43.72 [retained methods](apk/2.26.43.72-call-engine-callbacks/). TDU.invoke case 20 schedules TAx.run case 21. A0C suppresses late callbacks. T0x uses 2L9.A1Z to change A0A from false to true before iterating A08. addRenderListener independently checks started and valid even on duplicate insertion. T0y clears started, sets validity and chooses BqG on first connection or COJ on resume. Both branches reach CKf(true). T0z clears validity and calls COI only on remote ports before CKf(false). T0w forwards dimensions through CPj. notifyWhenReady clears connection alone. A00 clears started on engine transfer.

T12.release clears listeners, sets A0C, detaches the active callback and resets A0B. It stops an initialized executor. T11 cleanup submission is guarded by A0J and shutdown follows even after rejection. A previous connection triggers BtJ. Sfr resets while A09 remains unchanged.

**Inferred** supply delivered callbacks in executor order. For example, use the following T12 factory engine operations. The standalone project function assumes a local port. project_for_port accepts explicit locality. The trace assumes a fresh primary engine and reports listener broadcast cardinality.

```json
[{"port":{"add":1}},{"port":"ready"},{"port":"started"},{"port":"removed"},{"port":{"release":[true,false]}}]
```

**Unknown** executor races, cleanup completion and actual device output.

### T12 brightness

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-engine-brightness/).
T12.getAverageBrightness, getEnhancedBrightnessAvg, getCompositeBrightnessAvg,
getOverexposureAvg, getTotalFrameCount, getEnhancedFrameCount and
getBrightnessToggleCount dereference A05 even with a secondary engine selected.
They check T11.A0I and return positive zero or integer zero before initialization.
Otherwise each forwards its matching Tbe getter.

T12.getBrightnessStats passes null to T11.A01 as fallback. T11.A0A checks
the release flag written by T12.release and executor shutdown. Either skips
submission. TC2.call case 32 invokes TCz.invoke case 14, which checks A0I
on the worker and returns null if uninitialized. Registers v2 through v9
feed BrightnessStats.<init> in order. The first four are the averages above,
followed by composite brightness frame count, total frames, enhanced frames
and toggle count. Rejection, interruption, timeout, execution failure and
cancellation return null. The 5000 ms Future.get limit does not imply cancellation.

**Inferred** offline model for an apk-call-orientation T12 engine operation
`{"brightness":{"initialized":true,"reading":{"stats":{"ready":[[1,2,3,4],[5,6,7,8]]}}}}`.
Supply binary32 bit patterns then signed counters. Use `{"average_brightness":0}`
as reading for a single value. Rejection models failed submission. A wait limit
reports the configured budget, independent of actual elapsed time.

**Unknown** native measurement algorithms and worker timing. Inputs represent
observations, and the model does not process camera frames.

### T12 surface textures

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-engine-texture/).
T12.createSurfaceTexture and releaseSurfaceTexture both select A05. T11's
constructor passes a LinkedBlockingQueue and two pool sizes of one to AKf.
T11.A01 submits TC2.call case 32, waits up to 5000 ms and returns null on
the same failures as [brightness](#t12-brightness). TCz.invoke case 12
reads A06 first. A miss stores Seu.A00, including null after cleanup of a
zero GL name. A timeout does not call cancel.

T11.A07 checks A0A before execute. TAx.run case 20 checks again and runs
A04 before invoking TD3.invoke case 20. TD3 compares the captured object
to A06 before calling Seu.A01 and clearing A06. A stale release therefore
leaves the replacement intact even if GL reused a numeric name. Compare
T13's unconditional cache clear in RQQ case 7.

**Inferred** offline model for apk-call-orientation engine operations.
Use `{"texture":{"create":{"ready":7}}}`, then
`{"texture":{"release":[0,"accepted"]}}`, then
`{"texture":{"drain":false}}`. Handles count successful allocations from
zero. Supply a generated name on cache misses. The single worker runs
earlier texture jobs before a ready result. Timeout and interruption model
a worker that has yet to start. Drain supplies the observed shutdown flag.
Calls contain texture operations only. Each scenario starts with an empty
cache and assumes normal completion of A04.

**Unknown** actual driver names, timing, partial writes on exceptions and
interleaving with frame-driven allocation and final engine cleanup.

### T12 black screen reset

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-engine-reset/).
T12.resetBlackScreen selects A05 and returns zero after T11.A07, including
when A0A prevents posting or execute rejects the job. TAx.run case 20 checks
A0A again before A04. TCz.invoke case 11 calls T11.A09, requiring MX4, a
surface distinct from EGL_NO_SURFACE and A0I. T11.A08 then rejects A0K or
an invalid A07. T11.A0B rejects null, queries Surface.isValid and accepts
other non-null objects except released SurfaceTextures on SDK 26 or later
(00c.A02 checks 0x1a and SAG.A00 inverts isReleased).

T11's static initializer sets A0P to opaque black. RNG.A1E sets the clear
color and clears mask 0x4000. T11.A00 calls MX4.A01 after clearing. A missing
display, context or config throws before swap. Otherwise a failed swap
returns -3 internally, which A08 discards.

**Inferred** offline use in an apk-call-orientation T12 engine sequence
`{"texture":{"reset":["accepted",{"initialized":true,"egl":{"surface":false},"invalidated":false,"window":{"texture":[26,false]}}]}}`
then `{"texture":{"drain":false}}`. The submission reports reset_code 0.
The worker records clear_window true, swap and reset_swap_result -3.
Observations describe the worker after preparation. A released EGL object
ends that draw with a diagnostic. The projection assumes stable state
during the draw and does not simulate worker replacement after exceptions.

**Unknown** physical display output and actual scheduling.

### T12 native frames

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-engine-native/).
T12.renderNativeFrame writes the long and five integers to the reusable
T11.A0F object even before TAr.A00 checks A0A. RoO.A06 defaults to -8.
A00 resets it before execute and parks against a five-second nanoTime
deadline. Shutdown, rejection, interruption and timeout yield -8. TAr.run
rechecks A0A, prepares the worker via A04 and unparks the caller on exit.

TAr.run offsets 0110–0126 increment T11.A01 on failed A09 readiness.
Counts below eight yield zero, then -6. A0K or invalid A07 yields -6
immediately without incrementing. A successful Tbe.renderNativeFrame
invocation resets A01 before T11.A00 swaps, even if swap returns -3.
The first successful swap sets A09 and invokes A0L with T0x when present.
T12.clearRendererStarted queues TCz.invoke case 13 to reset that latch.

**Inferred** offline apk-call-orientation engine example
`{"texture":{"native":[1,[2,3,4,5,6],"ready",{"initialized":true,"egl":{"surface":true},"invalidated":false,"window":"other"}]}}`.
The long is opaque. No memory is accessed. Supply worker observations as
for [reset](#t12-black-screen-reset). A timeout or interruption here precedes
execution. Drain before the next accepted native submission to isolate late
results. Pending jobs read the most recently written RoO arguments. A ready
call models the schedule where earlier jobs finish and the caller sees its
own completion. EngineStarted assumes a callback is installed. Port clear
assumes accepted submission. Deliver port started separately on the UI
thread. A released EGL object models an exception before the A06 assignment.

**Unknown** actual worker races, callback delivery timing, native pixels
and graphics driver results.

### T12 texture frames

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-engine-render/).
T12.renderTexture writes the holder and two arguments to the reusable
T11.A0G (RoN) before TAr.A00. It discards the wait result. TAr.run
increments T11.A02 and sets A08 before checking A09 readiness and window
validity. Seu.A02 rejects name zero, otherwise updates the texture image,
adjusts its matrix with A05 and A04 and calls Tbe.renderOesTexture.
Only after that succeeds does TAr clear A08, before swapping. The first
successful swap sets the same A09 flag as native frames and invokes A0L
when present. A failed swap leaves the start flag unchanged.

**Inferred** offline apk-call-orientation engine operations
`{"texture":{"create":{"ready":7}}}` then
`{"texture":{"render":[0,[640,480],"ready",{"initialized":true,"egl":{"surface":true},"invalidated":false,"window":"other"},[1,0]]}}`.
Use previously allocated holder ordinals, including released ones. The final
pair supplies holder turns at execution. texture_progress reports the
attempt count and deferred update flag after the first worker attempt.
The model assumes a callback is installed and the same serialized timing
as [native frames](#t12-native-frames). Counts cover one stable surface
interval without a T11.A06 rebind.

**Unknown** driver exceptions, physical texture contents and actual worker
timing. The diagnostic models the transform operations on an external image.

### T11 surface binding

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-engine-bind/).
ADm writes A0N before posting TD3.invoke case 23. T11.A06 checks A0A,
target identity and validity before touching A07. For a different old
window A05 detaches and destroys it. A second validity check, EGL setup
or renderer initialization can fail. The first failure requests TD3 case
22 with the retry flag set, preventing another retry.

After MX4.A02 and A04, an outstanding A08 updates the cached texture if
present and clears the flag. A0I compareAndSet guards init(61, SjQ.A01).
Failure clears A0I, releases the renderer and runs A05. First success sets
A0R from the static initializer and replays non-null settings via A03.
Binding clears A0K, the A09 start latch and A02 texture count. Positive
changed EGL width and height cause setWindow. Optional A0M prewarming
fills an empty texture cache before T0y and any changed-size T0w callback.

**Inferred** apk-call-orientation engine example
`{"texture":{"bind":[1,"accepted",{"window":{"surface":true},"driver":"init_failed"},{"window":{"surface":true},"driver":"ready","size":[640,480],"scale":1,"prewarm":7}]}}`.
Drain twice with `{"texture":{"drain":false}}`. The retry observation means
submission was accepted. Null means no accepted retry. Lost represents a
failed second validity check. Bind failure leaves a created EGL surface.
Supply scale for a non-null settings snapshot and prewarm for enabled A0M.
This models a fresh worker with a prepared MX4 and installed callbacks.
Separate frame operations still supply their own execution-time observations.

**Unknown** actual device EGL outcomes, interleaving with destruction and
driver cleanup exceptions.

### T11 resize and removal

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-engine-unbind/).
Ca9 posts TDj. Its invoke method checks A07 equality, A09 readiness
and changed dimensions. It stores even nonpositive sizes. Before the
first successful frame it calls A08 with opaque black A0P when SjQ.A06
is true and transparent A0Q otherwise. A skipped clear or a failed swap
still leads to setWindow and the T0w size callback.

CuK and CuL check A0A before setting A0K and clearing A0N. CuK uses A07
and TAx.run case 20, which checks shutdown again. CuL uses A01 and
TC2.call case 32 with a 5000 ms wait. TD3.invoke cases 19 and 18 share
the A07 identity comparison. Only a match invokes A05, zeroes A03 and
A00, clears A07 and emits T0z when a callback is present. A mismatch
leaves the earlier invalidation in place.

**Inferred** after a [successful bind](#t11-surface-binding) of surface 1,
use apk-call-orientation engine operations
`{"texture":{"resize":[1,[320,240],"accepted",{"window":{"surface":true},"black":false,"swap":true}]}}`
and `{"texture":{"unbind":[1,"ready"]}}`. The synchronous removal drains
the pending resize after invalidation, so the resize skips clearing but
updates dimensions before teardown. Supply black from worker settings.
The model assumes installed callbacks and normal EGL teardown. A timeout
or interruption precedes worker execution. Drain delivers queued work.

**Unknown** actual driver errors, cancellation races and callback timing.

### T11 renderer settings

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-engine-settings/).
T11.ABh submits TD3.invoke case 21. It replaces A05 before testing A0I.
T11.A06 uses the stored scale for init and calls A03 after the first
successful initialization with a null previous snapshot. A03 substitutes
SjQ.A07 (zero scalars and null groups). It compares scale, radius, Lanczos,
video, thresholds and edges in order. Null replacement groups emit no call.
Radius uses cmpg-float, so signed zeros compare equal and NaNs differ.
SWg.equals and SWf.equals use Float.compare, distinguishing signed zeros
and equating all NaNs. SXY.equals compares the integer and boolean fields.
The constructor stores and A03 reads restore the original argument order.
Black affects the later resize clear and has no setter in A03.

**Inferred** offline apk-call-orientation engine sequence
`{"scale":[2,null]}`, `{"texture":{"drain":false}}`, then
`{"texture":{"bind":[1,"accepted",{"window":{"surface":true},"driver":"ready"},null]}}`
and another drain. The first drain caches the snapshot. The second initializes
with scale 2 and replays set_scale_type after the background. Primary Apply
effects assume accepted submission while open. Returning from a secondary
engine queues the transferred snapshot. Explicit bind scale and resize black
observations remain fallbacks when no full settings snapshot has run.

**Unknown** actual worker timing, rejection races and driver rendering.

### T11 worker cleanup

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-engine-cleanup/).
T12.release sets A0J once, invalidates A0K and submits TB2 case 10 before
executor shutdown. Rejection does not undo A0J. Unlike TAx.run case 20 and
TAr.run, TB2.run at 0d76 does not recheck A0A. It disposes A06 via Seu.A01,
clears the reference and releases Tbe only if A0I changes from true to false.
T11.A05 detaches and destroys an existing surface. If A04 holds an MX4,
MX4.A05 checks for a remaining surface, detaches again, destroys the context,
releases the thread and terminates the display. TB2 then clears A04.

**Inferred** offline apk-call-orientation engine operations
`{"port":{"release":[false,true]}}` and `{"texture":{"drain":true}}`.
Drain older jobs first. Texture outcomes report queued, complete or rejected.
A rejected submission leaves the resources in the model. Successful cleanup
forces subsequent brightness reads and direct enhancement guards to use
uninitialized state. Resource presence follows prior worker history, assuming
successful T11.A04 context creation and normal teardown. The first release
argument controls callback shutdown independently of renderer initialization.

**Unknown** actual driver failures, native resource lifetimes, concurrent
worker execution at the instant of release and physical display output.

### T11 lazy EGL context

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-engine-context/).
TAx.run case 20 and TAr.run invoke T11.A04 after the shutdown check.
A04 constructs MX4(null, MX4.A04) only while its context field is null.
The constructor checks display, initialization, configuration selection
and context creation in order. If construction throws, A04 records
`video-port-create-egl-context-failed` and returns without storing MX4.
The next eligible task therefore reaches construction again. T11.A06
skips window creation, binding and dimension queries on null MX4 but
still reaches renderer initialization. T11.A09 rejects missing MX4.

**Inferred** offline apk-call-orientation engine input
`{"texture":{"context":{"display":true,"initialized":true,"chosen":false,"context":true}}}`
queues observations for the next constructor. Supply multiple entries to
model successive failures. On drain or synchronous execution, contexts
lists explicit attempts in order, each with calls, outcome and diagnostic.
Unspecified attempts retain the previous success assumption. A supplied
frame surface cannot override a missing context or failed surface acquisition.

**Unknown** device-specific configuration support, error codes, and
resource state after a partially completed native constructor.

### T12 callback delivery

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-engine-delivery/).
T12's constructor installs A0H on the primary T11. A00 clears the old
subscription before installing it on the next engine. T11.A06, TDj.invoke,
TAr.run and TD3.invoke check A0L when emitting T0y, T0w, T0x and T0z.
TDU.invoke case 20 initializes A0E and submits TAx case 21. The serial
executor 098.execute offers the runnable and A00 polls the head into A01
when idle. A03 clears waiting entries. TAx checks T12.A0C at delivery,
so a scheduled head that runs after release cannot notify the port.

**Inferred** in an apk-call-orientation T12 trace, follow
`{"texture":{"bind":[1,"accepted",{"window":{"surface":true},"driver":"ready","size":[5,6]},null]}}`
with `{"texture":{"drain":false}}`, `"deliver"`, `"deliver"`.
The first delivery sets validity and connects. The second reports size.
Deliver consumes one scheduled callback and skips an empty queue. A switch
does not retract earlier submissions. While a secondary engine is active,
primary draws still execute but no longer emit port notifications. The
existing port events represent separately supplied deliveries. They do
not consume queued events. The model assumes accepted executor submissions
and no concurrent callback between explicit delivery steps.

**Unknown** actual scheduling latency, rejected executor work and races
with already-running callbacks.

### T12 integrated surface routing

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-engine-routing/).
T12.CKg forwards ADm to the active engine. onSurfaceSizeChanged forwards
Ca9 only for the current window. onSurfaceDestroyed clears the snapshot
before choosing CuL or CuK. During transfer A00 removes the old Cfb callback
before CuL. With a window present it calls ADm and Ca9 on the replacement
before ABh and callback installation. Thus old primary work completed by
CuL cannot submit a new notification through the disconnected callback.

**Inferred** integrated apk-call-orientation sequence
`{"surface":{"available":[1,{"window":{"surface":true},"driver":"ready"},null]}}`,
`{"texture":{"drain":false}}`, `{"surface":{"connect":7}}`, `"deliver"`.
The earlier ready event survives. Synchronous detach destroys the primary
surface without adding an unbound event. Surface effects contain ordered
engine calls and primary worker outcomes. Returning to primary queues bind,
resize and settings in order. Inputs assume accepted submissions, successful
synchronous waits and no concurrent worker execution during a transfer
except jobs drained by CuL. The route operation retains its call-only view
of surface changes. Use surface throughout an integrated lifecycle to avoid
submitting texture operations twice.

**Unknown** secondary worker implementation, actual scheduling and
driver outcomes. Secondary calls remain visible in the engine list.

### T10 camera engine

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-engine-camera/).
VoipLiteCamera.renderEngine_delegate$lambda$0 constructs T10 with SIC.
setVideoPortOnCameraThread connects the engine via VideoPort when the
render-engine branch is selected. T12.A00 attaches and resizes before Cfb
installs the new callback. T10.ADm always resets A03 and emits T0y only
when A00 changes to true and A02 is present. Ca9 calls SIC.A00.Cia for
SurfaceTexture or Cib for Surface, then emits T0w if subscribed. CuL calls
CuK, which always invokes CXA, clears A00 and emits T0z on a subscribed
attached-to-detached transition. ABh is empty. Both frameCallbackInternal
and imageAvailableListener set A03 before consulting A02 to emit T0x.

**Inferred** integrated surface operations treat secondary ordinals as
VoipLiteCamera T10 instances. The bind attempt supplies the window kind.
For example, use `{"surface":{"connect":7}}`, then
`{"surface":{"available":[2,{"window":{"surface":true},"driver":"ready"},null]}}`,
`{"camera_frame":7}`, `"deliver"`, `"deliver"`.
The frame input means execution reached the first-frame check. The
camera trace records delegate requests, with no camera access. As with
the primary worker, queued callbacks require explicit delivery. The
standalone route projection continues to record interface calls only.

**Unknown** native camera output, actual frame arrivals and delegate errors.

### Rjh camera preview

**Confirmed** in [2.26.43.72](apk/2.26.43.72-call-camera-preview/).
T10.Ca9 delegates to Cia or Cib. Rjh.Cia compares the texture directly
and calls A02 (CA7) before disposing a replaced wrapper. Cib instead
compares the result of MSu.A00 and disposes a mismatch without A02.
Both attach a new wrapper via A01 (CA6) and publish dimensions via
A03 (CA8), even on reuse. CXA resolves before detaching and disposing.
MSu.A00 lazily constructs a Surface for a texture. MSu.A01 releases
that owned Surface while leaving borrowed inputs alone. Rjh.AA1 and
CYI use SfL.A02/A03 for ordered membership. Only a newly added listener
gets attachment replay, with size replay requiring two positive dimensions.

**Inferred** offline input for a viewless delegate. Insert
`{"preview":[7,{"add":12}]}` before connecting engine 7 in the T10
example. Listener 12 receives subsequent events in camera.previews.
Use `{"preview":[7,"resolve"]}` for an explicit wrapper lookup.
Window ordinals represent stable references within a kind. Generated
Surfaces are assumed distinct from supplied ones.

**Unknown** runtime delegate selection (RXN.Cia/Cib/CXA throw),
native allocation failures and unreported access from listener code.

### Preview view lifecycle

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-preview-view/).
Rjh.Cic skips identical views. A00 unbinds the previous view before CA7
and disposal, leaving cached dimensions intact. Cic publishes CAD even
for null, then binds the new callback. AA1 replays a non-null view before
the current wrapper. Rjh constructs Sr2 and Sr5 with discriminator zero.
Sr2.surfaceCreated returns immediately. A valid holder and positive frame
cause an initial surfaceChanged, which calls Cib. A present texture with
positive dimensions triggers Sr5.onSurfaceTextureAvailable. That callback
disposes a prior wrapper without CA7 even for the same texture. Sr5 size
changes require matching texture identity. Both destruction callbacks
check identity before detaching and resetting dimensions, keeping the view.

**Inferred** example for the offline preview operation
`{"preview":[7,{"view":[{"texture":3},9,[320,240]]}]}`.
The second argument represents a ready window, or null for a missing
texture or invalid holder. Subsequent events represent callbacks already
dispatched by Android. Supply frame width and height after subtraction.
**Unknown** actual callback timing, native validity and reentrant listeners.

### Preview bitmap delivery

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-preview-bitmap/).
Rjh.B0d reads TextureView dimensions at request time and calls getBitmap.
A null result goes to SuL.BnR. Otherwise it passes the bitmap to SuL.A00.
Without a TextureView, B0d resolves MSu.A00 first. Missing output goes
to BnR. SDK_INT below 24 reaches the unsupported throw. 3q1.A0H creates
an ARGB_8888 bitmap using cached dimensions. Sqv retains it across
PixelCopy.request. Sqv.onPixelCopyFinished erases it to 0xff444444
for every nonzero status, then calls SuL.A00 on either branch.

**Inferred** offline inputs for an engine with a ready Surface
`{"preview":[7,{"bitmap":{"sdk":24,"view_size":[0,0],"acquired":true}}]}`
and `{"preview":[7,{"copied":[0,3]}]}`. Acquired represents a non-null
TextureView result or a successful submission. Invalid allocation sizes
are modeled as failure. Unsupported records the throw boundary. Each
submitted copy gets a zero-based ordinal per engine. Unknown or duplicate
completions are ignored. Delivery denotes entry to A00 only.

**Unknown** platform scheduling, actual pixels, exception handler coverage
and downstream processing after the callback.

### Preview photo controller

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-photo-controller/).
SuL.A00 posts TAV case 1 on Lite-Controller-Thread and optionally logs
completion without checking acceptance. BnP only logs cancellation here.
BnR clears RXK.A08 via RXK.A00 before Spd.A03 routes the error directly
on main or posts it otherwise, then optionally logs medium severity.

TAV.run at 0e26 rejects main-thread execution (Kls.A13). It rotates by
RXK.A00 and mirrors only for RXI.A00 equal to one and SPI.A03 true.
S8k.A00 returns its input on zero rotation without mirroring. Otherwise
it uses postRotate or preScale(-1,1) and recycles on a different result.
A null rotation leads to Spd.A03. A null mirror branches to 0f2e,
reusing the first result even though S8k may already have recycled it.
A distinct non-null mirror triggers another recycle at 0f06. Success
records the Spd.A01 handoff after clearing, with original input dimensions.

**Inferred** insert
`{"preview":[7,{"photo":{"configure":{"accepted":true,"logging":true,"main":false,"mirror":true}}}]}`
before bitmap delivery. Settings apply at callback time. Accepted tasks
retain the mirror preference in FIFO order. Supply observed native results
with `{"preview":[7,{"photo":{"run":{"main":false,"degrees":90,"mode":1,"rotated":"new","mirrored":"same"}}}]}`.
The trace records recycle calls, including repeated calls.
**Unknown** actual allocation outcomes, pixel content, preference mutations
before execution and final UI delivery.

### Preview photo delivery

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-photo-delivery/).
Spd.A00 uses the main looper. Spd.A01 and A03 send messages 5 and 9
through NhB.A14 from background threads. Spd.handleMessage re-enters
those methods. On main, SuK.BnR forwards errors after reporting them.
For SuK success, flag 0x31e1 schedules TB9.run case 27 when enabled.
Both routes call LiteCameraView.A04, which requests JPEG quality 100
and reads the byte array without branching on the compression boolean.
SkA.A00 runs TAx case 24 inline on main or posts it. That case calls
Tc3.C87 with null metadata and the byte array. The out-of-memory and
generic handlers call BnR directly.

**Inferred** select SuK with
`{"preview":[7,{"photo":{"delivery":"select"}}]}` before controller
handoff. After the controller runs, use delivery
`{"main":[true,"failed"]}`, `{"worker":{"bytes":[true,512]}}`,
then `{"main":[false,"failed"]}` to model background compression.
Only the action executing A04 consumes the compression observation.
The model assumes accepted posts and FIFO workers per engine. The copy
ordinal is a trace label. Null denotes the TextureView path.
**Unknown** actual JPEG bytes, handler rejection, executor ordering
and behavior beyond Tc3.C87 or BnR.

### Preview photo pixels

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-photo-pixels/).
Sqv.onPixelCopyFinished erases a nonzero result to opaque 0xff444444.
TAV.run case 1 passes degrees to S8k.A00 before the separate mirror call
when RXI mode is 1 and SPI.A03 is true. S8k uses postRotate and
preScale(-1,1). LiteCameraView.A04 requests JPEG with quality 100.

**Inferred** opaque RGB24 processing for quarter turns on the successful
allocation path. Feature `photo-render` exposes `photo_pixels::Photo`.
Use a packed top-to-bottom RGB frame without padding. For example,

```sh
cargo run --locked -p xtask --features photo-render -- apk-photo-jpeg frame.rgb 640 480 --degrees 90 --mode 1 --mirror > preview.jpg
```

Supply `--copy-status 1` for the gray fallback. The local 16,777,216
pixel limit bounds allocation. The command uses the Rust image encoder.
**Unknown** Android codec byte equivalence, color profiles, transparency,
non-quarter-turn interpolation and actual device capture.

### Preview center crop

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-photo-crop/).
Skt stores width then height. SZO.A00 normalizes ratios as longer over
shorter side. RND.A00 takes the absolute difference. SZO.A01 skips
differences at or below 0.02f widened to double, swaps target axes if
the signed product of dimension differences is negative, and truncates
single-precision products. S8k.A00 halves each leftover dimension using
integer division before Bitmap.createBitmap. The retained 0xc9 and 0xcc
instructions are float division and double subtraction per the
[Dalvik instruction table](https://source.android.com/docs/core/runtime/dalvik-bytecode).

**Inferred** use `--crop 16 9` with apk-photo-jpeg to supply a non-null
S8k target. This selects a ratio without scaling. Zero dimensions and
empty output are rejected locally. TAV case 1 passes null, so its normal
path retains the whole image. **Unknown** which live capture modes pass
a target and Android pixel equivalence.

### Captured JPEG processing

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-photo-capture/).
TAh.run uses A03 as the S8k crop target independently of A07.
A07 also supplies it to the bounds pass. The loop halves both dimensions
while the aligned target still fits. The sample divisor is original width
divided by retained width. SZT.A00 reads EXIF tag 0x112 and maps 3/4 to
180, 5/8 to 270 and 6/7 to 90 degrees. A05 swaps 90 and 270 before
S8k applies a horizontal pre-scale. The equivalent Rust ordering rotates
by the original angle then flips the output.

**Inferred** offline example with a positive target and sampled decode

```sh
cargo run --locked -p xtask --features photo-render -- apk-capture-jpeg input.jpg --target 640 480 --sample --mirror > capture.jpg
```

The local path limits encoded input to 32 MiB and source pixels to
16,777,216. It approximates sampled decoding with a full decode and
triangle resize to rounded-up dimensions. It uses the existing JPEG
output path. **Unknown** Android decoder rounding, malformed EXIF behavior,
runtime flag selection and byte equivalence.

### Native capture callbacks

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-native-photo/).
Swu.BnZ calls CiU(false) when RXK.A03 exists and Swu.A03 is set.
Only Tc3 receives the Spd.A04 start callback. Swu.C86 clears RXK and
passes the original JPEG with ShN metadata through Spd.A02 for Tc3.
Off main, start and JPEG use messages 7 and 6. Other callbacks run TAh
case zero immediately off main or post it to Lite-Controller-Thread
from main. TAh clears on either decode outcome before routing through
Spd.A01 or A03. Swu.BvT clears and forwards the error. All three
completion paths require Swu.A05 as well as the initial gates for
CiU(true). Rjj ignores this call. Rjk, Rjl and Rjm update MSu.A0D
when their wrapper exists. CLs logs separately.

**Inferred** after photo configure, send photo inputs
`{"native":{"start":{"direct":true,"toggle":true,"restore":true}}}`
and `{"native":{"taken":[512,true]}}`. Toggle combines the delegate
and A03 gates. Taken reports byte length and observed bitmap success.
Direct ignores bitmap success. Use native run for accepted TAh work and
delivery main for queued callbacks. The model pairs one start with one
terminal event. Successful processed captures use the SuK delivery route.
**Unknown** runtime delegate selection, actual metadata values, callback
timing and whether the preview is visible after the flag write.

### Native photo metadata

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-photo-info/).
ShN.A00 reads Sf5.A00 keys A0R, A0S, A0Q and A0P. The first two
are rectangles. The facing conversion accepts only 0 and 1.
Sf5.A01 and RND.A0f supply nullable boxed values. The 9rB constructor
assigns A00 through A09 from A0V, A0T, A0U, A0W, A0i, A0a, A0P, A0Q,
A0R and A0S respectively. ShN also reads A0c and A0Y without using
their results in that constructor.

Swu.C86 clears RXK before conversion for direct delivery. Spd.A02 and
handleMessage case 6 carry the metadata with the JPEG. TAh.run converts
only after successful processing, before clearing RXK. Spd.A01's SuK
branch does not pass metadata to LiteCameraView.A04.

**Inferred** replace native taken with
`{"with_info":[512,true,{"a0r":[0,0,640,480],"a0s":[0,0,320,240],"a0q":90,"a0p":1}]}`.
The model preserves float bits and reports invalid facing at the throw
boundary. Missing required fields fail input validation. Legacy taken
leaves conversion unobserved. **Unknown** units of unresolved keys,
runtime values and exception recovery outside these methods.

### Camera1 EXIF fields

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-call-photo-exif/).
Sp9.onPictureTaken constructs an Sf5 at 00da and schedules TB6 before
the optional EXIF branch. That branch writes Sp9.A06, a separate Sf4.
Pl6 supplies missing sentinels of -1. Sp9 converts ExposureTime seconds
to truncated nanoseconds (A0a), PhotographicSensitivity to A0i,
ApertureValue to A0V, FocalLength to A0c and WhiteBalance to A0W.
Aperture and focal length narrow to float. ShN.A00 reads A0c without
passing it to 9rB. These meanings are specific to this Camera1 producer.

**Inferred** inspect a local JPEG using
`cargo run --locked -p xtask --features photo-render -- apk-photo-exif input.jpg`.
The reader accepts scalar SHORT and unsigned RATIONAL values in the root
or Exif directory. Absent tags and unusable rationals yield null.
It rejects malformed directory bounds and limits input to 32 MiB.
**Unknown** runtime gate selection, nonstandard formats and which later
callbacks see the updated builder.
