# Media album membership

**Confirmed in Android 2.26.43.72.** [Retained methods](apk/2.26.43.72-album-links/).
DiW field 35 contains DiV, whose field 10 carries a DiF association.
DiF.dynamicMethod at 0046 assigns the enum, DiT parent key and signed
message index to fields 1, 2 and 3. F9H.isInRange calls 18l.forNumber.
Its switch maps 1 to A08, named MEDIA_ALBUM by 18l.<clinit> at 0018.
Ey1.<clinit> pairs it with 1wm.A09. FQv.C9P writes the parent key into
DiF before attaching it to DiV. DiT fields 1 through 4 are remote JID,
fromMe, message ID and participant.

FZm.ACi declines to create a relationship when the parent's local row ID
is -1. Otherwise it constructs FMx with that row ID and 1wm.A09. FZm.Bfn
conditionally writes an index computed from a long plus 29 modulo
2147483647. This does not establish display order.

**Inferred and tested offline.** Rust treats fromMe as relative to the
media author and requires true. Ordinary images and videos with a single
outer context can receive a private `Media.reference.album` in the event
journal. The enclosing message supplies the chat and author. Embedded
remote and participant values can veto the link. They cannot redirect
the lookup. A direct inbound remote may match an account identity.
Group lookup uses the authenticated participant. Synchronized copies
require the local account and matching wrapped destination.

A decrypted, non-disappearing [album header](collections.md) must already
be available. A missing or inconsistent association leaves media standalone.
The optional field is omitted on serialization when absent. The link never
selects a download or authorizes a send. Existing sealed references still
control media access. Rust struct literals for MediaReference now require
the album field. Set it to None for outgoing references.

**Unknown.** Live Android behavior for late parents, alias changes, item
order outside the loaded list and deleted children. No mutation of prior events or album sending.
Tests use independently encoded association fields, reopen the store,
replay each child and check access through its original media selector.

## Loaded album assembly

**Confirmed, Android 2.26.43.72.** [FZm.CxT](apk/2.26.43.72-album-assembly/eligible.txt)
requires F3O.A02 or A04. [FOu.CR7](apk/2.26.43.72-media-dimensions/video.txt)
001e..003a creates [9JT](apk/2.26.43.72-album-assembly/gif.txt) for GIF playback.
Its type 13 maps to gif at F3O.A00 0034..003c and 010e, failing the video
comparison. FZm.CxS delegates chat and author checks to 7vc.A00 and A01.
[FZm.Cw8](apk/2.26.43.72-album-assembly/insert.txt) 0096..010e inserts
into a loaded list before the first strictly greater 18U.A0l signed long.
Equal keys retain arrival order. The [constructor](apk/2.26.43.72-album-assembly/defaults.txt)
initializes this field to -1. The two counters at 0074..0092 and 0110..0128
are incremented by child type.

**Implemented offline.** AlbumView.assemble takes already linked messages
from one account. It checks header ID, chat, direction and sender contact,
keeps the first eligible occurrence per child ID and returns observed counts.
Use a common -1 to preserve input order when Android local keys are unavailable.
The transmitted index loses information under Bfn and is never used for sorting.
New links reject duplicate DiF or parent objects locally to prevent protobuf
merging. GIF playback remains ordinary standalone media. **Unknown.** Other native
ordering paths, alias reconciliation, unloaded lists and late parent repair.

## Local album order and removals

**Confirmed, Android 2.26.43.72.** [0xT.A0A](apk/2.26.43.72-album-order/insert.txt)
02bc..0314 names 18U.A0k as _id and 18U.A0l as sort_id. A positive
requested row supplies an unset (-1) sort ID. At 0318..0346 a positive
sort ID, [18U.A0Z](apk/2.26.43.72-album-order/preserve.txt) or 18U.A0a
preserves the value. A0Z checks values below -1 and the 0x100000 bit
through A0h. A0a delegates to 0Dn.A0a for chat type 21. At 0350..0394
a negative insert result or conflicting explicit ID fails. Otherwise the
ordinary branch copies the inserted row ID and updates sort_id at 039a..03de.
This explains the loaded list comparison in FZm.Cw8.

**Implemented offline.** android_sort_id evaluates those inputs. Rust journal
cursors are local positions. They cannot recover a different database's IDs.
AlbumView.from_journal orders supplied linked events by the full unsigned
cursor, scopes by header account and generation, and reconciles matching
deletions, revocations and chat clears. A removed header yields no view.
The caller must supply complete history, including removals. This read-only
local policy does not rewrite stored events or infer missing declarations.

**Unknown.** Exact Android deletion timing, alternative insertion paths,
late header reconciliation and alias changes.

## Late headers in a local journal

**Confirmed, Android 2.26.43.72.** [FZm.ACi](apk/2.26.43.72-album-links/FZm-ACi.txt)
skips the relationship when the parent lacks a saved row. [FZm.CxS](apk/2.26.43.72-album-assembly/scope.txt)
checks the chat and author. **Unknown.** Whether Android revisits a child
after a later header commit.

**Local policy, tested offline.** When no decrypted parent is available,
an otherwise eligible non-expiring image or video can retain a pending
parent ID and index after the same association and address checks.
MediaReference.album remains absent. AlbumView.from_journal requires a
later non-expiring album header from the same account, generation, chat,
direction and sender contact. Clears, deletions and revocations still apply.
The unscoped assemble helper ignores pending declarations. Existing events
without that field stay standalone. Neither the sealed selector nor the
original event changes. Tests reopen direct and group stores before and
after header arrival and compare the original event.

## Album counter callbacks

**Confirmed, Android 2.26.43.72.** [1fu.A01](apk/2.26.43.72-album-counts/load.txt)
0046..00a6 loads image_count and video_count into 18i.A00 and A01.
Expected counts use separate nullable fields A02 and A03.
[FZm.Cw8](apk/2.26.43.72-album-assembly/insert.txt) 002a..0092 sets
parent bit 0x800 on first insertion. Property 0x3a29 controls first-list
initialization. Later additions insert in stable sort order if loaded.
F3O.A02 recognizes image types 1, 25, 57 and 42. F3O.A04 compares
[F3O.A00](apk/2.26.43.72-album-assembly/types.txt) with video, reached
at 0122 by types 3, 28 and 43. GIF playback is excluded.

[FZm.Cw7](apk/2.26.43.72-album-counts/remove.txt) 0020..0066 uses
[FgF.invoke](apk/2.26.43.72-album-counts/match.txt) case zero to compare
message row IDs. Even a missing child continues to 0066..00ba, where a
known type decrements its signed counter with a zero floor. At 00bc..00e6
two zero counts clear bit 0x800 and return true. Otherwise the result
is whether a type was supplied. The return value cannot prove removal.

**Implemented offline.** AlbumState models individual callbacks with supplied
local rows and flags. AlbumView.remove_member instead handles scoped journal
keys idempotently, changing only the borrowed view. Neither rewrites the
sender declarations. **Unknown.** Live property values and callback timing.

## Stored album counts

**Confirmed, Android 2.26.43.72.** [1fu.A00](apk/2.26.43.72-album-store/album-write.txt)
0020..007e writes the parent row ID, two Long counters and two nullable
Integer expectations to message_album. The call at 008c uses mode 5 and
throws on result -1. [1fu.A01](apk/2.26.43.72-album-counts/load.txt)
0018..00a6 filters on the parent row ID and skips assignments on a miss.
[0MQ.A03](apk/2.26.43.72-album-store/album-null.txt) checks isNull before
getInt, preserving explicit zero. No caption, flags or list are assigned.

**Offline implementation.** StoredAlbum models these five columns in memory.
The Rust header keeps unsigned wire words, so Java signed words round-trip
bit for bit. **Unknown.** Whether live albums ever contain high-bit counts.
Database execution and failure handling remain outside these conversions.

## Revoked album members

**Confirmed, Android 2.26.43.72.** [J3t.getRevokedAlbumMessages](apk/2.26.43.72-album-revoked/revoked.txt)
returns [18i.A0w](apk/2.26.43.72-album-revoked/second.txt), the second list
of the pair. [18i.A0v](apk/2.26.43.72-album-revoked/first.txt) reads the
first. Both default to empty lists. [FZm.Cw8](apk/2.26.43.72-album-assembly/insert.txt)
012c..0158 copies the second list for a 1f0 child, appends it without a
sort or lookup, and stores the pair with the first list unchanged or empty.
This branch skips media counters. [FZm.Cw7](apk/2.26.43.72-album-counts/remove.txt)
0028..0066 removes from the first list and carries the second forward.

**Offline implementation.** AlbumState.append_revoked preserves callback
multiplicity. AlbumView.from_journal projects only keys of eligible members
in the same account generation and author scope. The first active revocation
cursor orders each distinct key. A local deletion suppresses the key.
These are local replay choices. **Unknown.** Native callback ordering across
restarts and whether Android retains revoked rows after a later local delete.

## TEE album composition

**Confirmed, Android 2.26.43.72.** [Ezn.A04](apk/2.26.43.72-album-composition/composition.txt)
1402..1426 checks the TEE request and albumCompositionClosed_ flag.
At 1468..14b4 null expectations become zero before signed int addition.
A nonpositive total takes the no-items branch. At 14b4..14da the sum of
active and revoked list sizes at or above the declaration reaches the
closure update at 1536..162c. Separate image and video totals need not match.
Only a shortfall checks [2LC.A09](apk/2.26.43.72-album-composition/clock.txt)
wall time minus 18U.A0F. The stuck diagnostic requires strictly more than
300000 ms (14da..1536). Both shortfall paths converge at 11de.

After closure, 1426..1468 checks for survivors and 1852..187e stops on
the first false virtual BVL. Base [1eQ.BVL](apk/2.26.43.72-album-ready/ready.txt)
accepts any non-null [AtH result](apk/2.26.43.72-album-ready/field.txt),
MediaDataV2 A0V or A0S, including an empty string.

**Implemented offline.** AlbumState.tee_composition classifies one phase.
The caller supplies the closed flag, timestamps and virtual readiness.
MarkClosed describes an attempted write. No TEE request or database is mutated.
**Unknown.** Live write outcomes, overrides and applicability outside this path.

## TEE album request rows

**Confirmed, Android 2.26.43.72.** [DbW.dynamicMethod](apk/2.26.43.72-album-extra/extra.txt)
0036..004e names optional bools 1 (item sent) and 2 (composition closed).
[FXj.A00](apk/2.26.43.72-album-extra/select.txt) reads extra_data by row ID.
[EJp.A00](apk/2.26.43.72-album-winner/parse.txt) treats malformed data as absent.
[Ezn.A04](apk/2.26.43.72-album-composition/composition.txt) 156a..162c
and 1778..183a build from the current value or the default.
[FgC.invoke](apk/2.26.43.72-album-extra/builder.txt) 0132..017e sets the
corresponding bit and true value. Only a positive UPDATE count schedules
the [Fc2.run](apk/2.26.43.72-album-extra/refresh.txt) cache assignment (0dd4).

Ezn.A04 16cc..1774 rejects an empty input and excludes every occurrence of
the target ID before [FXj.A01](apk/2.26.43.72-album-winner/winner.txt)
queries peers. Empty peers produce no winner. A count of 976 or more
throws. Otherwise a true field 1 on any peer prevents the update.

**Offline implementation.** TeeAlbumUpdate.apply takes exclusive access to
supplied rows. Only Updated supplies new cache data. TooManyPeers represents
the native exception. Unknown wire fields are retained as raw bytes.
**Unknown.** Live transaction results, concurrent database behavior and
byte equality for noncanonical unknown field encodings.

## TEE album member selection

**Confirmed, Android 2.26.43.72.** [Ezn.A04](apk/2.26.43.72-album-composition/composition.txt)
12b4..12fe starts with a [singleton parent](apk/2.26.43.72-album-ids/parent.txt).
[07Z.A15](apk/2.26.43.72-album-ids/append.txt) copies its second argument
before appending the first, so the two calls append active then revoked lists.
[DBh.A1O](apk/2.26.43.72-album-ids/ids.txt) collects 18U.A0k for every entry.
The full list goes into Eiu at 1342 and [FXj.A01](apk/2.26.43.72-album-winner/winner.txt)
at 1370. The first marked database row wins. At 137e..139a an absent winner
leads to composition checks, a matching current ID jumps to 1664, and a
different ID exits this selection path. The later check at 1710..1774
filters the original list before querying again.

**Offline implementation.** AlbumState.tee_selection takes rows in cursor
order and returns an owned snapshot for TeeAlbumCandidate.claim. Evaluate
composition when requested and supply fresh rows at claim time. An intervening
peer marker prevents the write even if the in-memory album changed.
**Unknown.** SQL ordering for multiple winners and live concurrency outcomes.

## Edited attachment snapshots

**Confirmed static, Android 2.26.43.72.** [FZm.Cw8](apk/2.26.43.72-album-assembly/insert.txt)
separates ordinary members from the revoked list at 012c..0158.
[18f.A14](apk/2.26.43.72-poll-image-map/map.txt) at 0034..009c
selects the first matching attachment for each poll option. Neither
method establishes which original messages survive a later edit.

**Local policy, offline.** AlbumView::from_journal and
AndroidPoll::images_from_journal borrow original messages. Those
references could expose an old caption or an obsolete option binding.
Both readers now compare the latest edit cursor for each message ID with
the original cursor within the same account, generation, chat, direction
and author contact. Device changes preserve contact identity. The cursor
comparison uses the full unsigned range and is independent of input order.

An edited header yields no borrowed view. An edited album member drops
out of the visible counts. An actual revocation can still leave a key in
the revoked list. An edited option image yields to the next matching
attachment. These projections leave stored messages untouched and require
the caller to supply complete history. [Revision inspection](message-edit.md#retained-message-revisions)
is separate. **Unknown.** Native handling of edits in these lists and
the availability of replacement attachment data remain unverified.

## Current member captions

**Confirmed static, Android 2.26.37.71.** [152.A00](media-caption-edit.md#original-attachment-and-native-kinds)
clones the original media and copies the caption. CiA.A03 and Cmr.A05
require a nonempty caption for ordinary image and video edits. The
[album assembly](#loaded-album-assembly) evidence comes from 2.26.43.72.

**Inferred Rust mapping, offline.** AlbumView::current_members takes
the complete journal used by from_journal. It borrows unchanged messages
and clones an edited member only when its latest replacement has the
same media kind and a nonempty caption. The original filename, attachment
reference, quote and album link stay intact. Missing or empty captions,
concealed replacements and unsupported kinds suppress that member.
An invalid latest edit cannot reveal an earlier caption. Deletion,
revocation and chat clearing still remove the member.

**Local policy.** Both journal projections and assemble exclude timed
and view-once headers and children even when a link is already saved.
Borrowed from_journal still omits edited rows. The owned caption copy
exists only for the caller and leaves stored events unchanged.

**Unknown.** Native album refresh order after edits and live handset
presentation remain unverified.

## Local album inspection

**Confirmed static, Android 2.26.43.72.** [1fu.A01](#album-counter-callbacks)
keeps expected and observed counts separate. [FZm.Cw8](#revoked-album-members)
does not add revoked entries to the media counters.

**Local policy, offline.** `whatsapp-cli events --album-at 42 --json`
takes the journal cursor of an album header. AlbumSummary::read scans
from the beginning in pages of 64 in one snapshot so earlier pending
children and later edits are both considered. It shares its scan with [image poll inspection](android-polls.md#image-poll-inspection).
It holds one candidate per linked ID and only its latest edit. Deletion
or revocation discards both and retains the ID and removal state until
the next chat clear. Memory grows with distinct removals and candidates,
independently of the number of edits to a single member. Trimmed history
produces a cursor error. A missing, duplicate, removed or ineligible
header yields null. A visible empty album yields four zero counts.

The result reports visible images, videos, members using a replacement
caption and distinct revoked members. Each edited member counts once.
The [Android second list](#revoked-album-members) motivates a separate
revoked count. The local journal counts a key once only when an eligible
linked original exists, even when it arrives after a revocation. A replay
never restores content. Local deletion wins in either order. GIF playback,
unlinked media and protected children cannot establish membership.
The first eligible linked child wins if an ineligible row reused its ID. Sender
declarations, captions, filenames and identifiers stay out of the result.
The command sends no acknowledgements and leaves consumer cursors alone.
**Unknown.** These counts cannot establish a remote device's album state.

## Reloading album members

**Confirmed, Android 2.26.43.72.** [DEN.BM8](apk/2.26.43.72-album-reload/eligible.txt)
0008..0038 checks that the parent is 18i, [18U.A0g](apk/2.26.43.72-album-reload/flag.txt)
finds 0x800 in A0o, and property 0x2150 is enabled. In
[DEN.BbA](apk/2.26.43.72-album-reload/dispatch.txt) property 0x3a2a controls
locking on 18i.A04. Both branches invoke A00.

[DEN.A00](apk/2.26.43.72-album-reload/load.txt) passes the parent row and
1wm.A09 to 0y6.AW6. The [0y7 query](apk/2.26.43.72-album-reload/query.txt)
joins available_message_view and orders by signed sort_id ascending. At
0062..0082 the loader appends 1eQ rows to the first list and otherwise
1f0 rows to the second. Null and other results fall through. There is no
deduplication. Both close calls precede the [18i.A0x pair assignment](apk/2.26.43.72-album-reload/pair.txt).
No counter or flag assignment occurs in this loader.

**Offline Rust mapping.** AlbumState::reload_members accepts decoded rows
for one album. Stable sorting each list preserves its relative cursor order.
An empty successful load replaces both lists. A skipped load consumes no
rows and an error leaves both lists unchanged. A later insertion uses the
[loaded list rules](#loaded-album-assembly). Journal cursors carry no Android
sort IDs, so journal inspection continues to use local history.

**Unknown.** SQL tie order, live feature settings and scheduling across
concurrent callbacks. Equal sort IDs retain caller order in Rust.

## Album observer callbacks

**Confirmed, Android 2.26.43.72.** For an 18i parent and 1eQ child,
[FZm.CwC](apk/2.26.43.72-album-callbacks/commit.txt) updates DDv.A00
and IaT.A01 independently when child 1dW.A02 is false and A00 is present.
Each map uses the child chat and searches its list for the first matching
parent 18U.A0k. New [Ej6](apk/2.26.43.72-album-callbacks/first.txt) and
[Ej7](apk/2.26.43.72-album-callbacks/second.txt) entries start at zero.
Type 1 increments A00 and type 3 increments A01. Other media types can
create an entry without incrementing either count. The broader F3O classes
used by [stored counters](#album-counter-callbacks) do not apply here.

At 01c6..01fc, a media child triggers 0G2.A0E unless
[0fy.A01](apk/2.26.43.72-album-callbacks/chat.txt) returns true. That requires
A03, a present A01 provider, [nullable equality](apk/2.26.43.72-album-callbacks/equals.txt)
between its chat and the parent chat, and false from 0KC.A0M.
Even a non-media child reaches 01fc. The final boolean requests
0a2.A09(-1), then every album parent gets 0UG.A0P(45).

[FZm.CwD](apk/2.26.43.72-album-callbacks/refresh.txt) instead tests child
[18U.A0o](apk/2.26.43.72-album-reload/flag.txt) bits 19, 29, 40 and 23.
Any one triggers 0UG.A0P(-1) when property 0x3c7f is false. It performs
no membership lookup or cache reset.

**Offline mapping.** AlbumCallbacks::commit accepts caller-supplied chat
identities and raw child metadata. The two maps belong to one account.
AlbumChatState::from_provider distinguishes a missing provider from a
provider returning null. AlbumState::refresh_notification computes the
optional second callback code. These methods describe effects without
invoking observers. **Unknown** are live property values, scheduling,
the meaning of 0KC.A0M and when other components drain each map.
