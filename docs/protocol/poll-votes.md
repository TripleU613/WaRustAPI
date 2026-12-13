# Poll vote keys and structural validation

2026-10-11 follow-up: [synchronized own-poll secret lookup](synchronized-poll-secret.md)
connects already authenticated creations to incoming peer and explicit outgoing
votes. Current Clc.A04/1hN.A02 parent-relative storage is traced independently;
full native parent hydration, special poll policy and own-device updates remain
unported. Historical local reservations retain priority and are not repaired.

## Receiver and parent-key trace (2026-10-09)

**Confirmed, static APK 2.26.37.71**, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
[Recipe](apk/recipes/2.26.37.71-poll-vote-key.json) and
[checksummed source topics](apk/2.26.37.71-poll-vote-key/targets.json) retain
full selected register operands and exception tables. These are build-specific
names, not the names from 2.26.37.70 or the pinned registration profile.

The exact DEX field-reference scan for `BWH.pollCreationMessageKey_:BZa`
found six references, all in `Ban.A01(LL)` and `Ban.AD7(VLL)`:
[field inventory](poll-vote-key-field-evidence.txt). This is a direct field
inventory, not a complete virtual/interface call graph. Only `A01` was traced
here; the `AD7` writer remains untraced in this chunk.

`BWH.dynamicMethod` declares pollCreationMessageKey=1, vote=2, metadata=3 and
senderTimestampMs=4. `BSp.dynamicMethod` declares encPayload=1 and encIv=2.
`BZa.dynamicMethod` supplies remoteJid=1, fromMe=2, id=3 and participant=4.
Top-level field 50 is the existing poll update envelope; vote creation and
cryptography evidence remain in [messaging transport](messaging-transport.md).

`Ban.A01` checks vote and encrypted-value presence at `0020..0066`, then
calls `C7G.A00` at `0066..007e`. The latter requires present/nonempty id and
remoteJid and a successful native ChatJid parse. Missing `fromMe` presence is
not rejected. The Rust shared key check retains local MessageId bounds and a
supported JID subset; complete native factory/subtype parity is **unknown**.
A recognized structural key is not proof of sender authority or poll ownership.

The receiver constructs a vote model from the envelope key/time and calls
`Clc.A02(sender, envelopeKey, pollCreationMessageKey)` at `00b8..00d0`.
`Clc.A02` delegates to `BoQ.A00` (`0010..0024`), passing the sender only for a
non-own envelope with a non-null sender. Thus the shared mapper is confirmed
on the poll path, independently of the earlier reaction trace. Its ordinary
branch uses the envelope chat and preserves parent fromMe; hosted, special
chat and own-envelope branches remain outside our direct-message port.
See [reaction mapper evidence](reactions.md). This call does not itself prove
that any contact-directory alias authorizes changing a saved target chat.

## Rust decoder and inspection

**Confirmed, implementation and independent wire fixture.** `decode_vote`
now applies the shared supported key check and requires timestamp, vote,
ciphertext and IV presence, with an exactly twelve-byte IV. This matches the
common supported receiver prerequisites. Both feature-selected APK branches
require senderTimestampMs: `0104..0118` and `055e..056e`. The deferred branch
checks the IV length at `0592..05a8`; the existing crypto helper also requires
it. We do not invent a positive timestamp requirement: present zero/negative
values remain structurally decodable. Present empty ciphertext is also
structurally decodable and subsequently fails AEAD authentication. Metadata
presence is not required by this common check.

`lab-inbox --inspect` calls the public `polls::vote_validation` independently
of successful decoding, so refused saved updates explain themselves without
printing target keys, option names, IVs, ciphertext or timestamp values. Labels:

- `valid`, `missing_key`, `missing_id`, `invalid_id`;
- `missing_remote_jid`, `invalid_remote_jid`, `unsupported_remote_jid`;
- `missing_sender_timestamp`, `missing_vote`, `missing_enc_iv`, `invalid_enc_iv`,
  `missing_enc_payload`.

**Unknown/unsupported:** undecodable protobuf or absent field 50 returns no
label. `valid` means supported structure only, not a valid decrypted vote,
resolved poll, acceptance, delivery or complete APK behavior. The diagnostic
never changes saved ratchets, projection markers, keys, request IDs or waits.
The raw `vote_key_fields` helper remains a raw diagnostic API and does not
validate or authorize those values.

**Confirmed, static branch; not ported:** property `0x1a74` chooses immediate
versus deferred vote decryption in `Ban.A01`. The immediate branch resolves a
parent via `1hQ.A02`/`Ayn.A0T`, checks a poll model, handles end-time rejection,
edit metadata via `CfV`, and resolves option hashes via `Cjh.A00`. The effective
property, transitive parent lookup, expiry/edit policy, quiz handling and full
option validation are **unknown/incomplete**. Absence of metadata in one
supported branch must not be promoted to complete edit/quiz support.

## Remaining chat binding

**Confirmed, local code audit; not corrected by structural validation:**
`inbox_events::poll_context` loads our own `poll-secret:<id>` without using
its saved `chat`; it projects outgoing-poll updates under the envelope sender.
`outgoing::vote_payload_for` checks the caller-supplied target chat but likewise
does not compare the saved own-poll chat before using its secret. Normal send
reservation saves `chat` alongside secret/options/creator identities. Some
historical fixtures lack chat; their binding is **unknown**. Incoming historical PN polls already use original authenticated
capture proof through `direct_record_in` and retain their stored target key.

Next work must bind outgoing poll targets to saved evidence, retain actual
voter identity and AEAD identity candidates, and refuse foreign stored poll
references without replaying sends or guessing aliases. Existing projection
markers and uncertain sends must remain unchanged. No fresh live poll or vote
was sent for this structural correction.

## Verification

Exact APK/recipe re-export passed `apk-research-bundle --check`. A checksum-
verified cached self-comparison took 0.020667 seconds for seven source topics
and four metadata artifacts. This exercises fast cached comparison, not a
new-release equivalence claim; no APK is read by the diff command.

The shared Rust change passed 732 workspace/all-feature tests, strict workspace
Clippy across all targets/features, warning-free Rustdoc, 24 default CLI tests,
CLI reference regeneration, API/library-symbol validation and formatting.
The CLI subprocess regression inspects a saved malformed poll key and reports
the missing remoteJid even though decoding refuses; the private target is not
printed. Repository hygiene checks 1,075 local links and 5,208,567 bytes across
11 checksummed APK bundles. Offline historical projection upgraded zero events;
existing durable markers were preserved.

The recovered active profile's peer keys, action outcomes, receipts, pending
outbox and event summary were unchanged after offline projection/inspection.
Normalized capture diagnostics were also unchanged. It contains no decodable
saved poll updates, so this inspection does not establish retained/live poll
interoperability; the existing two saved reaction keys still validate. New poll
validation is covered by the independent wire fixture and CLI subprocess test.

## Saved chat attribution (2026-10-09)

**Confirmed, local implementation correction.** This supersedes the initial
chat-binding gap above. Normal `outgoing::prepare` already atomically saves
`poll-secret:<wire-id>.chat` with the creation secret and its reserved send.
The correction uses that existing private field; it introduces no new request
format or protocol attribute.

`poll_context` now resolves an own poll only when its saved chat matches the
actual primary envelope sender, either exact address components or one
existing `authenticated-lid:<primary-lid>` PN association in either direction.
PN and LID remain distinct namespaces. Wire Plain/zero-component AD encodings
may represent the same primary address. Raw `sender_pn`, a directory/contact
`lid:` alias, unrelated addresses, nonzero agent/device, groups and peer routes
do not supply a binding. Successful vote AEAD projects the original saved poll
chat with outgoing direction/no target author while retaining the voter actor.
The original chat is also an authenticated voter-identity candidate, allowing
PN-encrypted votes arriving through an already associated LID. Existing incoming
historical poll lookup and original target-author attribution remain intact.
Previously committed event markers are never rewritten to change attribution.

Missing/null legacy chat provenance remains **unknown**: receive stores an
opaque supported placeholder rather than guessing a parent or decrypting with
an unrelated own-poll secret. A foreign/unattributed/companion target similarly
remains opaque. A malformed/non-string/unsupported saved chat or malformed
saved authenticated association produces a fixed local error atomically.
No secret, address, option or raw JSON is included in those errors.

`outgoing::vote_payload_for` additionally compares the actual saved own-poll
chat against the requested peer before identity lookup and vote entropy.
Refusals distinguish `saved poll has no chat binding`,
`invalid saved poll chat binding`, `saved poll belongs to another chat`, and
`invalid authenticated LID mapping`. They do not erase state or rotate IDs.
This checks preparation, not the offline `vote` enqueue operation: an invalid
queued intent may receive a local preparation refusal. Incoming poll voting
still requires the authenticated poll under the requested chat's exact key.

`polls::own_chat_binding(store, poll_id, peer)` is a read-only inspection of
that saved binding for the supplied peer. `lab-inbox --inspect` uses it for
own-poll votes and prints `own poll stored-selector binding` with `matched`,
`unattributed`, `missing_chat_binding`, `unknown_poll`, `inspection_failed` or
`invalid_peer`. Its peer is the inspected record's selector, which can be a
retained historical PN selector; this label does not independently recover an
envelope or prove that event projection would succeed. Vote cryptographic
inspection remains separately labelled. No query, receipt or send is queued.

**Confirmed APK context, not full native parent-store parity:** the prior
seven-topic 2.26.37.71 bundle traces `Ban.A01 -> Clc.A02 -> BoQ.A00` on poll
keys. It confirms envelope-chat reconciliation and common key validation.
Our own secret's saved chat and authenticated association are local durable
provenance guards, not claimed native database schemas. Transitive native
parent lookup/storage, key subtype parity, effective property, expiry/edit/
quiz/companion/group policy and fresh live PN/LID poll interoperability remain
**unknown/incomplete**. No parent-key or sender metadata alone authorizes pin
adoption, directory repair or retrying uncertain sends.

Offline tests exercise actual AEAD votes for exact PN/LID, both authenticated
namespace directions and zero-component AD encoding; the original target chat,
voter, selected option and direction survive durable projection/reopen without
a duplicate event. Unattributed, alias-only, foreign, missing-chat, corrupt-map,
corrupt-chat and companion cases verify opaque/error boundaries and unchanged
checkpoint state. Preparation fixtures verify encrypted valid votes, all fixed
refusal classes and read-only inspection without creating an outbox entry.

The new saved-binding helpers are available with the comparison receive feature
set (`experimental-signal-crypto`, `experimental-noise`,
`experimental-transport`). The initial default CLI build exposed an accidental
reference to gated receive modules; matching helper gates corrected that build
boundary without enabling experimental transport for default users.

This chat-binding chunk passed 734 workspace/all-feature tests, strict workspace
Clippy, warning-free Rustdoc, 24 default CLI tests, CLI reference regeneration,
API/library-symbol checks and formatting. The expanded CLI subprocess fixture
reports missing legacy binding without printing the private option. Hygiene
validated 1,078 local links and all eleven APK checksum bundles. Offline active-
profile projection upgraded zero events; peer/action/receipt/outbox/event
summaries and normalized capture diagnostics were unchanged. It has no saved
poll updates, so this does not establish retained-poll interoperability.
New canonical records retain actual voter namespaces; historical record/event
selectors and already committed markers retain their earlier representation.

**Observed, live runtime only:** a 45-second receive-only window authenticated,
entered active state and stopped cleanly with exit 0, chat sends disabled and
reconnect attempts zero. Peer keys, 20 action outcomes (including two retained
uncertain `sent` actions), nine acknowledged receipts, empty outbox and event
summary were unchanged. Fifteen decrypted payloads remained fifteen; capture
shape lines increased 432 to 437, not five user messages. No fresh DM/poll/vote
established new attribution behavior. No uncertain send/action was replayed.

## Incoming timed text votes

**Confirmed, Android 2.26.43.72.** [FOy.A01](apk/2.26.43.72-poll-deadline/poll-deadline.txt)
0388..03de boxes field 9 only when present. Explicit zero is a deadline.
[Dji.A01](apk/2.26.43.72-poll-deadline/vote-deadline.txt) 0092 reads
[F2D.A05](apk/2.26.43.72-poll-deadline/message-time.txt) into v6.
The sender timestamp at 0118 goes into v0. At 019c..01bc a missing
deadline or v6 less than or equal to 18c.A05 skips the late-vote path.
The late branch records poll_update_past_end_time at 031e.

**Inferred local mapping.** Use stanza t in seconds converted to milliseconds.
Require a nonnegative time with checked conversion for a timed parent. Only saved direct
text parents with a single context secret, simple choices and no other
extensions qualify. This reuses existing authenticated vote processing.
Late or undated votes follow unsupported projection. See [synchronized votes](own-device-vote.md#timed-and-addable-text-parents) for the own-device extension. Outbound voting and image associations are unchanged.
**Unknown.** Native missing-time fallback, feature rollout and live results.

## Direct ballot totals

**Confirmed** in Android 2.26.43.72. [0ft.A04](apk/2.26.43.72-poll-ballots/vote-order.txt)
0056..0066 loads a previous vote by sender and parent. 00da..0100 rejects
strictly older sender timestamps. A separate adjustment branch at 00b2..00da
can advance an older timestamp for the 02X.A0C operation.
0592..05c2 writes DwT.A00 as sender_timestamp and invokes
[EeA.A01](apk/2.26.43.72-poll-ballots/vote-write.txt). At 0014..0084
it deletes previous selections by message_add_on_row_id before inserting
each selected option ID. An empty list therefore clears the ballot.
[EeA.A00](apk/2.26.43.72-poll-ballots/vote-read.txt) reads the saved IDs.

[0ft.A03](apk/2.26.43.72-poll-tally/tally.txt) 00b0..00fc adjusts counts by
set differences in one branch. At 0136..0186 the recount branch tests
membership for each ballot. Repeated IDs count once per ballot.
[16P.A0C](apk/2.26.43.72-poll-tally/persist.txt) 007c..0086 uses F1C.A00
for vote_total.

**Offline Rust implementation.** DirectPollTally::read looks up the account
generation, chat, parent direction and ID. Authenticated peer votes and
synchronized own votes occupy separate encrypted slots. Each slot keeps the
sender timestamp from field 4, including on withdrawal. The store accepts
equal times in publication order. Counts use distinct resolved labels within
each ballot. Unknown hashes preserve the prior complete ballot. The update
and journal event share the same transaction. No network action is taken.

**Inferred** the ordinary timestamp comparison applies to these received
events. The special adjustment branch is not applied. **Unknown** live
ordering, pending hash reconciliation, group counts and historical completeness.
These counts cover observed votes only. Sending a local vote by itself does
not populate a synchronized ballot.

## Added choices

**Confirmed** in Android 2.26.43.72. [0ft.A04](apk/2.26.43.72-poll-ballots/vote-order.txt)
0100..011a passes the current poll list and selection limit to
[Exp.A00](apk/2.26.43.72-poll-choice-lookup/vote-resolve.txt).
At 0032..0070 it skips rows with F1C.A01 equal to −1, collects F1C.A02
and checks membership. [16P.A02](apk/2.26.43.72-poll-incoming/insert-option.txt)
002c..005e stores option_sha256 and option_hash independently.

**Inferred** accepted incoming additions belong in the lookup because they
join the poll's stored rows. Rust checks original labels in order and uses
only surviving added rows with a loaded child and matching exact name digest.
The checkpoint key binds account generation, chat, creator and poll ID.

**Offline tested** a direct text vote after store reopen counts the exact
label with surrounding spaces. Its trimmed spelling and opaque hash stay
unresolved. See [pending ballots](#pending-ballots) for late arrivals. See [option changes](#option-replacement-and-displacement) for local eviction behavior. **Unknown** live behavior.

## Selection validation

**Confirmed** Android 2.26.43.72 [Exp.A00](apk/2.26.43.72-poll-choice-lookup/vote-resolve.txt)
0000..000e calls [Exp.A02](apk/2.26.43.72-poll-choice-lookup/vote-limit.txt)
before membership lookup. At 0004..0046 the list must fit both 12 and any
positive parent limit. At 0046..00a6 every Base64 string must decode to 32
bytes and enter the set once. An empty list passes.

**Offline tested** Rust compares decoded bytes directly. Direct peer and
synchronized vote projection check the authenticated list before resolving
labels. A repeated hash leaves the prior tally intact, an otherwise valid
same-time replacement still counts, and an empty selection withdraws it.
Legacy saved parents without a limit retain the global ceiling.
**Inferred** outgoing preparation applies the same constraints to the hashes
of selected labels. **Unknown** live handling of invalid ballots.

## Incoming group votes

**Confirmed** Android 2.26.37.71. The [receiver trace](#receiver-and-parent-key-trace-2026-10-09)
places Ban.A01 00b8..00d0 on the Clc.A02 path to
[BoQ.A00](apk/2.26.37.71-reaction-key/ordinary-target-mapper.txt).
Its ordinary branch at 00fe..0106 retains the envelope chat. BZa.dynamicMethod
field 4 identifies the participant. The vote decryption inputs in 0ZG.A01
include the creator and voter separately. The group key mapper is shared
with [reactions](reactions.md#incoming-group-original-author-2026-10-09).

**Inferred** apply that mapper to a group vote using the authenticated
participant as voter. Look up the parent by group, author and ID, check its
original route and decrypted state, and retain its original device in the
event key. The voting device remains in PollVote.by. Bare user addresses
feed vote authentication. A different participant's same-ID poll cannot
supply the secret. Rust applies the [selection checks](#selection-validation)
and [deadline](#incoming-timed-text-votes) from Android 2.26.43.72.

**Offline tested** two members with the same parent ID and separate secrets,
a vote on the sender's own poll, another member's added choice after reopen,
missing and conflicting authors, mismatched voter, excess choices, mixed
payload, expiry and duplicate publication. These fixtures start at the
authenticated journal boundary. They do not exercise live group transport.

**Unknown** live address aliases and edited parent policy. Group sends
and votes targeting our own group polls remain open.

## Group ballot totals

**Confirmed** Android 2.26.43.72 [0ft.A04](apk/2.26.43.72-poll-ballots/vote-order.txt)
0056..0066 looks up the previous vote by sender and parent, and 00da..0100
rejects strictly older timestamps in the ordinary branch.
[0ft.A03](apk/2.26.43.72-poll-tally/tally.txt) 00b0..00fc updates totals
by set difference. [EeA.A01](apk/2.26.43.72-poll-ballots/vote-write.txt)
0014..0084 removes old selections before inserting the replacement.

**Inferred** apply that branch to authenticated incoming group votes.
GroupPollTally::read accepts the parent key of a PollVote event. Rust keys
the aggregate by generation, group, creator contact and poll ID. A separate
encrypted record per voter contact lets one replacement read only its
prior ballot and the aggregate. Both records share the journal transaction.
An empty vote retains the timestamp. Equal times follow publication order.
Unresolved ballots leave the previous complete ballot unchanged.

**Offline tested** two authors sharing a poll ID, another voter on the
same label, replacement from a different device, stale and unresolved votes,
rollback, withdrawal, restart and stale redelivery after withdrawal.
**Unknown** live behavior and native alias resolution. Distinct PN and LID
identities stay separate. Counts cover newly projected votes only.

## Pending ballots

**Confirmed** Android 2.26.43.72 [Exp.A00](apk/2.26.43.72-poll-choice-lookup/vote-resolve.txt)
006a..0086 returns a missing hash. [0ft.A04](apk/2.26.43.72-poll-ballots/vote-order.txt)
0252..0356 updates an existing dependency or calls
[0ft.A00](apk/2.26.43.72-poll-pending/park.txt) to park the vote.
At 022c..02b0 the latter looks up the parent and voter and skips an older
sender timestamp. [Eqw.A00](apk/2.26.43.72-poll-pending/row.txt) writes the
dependency, checks 32-byte hashes at 010c and stores selected_option_hashes
and sender_timestamp_ms at 0186..01a0.

**Inferred local policy** retain one encrypted pending selection per voter
on received parents. Store all hashes together. An accepted option causes
a fresh lookup against all surviving choices in that transaction. Only a
complete match updates the tally. The original event retains its unresolved
hashes. A complete ballot at the same or later time cancels the pending
selection, including on withdrawal. Older complete ballots can still
update the visible tally until a newer pending ballot resolves.

**Offline tested** multiple dependencies, a stale pending vote, same-time
withdrawal, group creator isolation, restart and atomic rollback.
**Unknown** native wake-up scheduling, edit dependencies and live
delivery ordering. No backfill of previously published votes is performed.

## Pending vote cleanup

**Confirmed** Android 2.26.43.72 [CeD.onDailyCron](apk/2.26.43.72-poll-expiry/cleanup.txt)
0010..004a checks [C0g.A02](apk/2.26.43.72-poll-expiry/gate.txt)
(property 0x7d26, false passed through 2L6.A0s to 00f), reads 0x582
and subtracts [2L8.A03](apk/2.26.43.72-poll-expiry/days.txt) days from
[2LE.A02](apk/2.26.43.72-poll-expiry/clock.txt), which calls 08q.A00.
At 006a..0084 it deletes pending rows strictly older by creation time.
08Y.A0Q 125c..127e supplies the default in its integer map.

    125c..1260 const/16 v0, #0x582
    1260..1268 Integer.valueOf(v0) -> v1
    1268..126c const/16 v0, #0x1f
    126c..1278 Integer.valueOf(v0) -> v46 -> v0
    1278..127e ImmutableMap.Builder.put(v1, v0)

[0ft.A00](apk/2.26.43.72-poll-pending/park.txt) 0116..011e loads
08q.A00 into v40, the final long passed at 015a. [Enq](apk/2.26.43.72-poll-expiry/created.txt)
0056..005e stores it in A01. [Eqw.A00](apk/2.26.43.72-poll-pending/row.txt)
01b6..01cc writes that field as created_timestamp_ms independently of sender time.

**Inferred local mapping** use the confirmed clock offset or wall time.
PollCheckpoint::cleanup_pending_votes supports explicit and scheduled calls. It visits encrypted
checkpoint values in pages of 128 blinded parent keys in one transaction.
Older Inbox rows still load by their exact key and migrate on mutation.
Undated votes survive. Negative retention and cutoff overflow are rejected
locally. No vote history or completed tally is deleted.

**Offline tested** strict cutoff, disabled cleanup, paging, migration, rollback
and reopen. **Unknown** live configuration, scheduling and preferred NTP time.

## Daily cleanup schedule

**Confirmed** Android 2.26.43.72 [Djp.A08](apk/2.26.43.72-poll-schedule/run.txt)
0074..0094 schedules the next alarm and checks frequency. At 02e0..0314
individual job exceptions are handled separately. At 032e..0348 the
executor saves wall time as last_daily_cron. [Djp.A02](apk/2.26.43.72-poll-schedule/guard.txt)
0010..009a skips a last run inside the fixed 86,400,000 ms window starting
at local midnight. It also skips strictly positive elapsed times below
21,600,000 ms. [Djp.A01](apk/2.26.43.72-poll-schedule/alarm.txt)
0016..0076 and 00c2..00d8 choose next local midnight plus a random integer
below positive property 0x1599, converted from seconds by
[2L8.A02](apk/2.26.43.72-poll-schedule/delay.txt).

**Inferred Rust mapping** activated listeners check at activation and on
maintenance ticks, coalesced to at most once per minute. The host local
calendar supplies midnight. The first eligible check of a day draws the
delay, shared across reconnects. The write rechecks account ownership,
the enable flag and the stored schedule. Cleanup and its completion marker
commit together. Failures leave the job eligible for a later check.
The explicit library method bypasses scheduling and retains its enable gate.

**Offline tests** cover day and elapsed boundaries, disabled configuration,
wrong account, a stored future alarm, rollback and restart. **Unknown**
Android catch-up timing, device-specific clock behavior and live results.
A disconnected comparison actor can also run [catch-up](#disconnected-cleanup). Nonexistent local
midnight skips that date and an ambiguous midnight uses the earlier instant.

## Disconnected cleanup

**Confirmed** Android 2.26.43.72 [Djp.A00](apk/2.26.43.72-poll-schedule/catchup.txt)
0042..0060 cancels a catch-up alarm when A02 suppresses the daily run.
At 0060..00ae it keeps an existing alarm only when its saved wall time
is strictly ahead and less than 900,000 ms away. Otherwise 00ae..00dc
schedules 15 minutes ahead and writes next_daily_cron_catchup.

**Inferred Rust mapping** the comparison actor owns this timer while it
has no connection worker. A future stored deadline represents an existing
alarm. The actor checks registration and the saved feature flag before
arming, then rechecks account identity, daily timing and retention policy
at dispatch. The active worker takes over when connected. Successful cleanup
clears the stored catch-up time in the same transaction. An idle actor
rechecks eligibility every 15 minutes. No task outlives actor shutdown.

**Offline tests** use a paused runtime clock and a saved configuration
reply. At 899 seconds no run has completed. At 900 seconds the completion
marker appears without a worker launch. Deadline tests cover stale,
near-future and distant saved times. **Unknown** alarm delivery by the
Android OS while the application process is absent and live behavior.

## Option replacement and displacement

**Confirmed** Android 2.26.43.72 [FZp.CwC](apk/2.26.43.72-poll-conflicts/insert-option.txt)
03e4 calls [16P.A0E](apk/2.26.43.72-poll-option-writes/replace-option.txt)
to change the name, digest and contributor on the existing row ID.
At 0454 the displacement branch instead reaches
[16P.A01](apk/2.26.43.72-poll-option-writes/delete-option.txt)
through 16P.A0D. It removes selected and delivered references before
deleting the option (0038..009c).

**Inferred Rust mapping** an earlier duplicate can change the exact spelling
of an added label. Existing votes follow that row to its winning spelling.
Displacement removes just that selection and preserves the ballot timestamp.
Only a ballot losing its final choice leaves the voter count. The change
commits with the received option, before pending selections are resolved.

Group votes maintain an encrypted per-option voter index. When a legacy
index is incomplete, retained journal pages supply candidate contacts.
Only their current stored ballots establish which labels they selected.
**Unknown** voters missing from both the index and retained history.
Their prior aggregate contributions can remain stale after a change.

**Offline tests** direct peer and synchronized selections, two group voters,
same-ID parent isolation, rollback, reopening, loss of the final choice,
stale vote suppression and recovery of a multi-choice legacy ballot.
Live client behavior remains unverified.

## Outgoing direct text votes

**Confirmed, Android 2.26.43.72.** [F1F.A05](apk/2.26.43.72-poll-selection/apply.txt)
takes two samples via [F1F.A00](apk/2.26.43.72-poll-draft/clock.txt).
[DwT](apk/2.26.43.72-poll-draft/vote.txt) stores the last long in A00.
[Dji.AET](apk/2.26.43.72-vote-clock/writer.txt) at 0034..0058 reads that
field and writes Dea.senderTimestampMs. [08q.A00](apk/2.26.43.72-vote-clock/now.txt)
uses elapsed time with a preferred baseline, then a secondary baseline,
then wall time minus a stored offset. [F3D.A04](apk/2.26.43.72-poll-local-add/deadline.txt)
closes local voting when the end time equals the current time.

**Inferred Rust mapping.** The existing direct vote encoder samples the
confirmed clock after loading the parent. It uses elapsed time or a saved
offset when available and otherwise local wall time. Inferred stanza time
does not override the clock. The same sample checks a received deadline
and supplies the sender timestamp. A saved received parent must be decrypted
and belong to the direct peer. The encoder shares the incoming V1–V6 text
reader and includes current accepted additions. Removed or pending labels
cannot qualify through the addition list. Hidden voters, quizzes and images
are excluded from this outgoing path.

**Offline tested.** Synthetic encrypted votes and withdrawals round-trip
for all six versions, including V4 with an outer secret. Tests cover clock
adjustment, expiry, selection limits, cleared parents, sender mismatch,
and a draft for an added label whose exact whitespace matters. The same
draft fails after that label is displaced.

**Unknown.** The preferred Android NTP baseline is unavailable here.
Preparation does not establish notice completion, server acceptance or
handset delivery.

## Rechecking a prepared vote

**Confirmed in Android 2.26.43.72.** [F3D.A04](apk/2.26.43.72-poll-local-add/deadline.txt)
closes voting at the deadline. [F1F.A05](apk/2.26.43.72-poll-selection/apply.txt)
passes the choice to [DwT](apk/2.26.43.72-poll-draft/vote.txt), which copies
the selected row IDs.

**Inferred Rust safeguard.** While preparing a direct vote on a received
text poll, Rust hashes the creation payload and binds its digest to the
selected row IDs in order. This lets unrelated ballots change independently.
Rust checks the parent, rows and current deadline under the writer lock
before reserving the send. The encrypted answered query retains the binding
for handoff and the final write check. A failed check after reservation
leaves the attempt in flight without automatically replaying it.

**Offline tested.** Replacing the creation, losing the binding, reaching
the deadline or displacing an added choice invalidates preparation.
The selection survives unrelated ballots and reopening the store.

**Unknown.** Native recheck timing, changes after the last read and live
delivery remain unverified. This check excludes own and group polls.

### Original question hash

**Confirmed, Android 2.26.43.72.** [FOy.A01](apk/2.26.43.72-poll-deadline/poll-deadline.txt)
0050..0074 assigns the question to 18c.A06. [Dji.AET](apk/2.26.43.72-vote-clock/writer.txt)
00dc and 01d6..0246 digest that string into DbC.pollNameHash and
conditionally attach a nonempty edit stanza ID. The [retained methods](apk/2.26.43.72-group-vote-name/)
show DBb.A0x selecting SHA-256 and 2LD.A1X using the UTF-8 charset
from 08Q.A05. Dea.dynamicMethod field 3 carries DbC, whose descriptor
at 0048 assigns bytes to field 1 and the edit ID string to field 2.

[Dji.A01](apk/2.26.43.72-poll-deadline/vote-deadline.txt) 033e..0394
and 0418 use an empty ID for an absent revision when the hash is present.
Etc.A01 0028..010a distinguishes missing history from invalid length and
a mismatching hash. Eg4.A02 queries by poll row and revision ID.

**Inferred Rust policy, verified offline.** For an incoming group vote,
use the saved authenticated original question for the empty revision.
Missing or empty metadata keeps the existing path. Otherwise require a
single matching 32-byte hash. Unverified edits, duplicate, incomplete and unknown
metadata stay unsupported. Android can skip comparison without history.
Rust requires the saved question for this branch. Author, voter, vote
authentication, deadline and selection checks still apply. The regression
uses a fixed SHA-256 digest for Q, an added option, same-ID polls from
different creators and a reopened encrypted journal.

**Unknown.** Live group behavior. See [peer question edits](message-edit.md#peer-poll-questions) for saved revision lookup.

### Outgoing original question hash

**Confirmed, Android 2.26.43.72.** [Dji.AET](apk/2.26.43.72-vote-clock/writer.txt)
0068..0078 tests property 0x7b69 (31593). The disabled jump lands at
014e, after the metadata decision. [08Y.A0J](apk/2.26.43.72-vote-stamp/vote-stamp-default.txt)
0000..0016 boxes false in v1, which remains unchanged through the
4170..4182 entry for this property. At 009c..00ec the writer looks up
a poll parent and skips a missing or wrong-type parent, an excluded chat,
row ID -1 or an empty question. [18U.A0a and 0Dn.A0a](apk/2.26.43.72-vote-stamp/)
test JID type 21. EpU.A00 looks up the FM4 extension. Without it the
00f4 branch goes to 01d4, clearing the edit ID before the
[question digest](#original-question-hash). A separate own-edit branch
can log vote_unstamped_unconfirmed_edit and skip stamping.

**Inferred mapping, tested offline.** Rust uses a settled property value
of 1 and a stored original direct phone or LID poll as the qualifying
case. It hashes the saved question exactly, including whitespace, and
encodes only DbC field 1 inside Dea field 3. No property query is queued
during preparation. An absent decision, pending initial reply, disabled
property or missing legacy question retains the observed empty metadata.
The standalone encoder without store context keeps that behavior.

Tests cover withdrawals and selections on six received parent formats,
a fixed Q digest, a forced property update, an own Unicode question and
legacy reservations. The vote still decrypts to the selected options.

**Unknown.** Live property rollout, metadata supplied by earlier Android
builders, full edited parent history and server handling of stamped ballots.

### Original revision storage

**Confirmed, Android 2.26.43.72.** [FXt.C0O](apk/2.26.43.72-poll-history/poll-history-initial.txt)
0028..00b8 checks property 0x7b68 (31592), poll type, chat exclusion,
stored row and positive question length. [08Y.A0J](apk/2.26.43.72-vote-stamp/vote-stamp-default.txt)
415e..4170 registers false using the same boxed value as 31593.
The two settings are independent. The [history methods](apk/2.26.43.72-poll-history/)
show 3q1.A0A returning string length. FXt hashes the UTF-8 question
under the empty revision ID. Eg4.A00 0000..0024 checks the existing
row and retains the first digest even on conflict. Eec.A00 002a..0094
requires existing history, a nonempty edit ID and a nonempty new question
before appending a later revision.

**Inferred mapping.** Rust uses a decrypted direct or group checkpoint
with matching creation bytes as the saved parent. On publication with
settled value 1 it writes the original digest in that encrypted row
alongside the journal transaction. A stamped vote must agree with both
the saved original digest and the decoded question. Older rows without
history keep the existing comparison. Clearing the chat deletes history
with the creation bytes. No digest is exposed through events.

**Offline tests.** Pending property, transaction rollback, duplicate
publication, reopen, conflicting digest and clearing one of two chats
with identical poll IDs. **Unknown.** Live rollout, synchronized imports,
and revisions beyond [peer question edits](message-edit.md#peer-poll-questions).

## Results after edits

**Confirmed, Android 2.26.43.72.** [16C.A00](apk/2.26.43.72-poll-edit-time/poll-edit-manager.txt)
0ba4..0c16 retains original choices in order and preserves additions.
[0ft.A03](apk/2.26.43.72-poll-tally/tally.txt) 0136..0186 counts option
membership across ballots. The edit trace does not establish the native
voter total after removing a selected option.

**Inferred Rust projection.** Results, display and tap previews replay
journal edits from the retained creation within the same generation.
Matching text edits can remove original choices in order. A changed
selection limit, reordered or restored option, conflicting sender,
deletion, revoke or chat clear invalidates the view. Existing labels and
IDs survive. The reader drops removed selections before computing bars,
checked rows and distinct voters. Direct totals use the latest two ballots.
When a removed group row had votes, the reader unions the remaining
per-option voter sets to avoid double-counting. Missing or inconsistent
indexes suppress those results. Stored ballots and raw tally APIs stay
unchanged. These checks do not authorize sending an edit.

**Verified offline.** Direct and group fixtures retain rows 1 and 3 after
removing selected row 2, drop its sole voter, refuse a tap on 2 and draft
the exact surviving label for 3. **Unknown** live display after edits.
