# Android status notifications

**Confirmed in Android 2.26.43.72.** [Retained methods](apk/2.26.43.72-status-notifications/targets.json)
and [DiW field 98](apk/2.26.43.72-contact-cards/fields.txt).
DiE.dynamicMethod 0046 lists response key first, original key second and
type third. FOp.CR7 0024..0040 tests all three presence bits. A present
zero is distinct from absence. EBf.forNumber and its initializer map 0 to
unknown, 1 to Add Yours, 2 to reshare, 3 to question answer reshare and
4 to group status reply. DiE.A00 falls back to unknown for unmapped integers.

FOp.CR7 0056..00aa builds two keys through DBb.A0g with the status singleton
and the outer direction. 2p4.getType returns 5, the value tested by 0Dn.A0h.
DxC.A00 resolves each embedded DiT relative to that status context.
FOp.CR7 00d4..0152 attempts to enrich the original from local storage.
The missing-status log at 0120 falls through to construction of the event.

**Inferred local policy.** The message retains its authenticated delivery
chat. Both references belong to the status feed. Rust requires usable IDs
and treats the participant as an unverified claim. A synchronized outgoing
copy keeps the supplied fromMe value. On incoming messages a sender-owned
key refers to another account. For the other author, compare the bare
participant against known account identities in the same namespace. Leave
authorship null when that comparison is unavailable. No
receipt or membership change is triggered.

**Unknown.** Live delivery routes, unknown enum handling before the getter,
identity fallback and status storage on other devices. The offline tests
cover both keys, all enum values, incomplete messages, mixed roots and
synchronized copies. Transmission remains unimplemented.

## Notification writer

**Confirmed in Android 2.26.43.72.** [FOp.AET](apk/2.26.43.72-status-notifications/FOp-AET-status.txt)
001a..002a requires both keys. It writes the response from 1fD.A02 first
and the original from A01 second. Unlike FPo.AET for quoted answers, both
calls to [EfE.A01](apk/2.26.43.72-status-quote-writer/key.txt) supply
F1A.A00 separately from F1A.A01. Each can carry a different participant.
[1Xl.A1Y](apk/2.26.43.72-status-privacy-fetch-callback/argument-flags.txt)
returns one. The comparisons at 0120..0136 and constants at 018a..019a
select [EBf](apk/2.26.43.72-status-notifications/EBf-values.txt)
A01, A04, A03 or A02 for input values 1 through 4. Unsupported values
throw at 019c. The receiver's zero fallback has no corresponding writer case.

**Inferred, offline.** `reactions::status_notification_payload` takes
two resolved status keys with independent optional participants. Rust
restricts both destinations to status using the receiver's interpretation
and limits the encoded envelope to 64 KiB. Round trips check all four
categories with opposite directions and distinct authors and IDs.
The writer rejects Unknown and non-status targets in either slot.

**Unknown.** How callers resolve each participant at runtime, reuse of
previous notification builders, delivery routes and live acceptance.

### Updating an existing notification

**Confirmed, Android 2.26.43.72.** [FOp.AET](apk/2.26.43.72-status-notifications/FOp-AET-status.txt)
0036..0048 copies DiE. The response at 0052..0066 and original at
00c0..00d4 each go through [DBc.A0y](apk/2.26.43.72-status-quote-builder/copy.txt)
on their own prior DiT or the default instance. The two calls to
[EfE.A01](apk/2.26.43.72-status-quote-writer/key.txt) pass distinct
participant inputs. For the [status address](status-interactions.md#quoted-status-writer)
the participant setter is skipped when that input is null, preserving the
old value in that slot. FOp replaces the category at 0142..015e.

**Inferred, offline.** `reactions::update_status_notification_payload`
accepts an existing notification from the same builder. It retains context
and extensions, rejects duplicate known fields and limits both input and
result to 64 KiB. Regression tests swap the two IDs and directions while
changing one participant at a time. The prior values remain unverified
claims. Runtime reuse and live delivery remain unknown.

## Original status row

**Confirmed, Android 2.26.43.72.** [FOp.CR7](apk/2.26.43.72-status-notifications/FOp-CR7.txt)
loads the original into v7 and the response into v9. At 00d4..011c only
v7 supplies the key to A8u.A06 and [8t5.A0f](apk/2.26.43.72-status-notification-row/lookup.txt),
which delegates to 1tj.A0O. The result's AQ5.A0I goes into 1fD.A03.
[AQ5.toString](apk/2.26.43.72-status-notification-row/row.txt) loads A0I
into v4 at 0014 and appends it after `rowId=` at 0048..0058. This corrects
the previous timestamp interpretation. The response slot 1fD.A04 receives
the null initialized at 007c.

**Inferred Rust mapping, tested offline.** The local counterpart is the
journal event ID. At publication, `events --json` can include
`StatusNotification.original_event_id` using the [saved incoming lookup](status-interactions.md#saved-status-lookup).
A response-only match or different author leaves the field absent and
preserves the notification. A multipart original can match the base ID.
Historical events remain unchanged.

**Unknown.** Live notification delivery and cross-device post availability.

## Own status lookup

**Confirmed, Android 2.26.43.72.** [FOp.CR7](apk/2.26.43.72-status-notifications/FOp-CR7.txt)
00d4..00f8 selects the self identity 0EG.A00 for a fromMe original.
[A8u.A06](apk/2.26.43.72-status-quote-lookup/key.txt) checks the direction
at 002e..0038 and normalizes the multipart ID at 0078 before lookup.

**Inferred Rust mapping, offline.** For both notifications and quoted answers
`events --json` can include `original_post_id` for an account-owned original.
The comparison CLI keeps outgoing posts as send checkpoints. The local
reference is the base wire ID generated by `messaging::new_message_id`.
The [local index](#own-status-index) detects duplicate wire IDs. It requires one acknowledged
status record and checks the encoded message destination and ID. Refusals,
uncertain outcomes, another chat and ambiguous status records leave the link
absent. The private request ID stays local. Incoming originals continue to
use `original_event_id`. Neither lookup sends a receipt.

**Unknown.** Android retention after expiry and availability of posts made
on other devices. A historical match establishes no current visibility.

### Own status index

**Inferred local implementation, offline.** Android 2.26.43.72
[1tj.A0O](apk/2.26.43.72-status-quote-lookup/read.txt) selects by UUID
and sender. Rust scopes this index to the account's own posts.
The first lookup on a store handle pages through message keys and reads
send headers. A unique ID maps to a checkpoint key. Duplicates stay
ambiguous. Subsequent hits recheck the selected record and encoded frame.
Misses need no checkpoint scan while the index is warm.

A send checkpoint write, deletion or generation change evicts the index.
The store serializes writers and never caches an index built after a send
mutation in the same transaction. A rollback therefore costs a rebuild.
Closing the handle discards the index. Memory grows with distinct local
status IDs, and rebuilding still costs a scan of send history.

**Observed locally, 2026-12-13.** In one debug run of
`own_status_index_survives_rollback_and_rebuilds_after_delete_and_reopen`,
512 unrelated send rows with 4 KiB synthetic strings plus one status
took 321 ms for the cold key lookup and 58 microseconds on average for
ten warm key lookups. Each timing includes a store transaction. Frame
validation and full notification projection are outside this measurement.
