# Status context

Android 2.26.43.72. Extract class methods with xtask apk-smali and
--signatures. Reproduce field numbers using xtask apk-proto-fields.

**Confirmed.** [DiB.dynamicMethod](apk/2.26.43.72-spoilers/status-context.txt)
maps 60 to rankingVersion, 69 to statusAudienceMetadata and 79 to
posterStatusId. [F2g.A05](apk/2.26.43.72-status-context/reader.txt) at
2730..277e copies present version and poster values to AQc.A09 and A0D.
[F2d.A05](apk/2.26.43.72-status-context/writer.txt) writes those fields
at 06c8 and 0882. [DeO.dynamicMethod](apk/2.26.43.72-status-context/audience.txt)
maps fields 1 through 4 to type, list name, list emoji and organization ID.
[EB9.forNumber](apk/2.26.43.72-status-context/numbers.txt) and
[its initializer](apk/2.26.43.72-status-context/values.txt) assign 0 to
unknown, 1 to close friends, 2 to custom list and 3 to organization.
F2g falls back to unknown on unrecognized codes. At 277e..282e it checks
for close friends or custom list and gate 0x4664 before storing list data.

**Offline implementation.** The private events reader stores audience
declarations on status broadcasts independently of display eligibility.
No membership, ranking or access decision follows from these fields.
A malformed audience leaves an independently valid ranking version intact.
Older event JSON can omit status_context. Debug output redacts both records.

**Regression.** [Status layouts](status-previews.md) can carry DiW.130
alongside DiW.6 and optional DiW.35. The generic single-root check lost
DiW.6 field 17 when a layout was present. Only after validation of the
status route and unique text and layout fields does Rust read the text
context directly. Ordinary chats still reject the extra layout. Tests
cover field order, selection, forwarding, reshare overrides, quoted
questions, private JSON replay and suppression on spoilers.

**Unknown.** Organization-specific display, runtime gate values, other outbound
status construction and live behavior remain unverified.

## List metadata setting

**Confirmed in Android 2.26.43.72.** [F2g.A05](apk/2.26.43.72-status-context/reader.txt)
27ac..282e admits EB9.A01 and A02 to a Boolean check before copying the
name and emoji into 9zJ. [EfR.A01](apk/2.26.43.72-spoilers/status-flags.txt)
054e..062c repeats the category and property checks before writing status
list fields. [00E.A14](apk/2.26.43.72-status-audience/audience-setting.txt)
passes a null override to A0D. The packaged [08Y.A0M map](apk/2.26.43.72-status-audience/audience-default.txt)
boxes false in v1 at 0000..0016 and uses that value for 0x4664 (18020)
at 1282..1294.

**Inferred Rust mapping, tested offline.** At publication, a settled value
of one enables the list branch for Close Friends and Custom List.
`events --json` includes `status_context.audience.list_metadata_applied`
alongside the original fields. A pending query, missing value or zero
leaves it false. Organization and unknown categories skip this branch.
The regression reads back earlier and later decisions after reopening
the journal. Old records can omit the decision. No membership or access
decision follows from it.

**Unknown.** Live property precedence, organization-specific handling and
the final Android display.

## Text status writer

**Confirmed, Android 2.26.43.72.** [F2d.A05](apk/2.26.43.72-status-list-writer/status-list-writer.txt)
06a4..06cc writes a present ranking version independently. At 06cc..06f6
type 4 or [AQc.A0H](apk/2.26.43.72-status-list-writer/status-list-eligible.txt)
leads to property 0x4a82 (19074). The [08Y.A0M map](apk/2.26.43.72-status-audience/audience-default.txt)
sets it to false at 1214..1226. With the setting enabled, 0716..0796
initializes [the category](apk/2.26.43.72-status-list-writer/status-list-kind.txt)
to Close Friends. For an [available record](apk/2.26.43.72-status-list-writer/status-list-local.txt),
[9zJ](apk/2.26.43.72-status-list-writer/status-list-fields.txt) stores
name in A02 and emoji in A00. Only a nonempty [name](apk/2.26.43.72-status-list-writer/status-list-name.txt)
switches to Custom List. Emoji is independent. With no local record,
0cca..0d12 checks 0x469d before consulting string settings 0x5f83 and 0x5f84.

**Inferred mapping, offline.** The private JSON status object for
`lab-transport --message` accepts optional `ranking_version` and
`list_metadata` on text posts. For example, `"list_metadata":{"name":"Team","emoji":"🏃"}`
requests a Custom List label. An empty object requests Close Friends.
An explicit object represents an eligible local record. The encoder refuses
the label unless settled property 19074 equals one. Only the existing
`audience` selects recipients. These fields are visible to recipients.
The regression checks unchanged plain bytes, explicit zero, disabled
settings, emoji-only and whitespace names, exact encoded fields and
decoding through the incoming status reader.

**Unknown.** Native list selection, fallback string settings, poster ID
generation and live acceptance. Rust does not infer a list from recipients.

## Image status writer

**Confirmed, Android 2.26.43.72.** The [DiL descriptor](apk/2.26.43.72-media-image-ingress/image-descriptor.txt)
identifies contextInfo and viewOnce. Running `xtask apk-proto-fields` for
`LX/DiL;` resolves them to 17 and 25. The [FWi.A00 status image reader](apk/2.26.43.72-spoilers/status-image.txt)
reads DiL.contextInfo at 05ca as DiB, the same context type built by
[F2d.A05](apk/2.26.43.72-status-list-writer/status-list-writer.txt).

**Inferred Rust mapping, offline.** A private JSON image status keeps
`status.text` empty and accepts the same `ranking_version` and
`list_metadata` as a [text status](#text-status-writer). Rust checks the
list setting before upload, then appends field 17 to the returned image
message. The cached upload stays context-free. With no context requested
the original bytes pass through unchanged. Only a single unwrapped image
with no previous context or view-once field qualifies for insertion.

The cached-upload fixture checks repeated preparation, exact zero-version
bytes, preservation of unrelated fields, disabled and enabled lists, unchanged storage
and rejection of ambiguous or truncated payloads. **Unknown.** Live
acceptance and recipient rendering of these metadata fields on image posts.

## Group status context

**Confirmed, Android 2.26.43.72.** The [DiB descriptor](apk/2.26.43.72-spoilers/status-context.txt)
names isGroupStatus at 029c. Running `xtask apk-proto-fields` with
`--class 'LX/DiB;'` resolves field 66. [F2g.A05](apk/2.26.43.72-call-context/parse.txt)
298e..29a4 passes a true declaration to [AQc.A0E](apk/2.26.43.72-group-status-context/group-status-marker.txt),
which writes A0N. [ABc.A02](apk/2.26.43.72-group-status-context/group-status-chat.txt)
requires that bit and a [chat type check](apk/2.26.43.72-group-status-context/group-status-jid.txt).
[ABc.A03](apk/2.26.43.72-group-status-context/group-status-category.txt)
also accepts the separate [broadcast path](apk/2.26.43.72-group-status-context/group-status-broadcast.txt).

**Inferred Rust mapping, offline.** A group chat with one outer DiB.66
equal to one exposes `status_context.is_group_status` in `events --json`.
The chat and participant remain those of the group delivery. A marked
extended text can also carry a unique DiW.130 layout in either order.
False, malformed, duplicate and nested markers cannot enable the layout.
Spoilers suppress the projection. Older events omit the marker.

**Confirmed, same build.** [F2d.A05](apk/2.26.43.72-status-list-writer/status-list-writer.txt)
07de..0886 also checks ABc.A03, own authorship and property 0x732b
before calling 0kk.A06 for posterStatusId. Static inspection of 0kk.A06
and A0C shows a locally persisted secret input. Rust preserves received
poster IDs and has no equivalent producer.

**Unknown.** Group status sending, specialized chat types, live delivery,
and Android presentation of a group layout.

## Broadcast age window

**Confirmed, Android 2.26.43.72.** [0wZ.A0I](apk/2.26.43.72-status-age/status-age-insert.txt)
0028..0074 enters the status expiry check for [chat type 5](apk/2.26.43.72-status-age/status-age-chat.txt),
the [status broadcast](apk/2.26.43.72-status-notifications/2p4-getType-status.txt).
[0bd.A0R](apk/2.26.43.72-status-age/status-age-check.txt) 0096..00bc
compares [9Lr.BCW](apk/2.26.43.72-status-age/status-age-time.txt), the
message timestamp, with [08q.A00](apk/2.26.43.72-status-age/status-age-clock.txt)
minus 86,400,000 ms. Equality survives the comparison. Earlier code has
a separate [type 7](apk/2.26.43.72-status-age/status-age-special.txt)
campaign branch. This check alone establishes no group status lifetime.

**Inferred Rust mapping, offline.** `events --recent-statuses` counts
incoming status broadcasts in the consumer's next batch. Add `--json`
for private message records. The limit applies before filtering. The
command leaves the cursor unchanged and sends no receipts. It uses one
[status clock](#status-clock-selection) reading per batch.
It excludes missing, nonpositive and future timestamps, view-once
messages and shorter disappearing timers at or beyond their deadline.
The local observation time cannot make an old post fresh.

**Unknown.** Campaign eligibility and group
status expiry. The age check alone cannot establish present visibility.

## Poster revocations

**Confirmed, Android 2.26.43.72.** In the [retained trace](apk/2.26.43.72-status-revoke/),
FWh.CR9 (001a..0062) requires a present type matching ECd.A0T
(REVOKE, zero in ECd.<clinit> 0000..0014). It reads the key and poster
at 0092..010c. Ev6.A01 (0434..04b8) compares the sender with the
original poster, including identity mapping through A8u.A01. The mismatch
branch explicitly rejects a different poster. F17.A03 (0108..0164,
028a..02c0) looks up stored posts including parts. ATx.BeG checks
revocation before allowing a reply.

**Inferred Rust mapping, tested offline.** Accept a single incoming
status@broadcast post with a resolved saved ID, explicit sender-owned key,
broadcast remote and empty or absent embedded participant. Compare the
authenticated sender against the decrypted original route using bare
identity or a stored authenticated phone/LID pair. An ID alone is insufficient.
The update and a checkpoint keyed by the original event ID commit together.
The recent view consults that checkpoint across journal pages. New quote
lookups skip revoked originals. Existing events and their links remain
historical. The regression test covers rollback, reopen, duplicate delivery,
wrong poster and route, missing type and an unowned key.

### Multipart revocation lookup

**Confirmed, Android 2.26.43.72.** [F17.A03](apk/2.26.43.72-status-revoke/status-revoke-store.txt)
at 0124..012c computes the base. The branch at 027a..02bc looks up
that key first and retries with the original ID only after a miss and
a positive part test. [F2a.A01 and A02](apk/2.26.43.72-status-ack-async-edit/wire-key.txt)
both use the first `__part__` at an index greater than zero. Neither
requires a numeric suffix.

**Inferred Rust mapping, offline.** A saved inbox marker counts as a hit
even if the post is already revoked or fails sender validation. This prevents
a second delivery from revoking a different row. The update carries the
resolved journal ID. The two-row regression uses repeated markers and
checks the exact fallback, base precedence and replay after revocation.

**Unknown.** Live key variants, part assembly and native retention. No live status was sent or revoked.

### Revocation before arrival

**Confirmed, Android 2.26.43.72.** The [retained methods](apk/2.26.43.72-status-orphan/)
separate legacy orphans from poster-bound revocation records. ADn.A01
0072..008c logs the legacy case when both poster and post are unresolved.
At 058c..0596 a resolved poster reaches ADn.A03, which calls ADn.A02
inside a transaction. With 0cM.A07 enabled, ADn.A02 003c..0066 writes
a type-5 record carrying the poster and target ID. 1vq.A04 queries
status_orphan by parent_key_id, parent_sender_user_jid and type 5.
1tj.A0e 01c4..021c checks for this record inside the insert transaction
and takes the early completion path on a match.

**Inferred Rust mapping, offline.** For a validated incoming revocation
with no original inbox marker, save a checkpoint by bare authenticated
poster and raw target ID. A late status checks its ID and, for a part,
the base ID. The extra base check follows the multipart lookup convention.
Matching content never becomes a new message in the journal. The journal
retains opaque placeholders for the two deliveries, and the late post's
marker blocks reprocessing. The encrypted capture is unchanged. Tests
cover rollback, reopen, redelivery, different posters and unrelated IDs.

**Unknown.** Native gate rollout, poster alias changes, legacy orphan
resolution and live multipart ordering. Rust requires the same bare
identity for an early revocation.

### Pending revocation retention

**Confirmed, Android 2.26.43.72.** In the [cleanup trace](apk/2.26.43.72-status-retention/),
FK1.Brp 0ede..0ee6 loads 0xa4cb800 (172,800,000 ms). The first delete
excludes type 5. At 0f40..0f8c it subtracts the same interval from a
fresh clock reading and deletes type 5 rows with timestamp strictly below
the cutoff. A record exactly 48 hours old survives this pass. The clock
helpers 2L9.A01 for cleanup and 2LE.A02 for [ADn.A02](apk/2.26.43.72-status-orphan/status-orphan-write.txt)
both call 08q.A00.

**Inferred Rust mapping, offline.** The local maintenance worker checks
daily while connected or at disconnected catchup, independently of the
poll property. An account check, paged deletion and schedule update share
one transaction. Pending records use the status clock. Duplicate records keep their first timestamp. Older true flags
start their window on first migration because their insertion time is
unknown. Cleanup never removes journal events, late-post rejections or
revocations already bound to an event. Tests cover the strict cutoff,
multiple pages, account mismatch, transaction rollback and legacy migration.

**Unknown.** Exact Android scheduling and live timing. Expiration occurs on a cleanup pass.

### Status clock selection

**Confirmed, Android 2.26.43.72.** The [clock trace](apk/2.26.43.72-status-ntp/)
shows 08q.A00 0000..0040 preferring nonzero NTP baseline A03, then
server baseline A04, then wall time minus saved server difference.
08q.A01 0012..0028 installs wall plus signed NTP offset minus elapsed
realtime. The constructor 0046..0098 restores an existing offset only
for a positive saved wall time with absolute age below 86,400,000 ms.
The getter does not repeat this age check.

**Inferred Rust mapping, offline.** A host can supply a fresh signed
millisecond offset using `clock::record_ntp_offset`. Linux and Android use
suspend-aware elapsed time. For a different process epoch, store opening
supplies the wall and elapsed pair for cache admission. Without elapsed
time the status clock falls back to confirmed server time or local time.
Both the recent broadcast view and pending revocation maintenance use
this clock. Historical stanza estimates do not set it. The separate
server clock used for token scheduling is unchanged. `clock-inspect`
reports `status_ntp_active` separately from server clock provenance.

**Unknown.** Live synchronization and
Android process lifetime equivalence across multiple store opens.

### NTP acquisition

**Confirmed, Android 2.26.43.72.** The [retained trace](apk/2.26.43.72-ntp-client/)
shows EYi.A00 0022..0064 checking six hours since a successful sync.
0090..0132 selects the Android NTP resource or 2.android.pool.ntp.org,
UDP port 123 and a 20 second timeout. Ezv allocates 48 bytes.
EYi.A00 013a..0256 writes version 3 client mode and a transmit timestamp
at byte 40, then checks the echo at byte 24. Fbo.A00 rounds the unsigned
fraction and uses the high seconds bit to select the era. EYi.A00
02e0..0408 uses receive and transmit times at bytes 32 and 40.
The offset is half the sum of receive minus originate and transmit minus
destination, truncated toward zero. A missing timestamp can leave just
one difference. 8t2.A14 subtracts its second argument from its first.
040c..0488 checks property 2225 when both server and device clocks differ
from the estimate by more than one day.

**Inferred Rust mapping, loopback tested.** Run `clock-sync` on an existing
Linux or Android store. The optional `--server` replaces the pool hostname.
This explicitly performs DNS and UDP outside WhatsApp. A successful sync
saves the offset and process-scoped guard together. The CLI prints
`"updated"` or `"recent"`. The guard is scoped to one store and process.
Separate CLI processes can each make a request. The Rust client uses
connected UDP, requires a complete server header with synchronized leap
state and stratum 1 through 15, and applies the day bound by default
when the property is unavailable. These are local choices. Correlation
does not authenticate NTP. The loopback test rejects a mismatched echo,
then accepts a correlated reply and checks the guard after reopening.

**Unknown.** Installed system configuration,
live server compatibility and the effective property on a given device.

### Periodic NTP scheduling

**Confirmed, Android 2.26.43.72.** The [scheduler trace](apk/2.26.43.72-ntp-schedule/)
shows Eoc.A05 003a..004e testing property 170. When enabled it cancels
the alarm, schedules named work with 43,200,000 and 21,600,000 ms
(0098..0104), then calls Djl.A00 (0274..0286). Km7.A01 0000..0098
distinguishes period and flex. When disabled, Eoc.A05 01ce..020a cancels
the named work. At 0258..0270 the alarm starts at elapsed time plus
12 hours and repeats inexactly at 12 hours. Eoc.A08 002c..0040 dispatches
the alarm to Djl.A00. Both Djl.A00 0060..006a and NtpSyncWorker.A0D
0018..001e call EYi.A00. Its six-hour guard applies to both routes.

**Inferred Rust mapping, offline and loopback.** `listen --ntp-server HOST`
opts in to UDP port 123 while the listener runs. Without the flag the
listener makes no NTP request. The library future is `clock::run_ntp_schedule`.
An absent property selects the alarm path. The worker path starts immediately
and uses the six-hour first delay followed by twelve-hour intervals.
The alarm path starts at hour 12. Missed intervals coalesce. The listener
drops the timer and any outstanding exchange on exit. Sync failures leave
the listener running. Account ownership is checked before acquisition and
again before committing the offset and guard. A loopback test replaces the
account while the response is outstanding and checks that neither record
is written. Offline tests exercise both schedules and cancellation.

### Restart and missed periods

**Confirmed, Android 2.26.43.72.** In the [period calculation trace](apk/2.26.43.72-ntp-period/),
MDJ.A05 004c..0074 passes the work name and policy to MW2. Km7.A00
0020..005e passes period count, enqueue time, initial delay, flex and
interval to LbA.A00. On its ordinary periodic path without override or
backoff, 0068..008a adds initial delay plus interval minus flex to the
first enqueue time. Later periods use enqueue time plus interval
(008a..0090). FKB.onDailyCron 0042..00b6 reads the NTP initialization
timestamp and clears counters. That timestamp alone does not identify
the next deadline.

**Inferred Rust mapping, offline.** One encrypted schedule per account
stores a deadline and mode. Elapsed time takes precedence within a process.
On reopening in another process, the remaining wall delay is bounded by
one period and reanchored. Claiming a due interval advances the deadline
before UDP. An interrupted attempt can therefore miss one interval.
After a long gap, alarm mode keeps its phase and work mode starts a full
interval from the new claim. Replacing the account or changing mode
starts a separate schedule. The host is supplied on each opt-in invocation.

`clock-inspect` reports `ntp_schedule` as `absent`, `waiting`, `due` or
`mode_changed`. Inspection leaves saved work untouched. A pending deadline
does not imply a running process. Tests cover reopen around the first
deadline, multiple missed intervals, repeated claims, clock shifts,
rollback, mode changes, ownership and cancellation.

**Unknown.** Exact OS dispatch, scheduling overrides, native replacement
policy and live property values. Rust does not install a background
service. Due work resumes only with an opted-in listener.

## Text status presentation

**Confirmed, Android 2.26.43.72.** [FWj.CR9](apk/2.26.43.72-status-previews/reader.txt)
003c..004c retains the original extended text in v3 and keeps the display
copy in v16. [StringUtils.A0F](apk/2.26.43.72-spoilers/status-limit.txt)
limits that copy to 65536 code points. The containment check at 00de
reads v3. The constructor at 024a receives v16.

At 01c6..0212 the reader checks presence separately for each color
and the font. [Di6.dynamicMethod](apk/2.26.43.72-status-previews/extended.txt)
identifies fields 7 and 8 as fixed32 ARGB colors and 9 as the font.
A missing font skips assignment. [ECJ.forNumber](apk/2.26.43.72-spoilers/ECJ-forNumber.txt)
recognizes 0 through 8 and returns null outside that range. FWj.CR9
0202..0206 then selects [ECJ.A07](apk/2.26.43.72-spoilers/ECJ-values.txt),
the zero-valued sans serif font.

**Inferred Rust mapping.** Only a status broadcast or an extended group
message with the outer status marker gets the fallback for an unknown
integer. This includes questions and context-marked spoilers. Generic
quote decoding and ordinary chats continue to omit unknown fonts.
Concealment still takes priority over visible question and link rendering.

**Verified offline.** The journal projection checks the 65536-byte
envelope limit in signal::payload_fields before decoding extended text.
Consequently no accepted UTF-8 body can exceed the display limit. The
fixture accepts exactly 65536 encoded bytes for ASCII and supplementary
text, preserves the body, and rejects one extra byte. Font tests cover
all nine values, absence, unknown values, both colors and route selection.
**Unknown** whether Android protobuf parsing keeps the presence bit for
an unknown font integer before the reader and how the UI renders it.

## Current journal display

**Confirmed static, Android 2.26.43.72.** [0bd.A0R](#broadcast-age-window)
compares the timestamp with the status cutoff. [Ev6.A01](#poster-revocations)
distinguishes the original poster from other senders. The committed
status revocation checkpoint remains authoritative for that event.

**Local policy, offline.** `recent_status_page` uses one store snapshot
for the requested page and later updates. The CLI reads the status
clock in that same snapshot. The limit applies to original events.
The reader tracks eligible posts in page order, then checks subsequent
events in groups of 64 until the snapshot ends or no candidates remain.
A clear removes earlier messages in that chat. Deletion, revocation or
editing suppresses the original body. Matching uses the chat, direction,
ID and incoming broadcast poster without the device suffix. Missing
poster information on a removal suppresses ambiguous matches. Alias
resolution belongs to the event producer.

The single-event reader requires the supplied envelope to equal the
retained event at its cursor. A trimmed cursor produces a store error.
Neither reader acknowledges events or sends receipts. The raw journal
is still historical. The scan can grow with the retained history after
the selected page. Live availability and remote deletion are unknown.
