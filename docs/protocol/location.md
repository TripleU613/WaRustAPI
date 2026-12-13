# Static location receive

**Confirmed static** for APK 2.26.43.72 (build 264307238, SHA-256
`887a6f94f6614791cfa845fe0b9990c064326d8b89cd71d81e817fc9fd530c2e`).
[DiW fields](apk/2.26.43.72-contact-cards/fields.txt) separate locationMessage
5 from liveLocationMessage 18 and requests 136 and 138.
[Cf5.CR7](apk/2.26.43.72-location/Cf5.txt) reads DiW.locationMessage as
DhQ at 0010 and passes it to Eem.A01 at 003c.
[DhQ.dynamicMethod](apk/2.26.43.72-location/DhQ.txt) at 00be and the
[decoded names](apk/2.26.43.72-location/locfields.txt) establish double
latitude and longitude 1 and 2, strings name/address/url 3–5, isLive 6,
thumbnail 16 and contextInfo 17.

[Eem.A01](apk/2.26.43.72-location/Eem.txt) reads property 0x96c5 at
0000..0016. When set it rejects NaN, infinities and latitude outside
[-90,90] or longitude outside [-180,180] at 0016..0096. Both endpoints
are legal. It copies both values without checking presence, so a missing
coordinate reads as protobuf zero. A missing point can therefore appear
as (0,0). Do not interpret this default as measured position.

At 00a6..0112 the three label presence bits are independent. On the
checked branch URL, name and address pass through
[StringUtils.A0F](apk/2.26.43.72-location/locstr.txt) with 8192, 256 and
1024 code points respectively. A0F uses codePointCount and offsetByCodePoints,
so truncation preserves supplementary characters. Eem checks a nonempty
thumbnail with E2EThumbnailValidator before attaching it at 0112..0146.

**Implemented offline.** Rust always selects the checked bounds. It stores
finite numeric coordinates, optional labels and an optional resolved quote
in MessageContent::Location. Links remain inert strings. The direct and
group projector uses the same expiration and quote handling as contacts.
The held-session wrapper also accepts this root for outgoing copies,
following [Exh.A01](apk/2.26.43.72-contact-cards/Exh.txt). Full events
include private coordinates. Debug and event summaries omit the pin data.
Outbox validation refuses this received-only form.

**Local limits and unknowns.** The active property value is unknown.
Rust leaves isLive=true in field 5 and mixed envelopes opaque.
Thumbnail rendering, accuracy, speed, bearing, comment handling, location
sending and live handset behavior remain unverified or unimplemented.
The encrypted fixture exercises ordinary own-device projection, while
literal and synthetic fixtures check boundary values, expiry, invalid
wire input, Unicode limits, group quoting and JSON round trips.

## Optional preview bytes

**Confirmed static, APK 2.26.43.72.** Eem.A01 at 0112..0146 checks bit
0x400 and nonempty DhQ field 16 before calling
[E2EThumbnailValidator.isValidThumbnail(byte[])](apk/2.26.43.72-location/validator.txt).
The check controls only the preview assignment. At 0018..0028, with property
0x46c2 disabled, [A02](apk/2.26.43.72-location/prefix.txt) compares the
[initializer constants](apk/2.26.43.72-location/signatures.txt) against
the first three JPEG bytes or all eight PNG signature bytes. The field
name jpegThumbnail therefore understates the accepted formats.

**Unknown at runtime.** With the property enabled the ByteBuffer path calls
Kaleidoscope.liteCheckBuf with A06 (JPEG and PNG) and accepts scores from
0 through 79 at 0078..009c. The active flag and native scoring are unknown.

**Implemented offline.** Rust uses the prefix branch and a local 64 KiB
ceiling. Full private event JSON includes optional pin.thumbnail as octets.
Older pins without that key still load. No image decoder runs. Literal
fixtures include signature-only JPEG, PNG, truncated and corrupt signatures,
empty bytes and WebP. An encrypted own-device fixture checks preservation.

## Live-location snapshots

**Confirmed static, APK 2.26.43.72.** The [field reads](apk/2.26.43.72-location/liverefs.txt)
link DiW field 18 to [FPb.CR7](apk/2.26.43.72-location/FPb.txt).
At 0004..0024 it tests presence mask 0x10000 and loads Dh9. Its
[descriptor at 00a6](apk/2.26.43.72-location/Dh9.txt) and
[field names](apk/2.26.43.72-location/Dh9.fields.txt) identify the fields.
FPb copies doubles 1 and 2 at 0042..0052, checks preview 16 through the
same byte-array validator at 0052..008a, preserves caption 6 only under
mask 0x20 and copies signed int64 sequence 7 at 009e..00a6. Missing
coordinates and sequence read as zero. This method does not copy fields
3–5 or 8. The static Cf5.CR7 and Eem.A01 path likewise does not copy
DhQ accuracy, speed, bearing or comment. The two roots have different
field numbers and semantics.

**Implemented offline.** Rust projects one LiveLocation snapshot per
accepted event. It applies local finite angle bounds, the signature check
above, and shared quote and expiration handling on context 17. A failed
preview leaves the point intact. Duplicate and mixed roots stay opaque.
Full events contain private data. Debug and summary output omit the point.
The outbox rejects this form. Literal direct and synthetic group tests
cover presence, signed sequence, bounds, quote context and expiry.

**Inferred.** The generic Exh.A01 unwrap described above also applies
to a held own-device copy. An encrypted synthetic fixture exercises
outgoing attribution and duplicate suppression. Its media label is
fixture input and has no live confirmation.

**Unknown.** Sharing duration, stop signals, ordering across updates,
and live handset behavior remain unresolved.
A stored event establishes neither freshness nor ongoing sharing.

## Requests and cancellations

**Confirmed static, Android 2.26.43.72.** The [DiW field list](apk/2.26.43.72-contact-cards/fields.txt)
separates request 136 from update 138. [FPJ.AET](apk/2.26.43.72-location/request-presence.txt)
writes DY7 and sets bitField3 mask 0x8000 at 0042..0056.
[FPJ.CR7](apk/2.26.43.72-location/request-receive.txt) tests that bit
and constructs type 0x96 without reading coordinates or checking the chat
type here. [DY7](apk/2.26.43.72-location/DY7.fields.txt) carries only
contextInfo at 1. An empty submessage therefore has meaning.

[FPZ.CR7](apk/2.26.43.72-location/request-cancel.txt) reads
[DdO](apk/2.26.43.72-location/DdO.fields.txt) under mask 0x20000.
At 0032..007a it requires a [one-to-one JID](apk/2.26.43.72-location/request-jid.txt),
a key with nonempty ID and presence of senderTimestampMs. It tests the
presence bit without comparing the value. At 007a..0096 only
[E9o.forNumber(1)](apk/2.26.43.72-location/request-enum.txt) maps to
[A01 CANCEL](apk/2.26.43.72-location/request-values.txt). Unknown values
fall back to UNKNOWN and fail. At 0096..00e8 type 0x99 uses the envelope
time and passes the [DiT key](apk/2.26.43.72-location/DiT.fields.txt)
to DxC.A00. A cancellation refers to a request, with no evidence here
that it ends an active share.

**Implemented offline.** Full events preserve optional request quotes,
and expose cancellations with the signed sender timestamp separately from
envelope time. The key fields remain private sender claims. Rust uses its
existing user-like chat check and bounded MessageId validation. It leaves
invalid updates, mixed roots and expired requests opaque. A request causes
no automatic reply. The outbox rejects both forms. Literal fixtures cover
empty requests, group and direct routing, missing fields, wrong enum,
mixed roots and expiration. A synthetic conflicting remote identity does
not change the authenticated chat. Encrypted own-copy tests exercise both
forms and duplicate suppression.

**Inferred and unknown.** Shared quote and expiry handling and Exh.A01
own-copy unwrapping follow the common projection paths. Fixture media
labels are synthetic. Native JID subtype equivalence, participant
attribution, request lifecycle and live handset behavior remain unverified.

## Cancellation target keys

**Confirmed static, APK 2.26.43.72.** [FPZ.CR7](apk/2.26.43.72-location/request-cancel.txt)
passes the envelope key, the supplied DiT key and two false flags to
[DxC.A00](apk/2.26.43.72-location/target-resolve.txt) at 00da.
DxC at 0016..002e and 00b4..00bc selects the envelope chat unless
[2p4.A00](apk/2.26.43.72-location/target-status.txt) recognizes the
[status singleton](apk/2.26.43.72-location/target-singleton.txt).
Its [user](apk/2.26.43.72-location/target-name.txt) and
[server](apk/2.26.43.72-location/target-server.txt) give status@broadcast.

For a synchronized sender's own envelope, the branch at 0032 reaches
00ac and copies DiT.fromMe unchanged. On incoming direct envelopes,
the [admitted types](apk/2.26.43.72-location/request-jid.txt) exclude
the [group predicate](apk/2.26.43.72-location/target-group.txt),
[its helper](apk/2.26.43.72-location/target-predicate.txt) and
[type 5](apk/2.26.43.72-location/target-type.txt). Both extra flags
are false. At 005a..00aa a true fromMe reaches 0070 and clears v4.
False reaches 0092 and retains the initial true v4 on either outcome
of the participant check. [DBf.A0P](apk/2.26.43.72-location/target-construct.txt)
passes this boolean, the chosen chat and DiT.id to the
[key constructor](apk/2.26.43.72-location/target-key.txt).

**Implemented offline.** New private cancellation events expose target
with account-relative direction. Absent fromMe defaults to false for
this calculation and remains absent in the original claim. Only the
literal canonical status address switches chats. Device attribution
remains empty. The encrypted own-copy fixture references the preceding
outgoing request. Matrix tests cover both perspectives, absent and
explicit booleans, conflicting addresses, ordinary broadcasts, status,
and loading older records without synthesizing a target.

**Unknown.** No local parent existence, alias match, participant identity
or authorization follows from the derived key. The projection neither
changes a stored request nor ends sharing. Live behavior is unverified.

## Saved cancellation parents

**Confirmed, Android 2.26.43.72.** In the [retained trace](apk/2.26.43.72-location-parent/),
J4M.A02 0048..0088 attaches the original request key to the cancellation.
0dH.A07 0046..0056 checks for a request on reopen. 1tf.A00 0010..0026
looks up the parent by key when available. DjZ.C9N 001c..005e retains
the history attachment only on a type 0x96 request whose authorship bit
equals the update's. Otherwise the history reader removes the attachment.

**Inferred Rust mapping, offline.** During journal projection,
`LocationRequestCancelled.request_event_id` links a direct cancellation
to the prior request. Require a different message ID from the cancellation,
the same authenticated chat and direction, a new-message marker and
a decrypted request rooted at DiW field 136. Own copies use their separate
destination-checked wrapper. No peer-supplied participant selects the
lookup. A missing, cleared, unrelated or wrong-direction parent leaves
the event unlinked. Old events deserialize without a link. Tests cover
reopening, duplicate delivery, mismatches, a phone request and a held
encrypted own-device exchange. This records a reference only. It does
not share coordinates or stop an active location session.

**Unknown.** General alias resolution, out-of-order updates, native request
reopening, expiry at cancellation time and live delivery. A saved event
identifier does not guarantee that the journal still retains the body.

### Chat row selection

**Confirmed, Android 2.26.43.72.** In the [retained lookup methods](apk/2.26.43.72-location-chat/),
`0a2.AtU` delegates to `0a6.AtU`, which checks `A07` before the database
path. The query in `0a6.A01` (002e onward) binds chat row, from-me and
key ID. At 0046 it obtains the row via `0at.A0F`. That method checks a
map, calls `0Fy.A0G` (see also `0Fy.A00`) and has a fallback to
`0at.A01` at 006c. A matching ID alone cannot establish the parent.

**Inferred storage policy, tested offline.** A Rust inbox created under
the older phone-keyed layout can contain a request received from a LID.
For an incoming LID cancellation the local authenticated mapping selects
one candidate phone. Its saved route or capture must agree on sender,
phone and ID. Only the storage lookup changes. The cancellation keeps
its original chat. Missing proof or two matching records leave the
reference unset. Delivery retains its stricter duplicate handling.
The location journal regression checks the results after reopening.

**Unknown.** Android's complete migration rules, including the row
fallback, and behavior on a live handset with competing records.
