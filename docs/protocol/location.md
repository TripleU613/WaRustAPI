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
Rust leaves isLive=true in field 5, requests and mixed envelopes opaque.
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
request roots 136 and 138, and live handset behavior remain unresolved.
A stored event establishes neither freshness nor ongoing sharing.
