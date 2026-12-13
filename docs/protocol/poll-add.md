# Added poll options

**Confirmed in Android 2.26.43.72.** [Retained methods](apk/2.26.43.72-poll-add/targets.json).
DiW field 121 carries DdN. Its dynamicMethod lists the DiT creation key
(1), Db9 choice (2) and metadata (3). FOw.CR7 checks setting 0x649e and
requires the key and choice. It checks the name with 0Cf.A0q and Java
length (2500 UTF-16 units), ignoring a blank supplied hash. At 00f2 it
passes the original name to 18c.A00, which hashes bytes in 08u.A0E
(UTF-8 in its class initializer) with SHA-256 and applies Android Base64
flag 2. The two hash sources are independent. At 0124 the reader passes
the creation key to Ezp.A02 for association.

**Inferred local policy.** Rust keeps the digest bytes before Base64 and
the sender hash separately. Resolve the key relative to the authenticated
actor and chat, using the same saved-parent lookup as event responses.
Require explicit permission to add options, fewer than twelve originals
and a label distinct after trimming. Disappearing, image and quiz
parents are excluded. A private PollOptionAdded event records a proposal.
Replay of the same journal key is idempotent. Separate messages proposing
the same label remain separate claims and leave voting state unchanged.

**Unknown.** Live rollout, Android's final merge and missing-clock behavior, and
how ballots reference additional choices. No live validation or send path.

## Proposal deadlines

**Confirmed, Android 2.26.43.72.** [FQZ.CxL](apk/2.26.43.72-poll-add-deadline/proposal-deadline.txt)
0004..001c accepts absent 18c.A05 or a supplied timestamp less than or
equal to its value. A later timestamp leads to poll_add_option_past_end_time
at 005c..006c. [FOy.A01](apk/2.26.43.72-poll-deadline/poll-deadline.txt)
0388..03de stores explicit zero as a boxed value.
[FZp.CxR](apk/2.26.43.72-poll-add-deadline/proposal-ack.txt) checks the
server acknowledgement separately using [F3D.A05](apk/2.26.43.72-poll-add-deadline/past-end.txt)
0012..0026, which also uses strict greater-than.

**Inferred local mapping.** Direct, group and authenticated own-copy proposal
projection uses the outer stanza time with checked seconds-to-milliseconds
conversion. A missing, negative, malformed or overflowing clock cannot
qualify a timed proposal. Untimed proposals require no clock. The existing
parent and author checks still apply. **Unknown.** Native fallback when
time is absent and live outcomes. No outgoing acknowledgement handling
or modification of ballot totals is implemented by this change.

## Insertion conflicts

**Confirmed, Android 2.26.43.72.** [FZp.CwC](apk/2.26.43.72-poll-conflicts/insert-option.txt)
00d2..0172 and 0204..0258 handles duplicates before capacity. A missing
incoming time defers reconciliation. Originals win. A resolved duplicate
is replaced only for a strictly earlier timestamp.
[Edp.A00](apk/2.26.43.72-poll-conflicts/duplicate-option.txt) takes the
first matching eligible row. [Shm.A00](apk/2.26.43.72-poll-conflicts/option-key.txt)
uses the trimmed nonempty name, otherwise a separate nonempty hash key.
[F1C.A02](apk/2.26.43.72-poll-conflicts/original-option.txt) tests absence
of both A07 and A06. [Edp.A01](apk/2.26.43.72-poll-conflicts/count-options.txt)
counts these originals and timestamped additions, skipping unresolved additions.

[FZp.A01](apk/2.26.43.72-poll-conflicts/capacity.txt) 00c8..0156 accepts
below the configured limit and rejects above it. At capacity it finds the
[maximum](apk/2.26.43.72-poll-conflicts/max-time.txt) non-null timestamp.
A strictly earlier proposal displaces a unique latest addition directly.
Otherwise 01d6..02bc requires every latest row ID and selects the greatest
Java string, retaining the first equal row. On equal times the incoming
ID must exist and compare strictly lower to win.

**Offline implementation.** PollAddition.resolve_option returns the decision
and affected input index for a supplied persisted snapshot. Pass only rows
from this poll. Journal proposals remain immutable. **Unknown.** Live option
limits, storage outcomes and later acknowledgement reconciliation.

## Option acknowledgement

**Confirmed, Android 2.26.43.72.** [FZp.Cw9](apk/2.26.43.72-poll-option-ack/poll-option-ack.txt)
0020..0096 requires an own child, zero parent A00, positive A0E, a valid
status and row ID other than -1. [1e4.A00](apk/2.26.43.72-poll-option-guards/status-compare.txt)
uses [array order](apk/2.26.43.72-poll-option-guards/status-order.txt)
for the [threshold of 4](apk/2.26.43.72-poll-option-guards/at-least.txt).
[1dX.A0J](apk/2.26.43.72-poll-option-guards/excluded.txt) excludes 7, 20 and 21.
00c4..017c stops on an already timestamped child. Replacement paths use a
[single pending row](apk/2.26.43.72-poll-option-guards/unique.txt).
0558..05dc checks for an accepted digest before
[16P.A00](apk/2.26.43.72-poll-option-guards/mark-time.txt) conditionally
writes a previously null timestamp.

At 02c8..02de [16P.A0E](apk/2.26.43.72-poll-option-writes/replace-option.txt)
updates the accepted duplicate in place. At 05e4..05fe
[16P.A04](apk/2.26.43.72-poll-option-writes/clear-pending.txt) clears the pending row.
At 0466..0486 the capacity path commits only after promotion and
[16P.A01](apk/2.26.43.72-poll-option-writes/delete-option.txt) removal of
the displaced option and its selected and delivered references.

**Local policy.** Supply one poll after deadline validation. Require a unique
pending row, matching label and digest, and a resolved contributor before
mutation. Only successful decisions change the in-memory snapshot.
Duplicate and capacity rejection cleanup is separate. **Unknown.** Live
database outcomes, notification behavior and contributor fallback.

## Rejected and displaced poll options

**Confirmed, Android 2.26.43.72.** [FZp.Cw9](apk/2.26.43.72-poll-option-ack/poll-option-ack.txt)
03ec and 061a use [FZp.A04](apk/2.26.43.72-poll-rejection/reject-ack.txt)
for capacity and duplicate rejection. [FZp.A06](apk/2.26.43.72-poll-rejection/reject-hide.txt)
0014..0038 passes 100 to [0xT.A0C](apk/2.26.43.72-poll-rejection/view-mode.txt).
Exactly one message row must update before [DBc.A1J](apk/2.26.43.72-poll-rejection/cache-mode.txt)
sets 18U.A0M. Regardless of that result, A04 calls
[16P.A04](apk/2.26.43.72-poll-option-writes/clear-pending.txt) for the
parent and child with null addition timestamp. A failed update passes a null
child to [FZp.A05](apk/2.26.43.72-poll-rejection/reject-change.txt).

Cw9 060c and 0664 handle a displaced old child through
[FZp.A02](apk/2.26.43.72-poll-displaced/displaced-mode.txt).
[1xJ.A00](apk/2.26.43.72-poll-displaced/hide-property.txt) enables the
mode write when property 0x9416 is at least one. Otherwise A02 delegates
to 0wZ.A0X with 16 and false. [Ecv.A00](apk/2.26.43.72-poll-rejection/chat-update.txt)
0062..0098 refreshes chat preview data if either stored row ID
[equals](apk/2.26.43.72-poll-displaced/same-row.txt) the hidden row.

**Offline implementation.** PollOptionSnapshot.acknowledge_with_views uses
supplied per-chat rows and reports preview work without dispatch. A missing
message leaves the cache untouched. Legacy displacement follows the local deletion path below.
**Unknown.** Live property values, persistence and notification delivery.

## Legacy message removal and chat preview

**Confirmed, Android 2.26.43.72.** FZp.A02 property below one calls
[0wZ.A0X](apk/2.26.43.72-message-preview/legacy-delete.txt) with reason 16.
[0wZ.A0Y](apk/2.26.43.72-message-preview/delete-main.txt) checks the positive
[0a2.A00](apk/2.26.43.72-message-preview/delete-subsystem.txt) result before
refreshing the chat. [3fo.invoke](apk/2.26.43.72-message-preview/delete-row.txt)
case 3 at 0c68..0c8a deletes message by row ID. A0Y 006c..00fe checks
both old pointers against that ID and [0at.A0Z](apk/2.26.43.72-message-preview/preview-assign.txt)
0032..0052 updates each matched slot.

[0x9.A03](apk/2.26.43.72-preview-fallback/preview-chat.txt) selects whether
[0hW.A07](apk/2.26.43.72-message-preview/preview-id.txt) and
[0hX.A0A](apk/2.26.43.72-message-preview/preview-sort.txt) exclude types
87, 88, 100, 102, 138 and 142. All branches exclude 128 and expired unkept
rows. Equality at expiry survives. The [base sort query](apk/2.26.43.72-message-preview/preview-sort-base.txt)
alone omits the action 226 exclusion in the [base ID query](apk/2.26.43.72-message-preview/preview-id-base.txt).
Empty results use ID 1 and minimum signed long sort ID.
[0wZ.A08](apk/2.26.43.72-message-preview/preview-special.txt) gates a mode 9
fallback for the first pointer. [0wZ.A01](apk/2.26.43.72-preview-fallback/preview-fallback.txt)
limits the descending query to 100 before loaded-message eligibility checks.

**Local model.** Removal from the supplied main-store snapshot invalidates
matching pointers and evicts the cached mode. With supplied available rows
the preview variant refills only invalidated pointers. Callers supply the
chat branch, clock, mode 9 setting and fallback eligibility. Equal sort IDs
preserve input order. **Unknown.** Native tie order, live database outcomes,
observer side effects and cache lifetime.

## Hidden message preview

**Confirmed** on Android 2.26.43.72. [Ecv.A00](apk/2.26.43.72-poll-rejection/chat-update.txt)
0062..0116 compares both preview IDs with the hidden row. When either matches,
it passes one replacement pair and separate match flags to
[0at.A0Z](apk/2.26.43.72-message-preview/preview-assign.txt) 0032..0052.
This path skips the mode-nine split used by deletion.

[0hW.A06](apk/2.26.43.72-hidden-preview/hidden-preview-id.txt) and
[0hX.A09](apk/2.26.43.72-hidden-preview/hidden-preview-sort.txt)
004c..006e select SQL through 0x9.A03. Both queries order by descending sort ID
and skip mode 100, type 128, system action 226 and expired unkept rows.
Null modes and expiry equal to the clock qualify. The extended branch also
skips types 87, 88, 100, 102, 138 and 142. Empty results yield ID 1 and
minimum signed 64-bit sort (00a6 and 00a8).

**Offline** acknowledgement snapshots overlay persisted modes on the supplied
chat rows so an earlier hide stays effective. Equal sort keys retain input order.
**Unknown** live observer timing and database tie ordering.

## Chat preview write

**Confirmed** on Android 2.26.43.72. [Ecv.A00](apk/2.26.43.72-poll-rejection/chat-update.txt)
00d0..0126 skips the replacement message load for row 1 and otherwise loads
once. It passes false as the final flag, then attempts one
[0at.A0b](apk/2.26.43.72-chat-preview-write/chat-write.txt) write and logs failure.
At 000e..00a8 this writer snapshots display and last row/sort pairs,
last_sticker_annotation_sort_id and sort_timestamp under the monitor before
calling A0a. The [0i4 getters and setters](apk/2.26.43.72-chat-preview-write/targets.json)
A0B/A0X, A0C/A0Y and A0F/A0e pair the last ID, last sort and timestamp
with A0R, A0S and A0c respectively.

[0at.A0Z](apk/2.26.43.72-message-preview/preview-assign.txt) 0010..0098
copies the loaded message timestamp before checking either slot, so a
display-only replacement can reorder a chat. Only the last slot clamps the
sticker annotation sort downward to the new sort, using Long.MIN_VALUE for
row 1. A loaded mode-nine message skips the clamp. Failed loads preserve
the timestamp and still allow the clamp.

**Offline** pass the Hidden update pair from acknowledge_with_preview and
the prior ChatPreview to hidden_write. No match yields no write.
**Unknown** observer delivery and live persistence. This function prepares
the values in memory and does not commit the chat or poll.

## Encrypted preview checkpoints

**Confirmed** on Android 2.26.43.72. [0at.A0a](apk/2.26.43.72-chat-store/chat-save.txt)
0000..0054 first calls [A08](apk/2.26.43.72-chat-store/chat-update.txt).
A08 009c..0134 looks up the JID row and uses account_jid_row_id when
0gO.A03 is true, otherwise jid_row_id. Zero updated rows trigger an insert.
A0a treats insert result -1 as failure.

[A0B](apk/2.26.43.72-chat-store/chat-insert.txt) has four refusal branches
before insertion. The library accepts resolved inputs for each branch.

| Offsets | Refusal condition |
| --- | --- |
| 000c..0074 | 0Dn.A0Y true, origin differs from 0iC.A04 and account mode off |
| 0074..00c6 | Account mode on, 0Dn.A0c true and 0x9.A03 false |
| 00d6..0166 | 0x9.A05 true and 1aa.A02 false |
| 018e..01e6 | Missing account column and 0gO.A04 fails to fill it |

**Offline** PreviewKey stores only the six preview fields in encrypted,
blinded Checkpoints records. The two ID namespaces are independent.
Read a prior snapshot, compute hidden_write, then pass the result and
expected stored snapshot to save inside ProtocolStore::write. For first
creation supply None as the expected stored value and explicit ChatInsert
facts. If creation facts are missing, save refuses insertion. An existing
row skips creation checks. A snapshot mismatch returns Stale. This local
comparison protects concurrent writers. Return an error from the transaction
on Stale or Refused if other changes must roll back with the preview.
Tests exercise rollback, reopening, cross-key isolation and plaintext markers.

**Unknown** live observer ordering and runtime predicate values. Full chat
creation, hidden-column changes, row-ID migration and automatic poll
reconciliation remain outside this checkpoint operation.

## Stored poll reconciliation

**Confirmed** on Android 2.26.43.72. The [FZp.Cw9 decision](#option-acknowledgement)
and [FZp.A04 cleanup](#rejected-and-displaced-poll-options) determine which
option, vote and child rows change. For legacy reason 16, [0wZ.A0Y](apk/2.26.43.72-message-preview/delete-main.txt)
00fe..0110 leaves flag 4 clear. Its split branch at 0192..01c2 applies the
last message before the alternate display message. Consequently the second
timestamp wins when both loads succeed. Hiding uses the [single replacement](#hidden-message-preview).

**Offline** PollCheckpoint::seed stores the complete supplied poll once.
The key blinds the chat key and a serialized creator and parent ID pair.
Order, duplicate vote references, pending children and nullable modes survive
reopen. PollReconciliation::apply reads the current poll inside a write
transaction. Pass validated proposal and acknowledgement data, current
available rows excluding earlier deletions, the prior chat checkpoint and
a local replacement lookup. Propagate errors from the write closure to abort.
A changed preview rejects a fresh mutation. Already resolved and missing
children return before any preview lookup or write. The encrypted checkpoint
records child modes for this poll only. Read the committed preview separately.

The restart test covers a winning displacement on each property branch and
a capacity rejection. It forces rollback, checks replay and inspects raw
database bytes for fixture labels and identifiers. Atomicity across the two
checkpoints is a Rust guarantee. **Unknown** whether Android uses the same
transaction boundary. The library still needs a caller to seed rows and
deliver acknowledgements. Live observer delivery remains unverified.

## Proposal index

**Confirmed** in Android 2.26.43.72. [FOw.CR7 and Ezp.A02](apk/2.26.43.72-poll-add/targets.json)
associate DiW.121 proposals with their parent creation key. See the field
trace above. **Unknown** native index layout and live delivery order.

**Offline Rust implementation.** Each newly journaled PollOptionAdded
message appends a blinded Inbox link for the account generation, chat,
creator and parent message ID in the same transaction. Each encrypted link
stores the event ID and previous cursor. The text remains in the journal.
This also indexes own-device events and keeps their direction intact.
PollProposals::read returns original events newest first. Pass None for
the first page and reuse next within the same read snapshot, with a page
size of 1 through 256. Reads check the parent, generation, event ID and
descending cursor order. A proposal does not establish acceptance.

The index stops at the journal floor. Trimming leaves obsolete link metadata
but removes the journal content. A full trim preserves the cursor high-water
mark. Requests beyond the head are clamped and older trims cannot regress
the floor. Direct and group fixtures cover reopen, replay, rollback, paging,
partial and full trimming, subsequent publication and generation isolation.
Events predating the index remain accessible through ordinary journal reads
until trimmed. Backfill is explicit.

## Historical proposal backfill

**Confirmed** on Android 2.26.43.72. [FOw.CR7](apk/2.26.43.72-poll-add/FOw-CR7.txt)
0124 passes the creation key to [Ezp.A02](apk/2.26.43.72-poll-add/Ezp-A02.txt).
**Unknown** whether Android uses a comparable migration.

**Offline Rust migration.** Call PollProposals::backfill inside a write
transaction and propagate errors. Commit one batch at a time until has_more
is false. A batch visits at most the requested 1 through 256 journal records,
including unrelated events. The scanned count includes existing proposals.
The indexed count includes only newly created links. The encrypted progress
record and links commit together. The scan starts at the current journal head
and moves toward the trim floor. Only events from the current account
generation qualify. Each parent retains the nearest newer cursor so older
rows can be linked without replacing a newer head. New arrivals continue
through the ordinary append path.

The migration fixture removes the index while retaining the original sealed
events. It checks transaction cancellation, an already indexed entry,
restart, arrival between batches, trimming during the scan, unchanged
journal head and a final empty pass. Trimmed messages cannot be recovered
by this operation. No votes or option acceptance flags are changed.

## Incoming option resolution

**Confirmed** on Android 2.26.43.72. [FZp.CwC](apk/2.26.43.72-poll-conflicts/insert-option.txt)
00e6..00fe reads Etx.A03 before the capacity check. [Etx constructor](apk/2.26.43.72-poll-limit/poll-limit-owner.txt)
002a..003a selects [Fg4.invoke](apk/2.26.43.72-poll-limit/poll-limit-value.txt)
case 48. At 01c2..01f8 it reads 00E.A0a(0x580) and applies Math.min with
12. The 08Y.A0Q default registry in the same APK contains this entry.

```
    12d2..12d6  const/16  v0, #0x580
    12d6..12dc  invoke-static  {v0}, Ljava/lang/Integer;->valueOf(I)Ljava/lang/Integer;
    12dc..12de  move-result-object  v1
    12de..12e2  const/16  v0, #0xc
    12e2..12e8  invoke-static  {v0}, Ljava/lang/Integer;->valueOf(I)Ljava/lang/Integer;
    12e8..12ea  move-result-object  v0
    12ea..12f0  invoke-virtual  {v13, v1, v0}, Lcom/google/common/collect/ImmutableMap$Builder;->put(Ljava/lang/Object;Ljava/lang/Object;)Lcom/google/common/collect/ImmutableMap$Builder;
```

CwC 006a..0082 uses 18U.A0F on received children. Own children branch to
0410..043c. A winning duplicate updates the prior option via 16P.A0E
at 03e4. A capacity winner inserts via 16P.A02 at 0338 before deleting
the displaced option at 0454. See the [tie rules](#insertion-conflicts).

**Offline** PollProposals::resolve reads the saved property when the transport
features are enabled and defaults to 12 otherwise or when absent. Pass the
original AndroidPoll and its chat, creator and message ID. The supplied
property variant allows reproducible comparisons. Negative limits allow no
new slots. The read snapshot replays retained indexed entries oldest first,
keeping original options fixed and replacing duplicate winners in place.
The 70-entry fixture crosses a page boundary and checks earlier duplicates,
equal-time displacement, missing timestamps, and reduced and capped limits.

**Inferred** journal order and incoming server timestamps stand in for native
insertion order and 18U.A0F. Own copies remain deferred pending independent
acknowledgement evidence. **Unknown** live property precedence and ballot
updates. The result covers indexed history only and does not mutate ballots.

## Incoming option transaction

**Confirmed** on Android 2.26.43.72. [FZp.CwC](apk/2.26.43.72-poll-conflicts/insert-option.txt)
01e2 and 0338 insert a new option via [16P.A02](apk/2.26.43.72-poll-incoming/insert-option.txt).
001a..00d8 writes the parent, digest, label, vote total, optional hash,
contributor, addition time and child row. On capacity replacement CwC 0454
calls [16P.A0D](apk/2.26.43.72-poll-incoming/remove-option.txt). At 0014
it delegates to [16P.A01](apk/2.26.43.72-poll-option-writes/delete-option.txt),
which removes the displaced row and its selected and delivered references.
By contrast, CwC 03e4 invokes [16P.A0E](apk/2.26.43.72-poll-option-writes/replace-option.txt)
with a predicate on the existing row ID. References to this ID survive.
CwC 02ac..02d2 and 035e..038a load the old child before replacement.

**Offline Rust implementation.** Apply retained proposals in journal order
to a seeded PollCheckpoint. Supply a validated chat and contributor mapping,
child and reserved option IDs, property inputs, current preview and query rows.
IncomingPollOption::apply verifies the journal position, generation and full
message key. Missing time defers. A fresh insertion needs an unused option ID.
Replacement requires an unambiguous loaded old child. Rejected proposals
hide the incoming child. The same preview rules as acknowledgement cleanup
apply. Propagate errors from the transaction to abort. A blinded message-key
marker prevents replay of completed decisions, including rejected proposals.
The fixture exercises all five decisions, mismatched keys, forced rollback,
restart, repeated references and replay.

**Unknown** native transaction boundaries and live observer effects.
This library call updates checkpoint references. It does not reconstruct
vote totals or allocate Android row IDs. Automatic receive uses a separate local mapping.

## Automatic inbox poll rows

**Confirmed** on Android 2.26.43.72. [FZp.CwC](apk/2.26.43.72-poll-conflicts/insert-option.txt)
0046..0056 checks the child row and 0092..00a8 loads parent options before
comparing candidates. [1xJ.A00](apk/2.26.43.72-poll-displaced/hide-property.txt)
uses property 0x9416 for displacement. The same APK's 08Y.A0Q registers zero
for that property. The relevant instructions follow. Register v12 retains
the boxed zero until the put.

```
    0000..0002  const/4  v2, #0x0
    0040..0046  invoke-static  {v2}, Ljava/lang/Integer;->valueOf(I)Ljava/lang/Integer;
    0046..0048  move-result-object  v12
    1248..124e  const  v0, #0x9416
    124e..1254  invoke-static  {v0}, Ljava/lang/Integer;->valueOf(I)Ljava/lang/Integer;
    1254..1256  move-result-object  v0
    1256..125c  invoke-virtual  {v13, v0, v12}, Lcom/google/common/collect/ImmutableMap$Builder;->put(Ljava/lang/Object;Ljava/lang/Object;)Lcom/google/common/collect/ImmutableMap$Builder;
```

**Offline Rust implementation.** When direct or group publication yields an
incoming proposal with a usable server timestamp, retain the validated parent
through journal append. Seed original options on the first eligible event
and run the [incoming transaction](#incoming-option-transaction) before
committing the projection marker. Saved property inputs control the option
limit and displacement. The inbox uses a separate encrypted checkpoint
scoped by generation, chat, creator and parent ID. Read it through
PollCheckpoint::read_inbox. Original option IDs start at 1. The journal
cursor plus 12 reserves an added option ID, plus 1 a child ID. A contributor
keeps their first qualifying cursor across devices sharing the contact.
These are local logical identifiers. No device database IDs are inferred.

Direct and group tests exercise replay, rollback, reopen and account
generation changes. A 70-event fixture checks the stored winners against
the read-only resolver and confirms that a missing clock defers mutation.
**Unknown** live behavior and observer delivery. The inbox checkpoint begins
with newly published events and empty vote references. Historical index
backfill does not reconstruct this checkpoint. Own copies, chat preview
mapping, ballot totals and synchronization across contact aliases remain open.

## Creator option edits

**Confirmed in Android 2.26.43.72.** [EYm.A00](apk/2.26.43.72-poll-creator-edit/rules.txt)
0004..001a rejects a non-creator. [F1C.A01](apk/2.26.43.72-poll-creator-edit/originals.txt)
filters the current sequence by [F1C.A02](apk/2.26.43.72-poll-conflicts/original-option.txt).
Only rows with both addition markers absent are originals. The first correct
original's [Shm.A00 key](apk/2.26.43.72-poll-conflicts/option-key.txt), if present,
must survive at 0074..00da. [T7k](apk/2.26.43.72-poll-creator-edit/name-equality.txt)
and [T7j](apk/2.26.43.72-poll-creator-edit/hash-equality.txt) compare their own
types, so identical text in a label and a fallback hash remains distinct.
At 00de and 018c..0202 each retained key consumes the same original iterator.
Skipping a row is allowed. Returning to a skipped row fails.

[3q4.A1U](apk/2.26.43.72-poll-creator-edit/shorter.txt) tests strict less-than.
Only a shorter retained list activates the minimum of two at 0132..014c.
The sum includes retained originals, every non-original and a caller count.
[9Ws.A02](apk/2.26.43.72-poll-creator-edit/sender.txt) 021e..0236 passes zero.
[FmU.invokeSuspend](apk/2.26.43.72-poll-edit-count/submit.txt) case 15,
1646..16a2, passes zero or the [Erj.A00](apk/2.26.43.72-poll-edit-count/count.txt)
count of non-null [EdN.A00](apk/2.26.43.72-poll-edit-count/add.txt) results.
That count measures local additions, independent of server acceptance.

**Inferred Rust mapping.** PollOptionSnapshot::check_creator_edit takes
the creator flag, current correct original ID for quizzes, retained choices
and successful additions outside this snapshot. The caller supplies the
answer ID because the option checkpoint lacks the Android correctness flag.
An absent or unkeyed supplied row returns UnknownAnswer. This is stricter
than Android skipping the answer check when no key exists.

**Offline tests** cover order, multiplicity, trimmed labels, hash fallback,
answer preservation, pending and timestamped additions and unchanged ballot
references. **Unknown** live edit acceptance and application to stored votes.

## Checking edits from a saved message

**Confirmed, Android 2.26.43.72.** [EYm.A00](apk/2.26.43.72-poll-creator-edit/rules.txt)
0004..000c uses the creation key's direction. At 0044..0086 it finds the
original option marked correct. [FOy.A01](apk/2.26.43.72-poll-deadline/poll-deadline.txt)
02a8..02be sets F1C.A03 after exact answer-name equality.

**Inferred Rust mapping.** Message::check_poll_edit uses the stored outgoing
direction and creation answer flags. The optional snapshot must come from
this poll. The helper matches original labels and optional hashes in order,
skipping additions, then resolves the current answer row ID. Without a
snapshot it numbers the original rows locally and assumes no saved additions.
Pass the number of new successful additions outside the snapshot separately.
Only the original flags determine answer preservation. A missing or multiple
quiz answer, an answer on an ordinary poll, or an ambiguous answer row ID
fails validation. A snapshot has no chat or poll ID of its own, so identical
originals from two different polls cannot be distinguished by this check.

**Offline tests** use a decoded V6 quiz round-tripped through JSON with a
synthetic outgoing direction. They cover stale order, changed hashes, a
reused answer ID, an interleaved addition, contradictory proposed flags,
a missing answer and ordinary text choices. **Unknown** live editing,
transport admission and application of accepted edits.

## Journal-bound creator edit check

**Confirmed, Android 2.26.43.72.** [EYm.A00](apk/2.26.43.72-poll-creator-edit/rules.txt)
0004..001c reads both ownership and options from the same original poll.
The [sender](apk/2.26.43.72-poll-creator-edit/sender.txt) 019e..01de filters
that poll's originals before applying the retention rules.

**Inferred local binding.** PollCheckpoint::check_journal_edit re-reads an
expected event in a single read transaction and compares the entire envelope.
It checks account, generation, direction, chat and message identity. It scans
later rows in pages of 128. It applies [supported edits](#controls-after-edits)
and rejects replacement creations, deletion, revocation and chat clearing. A trimmed cursor propagates the
store error. Vote updates do not supersede a creation.

For addable polls the current login checkpoint supplies the account's phone
and logical identities. The lookup uses each identity with the saved chat,
poll ID and generation. A missing identity or two matching checkpoints
returns UnresolvedCreator. With one checkpoint the validator compares the
original options before counting additions. With none it uses the saved
originals alone. Only automatically maintained incoming additions participate.
The caller still supplies successful new additions outside that snapshot.
No cursor acknowledgement, edit, reservation or vote mutation occurs.

**Unknown** native alias merging and live edit acceptance. The journal check
cannot reconstruct additions absent from the local checkpoint.

## Preparing a local option

**Confirmed in Android 2.26.43.72.** [EdN.A00](apk/2.26.43.72-poll-edit-count/add.txt)
0020..0082 checks [Eea.A00](apk/2.26.43.72-poll-local-add/enabled.txt)
and [Eea.A01](apk/2.26.43.72-poll-local-add/flags.txt) before trimming the
proposed label. An open list uses 0x8b5d. Otherwise the creator needs 0x8bbb
or a relevant group override 0x8bbc equal to true. Blank labels, more than
2500 UTF-16 units or a [Jue count](apk/2.26.43.72-poll-local-add/count.txt)
above 0x57f's configured value fail.

At 0092..00c8 EdN needs persisted rows and [Etx.A01](apk/2.26.43.72-poll-local-add/eligible.txt)
checks zero state, [F3D.A04](apk/2.26.43.72-poll-local-add/deadline.txt),
[Etx.A00](apk/2.26.43.72-poll-local-add/parent.txt) and capacity.
Local additions close when the deadline equals the clock. Etx excludes
18U.A0a, quizzes and non-creators without open additions or with
[0Fy.A0a](apk/2.26.43.72-poll-local-add/group.txt) true.
At 01a8..01c0 existing names use [3q5.A0l](apk/2.26.43.72-poll-local-add/trim-existing.txt)
before exact equality. At 00e2..0118 DwC receives the trimmed name and
[18c.A00](apk/2.26.43.72-poll-image-votes/digest.txt) digest.

**Inferred and offline tested.** AndroidPoll::prepare_local_option accepts
the current same-poll snapshot and explicit runtime inputs. Each native
[advance](apk/2.26.43.72-poll-local-add/advance.txt) consumes at least one
code point. Above the scalar limit the supplied counter can override the
bundled Android count. Returning None uses the bundled count.

### Poll label sequence length

**Confirmed in Android 2.26.43.72.** [Jue.A01](apk/2.26.43.72-poll-local-add/count.txt)
restarts [1cb.A01](apk/2.26.43.72-poll-emoji/reader.txt) at each label
position. [1cd.A00](apk/2.26.43.72-poll-local-add/sequence.txt) with false
searches sorted code points in 1ch between 1ci and 1cj offsets. Positive
1cl links continue, negative links terminate, and a miss or end uses 1ck
at the current node. A missing result advances one scalar. Otherwise
[1cc.A04](apk/2.26.43.72-poll-emoji/advance.txt) counts the low four bits
of the result in code points, skipping U+FE0F and including one trailing
U+FE0F. The matched prefix and consumed span can differ. For example,
1 followed by U+FE0E and U+20E3 consumes two scalars on the first step,
leaving the combining keycap for the second step.

**Offline verified.** Run `python docs/protocol/poll_emoji.py /path/to/WhatsApp.1.apk`
and compare stdout with `crates/whatsapp-api/src/model/poll_results/emoji/table.rs`.
The extractor pins the APK hash, locates the unique DEX array payloads using
[retained initializer prefixes](apk/2.26.43.72-poll-emoji/targets.json)
and checks every root key against optional 2BJ ranges. Only widths and
transitions are retained in Rust. Tests visit all 6,538 recognized paths.
This covers whole valid Unicode strings. **Unknown** live settings and
handset behavior. The library call does not persist or send.

### Journal-bound local poll options

**Confirmed in Android 2.26.43.72.** [EdN.A00](apk/2.26.43.72-poll-edit-count/add.txt)
checks the loaded parent and its current rows before constructing a type
0x89 child (0102..0118). At 012c it passes the child and parent to
0y6.ACj, then passes 0x20000000 to 18U.A0L. The later ExH.A06,
0wZ.A0U and FLk.A02 calls precede the log entry at 0180. That entry
alone cannot establish server acceptance.

**Inferred Rust mapping, offline.** PollCheckpoint::prepare_journal_option
rereads the expected creation and checks later journal changes in one read
transaction. It overrides LocalPollRules.from_me from the retained direction.
Incoming direct polls use the peer, groups use the original sender, and
outgoing polls use the same account identity lookup as creator edits.
Original names and hashes must match in order. Before the first automatic
checkpoint, original rows use the same projection as inbox insertion.
A read cannot reserve a choice. Later changes require a fresh check.

**Unknown** effects of the downstream Android calls on persistence and
scheduling. This helper ends at label and digest preparation. Chat policy,
effective properties, clock and poll state remain caller inputs.

### Saving a pending local child

**Confirmed in Android 2.26.43.72.** [EdN.A00](apk/2.26.43.72-poll-edit-count/add.txt)
uses [2LE.A0K](apk/2.26.43.72-poll-child/key.txt) for the key and
[2LE.A02](apk/2.26.43.72-poll-child/time.txt) for the 08q clock.
[DwC.A0q](apk/2.26.43.72-poll-child/set-label.txt) pairs A01 with the
18c.A00 digest in A02. [1wm.A0C](apk/2.26.43.72-poll-child/link.txt)
is POLL_ADD_OPTION (18). [18U.A0L](apk/2.26.43.72-poll-child/flags.txt)
ORs the supplied mask into A0A. After ExH.A06, EdN passes reason 58
to [0wZ.A0U](apk/2.26.43.72-poll-child/dispatch.txt). Its delegate
[0wZ.A05](apk/2.26.43.72-poll-child/commit.txt) calls
[0wZ.A0C](apk/2.26.43.72-poll-child/write.txt) at 00b0. At 00e2 it
checks EVA.A03 and logs isWrittenToDb=false on failure. Neither a log
nor a successful database write establishes server acceptance.

**Inferred Rust mapping.** PollCheckpoint::save_local_option takes a
fresh child ID and obtains the writer before rechecking the creation and
options. One encrypted transaction records the outgoing PollOptionAdded
event, parent index, pending option with contributor and digest, child mode
and a generation/chat/ID reservation. The proposal carries the parent ID
and creator. It has no server timestamp. The local clock comes from the
supplied rules. Incoming and local children share the journal numbering
scheme. Only timestamped additions extend ballot choices.

An existing reservation returns its original cursor regardless of the new
label. It survives journal trimming and does not establish content equality.
The reservation covers only local poll children, so callers must allocate
fresh IDs across message kinds. Reuse the same ID after an uncertain commit.

**Unknown** exact native transaction boundaries and downstream scheduling.
The Rust store does not enqueue a transmission, set transport flags or
promote the pending row on its own.

### Resolving a saved local child

**Confirmed in Android 2.26.43.72.** [FZp.CxR](apk/2.26.43.72-poll-add-deadline/proposal-ack.txt)
001a..002e calls [F3D.A05](apk/2.26.43.72-poll-add-deadline/past-end.txt)
for a timed parent. The acknowledgement may equal the deadline. Local
creation uses the stricter F3D.A04 check. [FZp.Cw9](apk/2.26.43.72-poll-option-ack/poll-option-ack.txt)
checks status and child identity before [reconciling rows](#option-acknowledgement).

**Inferred Rust mapping, offline.** LocalPollAck::apply takes supplied
status, time, parent state and effective limit and displacement settings.
The caller supplies the retained creation and child message ID. The store
derives the child cursor from the local reservation and checks the journal,
creator, original rows and option linkage under the writer lock. It records status 21 for
late times and ignores invalid statuses. A successful decision updates the encrypted
checkpoint without rewriting the journal. Replaying an accepted child
returns AlreadyResolved while its row remains. A capacity or duplicate
loss removes the pending row and updates visibility. A later replay without
the row returns Unresolved. Trimmed history may produce a cursor error.

With the experimental transport, noise and signal features enabled, an
accepted option on an incoming creation also triggers waiting ballot
reconciliation in the same transaction. The journal has no Android chat
preview IDs. **Unknown** live acknowledgement routing and how Android
cleans up the late-time branch. Rust leaves that pending row unchanged.
This local operation cannot establish transmission or server acceptance.

**Confirmed in Android 2.26.43.72.** [FZp.BLp](apk/2.26.43.72-poll-late-ack/enabled.txt)
returns true. With a loaded parent, [Fcy.run](apk/2.26.43.72-poll-late-ack/received.txt)
016e..01ce invokes FvX.CxR. The FZp late result 02X.A01 selects
[18U.A0J](apk/2.26.43.72-poll-late-ack/status.txt) with 21, writing A08
even if it logs a downgrade. Fcy then calls 0a2.A09 with reason 23.
[1dX.A0J](apk/2.26.43.72-poll-option-guards/excluded.txt) excludes status
21 from promotion. **Inferred local replay policy.** Rust persists the late
status by generation and journal cursor. PastDeadline repeats after reopen
even if a different earlier time is supplied. A previously accepted child
keeps its original timestamp on conflicting replays.

### Removing an associated option

**Confirmed in Android 2.26.43.72.** For an own DwC with status 21,
[FZp.CwD](apk/2.26.43.72-poll-removal/status-change.txt) 0032..007e
calls [F11.A04](apk/2.26.43.72-poll-removal/refresh.txt) and FZp.A05.
The option deletion appears in another callback.
[0y7.Bfq](apk/2.26.43.72-poll-removal/change.txt) passes false as the first
boolean of FvX.CwA. [0y7.C4R](apk/2.26.43.72-poll-removal/callback.txt)
passes its boolean argument through.
[FZp.CwA](apk/2.26.43.72-poll-removal/remove.txt) requires type 0x89.

* With that flag true and [1xJ.A00](apk/2.26.43.72-poll-displaced/hide-property.txt)
  enabled (0x9416 at least one), offsets 005e..00c8 find the child by
  F1C.A05. [16P.A0D](apk/2.26.43.72-poll-removal/delete.txt) wraps
  [16P.A01](apk/2.26.43.72-poll-option-writes/delete-option.txt) in a
  transaction to remove selected and delivered references and the option.
* Otherwise 00e4..013e loads an own child and checks
  [1dX.A0J](apk/2.26.43.72-poll-option-guards/excluded.txt) for 7, 20 or
  21. [16P.A04](apk/2.26.43.72-poll-option-writes/clear-pending.txt)
  deletes the matching pending row only.

**Inferred Rust mapping.** PollChildRemoval::apply models the first flag
as Revoked based on the removeRevokedOption log. Changed models false.
The caller supplies the callback separately. Saved status 21 takes precedence
over the supplied status. Rust requires an exact retained child, the local
reservation for outgoing children and a unique checkpoint row. The journal,
message mode and ID reservation survive deletion. An eligible removal frees
a slot for a new child and removes that option from future ballot choices.

**Unknown** when a late acknowledgement triggers this callback in production.
Proposal history and notification delivery remain separate.

### Ballot totals after option changes

**Confirmed in Android 2.26.43.72.** [16P.A0D](apk/2.26.43.72-poll-removal/delete.txt)
delegates to [16P.A01](apk/2.26.43.72-poll-option-writes/delete-option.txt).
Its SQL at 0038, 007a and 009c scopes selection, delivery and option deletion
to the parent and option ID. [16P.A0E](apk/2.26.43.72-poll-option-writes/replace-option.txt)
retains the row ID when replacing a duplicate.

**Inferred Rust mapping, offline tested.** Ballots store exact labels.
The automatic checkpoint passes the removed row's label into the ballot
update in the same write transaction. A duplicate winner inherits the
previous selections. Displacement and full revocation drop only the lost
selection. Failed pending rows never contributed choices. Changes preserve
ballot timestamps, including when the last choice is removed, so an older
vote cannot restore the removed selection. Incoming proposals, saved local
acknowledgements and removal callbacks share this logic.

For direct polls, the resolved peer creator selects the incoming tally.
The account creator selects the outgoing tally even for a proposal from
the peer. Group tallies use the incoming creator contact. Group index
recovery can identify older voters only from retained events. Counts for
unrecoverable legacy voters remain untouched. This change applies on future
mutations and does not reconstruct previously deleted option rows.

## Poll option controls

**Confirmed for Android 2.26.43.72.** The [retained methods](apk/2.26.43.72-poll-controls/)
show two separate decisions. Eeb.A00 rejects chat type 21. For creators
it protects the correct answer and selects property 0x9363 for originals
or 0x9364 for additions with a child. Participants need property 0x9366,
a child and membership in the account's option set. Eeb.A01 checks for
any eligible addition on an active, unexpired parent with over two options.

DGm.A03 at 00b2..011e filters the editor's two exclusion sets before
counting. EWt.A04 can relax the minimum. At 0190..01d8 the row also
needs a nonblank label, an open deadline and Eeb.A00 eligibility.
Originals require the EWt.A05 and DE7.A0B edit conditions.

FZp.CwC at 0184..01aa in [the insert path](apk/2.26.43.72-poll-conflicts/insert-option.txt)
uses FZp.A00. Both this helper and Eyh.A00 use 2LE.A0H to get the
account LID. In 16P.A0F at 00d4..0178 the loader uses contributor
matches to build the set of owned option IDs.

**Inferred Rust mapping.** PollControls::read projects a retained creation
and matching checkpoint in Android loader order. The caller supplies runtime
flags, state, clock and excluded IDs. New local proposals require the
account LID. A phone number alone returns MissingContributor. Existing
rows are unchanged, so older phone-keyed additions may lack an ownership
match. This read does not remove rows or send anything.

**Unknown.** Live property values, exact rendering order and handling
of unresolved foreign candidates outside the stored snapshot remain unverified.

## Poll loader order

**Confirmed for Android 2.26.43.72.** [16P.A0F](apk/2.26.43.72-poll-controls/load.txt)
at 00d4..0148 partitions the output of [Eyh.A01](apk/2.26.43.72-poll-visible/visible.txt).
An unresolved contributor option becomes a separate candidate for the local
sender and disappears for another sender. Neither contributes to the loaded
option count. Originals keep their order. The [sort methods](apk/2.26.43.72-poll-visible/targets.json)
show Eyh selecting FgZ cases 44 and 45. Fez case 32 compares F1C.A06 then
F1C.A02 ascending with null first. The [column writer](apk/2.26.43.72-poll-incoming/insert-option.txt)
identifies A02 as option_sha256. [18c.A00](apk/2.26.43.72-poll-image-votes/digest.txt)
uses padded Base64 without wrapping. The comparator therefore uses encoded text.
07Z.A15 appends sorted additions to originals.

**Inferred.** PollControls projects visible and pending IDs without modifying
storage. It uses the current contributor LID mapping for sender locality and
encodes the retained digest for sorting. Exclusions affect removable IDs only.

**Unknown.** Android alias resolution for older phone-keyed pending rows and
subsequent screen-specific ordering have no live comparison.

### Controls after edits

**Confirmed, Android 2.26.43.72.** [16C.A00](apk/2.26.43.72-poll-edit-time/poll-edit-manager.txt)
0ba4..0c16 keeps surviving originals and separately added choices.
[EYm.A00](apk/2.26.43.72-poll-creator-edit/rules.txt) 018c..0202 walks
originals in order. [DGm.A03](apk/2.26.43.72-poll-controls/) 00b2..011e
counts the remaining editor rows after exclusions.

**Inferred Rust mapping.** The creator check and removal controls now
share the [results replay](poll-votes.md#results-after-edits). The saved
creation still identifies the poll. Replay filters an in-memory copy of
the rows, so a later creator edit cannot restore a removed choice. The
editor minimum applies after replay and caller exclusions. See [pending choices after edits](#pending-choices-after-edits) for local writes.

**Verified offline.** The creator fixture reopens an addable poll after
a journal page boundary and an edit. Original IDs 2 and 3 and an accepted
addition remain. Excluding one of those three disables further removal.
Deletion invalidates both readers. **Unknown** live editor behavior.

### Pending choices after edits

**Confirmed, Android 2.26.43.72.** [16C.A00](apk/2.26.43.72-poll-edit-time/poll-edit-manager.txt)
0ba4..0c16 filters originals and preserves separate additions.
[FZp.Cw9](apk/2.26.43.72-poll-option-ack/poll-option-ack.txt) 00c4..017c
checks child identity, 0466..0486 handles displacement and 0558..05dc
marks an accepted pending option. See [acknowledgement](#option-acknowledgement).

**Inferred local behavior.** Preparation, saving and acknowledgement replay
supported parent edits before deciding capacity. Pending and accepted
children keep their row IDs. Removed labels stay reserved under the same
trimmed-name comparison because a recycled label could inherit earlier
votes. Acknowledgement applies to the surviving rows and maps replacement
or displacement indices back to the original checkpoint before updating
ballots. The encrypted checkpoint keeps all original rows for comparison
with the authenticated creation. During this local acknowledgement,
waiting votes cannot resolve through a removed original. Changes to the
child itself, parent deletion or revocation still block resolution.

**Verified offline.** A pending child created before an edit fills a freed
slot at limit three after restart. An earlier second acknowledgement
displaces the first addition at stored index 3. Reopening and replaying
leaves visible IDs 1, 3 and 16. Deletion then prevents replay.

**Unknown** live ordering and native reuse of removed labels. See [incoming proposals after edits](#incoming-proposals-after-edits).

### Incoming proposals after edits

**Confirmed, Android 2.26.43.72.** [16C.A00](apk/2.26.43.72-poll-edit-time/poll-edit-manager.txt)
0ba4..0c16 preserves additions and filters original rows. Etx.A03 limits
the option count to 12. [FZp.CwC](apk/2.26.43.72-poll-conflicts/insert-option.txt)
0212..0258 compares duplicate timestamps and 0338/0454 handles displacement.

**Inferred Rust mapping.** The receiver reads the retained original positions
and creation from the same authenticated parent. Both the initial 12-choice
test and the configured limit use surviving originals. The automatic inbox
checks the complete creation against the saved row names and hashes. It
maps replacement and displacement positions back to checkpoint indices.
Removed original labels remain reserved and cannot resolve waiting votes
when an addition arrives. The caller-supplied snapshot and proposal history
APIs continue to operate on their supplied rows.

**Verified offline.** In direct and group fixtures a full creation refuses a
proposal until one original is removed. The new choice occupies ID 13.
After reopening, an earlier proposal displaces it with ID 14. The removed
original stays in storage for identity checks. **Unknown** live ordering
and native reuse of removed labels.
