# Private media display

**Confirmed schema, Android 2.26.43.72.** The apk-proto-fields reader
followed each dynamicMethod object array, including helper writes. Labels
occupy four different fields. Each descriptor uses field 17 for context.

| Attachment | Accessibility label | Other display fields |
|---|---|---|
| [DiL image](apk/2.26.43.72-media-image-ingress/image-descriptor.txt) | 32 | height 6, width 7, thumbnail 16 |
| [DiM video and video note](apk/2.26.43.72-media-video-ingress/video-descriptor.txt) | 26 | seconds 5, GIF playback 8, height 9, width 10, thumbnail 16 |
| [Dhn audio and voice](apk/2.26.43.72-media-audio-ingress/audio-descriptor.txt) | 22 | seconds 5, push-to-talk 6 |
| [Di0 document](apk/2.26.43.72-media-document-ingress/document-descriptor.txt) | 21 | title 3, page count 6, contact card 12, thumbnail 16, thumbnail height 18 and width 19 |

**Confirmed readers.** [EwA.A03](apk/2.26.43.72-media-image-ingress/image-projector.txt)
reads the image label at 004a and dimensions at 0500..050c.
[F1B.A05](apk/2.26.43.72-media-image-ingress/video-projector.txt) reads
the video label at 0256, dimensions at 0120..012c, seconds at 035e and
GIF playback at 0506. [Etl.A00](apk/2.26.43.72-media-audio-ingress/audio-projector.txt)
reads seconds at 01f8. [Eel.A01](apk/2.26.43.72-media-document-ingress/document-projector.txt)
reads title and page count at 018e..01b8, preview dimensions at 02dc..02f2
and contactVcard at 0306. **Unknown.** These audio and document readers
do not establish native use of their declared accessibility labels.

**Offline implementation.** The private media_display record is optional
and redacted in debug output. Only already-admitted media can supply it.
The reader checks the reference kind and reads a single root, optionally
inside a captioned document, event cover, poll image or question wrapper.
Spoilers, view-once media and quoted snapshots do not supply display hints.
Duplicate or invalid UTF-8 strings are skipped independently. Image,
document and video previews use the local 65,536-byte limit and JPEG or
PNG signature check. No URL is followed. The title cannot select a file
path. Download references and redacted media listings are unchanged.

Tests use literal wire tags, including explicit zero and false, and reopen
the encrypted event journal for questions, covers, poll options and both
spoiler forms. Native rendering and live reception remain unverified.

## Progressive images and video timing

**Confirmed, Android 2.26.43.72.** [DiL.dynamicMethod](apk/2.26.43.72-media-image-ingress/image-descriptor.txt)
at 0190 and [the field report](apk/2.26.43.72-media-image-ingress/image-fields.txt)
identify scansSidecar 21, repeated scanLengths 22 and the two medium-quality
digests 23 and 24. [EwA.A03](apk/2.26.43.72-media-image-ingress/image-projector.txt)
sets v12 to 2 at 00ee. The branch at 0160..01f8 requires a sidecar and
2 through 20 positive signed lengths. It divides sidecar size by ten with
integer division and compares the result to the count. Thus two scans
accept 20 through 29 bytes. The sum accumulates in a long and must stay
at or below 2,147,483,647. Failures jump to 0282 and leave the image intact.

EwA calls Cdn at 0206. It independently accepts 32-byte plaintext and
ciphertext hashes at 020c..0264 and copies the first ten sidecar bytes
and first length at 0264..0282. Rust retains the raw digests in private
events and derives the prefix from the validated list. This path uses
fields 21 and 22 even though separate first-scan fields 18 and 19 exist.

**Confirmed, same build.** [DiM.dynamicMethod](apk/2.26.43.72-media-video-ingress/video-descriptor.txt)
at 01a4 declares 28 as uint32 and 29 as uint64.
[F1B.A05](apk/2.26.43.72-media-image-ingress/video-projector.txt)
uses independent presence bits at 0368..0398 for full external duration
in seconds and motion-photo presentation offset in milliseconds.
If clip seconds are absent, 0482..0488 rejoins the timing branch.

**Verified offline.** The scanner accepts packed and unpacked lengths
in wire order. It stops at the 21st length and checks sidecar size before
copying. Deserialization rechecks count, sum and sidecar consistency.
Tests cover signed overflow, malformed packed data, digest lengths,
old records with no new fields, video notes, explicit zero, offsets above
32 bits, concealed media and encrypted journal replay.

**Unknown.** Native provider behavior, Android decoding, partial
downloads and live timing are unverified. The metadata grants no download
authority and does not change the existing whole-file verification path.

## Audio waveform length and background

**Confirmed, Android 2.26.43.72.** [Dhn.dynamicMethod](apk/2.26.43.72-media-audio-ingress/audio-descriptor.txt)
assigns waveform bytes to field 19 and fixed32 background ARGB to field 20.
[Etl.A00](apk/2.26.43.72-media-audio-ingress/audio-projector.txt)
checks presence bit 12, positive size and a maximum of 0xc0 before copying
the waveform (0022..005e). The missing or rejected branch rejoins the
color check at 005e via 019a..01a6. Bit 13 controls color presence and
zero alone contributes no display data. This allows a color without samples.

**Implemented offline.** Ordinary audio and voice note events expose the
accepted byte count and nonzero color independently. The journal borrows the
field for counting and stores no samples. Duplicate waveform fields suppress
the count under the local unique-field rule. Android handling of duplicates
is unknown. The existing local audio reader provides samples separately.
View-once audio and spoiler references remain excluded from display projection.

## Image and video source declarations

**Confirmed, Android 2.26.43.72.** DiL.dynamicMethod (0164..0178) assigns
imageSourceType to field 31. DiM.dynamicMethod (00c8..00d2 and 0176..018c)
assigns gifAttribution to 19 and videoSourceType to 31. The descriptors
load the enum verifiers at 001c..0024. Each verifier calls forNumber.
Following each returned static field to its class initializer gives this
mapping. The fallback returns null in all three methods.

| Field | Verifier and enum | Values in order from zero |
|---|---|---|
| Image 31 | F8q, [EBE](apk/2.26.43.72-media-sources/ebe-number.txt) | USER_IMAGE, AI_GENERATED, AI_MODIFIED, RASTERIZED_TEXT_STATUS |
| Video 31 | F9G, [E9s](apk/2.26.43.72-media-sources/e9s-number.txt) | USER_VIDEO, AI_GENERATED |
| Video 19 | F9F, [EBG](apk/2.26.43.72-media-sources/ebg-number.txt) | NONE, GIPHY, TENOR, KLIPY |

**Implemented offline.** Events keep each known declaration independently
of playback flags, including explicit NONE. Unknown values are omitted.
These labels describe sender claims. They do not verify how content was made.
**Unknown.** Android rendering, duplicate field resolution and live delivery.

## Processed video variants

**Confirmed, Android 2.26.43.72.** [DiM.dynamicMethod](apk/2.26.43.72-media-video-ingress/video-descriptor.txt)
013a..0152 places Dgi after processedVideos. The descriptor at 01a4
assigns field 27 repeated message type 0x1b and field 34 smartThumbnailTs
signed int64 type 0x1002. [Dgi.dynamicMethod](apk/2.26.43.72-video-variants/variant.txt)
002e..0084 assigns 1 path, 2 digest, 3 height, 4 width, 5 length, 6 bitrate,
7 quality and 8 repeated capability strings. F9K.isInRange delegates to
[EBH.forNumber](apk/2.26.43.72-video-variants/quality.txt). Matching its static
fields to the [initializer](apk/2.26.43.72-video-variants/names.txt) yields
0 UNDEFINED, 1 LOW, 2 MID and 3 HIGH. Other numbers return null.

**Implemented offline.** Private events preserve ordered display declarations
and the raw signed timestamp. Paths and digests stay outside this projection.
Local allocation limits take the first 16 variants and first 16 capability
entries per variant before filtering. Invalid UTF-8 and strings over 128 bytes
are dropped. Malformed or display-empty variants are skipped. Unknown quality
leaves other metadata intact.

**Unknown.** Timestamp units, native limits, rendition selection and playback.

## Image QR selection

**Confirmed, Android 2.26.43.72.** [DiL.dynamicMethod](apk/2.26.43.72-media-image-ingress/image-descriptor.txt)
0184..0194 declares qrUrl as string 34. [EwA.A03](apk/2.26.43.72-media-image-ingress/image-projector.txt)
0526..0536 skips empty input. The case-sensitive prefix upi://pay selects
feature 0x4c0a. At 0562..058e the prefix 000201 plus a Locale.ROOT
lowercase substring br.gov.bcb.pix jumps directly to the original-string
store at 055c. The relative branch is -0x19 code units. Other input
selects 0x878c and jumps to the lookup at 0550. A false lookup skips storage.

**Implemented offline.** The encrypted private event preserves a candidate
before selection so the library can evaluate it with supplied flag values.
ImageQr.display_text suppresses gated text when the flag is unknown.
The decision retains original spelling and performs no QR scanning, URI
launch, network access or payment validation. Debug output hides the text.
The local ceiling is 4096 UTF-8 bytes, also enforced on replay. Invalid or
duplicate fields leave unrelated display data intact. Existing spoiler and
view-once exclusions apply. **Unknown.** Runtime flag values and native UI.

## Video link selection

**Confirmed, Android 2.26.43.72.** [F1B.A05](apk/2.26.43.72-media-image-ingress/video-projector.txt)
03a8..03f2 checks DiM.30 presence, feature 0x4483, positive string length
and host. A failed host rejoins at 03f2 via 0480. DiM.33 uses a separate
decision at 03f2..0460. 18U.A0a delegates to [0Dn.A0a](apk/2.26.43.72-video-links/type.txt)
for chat JID type 21. The [ELy initializer](apk/2.26.43.72-video-links/feature.txt)
assigns 0x96ce to A00. This DASH branch also requires the exact scheme https.

[5km.A01](apk/2.26.43.72-video-links/host.txt) uses 2LC.A11 for root-locale
lowercasing and 06K.A07 for a full match against
[5km.A00](apk/2.26.43.72-video-links/pattern.txt). Both branches require
one or more ASCII subdomain labels of 1 through 63 alphanumeric or hyphen
characters without edge hyphens under whatsapp.net, whatsapp.com or fbcdn.net.

**Implemented offline.** The private event stores host-checked candidates
before runtime selection. The two accessors hide unknown flags. No link is
fetched or used as a download route. Debug output is redacted. Replay checks
the same bounds. Local parsing limits input to 4096 UTF-8 bytes and excludes
credentials, encoded hosts, controls and backslashes. **Unknown.** Runtime
flag values and parity for unusual Android URI forms.

## Dimension assignment

**Confirmed, Android 2.26.43.72.** [FOs.CR7](apk/2.26.43.72-media-dimensions/image.txt)
00dc..00f6 and [FOu.CR7](apk/2.26.43.72-media-dimensions/video.txt)
004c..0066 pass F2D.A00 and [F2D.A06](apk/2.26.43.72-media-dimensions/context.txt)
(A0W or A0X). [EwA.A03](apk/2.26.43.72-media-image-ingress/image-projector.txt)
0018..004a and [F1B.A05](apk/2.26.43.72-media-image-ingress/video-projector.txt)
0022..0054 take the caption path before dimension handling when mode is
1 and A06 is false. [FOt.CR7](apk/2.26.43.72-media-document-ingress/document-converter.txt)
004e..0068 passes those same arguments to Eel.A01. Its 001a..003e
caption path also exits before preview dimensions. Empty captions on that path lead to an exception.
The dimension helper reports only whether each axis is written.

| Condition after the caption path | Android assignment |
|---|---|
| A06 or [chat JID type 21](apk/2.26.43.72-video-links/type.txt) | Both presence bits required, otherwise neither axis is written |
| Other image or video context | Both fields read directly, missing scalars default to zero |
| Document preview | Each present axis written independently only after the remote preview checks below |

Image offsets 0072..008c and 04e8..0510 use masks 0x40 and 0x20.
Video offsets 0062..007a and 0108..0130 use 0x200 and 0x100.
[Eel.A01](apk/2.26.43.72-media-document-ingress/document-projector.txt)
02ce..02f6 checks 0x40000 and 0x20000 independently. Image 0054..006a
and video 0256..0274 also skip empty accessibility labels without trimming.

**Implemented offline.** MediaDisplay.dimension_writes uses supplied context
and keeps declared field presence intact across replay. A missing axis in
the result means no assignment. **Unknown.** Runtime context values for each
message and final handset layout.

## Media text limits

**Confirmed, Android 2.26.43.72.** [Eel.A01](apk/2.26.43.72-media-document-ingress/document-projector.txt)
018e..01f8 skips empty title, caption and filename independently. Title
and filename pass through StringUtils.A0F with 0x10000 before separate
1eQ.A0y and Ch6 writes. [9JR.A13](apk/2.26.43.72-media-labels/document.txt)
applies the same cap to the caption. EwA.A03 0420..043a and F1B.A05
023c..0256 send nonempty captions through [DBg.A11](apk/2.26.43.72-media-labels/caption.txt).
[StringUtils.A0F](apk/2.26.43.72-media-labels/limit.txt) uses codePointCount
and offsetByCodePoints before substring. Supplementary characters count
once and combining marks count separately.

**Implemented offline.** New ordinary inbox events apply this rule after
existing envelope checks. A sender filename remains display text only.
The code point limit is tested independently of the smaller byte limit
on inspected messages. Stored events are unchanged. **Unknown.** Rendering
of truncated text on a handset.

## Remote thumbnail declarations

**Confirmed, Android 2.26.43.72.** [Eel.A01](apk/2.26.43.72-media-document-ingress/document-projector.txt)
0092..00b8 accepts an inline thumbnail separately. At 0220..0254 it
requires a nonempty path (Di0.13), both digest fields (14 and 15) and
the parent media key (7). Failure jumps to 02fc, skipping both dimension
assignments. Field 11 writes milliseconds only when present (0286..029c).

[EwA.A03](apk/2.26.43.72-media-image-ingress/image-projector.txt) 00d2..0160
and [F1B.A05](apk/2.26.43.72-media-image-ingress/video-projector.txt)
02b8..0352 use the path and digest triplets DiL.26 through 28 and DiM.21
through 23. With both digests they multiply DiL.12 or DiM.14 by 1000,
including the zero default. Without the encrypted digest, 02fa..033e
and 0488..04d0 require JID type 21, a nonempty path and the plain digest.
Those branches skip the timestamp write. Caption-only updates exit earlier.

**Implemented offline.** The journal keeps the declaration and timestamp
without copying paths, keys or digests. Duplicate fields suppress the
declaration locally. The library applies the supplied chat and caption
context. Older events without evidence of a remote preview keep raw
dimensions but report no document dimension writes. **Unknown.** Live
download behavior and digest validity. Presence alone cannot establish either.

## Local three-scan previews

**Confirmed in Android 2.26.43.72.** [1fW.Cdn](apk/2.26.43.72-progressive-image-boundary/boundary1fWCdn.txt) delegates to [A00](apk/2.26.43.72-progressive-image-boundary/boundary1fWA00.txt), which stores lengths in A02. [EH1.A00](apk/2.26.43.72-progressive-image-boundary/boundaryEH1A00.txt) checks [BNb](apk/2.26.43.72-progressive-image-boundary/boundary1fWBNb.txt) and reads them via [AbZ](apk/2.26.43.72-progressive-image-boundary/boundary1fWAbZ.txt). At 00ba..0156 it requires four entries, validates the first four as positive and takes the first three. At 0156..01ca it sums these as longs, adds two, checks the exact file length and reads the last two bytes. [1dr initialization](apk/2.26.43.72-progressive-image-boundary/boundary1drclinit.txt) supplies FF D9.

**Inferred mapping.** ProgressiveImage::preview_length and matches_preview implement this local file branch on previously validated declarations. Other Android eligibility flags and the earlier Icy.A01 success path remain outside this predicate. Length and trailer cannot establish authenticity or decodability. With progressive-render, call preview_png on already verified local bytes including the JPEG trailer. It uses the existing image decoder with local limits of 8 MiB input, 4096 pixels per axis and a 64 MiB decoder allocation setting. No new downloads, store reads or verification shortcuts are introduced.

**Observed offline.** Tests cover too few scans, ignored later lengths, a length above signed 32-bit range, malformed trailers, invalid JPEG data and dimension limits. In a separate run, 24 generated progressive gradients were cut after the third entropy stream and terminated with FF D9. Each decoded PNG preserved dimensions and gradient direction. Native display results and partial retrieval remain unverified.

## Bitmap sizing and orientation

**Confirmed in Android 2.26.43.72.** [1dr.A01](apk/2.26.43.72-bitmap-scale/bitmap1drA01.txt) at 001e..0044 rounds scaled dimensions. [A0K](apk/2.26.43.72-bitmap-scale/bitmap1drA0K.txt) at 0004..002e applies an optional matrix to the whole source before [A02](apk/2.26.43.72-bitmap-scale/bitmap1drA02.txt). A02 returns the input for a nonpositive threshold or when both axes fit. Otherwise it uses a separate target, truncates each output dimension, enforces a minimum of one and requests filtered drawing. [A0H](apk/2.26.43.72-bitmap-scale/bitmap1drA0H.txt) at 0000..004e repeatedly doubles the sample multiplier while both ceiling-halved dimensions still meet their minima.

**Inferred mapping.** Reading c9 as float division gives Fit a multiplier of target divided by the longer edge. Threshold instead divides each axis by the larger source-to-target ratio. Rust exposes both rules through PreviewScale::dimensions. Under progressive-render, transformed_preview_png accepts the eight EXIF transforms as a subset of possible matrices and uses triangle filtering. The caller supplies orientation. Outputs are limited to 4096 pixels per axis. The separate preview_sample_size calculation rejects invalid inputs and overflow, including the nonterminating 1×1 minimum case. The decoder still processes the bounded source at full size.

**Observed offline.** The 24 three-scan JPEG fixtures produced 576 combinations of orientation and sizing. Independent checks confirmed output dimensions and gradient direction. Tests also cover thin images, half-size boundaries, invalid orientation codes and different rounding for the same target. The Android UI's choice of sizing path, other matrices and exact platform filtering remain unverified.

## Embedded orientation

**Confirmed in Android 2.26.43.72.** [0jQ.A06](apk/2.26.43.72-bitmap-orientation/orientation0jQA06.txt) obtains a matrix at 003e and passes it to 1dr.A0K at 012a or 0170. [ADt.A05](apk/2.26.43.72-bitmap-orientation/orientationADtA05.txt) invokes [A00](apk/2.26.43.72-bitmap-orientation/orientationADtA00.txt), [A03](apk/2.26.43.72-bitmap-orientation/orientationADtA03.txt) and [A04](apk/2.26.43.72-bitmap-orientation/orientationADtA04.txt) in sequence. A03 switches on codes 2 through 8, using [four matrices](apk/2.26.43.72-bitmap-orientation/orientationADtclinit.txt) and three right-angle rotations. A04 tests for the presence of flip-h and flip-v and post-concatenates each requested flip. It parses rotation as a signed integer and calls postRotate.

**Inferred mapping.** Under progressive-render, oriented_preview_png uses embedded EXIF for local JPEGs and takes the three decoded settings as PreviewEdits. It applies orientation, horizontal flip, vertical flip, clockwise rotation and sizing in order. The host provides the flags. No URI is opened. Existing preview_png ignores metadata and transformed_preview_png uses the explicit orientation. Non-right-angle rotation uses inverse bilinear sampling with transparent corners and rejects intermediate axes above 4096 pixels.

**Observed offline.** Tests cover missing orientation, the eight EXIF codes, manual override, edit order and a 45 degree rotation. A separate comparison used 24 three-scan JPEGs with little- and big-endian EXIF. All 384 flip and quarter-turn combinations matched Pillow transformations of the same decoded pixels. Android provider fallbacks, arbitrary-angle edge filtering and device output remain unverified.

## Region cropping

**Confirmed in Android 2.26.43.72.** [CropImage.A03](apk/2.26.43.72-bitmap-crop/cropCropImageA03.txt) at 0040 and [CropBakeManager.A00](apk/2.26.43.72-bitmap-crop/cropCropBakeManagerA00.txt) at 00f6 both call [1dr.A04](apk/2.26.43.72-bitmap-crop/crop1drA04.txt). The latter intersects a copy of the requested rectangle with decoder bounds and returns null for no overlap. The composer checks positive dimensions, doubles the sample factor while a halved axis exceeds the cap and divides each signed edge separately at 0078..00ac. At 0114..0132 it limits the longer output axis with integer arithmetic.

**Inferred mapping.** PreviewCrop::plan returns the clipped source, sample factor and requested output dimensions. A zero cap preserves the requested size. With progressive-render, cropped_preview_png accepts verified local JPEG preview bytes and coordinates before orientation, excluding right and bottom edges. The Rust host decodes the full bounded image and resizes the clipped region directly to the planned size. It rejects overflow, empty output and axes above 4096 pixels. The sample factor is available for region-aware decoders.

**Observed offline.** Tests cover disjoint and reversed edges, signed offsets, odd dimensions, the strict sampling threshold and single-pixel regions. Across 24 three-scan images, five rectangles and three caps, all 360 PNG dimensions matched an independent calculation and channel values differed by at most one from Pillow bilinear resizing of the same source pixels. Native region decoding, memory behavior and exact Android filtering remain unverified.

## Rounded thumbnails

**Confirmed in Android 2.26.43.72.** [1dr.A00](apk/2.26.43.72-bitmap-rounded/rounded1drA00.txt) computes half the signed width minus height difference with integer division and removes equal margins from the longer axis at 0036..006e and 00da..00f8. It draws a rounded square for nonnegative radius or a full arc for negative radius and composites the source through the mask using SRC_IN. [13n.A05](apk/2.26.43.72-bitmap-rounded/rounded13nA05.txt) at 004e and [KVt.call](apk/2.26.43.72-bitmap-rounded/roundedKVtcall.txt) at 028a use the helper.

**Inferred mapping.** Under progressive-render, rounded_preview_png supplies an oriented bitmap from verified local JPEG bytes. An odd dimension difference leaves one extra source pixel before square resizing. Rust accepts an edge of 1 through 4096 and a finite radius in output pixels. It filters with a triangle kernel and approximates mask coverage with 32 subpixel rows at the curved edge.

**Observed offline.** Tests cover portrait and landscape margins, fractional coverage, symmetry and very small circles. Across 24 images, four sizes and five radii, all 480 masks were symmetric and their integrated alpha areas were within 0.35 square pixels of the analytic area. Alpha-weighted color differences from Pillow bilinear crops were at most one level. Android edge coverage and filtering remain unverified.

## Inline thumbnail rendering

**Confirmed in Android 2.26.43.72.** [E2EThumbnailValidator initialization](apk/2.26.43.72-inline-thumbnail/inlineclinit.txt) defines the JPEG and PNG prefixes. [A02](apk/2.26.43.72-inline-thumbnail/inlineA02.txt) checks those signatures. This establishes format admission only. The separate [rounded bitmap helper](apk/2.26.43.72-bitmap-rounded/rounded1drA00.txt) composites source pixels through the shape with SRC_IN.

**Inferred mapping.** With progressive-render, call LocationThumbnail::preview_png with a PreviewScale or rounded_preview_png with an edge and radius on already available inline data. Both use the existing bounded decoder and embedded orientation. The 64 KiB wire ceiling remains unchanged. Rendering happens on demand outside storage. Scaling filters premultiplied color channels. Mirrored corners share mask coverage while retaining each source pixel's own alpha. No scan metadata or download is required.

**Observed offline.** Tests preserve signature-only inputs when decoding fails, exercise asymmetric opacity on an odd-sized circle and check transparent color bleed. A separate public API run used 24 oriented JPEGs and 24 RGBA PNGs. All 48 unscaled images matched reference pixels. The 192 circular outputs differed by at most two alpha levels from Pillow resizing with the same geometric mask. Per-screen Android rendering choices and native filtering remain unverified.

## Audio preview path

**Confirmed, Android 2.26.43.72.** The [retained methods](apk/2.26.43.72-audio-waveform/)
show KOQ.CPS, J5J.A0K and J5J.A0L writing a callback buffer to
ConversationRowAudioPreview's WaveformVisualizerView.A00. Its onDraw
(0032..009e, IWS.A0D and 3q0.A01) insets the rectangle by view padding and
halves its height in float. At 009e..0122 the signed byte plus 128 narrowed
back to a byte is equivalent to unsigned sample minus 128. Positive values
move down by that offset times half-height times 0.55 divided by 128.
The path moves to sample zero, then draws from index zero through N−2.
The x increment uses the integer width times index before float division by N−1.

**Observed offline.** Rust `model::waveform::preview_path` takes the inset
rectangle and borrowed bytes. Tests cover all byte values, fractional center,
the repeated first point and omitted final sample. Empty input yields no
commands as a Rust guard against the native first-element access.

**Confirmed, Android 2.26.43.72.** [Preview sources](apk/2.26.43.72-audio-preview-sources/)
show J5J.A0J and A3h attaching KOQ as IX7.A0U. IX7.A03 registers K55
with Android Visualizer at half maximum rate. K55.onWaveFormDataCapture
forwards the captured array directly. When A0U exists and the Visualizer is
absent, IeF.handleMessage (013c..0210) increments the player counter A08.
It initializes shared A1N once with 128 samples of a sinusoid modulated by
two absolute sine envelopes. Every fourth tick negates the existing bytes
modulo 256 before dispatch. Rust FallbackWaveform::frame lets callers share
that array while retaining distinct player counters. Only call with None
on a fallback tick. No Android audio capture or scheduling runs in Rust.

**Unknown.** Handset pixel agreement and any separate use of audio field
19 remain unverified. The event still records length only.

## Voice recorder seek bar

**Confirmed, Android 2.26.43.72.** [VoiceNoteSeekBar methods](apk/2.26.43.72-voice-seek/)
in com.whatsapp.voicerecorder show A00 resolving dimensions and colors.
onMeasure requests twice the thumb size on both axes before parent constraints.
onDraw (0026..015a) derives the thumb x from padded width with float scaling
and integer truncation. 3q6.A09 subtracts both vertical insets. The background
uses full width via 3q0.A03. The foreground begins at left padding. Integer
halving drops an odd track pixel. Pressing changes the radius from half to
three quarters of thumb size. A05 hides rectangles independently of the thumb.
A06 suppresses the foreground and circle at zero progress.

**Confirmed.** onTouchEvent consults ancestor delay policy on down. For a
delayed press, 3q1.A01 takes absolute horizontal displacement and the drag
starts only above touch slop. A01 truncates x before endpoint tests, then
scales into the configured range. A drag starts tracking, reports progress
and calls 3q5.A14 to request exclusive handling. Release reports a final
position before stop. A delayed tap starts and stops on release. Cancellation
ends active tracking without another selection.

**Observed offline.** Rust `model::voice_seek::SeekBar` accepts resolved layout
and input events. Tests cover notification order, cancellation, odd dimensions,
visibility and degenerate ranges. **Unknown.** Parent measurement, platform
gesture detector callbacks, resource colors, playback binding and handset
rendering remain outside this model. The control requires no field 19 samples.

## Stored voice segments

**Confirmed, Android 2.26.43.72.** [Audio ingress](apk/2.26.43.72-media-audio-ingress/audio-projector.txt)
shows Etl.A00 forwarding 1–192 waveform bytes to AQa. The
[display chain](apk/2.26.43.72-stored-voice/) starts with AQa constructors
assigning A09 and installing Akq case 34 as lazy A06. Akq.invoke at 0030..0068
divides signed bytes by 100 in float. J3w.A08 reads the list via 6oe.A1C.
AudioPlayerView.A02 sends it with a playback ratio to VoiceVisualizer.A05
and hides VoiceNoteSeekBar tracks. This resolves the stored sample path
separately from the audio preview callback.

**Confirmed.** A05 copies into source and display lists. onMeasure uses the
integer display width and only resamples from source when the width bound
is positive, below 100000, and differs by more than one spacing. 9fZ.A00
interpolates up to the original last value when expanding. When shrinking,
it accumulates the output/input ratio and averages each group crossing one,
then emits a remaining partial group. setPlaybackPercentage retains its prior
value for ratios outside [0,1] or NaN.

**Confirmed.** onDraw and A01 walk the stored list backwards from one
spacing inside the right inset. A02 centers vertical lines within the padded
height, floors amplitude at 0.006 and skips centers left of padding minus
stroke width. A clipped second pass colors the played portion, including
partial strokes. The optional filled and outlined bubble uses full view
height for its center. The seek thumb uses its own padded center.

**Observed offline.** Rust `model::voice_segments::StoredVoice` keeps both
lists outside the event journal. Its frame takes resolved pixel dimensions,
uses shared outer bounds for the waveform and seek overlay and returns draw
geometry. The 100000-segment allocation guard is local. Java arithmetic
checks covered all source lengths 1–192 and targets 0–256. Tests cover
remeasurement, sample signs, clipping, invalid progress and minimum height.

**Inferred.** Shared outer bounds approximate the player layout. **Unknown.**
Resource colors, device rasterization and live recording animation are unverified.

## Waveform input

**Confirmed, Android 2.26.43.72.** The [retained input methods](apk/2.26.43.72-voice-controls/)
show VoiceVisualizer.A00 subtracting the window origin and left padding from
raw x. The denominator is padded width multiplied by scaleX. The fraction
is clamped to [0,1]. onTouchEvent delegates without a listener. With a
listener, down records the anchor and movement by at least 0.015 starts a
drag (0054..0074). Only subsequent moves issue an integer target by
multiplying player duration converted to float by the fraction. Up and
cancel both return false and finish an active drag without resampling.
SoZ.A0Q clears a pending seek, A0Z stages the target and A0R applies it
if present. A threshold crossing alone therefore changes the display but
can finish with no target.

**Confirmed.** onInitializeAccessibilityNodeInfo advertises SeekBar scroll
actions when enabled. performAccessibilityAction consumes 0x1000 and 0x2000
even without a listener. With one, it moves by ±0.05, clamps, begins,
targets, finishes and announces. 0Fc.A0W clones the formatter from 0PR.A04,
whose constructor selects 1Wt.get case 21, NumberFormat.getPercentInstance.

**Observed offline.** StoredVoice::motion and accessibility produce ordered
callbacks. current_frame uses the visual position until frame synchronizes
from the player. The caller formats the announcement fraction for the locale.
Tests cover delay, threshold equality, scaled coordinates, no listener,
release, cancellation, limits and redraw. **Unknown.** Platform event routing,
localized speech and actual player timing have no device verification here.
An independent Java arithmetic comparison matched 5,000 synthetic motion
and accessibility sequences, including mirrored horizontal scale and signed zero.

## Recording waveform

**Confirmed, Android 2.26.43.72.** The [recording methods](apk/2.26.43.72-recording-waveform/)
include RQR.handleMessage forwarding a float to VoiceVisualizer.A04. A04
appends a sample, measures elapsed milliseconds since the prior nonzero
timestamp and starts invalidation if inactive. The constructor and 8t6.A0x
set the initial interval to 166 ms. A03 clears readings and resets timing.

**Confirmed.** onDraw (0046..006e) divides elapsed time by the last interval
without limiting the quotient to one. A01 walks newest first. Its line centers
use right padding while the distance calculation subtracts left padding.
The nearer edge selects the fade ramp before division by 2 spacings at entry
or 1.8 at exit. A01 applies cubic easing, using double precision for the
upper power. A02 multiplies the height by this gain after applying a 0.006
amplitude floor. Once a center falls below left padding minus stroke width,
A01 removes that sample and all older ones. An empty queue on entry ends
the redraw loop. Detach alone calls the superclass.

**Observed offline.** Recording::push accepts caller-supplied finite levels
and monotonic elapsed milliseconds. Recording::draw replaces a reusable
segment buffer and returns the redraw decision. Tests cover first-frame
timing, interval changes, edge removal, clearing and coincident readings.
Nondecreasing input time and finite levels are local guards. When elapsed
and interval are both zero Rust omits non-finite lines and keeps the queue.

**Unknown.** Device handling of non-finite canvas coordinates, microphone
level production and platform frame scheduling remain unverified.

## Recorder levels

**Confirmed, Android 2.26.43.72.** [Recorder evidence](apk/2.26.43.72-recorder-levels/)
shows T8c.AWR returning -1 when stopped, released or lacking a nonnegative
short. AWR (0098..00c2) scales the natural log by 0.25, subtracts double
bits 0x3ff94a8c20000000 and narrows to float before 0HS.A01 clamps to [0,1].
Zero becomes silence. SPG accumulates count, raw sum, count below 1000 and
all-zero and all-one flags. For negative samples the timestamp sentinel is
zero. AWR posts case 14 once after strictly more than 1000 ms of absent
readings and case 13 on recovery. SdT.A00 prepares the stream. AWR writes
the truncated level times 100 when possible and returns the float even on
write failure.

**Confirmed.** RQS.handleMessage publishes a widened float every scheduled
50 ms tick. SoZ constructs RQR with TCq case 10. Its atomic exchange resets
the pending value to double bits 1. RQR.handleMessage distinguishes empty,
-1 and a level forwarded to VoiceVisualizer.A04. Rust Latest uses an unused
float NaN for empty. Meter::poll returns the optional file byte to its caller.
The host supplies both clocks and storage. No recording is persisted here.

**Confirmed.** A9K.A01 reads signed bytes to -1, capping positive values at
0.99. The independent A9K.A02 path reads both endpoints and interpolates
interior points at index times file length divided by requested count, with
the division performed first in float. Its A00 reads unsigned values capped
at 99 and returns zero at EOF. 9In.A0i requires 64 points before building AQa.
TA9.run defaults to 43 for zero and divides the output by 100 for display.

**Inferred.** 8t1.A1E opens a FileInputStream. The in-memory reader models
a seekable regular file, including backward skips and the difference between
expected and actual cursor after EOF. [Android FileInputStream](https://developer.android.com/reference/java/io/FileInputStream)
describes backward skip support as dependent on the underlying file.
A failed seek ends the partial list. No file deletion is performed.

**Observed offline.** Rust matched a desktop Java calculation over all
65536 signed shorts and regular files of lengths 0 through 512 for message
output and eight preview counts. **Unknown.** Device-specific stream errors,
microphone readings, handler scheduling and user-facing effects of the
missing-input callbacks have no handset confirmation.

## Recorder input recovery

**Confirmed, Android 2.26.43.72.** The [callback and drawing methods](apk/2.26.43.72-voice-input-state/)
show TD1.invoke case 40 retrieving a short from OpusRecorder.getWaveformData.
T9p.run cases 14 and 13 call Co1 and ANg respectively on the recorder listener.
Ahh ignores both. Ahi.Co1 hides both chat waveforms as GONE via 6oi.A02 and
shows SlO.A06. 8t5.A0U creates a zero-to-one alpha animation. Co1 configures
one second per direction, reverse mode and infinite repetition. ANg restores
both waveforms and cancels the indicator.

**Confirmed.** Ahi's status branch resolves a weak owner and returns if
absent. Co1 shows 8zA.A03 and the A00 indicator with the same pulse via 8xT.
A08, A05, A0A and A01 become INVISIBLE, retaining their layout space. ANg
checks AeJ.A0F when dispatched. BKd restores the recording waveform and
replaces its sample list. BKc returns to preview with a 200 ms decelerating
transition, shows playback controls and resets the seek description to zero.
Both hide the indicator and cancel the animation.

**Confirmed.** VoiceStatusComposerFragment.CP7 resets the timing interval to
750 ms before BKd. Ai7.run updates it using elapsed time between nonzero
timestamps. VoiceStatusRecordingVisualizer.getTotalSegmentsCount uses width
minus right padding and stroke, divided by spacing, floored and incremented.
onDraw starts at half a stroke and assigns A07 to the first unfilled slot
as well as recorded values. A08 paints later slots. Only the newest recorded
sample uses cubic easing. Redraw stops strictly after the interval.

**Observed offline.** Meter polls drive chat and status changes. Tests cover
separate recovery paths, retained timing after BKd, fixed slots and the exact
redraw boundary. Rust rejects more than 100000 slots and uses zero phase for
coincident timestamps. Host code applies visibility and animation commands.

**Unknown.** Physical microphone behavior, native level extraction, actual
device colors, animation scheduling and resource-specific layout remain open.

## Voice status sampling

**Confirmed, Android 2.26.43.72.** [Recorder timing methods](apk/2.26.43.72-status-cadence/)
show AeJ.A00 reading positive seconds from 0x1abd or defaulting to 30
(AeJ class initializer and 8t4.A09). AeK.CFp divides the duration in
milliseconds by the measured segment count. A worker takes this period in
its constructor. A later measurement updates the controller value while an
existing worker keeps its original period. VoiceStatusComposerFragment.CP7
checks for the unmeasured sentinel and initializes the view.

**Confirmed.** 8we.A01 posts Ajk cases 46, 47, 48 and 41. Case 46 starts
the recorder. Cases 47/42 sample every 16 ms, ignoring -1 and accumulating
the other normalized levels in float. Cases 41/43 average and reset the
nonempty accumulator on the worker interval. An empty window generates
no bar. Ai7.run case 4 delivers the average when the owner still exists.
Cases 48/45 report elapsed time immediately and every 150 ms. Ai8.run
case 4 calls AeJ.A06, which rounds remaining seconds up and hides the text
after 500 ms within each of the final three seconds for limits above three
seconds. Reaching the limit starts recorder shutdown.

**Observed offline.** Rust Cadence shares Meter conversion with chat. Pass
the next_due task's short to dispatch for Sample, apply Reading through
Status::update, and deliver Bar(Some(value)) through Status::push at UI time.
Tests cover valid silence, missing levels, delayed execution, ties, resize,
countdown thresholds and completion. The host supplies monotonic time and
handles storage, localization and the actual recording lifecycle.

**Inferred.** The model orders equal deadlines by insertion and assumes
successful recorder startup at worker creation. Rust waits for a positive
period instead of dispatching zero or sentinel delays. **Unknown.** Device
scheduling latency, native microphone values and shutdown timing are unverified.

## Voice status preview

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-status-preview/).
AeJ.A07 submits separate 9nV inputs for the display count and 0xc0
saved points. 9IY.A0i returns an empty list for a null file argument.
Otherwise it reads A9K.A01 levels and calls 9fZ.A00 unless the count
is -1. A supplied empty file therefore goes through the zero-fill path.
AJK.accept case 2 passes the display list to AeJ.A03 at zero progress.
Case 3 multiplies each storage level by 100, truncates and narrows it to
a byte (00ca–00d4). This loses precision, so the initial preview uses
the original levels. The storage count is independent of chat audio.

**Confirmed** AeJ.A08 reads saved signed bytes divided by 100, including
-1. A null array becomes an empty list before resampling. If the count is
not positive it retains the list in A0B. AIp.onGlobalLayout consumes it
after measurement. 8zA.getPreviewSegmentsCount floors the full width
divided by spacing, with no recording stroke or padding adjustment.

**Observed offline** in StatusPreview tests. The caller can repeat layout
after measurement. Rust returns no view for a missing file, invalid geometry
or more than 100,000 bars. A restored null array yields silence at positive
width. The model retains private samples in memory only.

**Unknown** on device. Async completion order, recorder file changes
between reads, audio preparation and playback timing remain unverified.

## Voice status seeking

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-status-seek/).
AeL constructor takes the supplied positive duration or the ShV.A01 file
duration. AJ6.onProgressChanged case zero samples the bound bar and forwards
the user flag. AeL.A02 divides progress by 1000 before multiplying by
duration in float (3q1.A05), rounds via Math.round (1U5.A02), limits to
duration minus 51 ms and floors at zero (8t4.A00). It publishes position
even for a programmatic change. Only the true flag requests a localized
description through 8zA.setSeekbarContentDescription.

**Confirmed** AJ6.onStartTrackingTouch saves state, publishes 9SZ, pauses
an attached SZ8, removes callbacks and samples without a description.
AJ6.onStopTrackingTouch first samples with a description. For 9Sa it
skips player operations. For 9Sb or a previous 9SZ it seeks if attached
and posts the tick. For 9Sc it posts first, seeks and resumes if attached,
then calls HNg.A04. It publishes the resulting state before resetting the
bubble dimensions through 8zA.A03 and setupPreviewProgressIndicatorSizes.
SZ8.A03, A0A and A07 identify the player operations by their MediaPlayer
calls and Opus failure strings.

**Inferred** the names idle, paused and playing follow the actions above.
**Observed offline** StatusSeek drives the existing SeekBar and returns
ordered host effects for delayed taps, cancellation, short clips and
detached players. Use one controller per bound bar and pass enabled touches.
**Unknown** on device. Player latency, asynchronous observers, resource
resolution and spoken output have not been tested.

## Voice status playback

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-status-playback/).
The AeL constructor binds Ajk.run case 49 to the preview. At 054e–059e
it reads SZ8.A02 (duration), then SZ8.A01 (position, default zero if
detached). Positive duration publishes position first, then duration.
All branches post the runnable again with a 16 ms delay. This is a
relative delay and does not guarantee a frame rate.

JW8.A00 wraps the inputs through 2QU.A00. KBB.Bnu forwards to R4O.invoke
case zero, which filters equal values. KB5.Bnu reads the opposite input
before 3We.apply case three constructs the pair. AJh.Bnu case 28 reads
first and second via 2LC.A06/A07, sets the waveform fraction, then calls
AeL.A01 only if fewer than 50 ms remain. SZ8.A09 stops playback and
SZ8.A06 releases the attached player. AeL clears the player, publishes
idle then zero position and calls HNg.A00 for focus cleanup. AJh.Bnu
case 27 uses 0x7f08071a for playing and 0x7f08075d otherwise.

**Observed offline** StatusSeek::tick updates StoredVoice and emits ordered
host operations. Tests cover the 49/50 ms boundary, stale and changed
samples, duration changes and player detachment. Call sync_waveform when
binding a view or after a seek, and render through current_frame.

**Inferred** the model processes active observers synchronously with a
single reset per changed pair. A reset writes zero directly to avoid
recursive dispatch on very short clips. **Unknown** on device are observer
reentrancy, actual callback latency, audio release and focus timing.

## Voice status play button

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-status-button/).
8zA.A01 begins with feedback. 8uM.A06 and 00c.A06 select view feedback
16 on SDK 30 and up. Older systems use 8uM.A04 with arguments 48 and
30 ms. A drag has no player action. Idle constructs a stream 3 player,
prepares it, seeks and starts. Only this branch posts the progress runnable.
The paused branch seeks and resumes if attached. Both successful paths
call HNg.A04 before HNg.A01 and publish 9Sc.

8zA.A01 exception ranges are in code units. Preparation at byte 011e
reports IOException or IllegalStateException then rethrows. The enclosing
IOException handler clears the player. A later IOException during seek
or start displays 0x7f121d55 instead. AeL.A00 pauses a playing preview,
publishes the first SZ8.A01 position, discards the second read and uses
the published value for accessibility before setting 9Sb and abandoning
focus. No progress callback is removed there.

HNg.A04 checks stream 3 through A05. Only zero volume reaches A03,
which requires more than 2000 wall-clock milliseconds since the last
notice. HNg.A01/A00 use flag 0x359e to dispatch IBS.run cases 15/16
or perform focus operations directly. HNg.A02 requests stream 3 with
gain hint 2 when a manager exists and ignores the result.

**Observed offline** Rust tests use a fake Player with changing position,
injected failures and both focus paths. AudioPolicy uses one supplied
timestamp per decision for both clock reads. The host resolves resource
IDs, executes effects, and supplies the shared audio listener and worker.
**Unknown** device focus grants, actual audio, vibration and UI timing.

## Voice draft discard

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-status-discard/).
VoiceStatusComposerFragment.Bki passes true to A0I. AHv.onClick and
8yp.A06 pass false. A0I checks the A09 audio reference before opening
a warning. Without it Back returns false and Close calls 2LD.A0x to
finish. With audio it binds mode 2 and back_button_pressed, presents
DiscardWarningDialogFragment, then pauses any preview through AeL.A00.

DiscardWarningDialogFragment.A2F selects message 0x7f125289 for mode 2.
AEo.onClick case 8 dismisses without invoking either cleanup callback.
AEs.onClick dismisses and dispatches CC1 for mode 2 with Back, BwQ
otherwise. CC1 calls AeJ.A05. States 02X.A0N and A15 transition to 9SP
with ACS.A04(300). The fragment recreates the recorder view (A0D),
restores the composer (A0A, Ajk case 28 after 100 ms when bound), hides
mentions and detaches the preview. BwQ calls AeJ.A04(true), which
unregisters a listener if present. Only a bound worker triggers recorder
focus and wake cleanup. Its handler posts Ajo case 19 to 8we.A00.

Both paths clear A0D and pending levels A0B, then queue each available
file via Ajk case 39 in audio and visualization order and clear their
slots. KmE.A0S treats absence as success and logs failed deletion.
BwQ finishes the activity after dispatch.

**Observed offline** Draft transfers owned handles to the host once.
Tests cover cancellation with an attached playing preview, absent audio,
worker and handler branches and duplicate callbacks. Ignoring repeated
requests while a dialog is pending is a Rust guard. **Unknown** on device
are UI transitions, worker timing and actual deletion. Host operations
are local and no file paths are recorded.

## Voice recorder layout

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-status-composer/).
VoiceStatusComposerFragment.A0D replaces the voice view under 0x7f0b3d76
when present, assigns ID 0x7f0b4261 and centers a match-parent child
(rule 13). Both missing-container jumps reach A07, then tint updates.
A07 preserves top and bottom while writing both physical and relative
horizontal margins. onConfigurationChanged calls A07 without rebuilding.
1AO.A03 truncates the four float channels after blending the selected
color 20% toward opaque black. 8zA.setBackgroundTint also invokes
VoiceStatusProfileAvatarView.setMicrophoneStrokeColor, which mutates
drawable 0x7f0809fe before applying the same background tint.

**Observed offline** with Android SDK build-tools 35.0.0. Reproduce with
`aapt2 dump resources "$apk"` and `aapt2 dump xmltree "$apk" --file res/kjg.xml`
(repeat for kjf.xml and f68.xml). The APK SHA-256 is in the linked manifest.

| Resource | Value | Use |
| --- | --- | --- |
| 0x7f070fc6, fc7 | 68 dp, 36 dp (land 140 dp) | Height and side margins |
| 0x7f070fc8, 0x7f080ef9 | 10 dp, f68.xml with 12 dp corners | 8zA constructor padding and background |
| 0x7f0e1730 | kjf.xml, fca 48 dp and fc9 38 dp | Profile square and bottom microphone left inset |
| 0x7f0e1731 | kjg.xml, fcb/fcc 9 dp, f1f 8 dp | Horizontal and vertical waveform padding |
| 0x7f070fcd through fd0 | 6, 9, 1, 1.5 dp | Normal and tracking bubble radii then outlines |
| 0x7f070fd1, fd2 | 4.299988 and 2.5 dp | Spacing and stroke |

**Inferred** from kjg.xml attribute order and the [VoiceVisualizer constructor](apk/2.26.43.72-stored-voice/storedVoiceVisualizerinitVLLI.txt).
The first radius, spacing and stroke use pixel offsets. The outline and
both later indicator dimensions use pixel sizes. The seek overlay uses
un-padded touch bounds, maximum 1000 and a hidden track. Recorder::preview
uses the measured waveform bounds supplied by the host. Tests cover
fractional density, replacement, reuse, rotation and a stored playback frame.

**Unknown** on device are the final constraint measurements, theme-specific
drawables and pixel appearance. No avatar or microphone media is embedded.

## Voice recorder lifecycle

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-status-lifecycle/).
8zA.onAttachedToWindow adds the preview layout listener when the observer
is alive. onDetachedFromWindow stops the avatar loader. The recorder
callback A07 and player callback A09 have independent null checks.

The recorder branch clears the worker reference, calls AeJ.A04(false)
and clears each job callback before 0GW.A0g(true) forwards cancellation.
[AeJ.A07](apk/2.26.43.72-status-preview/statusAeJA07.txt) identifies
A06 as preview and A05 as saved waveform. The controller link and A0A
visualization reference are cleared. The audio slot remains. The player
branch removes both observers and the pending tick before AeL.A01
resets the player. The live layout observer loses its listener last.

The [8zA constructor](apk/2.26.43.72-status-composer/composer8zAinit.txt)
binds AHv.onClick case 31 to 0x7f0b4267. SDK 35.0.0 aapt2 dump xmltree
for res/kjg.xml and dump resources resolve that button to 0x7f12527b
and delete icon 0x7f0805ae. 8zA.A02 invokes 8uM.A07 for feedback and
calls [AeJ.A05](apk/2.26.43.72-status-discard/discardAeJA05.txt)
when linked, then AeL.A01 for the bound player. No exit warning is shown.

**Observed offline** Window rejects stale completions with per-job weak
tokens. Hosts call complete before publishing results and perform the
requested cancellation. Detach returns the visualization handle without
queuing deletion. Tests cover active cadence, reattachment, an absent
recorder, a dead observer and explicit deletion with a fake player.
**Unknown** on device are actual worker interruption, observer races and
host file cleanup. Duplicate attach and detach suppression is a Rust guard.

## Voice duration text

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-voice-duration/).
8zA.setRemainingSeconds passes seconds through 8t2.A18 and 6qC.A07 to
A0M with no custom pattern and colon replacement disabled. A0M uses
0xdd when hours are positive and 0xde otherwise. Doubled h, m or s pads
to two digits. A negative value skips both divisions. The reminder audio
renderer uses this same English path after its existing visibility checks.

8zA.setSeekbarContentDescription uses 6qC.A0C for nonnegative milliseconds.
2LB.A06 truncates the remainder to seconds. A02 selects quantity IDs
0x117, 0x11c and 0x122 for hours, minutes and seconds. A0C includes zero
lower units. It combines hours and minutes with 0xf3 then seconds with
0xee, or minutes and seconds with 0xf4. The resulting phrase fills
0x7f125273. 0Fc.A0I/A0L/A0T access the locale resources through 0Pj.
0Pq.A00/A01 read string slices and fall back to variant zero for missing
quantity forms.

**Observed offline** in assets/cldr_strings.pack (SHA-256
`e731f6ad7a19bdd5fe9a8a94a87c612ef8240bb54615976779f811563d768c9b`).
The 11-byte header supplies a little-endian row count and index offset,
encoding byte zero and string pool offset. Each directory entry has a
seven-byte tag and relative offset. Locale rows have two 16-bit counts,
eight-byte string records and groups of seven-byte plural variants.
English clock records at 32889 and 32897 resolve to h:mm:ss and m:ss.
English quantity records begin at 33291, 33355 and 33443. SDK 35.0.0
aapt2 dump resources resolves the surrounding English phrase.

**Inferred** caller-selected fallback order. An offline reader check
loaded all 268 tags over English plus a base-language row where present.
This checks record decoding only. Host digits, integer plural selection
and the outer Android string are explicit inputs. **Unknown** are device
locale negotiation, runtime language changes and speech output.

## Voice duration plurals

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-voice-plural/).
`0Q6.<clinit>` assigns language groups to 36 `1VS` instances.
`0Q6.A00` expands pt_PT using the twelve regions in `0Pt.<clinit>`.
For integer units, `0Pq.A01` passes zero fractional operands to
`1VS.A01` and maps masks 0, 1, 2, 4, 8 and 16 to pattern slots 0 through 5.
The default slot supplies missing variants. A nonnegative signed 32-bit
millisecond timer reaches at most 596 hours and 59 minutes or seconds per field.

**Observed offline** with a local interpreter of the retained switch, comparisons,
remainders and jumps. For each switch ID 0 through 35, including default 35,
write one slot byte per integer 0 through 596 in ascending order. Both the
interpreter and Rust produced 21,492 bytes with SHA-256
`0cf70d2bce92122c1180ac9dcb07d871e641338c8a35845c7189e6043a9582b9`.
Tests retain a fingerprint per rule. Romanian 101 selects other and Breton 73
selects few. Use `duration::plural::rule("pt-PT")` for `Locale.quantity`.
Unknown languages return None. This helper covers only whole timer units.

**Unknown** on a device. The host still chooses the language fallback chain,
digit characters and surrounding accessibility phrase. TalkBack output is untested.

## Voice locale resolution

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-voice-locale/).
This supersedes the inferred row order in [voice duration text](#voice-duration-text).
`0Pj.<init>` gates loading on `0P8.A05`. `0Pj.A00` calls `0GL.A00` with
the CLDR flag set, so `0GL.A01` skips its special non-CLDR English branch.
`0P8.A02` honors explicit scripts and infers defaults for az, pa, sr, uz and zh.
For example zh-HK selects zh-TW then zh-HK, while an explicit Hans script
with HK selects only zh-CN. Portuguese uses pt for the twelve regions in
`0Pt.<clinit>` and pt-BR elsewhere before applying a matching region.

`0Pq.<init>` delegates to `0Pr.<init>`, which indexes rows by parent
position and skips unmatched entries. `0Pj.<init>` retries with US English
when no plain strings loaded. It chooses the plural rule by region, language
and finally root. `0Pj.A01/A03` consult the sparse map in `0Pj.<clinit>`
after normal lookup fails. The three joins can follow two alternate IDs each.
Oromo uses 0x119, 0x11e and 0x124 instead of the preferred unit IDs.

**Observed offline** using the pack identified above. A separate Python reader
and Rust agreed on 4,556 lines across 268 directory tags, interpreting sr-Latn
as an explicit script. With ASCII digits and the English outer phrase, each
line is tag, clock and description separated by pipes, UTF-8 with LF. In pack
order, seconds 0, 1, 2, 3, 7, 59, 60, 61, 62, 3599, 3600, 3601, 3661, 7202,
86399, 86400 and 2147483 yielded SHA-256
`675b6e25dba6b30918af5b07c4ae8d69273e65c686202137ec6209d8a5499a21`.

**Unknown** on a device. The host supplies the current locale components,
digits and surrounding phrase. Rust rejects incomplete timer resources.

## Application translation packs

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-voice-translations/).
`0GL.<init>` bypasses translated app strings when `0P8.A09` selects US
English. `0PT.<clinit>` populates 102 country entries with `0PU.A03`.
`0PU.A00/A01` index uppercase country pairs. Unlisted English countries
use US resources. With the CLDR flag clear, `0GL.A01` uses one English
parent. For example NZ reads en-AU. `0P8.A05` chooses the asset suffix
separately from the parent list. Slovak reads sk rows from strings_cs.
`0GL.A00` calls AssetDecompressor on the compressed strings archive.

`0GL.A02` accepts IDs 0x7f120000 through 0x7f12565f and adds 0x374 to
their zero-based index. The elapsed resource 0x7f125273 therefore maps
to 0x55e7. `0Pr.<init>` builds the plain string index in parent order.
`0Pq.A00` reads a pool offset and byte length. Encoding indices 0 and 1
are UTF-8 and UTF-16BE in `0Pt.<clinit>`.

**Observed offline**. Selected paths matched all 62 APK strings archives.
Across AA through ZZ the English selector returned 83 GB, nine AU, one CA
and 583 built-in paths. Refactoring the shared directory reader preserved
all 4,556 CLDR timer lines. Synthetic two-row packs exercise reverse directory
order, overrides, supplementary characters, absent keys and truncated data.

**Unknown** for actual translated app strings. The caller supplies decompressed
.pack bytes to `Translations::elapsed` and passes the result as the description
in `Durations::localized`. No Superpack decompressor is included. Rust rejects
malformed encodings. Device speech has not been verified.

## Compressed string index

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-translation-index/).
`0GL.A00` selects a compressed archive and calls AssetDecompressor.
`0GL.A02` maps ordinary IDs to pack keys. The row widths used by
`0Pr.<init>` provide a check on the decoded index.

**Observed offline**. Run
`cargo run --locked -p xtask -- apk-translation-index <apk> --id 0x7f125273`
with xz on PATH. The 62 archives contain 67 locale rows, 1,219,094 ordinary
records and 52,652 quantity groups. The elapsed phrase has a direct entry
in 63 rows. The three English overrides and es-ES lack it. A missing
override leaves parent and built-in resources available. Independent Python
lzma and Rust with xz agreed on counts and lengths for all rows at Android
IDs 0x7f120000, 0x7f125273 and 0x7f12565f (11, 63 and 63 direct entries).

**Inferred** from these assets. The single member starts with its name at
byte 56. After the two NUL-terminated strings and 20 bytes of metadata,
streams have 38-byte headers and four intervening bytes. Method 1 is XZ.
The small directory has the normal pack header and tags followed by big-endian
count pairs. Ordinary lengths are big-endian words in stream three. Another
stream contains delta IDs reset per row, followed by that row's quantity IDs.
Their ordering and range hold across every plain entry. With one offset per
plain string or quantity variant, all 62 computed table ends match pool starts.

**Unknown**. Method 42 still carries offsets and some text pools. The command
reads only index metadata and does not verify complete archive integrity,
resolve a phrase, or prove device speech.

## Application quantity lookup

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-translation-quantities/).
`0Fc.A0N` at 0056–007c accepts 0x7f100000 through 0x7f100373 and
subtracts 0x7f100000 before `0Pq.A01`. `0Fc.A0S` uses the same base.
`0Pr.<init>` indexes groups by key in parent order. The selected group's
default supplies absent variants in `0Pq.A01`. Pass the selected
`Quantity` to `Translations::quantity` for an unformatted template.

**Inferred** from the compressed columns. Within each locale the first
quantity delta wraps from the last ordinary ID modulo 65536. Subsequent
group keys strictly increase. One byte per group gives the number of selector
bytes. Those selectors start at zero and increase through at most five.
When each group has only a default, the two equal-sized streams are
distinguished by their first byte. Parallel big-endian words give lengths.
Run `cargo run --locked -p xtask -- apk-translation-index <apk> --id 0x7f100000`
to inspect the six direct lengths. Null entries preserve absent overrides.

**Observed offline**. Across 64 rows with quantities, 52,652 groups have
86,114 forms. Three English override rows have no groups. Rust and Python
agreed for all 884 candidate keys per populated row using the same inflated
columns. In sorted asset order then directory order, ascending key and
selector, big-endian lengths with 0xffff for absence produced SHA-256
`be5aaf262df51a9710d2cae6d005a579636953eacefd1ba8f8924a37a429f29a`.
Tests use synthetic packs for actual text selection and missing categories.

**Unknown**. The column comparison leaves the text pool and offsets
unverified. It does not establish handset rendering or decimal plural rules.

## Translation stream checks

**Confirmed** in [Android 2.26.43.72](apk/2.26.43.72-translation-index/).
`0GL.A00` delegates archive extraction to AssetDecompressor. The x86_64
libsuperpack.so in this build contains diagnostics for stream checksum
mismatches and XXH64. Those strings alone do not establish a layout.

**Observed offline**. Run
`cargo run --locked -p xtask -- apk-translation-index <apk> --audit-streams`.
The eight bytes at stream descriptor offset 26, interpreted little-endian,
match seed-zero XXH64 over the decoded bytes of every method 1 stream.
The independent Python lzma and libxxhash check matched Rust with system
xz for all 369 metadata streams and 17 XZ text pools. Ordinary lookup
checks only the columns it reads. The optional audit checks all XZ columns.
A successful checksum detects accidental corruption and provides no provenance.

**Inferred** for method 42. All 62 offset columns use width 32 and prefix
`fd34073477020203`. At byte 8, fe introduces a little-endian 16-bit
size and fd a 32-bit size. Each equals the outer uncompressed size and
is divisible by four. All 45 remaining text pools use width 8 and prefix
`fd34073477020904`. Their corresponding integer can differ from the
outer size, so the reader does not use it to allocate a buffer.

**Unknown**. The 107 method 42 streams have only framing checks and
report verified=false. Their decoded bytes and checksums, full member
reconstruction and rendering from the original archives remain unverified.

## Method 42 blocks

**Confirmed** by static inspection of Android 2.26.43.72,
`lib/x86_64/libsuperpack.so` SHA-256
`481c4ce71d1070cab27bc6437c3206bb85af4f91c381bf397afa2ed7a0478a97`.
[0GL.A00](apk/2.26.43.72-translation-index/) delegates extraction to
AssetDecompressor. Inspect the native range with
`objdump -d -Mintel --start-address=0x355d0 --stop-address=0x356c9 libsuperpack.so`.
The routine at 0x355d0 reads a 32-bit lane at 0x40 + 4 times the lane index.
For widths through 15 it masks off low bits and shifts the lane right.
Below 65536, 0x3565d shifts in bytes from a shared cursor at 0x80 using
the buffer at 0x88. The branch at 0x355f8 handles wider reads by taking
the high part first, normalizing and then taking 15 low bits. Rust bounds
width to 30 and leaves the cursor unchanged on exhaustion.

**Observed offline**. The 107 method 42 streams have 214 blocks accounting
for 9,168,008 payload bytes plus 13,096 bytes of headers and trailers.
`apk-translation-index --audit-streams` exposes both stream-relative
payload ranges. The first profile is 21 for pool streams and 14 for offsets.
The second is 12. Each descriptor has marker 3, a varying integer, profile,
count 8, eight values in [65536, 16777216), and a payload length. Both
payloads must fit and exactly two zero bytes must remain.

**Inferred**. Treating the eight values as initial lanes, Rust and a separate
Python implementation matched on 53,072 synthetic reads. Iterate assets in
APK order, then streams, blocks, widths 0 through 30 and lanes 0 through 7.
Reset state per read and append the result as four little-endian bytes
followed by the one-byte consumption. SHA-256 was
`e81e3b9c7a99d63f620be9094777ecd9d84a3825cc508d23663821a1a257c55d`.

**Unknown**. The varying integer, adaptive symbol model, actual lane schedule
and full decoded result remain unverified. Method 42 still reports
verified=false. No native APK code ran in this comparison.

## Method 42 adaptive reads

**Confirmed** by static inspection of Android 2.26.43.72, the x86_64
libsuperpack.so identified in [Method 42 blocks](#method-42-blocks).
The 0x351d0 initializer switches via 0x65b0. Mode three calls 0x358b0,
whose table at 0x3bc48 has a relocation to 0x34f80. That allocator
fills nodes with 0xfc. The low nibble stored at 0x35540 determines the
power-of-two allocation at 0x354b0. Mode three is the observed block marker.

At 0x34fa0 the state byte indexes a probability at 0x64b0. Multiply it by
the lane. A decision is one when the low product byte plus the probability
reaches 256. For one, take the product shifted right eight. For zero,
subtract that quotient from the lane. The state plus decision selects
the next state at 0x63b0. All transitions are even, so Rust retains only
even probability entries. SHA-256 for file bytes 0x63b0 through 0x65af is
`2fb2db81ec87f9b84803f61f9605b2047728a0cbd6eec76d7318f7e7b1deec86`.
Below 65536 the lane takes one byte from the block cursor. The symbol
routine at 0x35070 starts at the leaf boundary shifted right by the
requested width, then doubles the index and adds each decision until
it reaches a leaf. Rust stages updates so a truncated read commits nothing.

**Observed offline**. Rust and Python using the original tables agreed on
334,185 results and byte counts. In APK order, start each block with a fresh
depth-eight tree. For i from 0 through 2047 use lane i modulo eight.
Every third operation starting at zero reads node one directly. Others
read a symbol of width lane plus one. Stop each block at exhaustion.
Concatenating little-endian u16 values and u32 consumed counts gives SHA-256
`d6a0b335231a1d499fa0fe1d2dcb4db2f6613b9089844df973875f4b141384f1`.

**Unknown**. This synthetic schedule tests the arithmetic. It does not
establish the native context and lane sequence or decode a complete
method 42 stream. No APK code ran in this comparison.

## Method 42 offsets

**Confirmed by static inspection.** Android 2.26.43.72, x86_64
libsuperpack.so identified under [Method 42 blocks](#method-42-blocks).
The mode 2 branch at 0x23dde reaches 0x22f60. Preset 1 at 0x2c42d
selects four-byte words. At 0x237a6 lane 1 uses the previous literal
decision. Lane 5 selects between direct bytes (0x235fa, previous byte
context) and a lane 4 residual added to the last byte of a prior word.
The scan at 0x23880 can skip the entire current three-byte prefix run.
0x22ce0 expands distance and length on lanes 2 and 3 respectively,
adding the prediction from 0x24230 before copying overlapping words.

**Inferred.** Searching closer occurrences of the source word for the
longest common prefix reproduces the predictor on these assets. Rust
indexes positions directly and caps comparisons at 64 per word averaged
over a column, with a 1 MiB output ceiling. This avoids relying on native
hash bucket layout. Both blocks must end with no input and all lanes at
65536. The seed-zero XXH64 covers the big-endian word bytes.

**Observed offline.** Run `cargo run --locked -p xtask -- apk-translation-index
WhatsApp.1.apk --audit-streams`. All 62 second columns passed, totaling
1,305,208 words (5,220,832 bytes). Flipping bit zero in the first byte
of each first entropy payload separately caused all 62 decodes to fail.
Including XZ gives 448 verified columns of 493. This supersedes the
earlier framing-only status for offsets.

**Unknown.** Other profiles and predictor behavior outside the corpus
remain unverified. The remaining 45 mode 9 text pools have framing checks
only. A checked word alone does not establish its mapping to a resource.

## Reconstructed translation packs

**Confirmed.** Android 2.26.43.72, 0Pr.<init>, 0Pq.A00 and 0Pq.A01
consume a little-endian record directory and byte ranges as described
under [application plurals](#application-quantity-lookup). The last
eight bytes immediately before the four-byte member type in each
Superpack member header match the seed-zero XXH64 of the complete pack
for every XZ-backed asset. This check includes the directory, counts,
interleaved pointer records and original text bytes.

**Inferred and tested offline.** Retain the directory, convert each
row's two counts from big to little endian, accumulate the key deltas,
and pair the first offsets with ordinary lengths and the remainder with
variant lengths. Emit key, offset and length for plain records. For
groups emit key and count followed by selector, offset and length per
variant. Append the pool unchanged. Some pools have odd total lengths,
so decode UTF-16BE only after slicing the requested byte range.
The 17 matching whole-member checksums support this layout independently
of the individual column checksums.

**Observed offline.** Run `cargo run --locked -p xtask -- apk-translation-index
WhatsApp.1.apk --decode-text --audit-streams` and repeat with
`--id 0x7f100000`. Each returned 17 verified packs across 67 rows.
The 17 plain results for 0x7f125273 and 17 default plural templates
matched their recorded byte lengths when re-encoded. The library can
select a specific quantity with Row::lookup or apply locale precedence
through Translations on the returned pack.

**Unknown.** Mode 9 pool reconstruction and the whole-member checksums
of the remaining 45 assets remain open. No device rendering was tested.

## Mode 9 text pools

**Confirmed by static inspection.** Android 2.26.43.72 x86_64
libsuperpack.so, identified in [Method 42 blocks](#method-42-blocks).
0x23d91 dispatches mode 9 to 0x21be0. The two sizes at 0x21d46 and
0x21ed5 count bytes of 16-bit intermediates. The first phase uses a
previous-byte model seeded with LF at 0x21f18. 0x22089 switches phases
after copying a whole match. The Greek dictionary ends one symbol
before that copy finishes, so keep the excess as the first text symbol.
The literal decision and distance/length models carry over at 0x22501.

0x2253b classifies the penultimate symbol. A literal can select a
common byte (0x4cf0), a parity-dependent raw byte, a new dictionary
entry (0x2292f), or a prior index (0x22778). 0x22377 builds an LF-delimited
dictionary. 0x22ace expands codes above 255 after subtracting 256,
using the high bit to subtract 32 from the first byte. 0x22b46 returns
the actual length. All 45 mode 9 pools are shorter than the descriptor
bound, so the audit retains both bytes and decoded_bytes.

**Observed offline.** The two commands in [Reconstructed translation
packs](#reconstructed-translation-packs) now verify all 493 streams and
all 62 complete members, including 72,047,745 text bytes. Both selected
IDs returned 63 direct overrides across 67 rows. Flipping the first bit
of each compressed block separately caused all 90 mode 9 trials to fail.
No APK code executed.

**Correction to the single-row inference above.** Read offsets in record
order within each row, then advance to the next row. Using a global
plain/variant partition passed 59 member checksums and failed cs, es
and pt. A shared cursor passed all 62. The regression fixture places a
quantity group between two ordinary records from different locales.

**Unknown.** Other compression presets and builds, runtime locale
selection on a handset and visual parity remain unverified.

## Compiled text fallback

**Confirmed by static inspection.** Android 2.26.43.72,
[0GL.A02](apk/2.26.43.72-translation-index/index0GLA02.txt)
returns a nullable pack result. [0Fc.A0S](apk/2.26.43.72-translation-quantities/quantity0FcA0S.txt)
calls 0Pq.A01 at 0070 and Android Resources.getQuantityString at
0092 on the fallback path. The US English bypass and parent order are
documented above. The uncompressed resources.arsc member has a global
UTF-8 string pool at byte 12 and app package 0x7f at 3,059,972. Dense
default types 0x10 and 0x12 start at 6,208,372 and 6,589,508. Their
64-byte configuration records contain only the size and zeroes.

**Observed offline.** Reading every default slot yielded 22,888 strings
of 23,562 slots, including 0x7f124829 and 0x7f12482a referencing
0x7f1216c9. All 864 populated groups out of 893 returned templates for
all six categories with other fallback. Supplementary characters such
as the first character of 0x7f1207bb require paired surrogate decoding.
Validate both the encoded byte and decoded UTF-16 counts.

**Inferred offline fallback.** Use the selected pack and its parents
first. On absence, try the compiled default. Run
`cargo run --locked -p xtask -- apk-translation-index WhatsApp.1.apk --decode-text --locale en-AU`
to see the elapsed label use the default, or select
`--locale es-ES --id 0x7f100000` to see the Spanish parent supply the
default plural form. Direct row text stays absent in both requested
rows. The source field identifies where the lookup succeeded.

**Unknown.** Android configuration ranking beyond the default table,
spans, device rendering and quantity selection at runtime are outside
this lookup. The caller chooses a quantity category in Rust.

## Compiled resource qualifiers

**Confirmed by static inspection.** Android 2.26.43.72,
[0GL.A02](apk/2.26.43.72-translation-index/index0GLA02.txt) and
[0Fc.A0N](apk/2.26.43.72-translation-quantities/quantity0FcA0N.txt)
limit pack keys. The app's resources.arsc package 0x7f has larger
dense string and plural arrays with 23,562 and 893 slots. In each
84-byte type header the configuration starts at byte 20. Language
and country occupy bytes 28–31. The only non-locale override has
UI mode 0x20 at byte 49 and no other selectors. Combined or unknown
configurations are skipped. This extends the earlier default lookup.

**Observed offline.** Enumerating populated offsets independently and
then reading each through Defaults::direct yielded 50,481 string
overrides (70 locale tables plus 43 entries in one night table)
and 340 groups across 64 plural tables. All six category lookups
succeeded per group including fallback to other. The compiled forms
include 340 other, 226 one, 40 few, 11 many, 10 two and 4 zero.
No handset was used.

**Inferred.** The CLI checks the selected pack first within its ID
range. After a miss it tries compiled entries in reverse APK parent
order, then optional night and the unqualified default. A compiled-only
ID has no pack rows. Direct row output and default_text remain separate
from selection. Verify with
`cargo run --locked -p xtask -- apk-translation-index WhatsApp.1.apk --decode-text --locale es-ES --category one --id 0x7f100374`.
The selected qualifier was es-ES. Using en-US with --night and
0x7f12570a selected night. For 0x7f125c09, fr-CA selected fr-CA and
he selected iw. All four differed from the compiled default.

**Unknown.** Full Android locale ranking, device-specific configuration
changes, span rendering and runtime quantity rules remain unverified.

## Application integer counts

**Confirmed by static inspection.** Android 2.26.43.72
[0Fc.A0N](apk/2.26.43.72-translation-quantities/quantity0FcA0N.txt)
passes a boxed Long into pack lookup at 0046–0082.
[0Pq.A01](apk/2.26.43.72-voice-plural/plural0PqA01.txt)
at 0196–01b6 passes the signed integer, its double conversion and zero
fraction operands to the plural rule. Every i32 converts exactly.
[1VS.A01](apk/2.26.43.72-voice-plural/plural1VSA01.txt)
uses signed remainder. The Cornish branch at 024a–02e2 checks thousands
and decimal suffixes up to a million. Breton checks a nonzero million
multiple at 0550. The old 596 timer cutoff excluded both cases.

**Observed offline.** A separate bytecode interpreter used all 814
instruction rows of the retained method, with Java remainder signs.
For switch IDs 0 through 35 concatenate the selected slot bytes for
-1000 through 1000, then 1000k minus one, 1000k and 1000k plus one
for k from -1100 through 1100, then i32 minimum and maximum. Rust
matched all 309,816 bytes. The reference SHA-256 is
`73e304d3c32bb1b6596d45b3e745afcb7cd027f4d2999a2112e34ef814c67c14`.
The regression retains the FNV-1a fingerprint and the earlier timer vectors.

Run `cargo run --locked -p xtask -- apk-translation-index WhatsApp.1.apk --decode-text --locale ru --id 0x7f100000 --count 1001`.
The requested category was one. The 67 direct rows independently
selected 57 other, nine one and one many. Arabic 103 on 0x7f100374
selected few from a compiled table. The reported category precedes
any fallback to the group's other form.

**Inferred and unknown.** For compiled lookup the CLI applies the same
category as the pack. Android Resources.getQuantityString has its own
runtime rules. Device agreement, fractional quantities, counts outside
i32 and final argument formatting are unverified.

## Application decimal counts

**Confirmed by static inspection.** Android 2.26.43.72
[0Pq.A01](apk/2.26.43.72-voice-plural/plural0PqA01.txt) at 00d4–0194
separates numeric strings at the point. The decimal branch passes a
double, visible fractional digit count, whole component, fraction and
fraction stripped of trailing zeros to
[1VS.A01](apk/2.26.43.72-voice-plural/plural1VSA01.txt).
The latter two operands are integers. Keep the visible length separately.
For example, the Serbian branch uses the untrimmed fractional remainder
at 0a02. Gaelic at 0958–097c compares the double against 1, 11, 2 and 12
before the whole-component comparison. Thus a rounded input such as
0.999999999999999999 can select one even with a zero whole component.

**Observed offline.** The independent DEX interpreter used the retained
method with signed remainders and decimal operands. For each switch ID
0 through 35 the 156 whole values and 27 fractional spellings listed
in the decimal bytecode_fingerprint test yielded 151,632 category bytes
in loop order. Rust matched every byte. Reference SHA-256
`1465d30ebc2566e99a2898e436d6e0ea24db3f2c6a6c8ad2f532c123ad16d553`.
The integer regression remains separate.

Run `cargo run --locked -p xtask -- apk-translation-index WhatsApp.1.apk --decode-text --locale sr --id 0x7f100374 --decimal 1.10`.
This selected other. Replacing 1.10 with 1.1 selected one.
At 0x7f100000 the 1.10 query selected a pack template and classified
all 67 direct rows independently. JSON retains the decimal as a string.

**Inferred and unknown.** This models pack category selection for ASCII
decimal spellings with an optional signed i32 whole component and a
nonempty unsigned fraction fitting a Java long. Integer strings use
--count. [0Fc.A0S](apk/2.26.43.72-translation-quantities/quantity0FcA0S.txt)
also has framework and formatting paths. Using the pack category for
compiled templates is an offline approximation. Runtime framework
selection, larger operands and placeholder substitution remain open.

## Application template formatting

**Confirmed by static inspection.** Android 2.26.43.72
[0Fc.A0S](apk/2.26.43.72-translation-quantities/quantity0FcA0S.txt)
calls String.format with the selected locale, template and argument
array at 00a4. The pack category and arguments are separate inputs.
The voice paths [0Pj.A01](apk/2.26.43.72-voice-locale/locale0PjA01.txt)
at 003a and [0Pj.A03](apk/2.26.43.72-voice-locale/locale0PjA03.txt)
at 0058 also call the locale overload. A single pass prevents one
argument's contents from being scanned for the next placeholder.

**Observed offline.** Enumerated 308,995 ordinary and plural records
containing a percent sign across all 62 reference packs. With synthetic
text containing a positional marker and supplementary character,
integer -1234 and floating value 9.95, the Rust output matched
OpenJDK 27.0.1.1 String.format with Locale.US for 308,932 records.
Both rejected 63 entries containing a percent sign followed by a comma.
This comparison exercised the supplied arguments, not all possible values.
Reading raw text remains available without formatting.

Run `cargo run --locked -p xtask -- apk-translation-index WhatsApp.1.apk --decode-text --locale en-US --format-json args.json`
with a local file containing `{"arguments":["2 minutes"]}`.
The selected template remains in selection.text. The rendered value
is in selection.rendered. For an integer try ID 0x7f100000, --count 123
and `{"arguments":[123],"zero_digit":"٠","decimal_separator":"٫"}`.
Number symbols are host inputs. The defaults are ASCII zero and period.

**Inferred and unknown.** The renderer handles common string and integer
fields, one-place fixed decimals, width in UTF-16 units, ordinary and
indexed arguments, null and escaped percent signs. Unsupported conversions
fail. Android locale symbols, floating-point extremes, device speech and
the IllegalFormatException recovery at 0Fc.A0S 00ae remain unverified.

## Bundled English formatting retry

**Confirmed by static inspection.** Android 2.26.43.72
[0Fc.A0M](apk/2.26.43.72-format-recovery/format0FcA0M.txt)
catches IllegalFormatException and tests a flag at 0044–004c before
loading the alternate string. [0Fc.A04](apk/2.26.43.72-format-recovery/format0FcA04.txt)
compares the templates at 0000–0008. If different it calls String.format
at 0014 with the original locale and argument array. The log names
bundled English. An identical template or another formatting exception
rethrows the first failure at 0140–014a.
[0Fc.A0U](apk/2.26.43.72-format-recovery/format0FcA0U.txt) uses quantity
one only for integer 1. [0Fc.A0S](apk/2.26.43.72-format-recovery/format0FcA0S.txt)
compares the exact spelling to "1", so "1.0" requests quantity two.
The [pinned recipe](apk/recipes/2.26.43.72-format-recovery.json)
reproduces the four methods and exception tables.

**Inferred.** The offline CLI uses the default resource table for the
English candidate and selects one or other independently of the original
language. It requires an explicit count or decimal for plural recovery.
The optional english_fallback setting models the enabled branch for
missing arguments and type mismatches. Unsupported conversions and
local bounds stay errors. The original selection and template remain
visible. Only a successful second render sets used_english_fallback.

**Observed offline.** Run
`cargo run --locked -p xtask -- apk-translation-index WhatsApp.1.apk --id 0x7f12097a --locale ko --decode-text --format-json args.json`.
With `{"arguments":["abc"]}` the two ordinary Korean string placeholders
yield MissingArgument. With `{"arguments":["abc"],"english_fallback":true}`
the single English placeholder rendered successfully. The unassisted
renderer still matched all 308,995 OpenJDK comparisons described above.

**Unknown.** The runtime flag value, actual arguments at this resource's
call site, device locale and on-device recovery remain unverified.

## Channel status introduction

**Confirmed, Android 2.26.43.72.** The [retained methods](apk/2.26.43.72-channel-status-intro/targets.json)
cover ChannelStatusIntroBottomSheet.A2O (layout 0x7f0e03cd) and A2A.
A2A creates three LX/81S entries in order. Each uses a null listener and
a true final flag. The following hexadecimal IDs come from its constructor
registers, with the title obtained via LX/2LB.A14 and body via Fragment.A1N.

| Title | Description | Drawable |
|---|---|---|
| 7f120e25 | 7f120e24 | 7f080f06 |
| 7f120e23 | 7f120e22 | 7f080e18 |
| 7f120e21 | 7f120e20 | 7f080e83 |

Fragment.A1N calls Resources.getString. The preview therefore requests plain
text even for the annotated second description. A2A sets headline 7f120e27,
then LX/3q7.A0i binds primary label 7f120e26, content and size LX/Gdt.A02.
A2A installs LX/4Ul with discriminator 18. Its A02 branch at 063c packages
a true ChannelStatusIntroBottomSheet.continue entry for
ChannelStatusIntroBottomSheet.request via LX/3GV.A00 and jumps to
DialogFragment.A2G at 06ba.

**Offline implementation.** Run
`cargo run --locked -p xtask -- apk-translation-index <apk> --id 0x7f120e22 --decode-text --locale es --channel-intro`.
Each label independently checks the selected translation pack, then compiled
resources. The requested index ID only controls the accompanying lookup.
Missing text aborts the preview with the resource ID. Intro::activate consumes
the model and returns the local result for inspection.

**Unknown.** Device appearance, accessibility behavior, and the caller's
reaction to the result remain unverified. Drawable IDs identify assets only.

## Compiled inline spans

**Confirmed, Android 2.26.43.72.** The global ResStringPool in resources.arsc
starts at byte 12. Its 28-byte header reports 77,499 strings, three style
offsets and style data at relative byte 3,059,892. The offsets follow the
string offsets. Reading each descriptor index and inclusive UTF-16 bounds
until the all-ones name sentinel yields these records in storage order.

| Pool index | Referencing resource | Descriptor | Inclusive units |
|---|---|---|---|
| 0 | 0x7f120e22 | annotation;type=learn_more | 29–38 |
| 1 | 0x7f123339 | a;href=privacy_policy | 9–22 |
| 1 | 0x7f123339 | a;href=terms_of_service | 64–79 |
| 2 | type 21, entry 1333, map item 7 (zero-based) | span | 0–9 |

**Offline reproduction.** Run
`cargo run --locked -p xtask -- apk-translation-index <apk> --decode-text --id 0x7f123339 --styled-pool 1`.
Compare default_spans with styled_pool.spans. Defaults::styled follows the
default alias chain. Defaults::styled_pool also reaches the map-only entry.
Rust returns exclusive ends for both UTF-16 units and UTF-8 bytes and
rejects split surrogate pairs, reversed bounds, missing terminators and
out-of-range descriptors. Local limits are 4,096 spans per entry and 1,024
bytes per descriptor.

**Unknown.** The descriptors alone do not establish click behavior.
ChannelStatusIntroBottomSheet.A2A uses Fragment.A1N and Resources.getString
for the second description. Its plain presentation remains unchanged.
Offsets stay attached to the original string and never transfer to selected
translations or formatted output.

## Compiled resource arrays

**Confirmed, Android 2.26.43.72.** In resources.arsc, package 0x7f
type 3 has 57 default slots and 57 additional configuration tables.
The 84-byte type headers point to dense offsets. Each populated slot
has a 16-byte complex entry with zero parent. Its map keys start at
0x01000001 and increment by one. This differs from plural category keys.
There are 172 populated arrays with 679 items across the tables.

| Value encoding | Count | Interpretation |
|---|---:|---|
| 3 | 376 | Literal strings in the global pool |
| 1, 0x7f12 | 77 | String references |
| 1, 0x7f06 | 224 | Preserved resource IDs |
| 1, 0x7f07 | 2 | Preserved resource IDs |

**Observed offline.** Run
`cargo run --locked -p xtask -- apk-translation-index <apk> --decode-text --locale es-ES --night --arrays`.
An independent binary walk matched every inventory item, including the empty
0x7f030015. Selection checks covered all 57 slots for en-US, es-ES and ko
with night enabled. Slots 39–41 (decimal) select night. Slots 36 and 37
select es-ES and ko for those locales. String references were checked for
resolution. Other references remain numeric. The inventory retains every
reference without expansion. Local bounds are 128 configurations, 1,024
inventory items, 128 items per array and 1,024 UTF-8 bytes per text item.

**Inferred.** The selector reuses the compiled string qualifier order and
tries the selected pack before compiled text for string references.
**Unknown.** Android runtime overrides and per-screen consumers have not
been verified on a device.

## Display resource aliases

**Confirmed, Android 2.26.43.72.** In resources.arsc package 0x7f, types
6 and 7 supply the remaining 179 distinct array references. The first
177 colors end in expanded ARGB values. The two dimension aliases
0x7f070bf9 and 0x7f070bfa reach type 5 data 0xe02 and 0xc02 (14 and 12 sp).
The 8-byte simple entry precedes an 8-byte Res_value. A reference
(kind 1) restarts lookup with its target ID. The Rust reader retains
each selected ID and whether its table used the night qualifier.
Dimensions expose the signed high 24 bits over the radix denominator
(1, 128, 32768 or 8388608) with the original px, dp or sp unit.

**Observed offline.** Run
`cargo run --locked -p xtask -- apk-translation-index <apk> --decode-text --locale en-US --arrays --display-values`
and repeat with `--night`. An independent resource walk checked each path,
color and exact dimension against the same default and night tables.

| Mode | Colors | Dimensions | Selected array display entries |
|---|---:|---:|---:|
| Default | 2088 | 4743 | 196 |
| Night | 2090 | 4743 | 196 |

The two selections each reference 149 distinct display IDs. Across the
union of array IDs, 74 color lookups change with night mode. Inventory
rows retain their original references. Selected rows add display values.

**Inferred and unknown.** This models only default and night-only tables.
For example 0x7f07034b resolves to 16 dp in night-only lookup. A separate
night configuration with minimum width 360 dp and height 700 dp stores
32 dp. Device configuration ranking, theme attributes, XML selectors and
pixel conversion remain unverified. Unsupported values, cycles and paths
longer than eight entries are omitted from the scalar listing.

## Screen-qualified display values

**Confirmed, Android 2.26.43.72.** In the resources.arsc type 6 and 7
tables, the 64-byte ResTable_config starts at type offset 20. Relative
offsets 12 and 29 carry orientation and UI mode. Little-endian words at
30, 32 and 34 carry smallest width, width and height in dp. The dimension
0x7f070ea4 has a 260 dp value at minimum width 840 dp and no default entry.
Enumerating only populated default entries would lose it.

**Implemented offline.** Following [Android ResTable_config::isBetterThan](https://android.googlesource.com/platform/frameworks/base/+/refs/heads/main/libs/androidfw/ResourceTypes.cpp#2680),
filter incompatible tables per entry. Prefer greatest eligible smallest
width, then minimum combined width and height shortfall, then orientation
and night matches. Equal ranks keep the earlier table. Repeat for each
reference. The CLI assumes portrait for square windows. Smallest width
defaults to the shorter side. An optional third positive dp value specifies
a smaller minimum across orientations. Omit the screen to retain the
default and night-only lookup.

**Observed offline.** Run
`cargo run --locked -p xtask -- apk-translation-index <apk> --decode-text --locale en-US --arrays --display-values --screen-dp 360x700 --night`.
An independent walk compared all 109,324 scalar results and their paths for
359x700, 360x699, 360x700, 700x360, 840x700x340, 840x700, 600x900 and
1440x1800 with night off and on. Each selected array display reference
matched its scalar. Example results for 0x7f07034b in dp follow.

| Window | Day | Night |
|---|---:|---:|
| 359x700 | 32 | 16 |
| 360x699 | 32 | 32 |
| 360x700 | 64 | 32 |
| 840x700 | 32 | 32 |

**Unknown.** Results have not been checked on a device. Density, SDK,
screen class, layout direction and other unrelated qualifiers are excluded.
The 128-table bound is a local parser limit.

## Density and SDK selection

**Confirmed, Android 2.26.43.72.** The resources.arsc type 6 and 7
ResTable_config words at offsets 14 and 24 hold density and minimum API
level. IDs 0x7f070503 through 0x7f070505 have 160, 240, 320 and 480 dpi
entries without defaults. The first stores 4, 6, 7 and 7 px respectively.
0x7f07042f changes from 0 to −8 dp at API 24. API 26 changes 0x7f0600e1
from an RGB color to a string pool reference. API 28 overrides twelve
floating-point entries. API 31 adds 87 color entries including framework
references. A terminal reference outside the two local types remains raw.

**Implemented offline.** Following [Android ResTable_config::isBetterThan](https://android.googlesource.com/platform/frameworks/base/+/refs/heads/main/libs/androidfw/ResourceTypes.cpp#2784),
exclude newer SDKs and rank density after the size, orientation and night
criteria. Prefer the smallest available density at or above the requested
dpi, otherwise the largest available. An unqualified density compares as
160 dpi. Higher eligible SDK breaks remaining ties. Omitting either option
excludes that qualifier, preserving the earlier limited preview.

**Observed offline.** Run
`cargo run --locked -p xtask -- apk-translation-index <apk> --id 0x7f125c09 --locale en-US --decode-text --display-values --display-records --screen-dp 360x700 --density-dpi 320 --sdk 28 --arrays`.
An independent table walk checked 130,704 terminal records including
123,018 scalar results, with every selected path and array reference.
The dpi/API pairs were 120/23, 160/24, 161/25, 240/26, 241/27, 320/28,
321/30, 480/31 and 640/35 in both day and night mode. Without the new
options, the previous 360x700 night output was byte-identical.

**Unknown.** This follows current framework selection rules across the
requested resource levels. Historical platform differences, XML selector
evaluation, framework theme values, device rendering and pixel scaling
remain outside the comparison.

## Compiled color selectors

**Confirmed, Android 2.26.43.72.** The type 6 Res_value string entries
in resources.arsc identify 283 distinct binary XML selectors. Their
resource maps bind 0x010101a5 to color and 0x0101031f to alpha. Among 782
item nodes, 603 colors use theme attributes, 175 use references and four
carry literal ARGB. Boolean states use zero or all ones. The parser
retains application state IDs as well as framework IDs. Limits are 64 KiB
per file, 128 items per selector and 32 attributes per item.

**Implemented offline.** Following [Android ColorStateList](https://android.googlesource.com/platform/frameworks/base/+/refs/heads/main/core/java/android/content/res/ColorStateList.java),
choose the first item satisfying every positive and negative state.
Multiply the existing alpha channel by its modifier, round and clamp.
The library accepts a typed theme lookup callback. The CLI leaves missing
theme or framework values unresolved. A null selected index means no
matching rule. A selected index with null argb means unresolved input.

**Observed offline.** Run
`cargo run --locked -p xtask -- apk-translation-index <apk> --id 0x7f125c09 --locale en-US --decode-text --display-values --display-records --screen-dp 360x700 --density-dpi 320 --sdk 31 --selector-states 0101009e,010100a7`.
The display record data indexes color_selectors.by_pool_index.
An independent XML walk compared all ordered attributes, selected indices
and available colors. Day and night runs used API 23 with no active states,
26 with enabled, 31 with enabled and pressed, and 35 with enabled and
checked. Across 2,146 selections, 2,140 matched and 428 resolved to ARGB.

**Unknown.** Device theme choice, nested XML colors, framework assets and
actual rendering remain unverified. No default color is invented for an
unmatched state set.

## Application theme inheritance

**Confirmed, Android 2.26.43.72.** AndroidManifest.xml, application
attribute android:theme (0x01010000), references 0x7f1504de. The default
resources.arsc type 21 entry has no local map items and inherits from
0x7f150535. Following the parent word at entry offset 8 through the
unqualified tables reaches framework style 0x01030241 after 22 local
styles. The map count at offset 12 precedes attribute ID and Res_value
pairs. Night and API changes can select different parents.

**Implemented offline.** Following the [Android style bag merge](https://android.googlesource.com/platform/frameworks/base/+/refs/heads/main/libs/androidfw/AssetManager2.cpp#1266),
choose each parent using the same display configuration, keep the most
specific definition and resolve attribute aliases against the merged map.
Each winning entry retains its source style. Limits are 64 styles, 1,024
items per style and 32 attribute lookups. Local parent cycles and missing
local styles fail the lookup. A framework parent terminates local traversal.

**Observed offline.** Add `--selector-theme app` to the preceding
[selector command](#compiled-color-selectors), or supply an explicit
hexadecimal style ID. Across the same eight configurations, a separate
table walk matched every selected style ID, 808–821 effective attributes
per configuration and all 2,146 selector results. Concrete colors increased
from 428 to 1,874. The remaining evaluations contained 162 external
framework color references, 104 unresolved attributes and six unmatched
state sets. Omitting the option preserves the theme-free preview.

**Unknown.** The manifest theme is a baseline. Activity overrides, runtime
overlays, framework defaults and actual displayed colors remain unverified.

## Activity theme selection

**Confirmed, Android 2.26.43.72.** AndroidManifest.xml declares 846
activities and 37 aliases. Of the activities, 784 specify application-local
styles, 49 omit android:theme and 13 specify framework styles. Every
targetActivity names a declared activity. MediaGalleryActivity specifies
0x7f1504f0 while the application specifies 0x7f1504de.

**Implemented offline.** Follow the [alias target](https://developer.android.com/guide/topics/manifest/activity-alias-element)
and use the [activity theme or application fallback](https://developer.android.com/guide/topics/manifest/activity-element#theme).
Unknown names and dangling aliases fail. Framework styles remain explicit
with null selector_theme. Their selectors can still use literal colors.
The inventory groups local style paths by effective ID with a limit of
512 distinct local themes.

**Observed offline.** Add `--activity-themes` to the preceding
[selector command](#compiled-color-selectors) and use
`--selector-theme activity:com.whatsapp.gallery.ui.MediaGalleryActivity`.
An independent manifest and table walk matched all 883 assignments and
95 local style chains with their effective attribute counts in each of the
eight configurations described above. The gallery preview resolved
1,874 of 2,146 selector evaluations. Comparing the same state sets with
the application theme changed 128 ARGB results. An alias and its target
produced identical selectors. An activity without an explicit theme
matched the application, and a framework-only activity retained its ID.

**Unknown.** These comparisons evaluate the selector inventory under a
chosen theme. They do not establish which selectors the gallery displays
or whether an activity replaces its theme at runtime.

## Layout theme scopes

**Confirmed, Android 2.26.43.72.** The resources.arsc type 14 tables
name 6,211 distinct XML members containing 34,009 start tags. Matching
the attribute name index against the binary XML resource map for
android:theme (0x01010000) finds 101 declarations across 76 members.
62 are direct references and 39 are theme attributes. Matching by local
name alone missed these declarations.

**Implemented offline.** Following [Android ContextThemeWrapper](https://android.googlesource.com/platform/frameworks/base/+/refs/heads/main/core/java/android/view/ContextThemeWrapper.java#208),
apply the local style over the inherited theme. Node indices count XML
start tags from zero. Each scope runs from the declaring tag through its
descendants, ending before the next sibling. Apply outer scopes first.
Limits are 8,192 files, 64 MiB total XML, 1 MiB per file, 128 levels and
256 explicit overrides per file.

**Observed offline.** Add `--layout-themes --selector-theme app --view-theme 0x7f0e0082:4`
to the [selector command](#compiled-color-selectors). The WDSToolbar in
res/gj3.xml applies 0x7f1505b6 at index 4. One color result changed and
node 5 reproduced the base theme. Index 13 was rejected. An independent
walk matched all declaration offsets, elements, types and values. Using
the application theme at API 31 and 360x700 dp, with API 23 and 600x900
dp for the alternate layouts, all 62 direct styles and three attribute
references resolved. The other 36 had no usable local style binding.

**Unknown.** The XML tree excludes runtime inflation changes, expanded
includes, custom factories and overlays added by code. The caller chooses
the base theme. A missing binding returns an error for the selected node.

## Status privacy layout

**Confirmed, Android 2.26.43.72.** The retained
[StatusPrivacyActivity.onCreate](apk/2.26.43.72-status-privacy-layout/statusPrivacyCreate.txt)
sets content 0x7f0e149d and title 0x7f12479c at 002e–0054. It obtains
ViewStub 0x7f0b350b at 013a. At 0154–016c, LX/0c7.A0I returning true
selects 0x7f0e14a3. Otherwise 01f6–021c reads LX/00E.A0a(0x5c75) and
branches on the signed result. Both branches return to the same
setLayoutResource and inflate calls. The selected XML identifies the
initial controls before the activity populates them.

| CLI input | Layout | Compiled controls |
|---|---|---|
| dynamic | 0x7f0e14a3, res/j4a.xml | RadioGroup 0x7f0b0c57 |
| zero or negative | 0x7f0e14a4, res/j4b.xml | RadioButton nodes 2, 4 and 7 |
| positive | 0x7f0e14a5, res/j4c.xml | Three ViewStubs |

**Observed offline.** Run
`cargo run --locked -p xtask -- apk-translation-index <apk> --decode-text --locale en-US --display-values --screen-dp 360x700 --status-privacy 0 --activity-themes --layout-themes`.
The dynamic, −1, 0 and 1 previews matched the three layouts and standalone
title lookup. The manifest selects 0x7f150510. Its parent 0x7f150513 binds
0x7f040739 to style 0x7f1503de for all three radio buttons.

Combining both theme inventories exposes local style bindings for the
four layout theme attributes. A separate table walk matched all 95 local
chains. Counting activities without aliases, 116 bind 0x7f040739, one
binds 0x7f04092f and 821 bind 0x7f040027. None supply a local style for
0x7f040605. Its application binding points to a color. These are potential
contexts and do not establish which activity inflates a given layout.

**Unknown.** The caller supplies the branch inputs. Runtime values, later
inflation, audience state, submission and device rendering remain unverified.

## Dynamic status privacy rows

**Confirmed, Android 2.26.43.72.** In
[StatusPrivacyActivity.onCreate](apk/2.26.43.72-status-privacy-layout/statusPrivacyCreate.txt)
02c2–035c, the dynamic group uses LX/8Za.A0C. The
[helper methods](apk/2.26.43.72-status-privacy-rows/targets.json)
show that LX/0c7.A0I reads 0x4a82. With that predicate true, LX/8Za.A0C
inverts 0x6901. The alternate branch starts at 08b4. The following inputs
are true when explicitly listed. Unlisted inputs are false in the preview.

| Input | Initial effect |
|---|---|
| none | Inflate 11c6, 11be and 11c2 under layout prefix 0x7f0e |
| 62f2 | Substitute 11bf and 11c3 for the final pair |
| 6901 | Use only 11b2 as the initial group |
| 6c7d | LX/8Za.A0B delegates to LX/0c7.A0G, selecting 11b1 instead of 11b2 |
| 8956 | Append 11c7 at 04f8–05b8 if LX/0c7.A0C is false |
| A0D | LX/1Z5.A0D through LX/0c7.A0C suppresses 11c7 |
| A0E | LX/1Z5.A0E replaces 11c7 text 0x7f1247a7 with 0x7f1247a8 |
| 3685,5c75=4,7f88 | LX/0c7.A0D requires all three to add 11c0 |

At 06f8–0712 the activity inserts 11c0 at the index of the earlier
11c7 view. Without that child, 0896 appends 11c0. Row labels come from
android:text in res/jk7, jkz, jk3, jk0, jk4, jkm, jkn, jk1 and jk8 XML.

**Observed offline.** Add `--status-privacy dynamic --privacy-flags 8956,3685,5c75=4,7f88`
in place of `--status-privacy 0` in the preceding example. Seven CLI cases
covered all nine files and matched all seven label IDs against an independent
default string table walk. Unit tests enumerate 512 predicate combinations.
Omitting --privacy-flags retains the initial layout preview.

**Inferred and unknown.** The preview assumes a fresh, present group with
stable predicate reads and no saved audience list. Runtime configuration,
asynchronous updates, selected states and submission remain unverified.

### Saved privacy list rows

**Confirmed, Android 2.26.43.72.** StatusPrivacyActivity.onCreate 08aa calls
[LX/8Za.A0H](apk/2.26.43.72-status-privacy-saved/privacy8ZaA0H.txt), which
checks LX/0c7.A0I before setting a callback. For an explicit sequence of
[LX/8Za.A0G](apk/2.26.43.72-status-privacy-saved/privacy8ZaA0G.txt) calls
with a group present, 001a–0038 removes the previous view by LX/8DN.A02.
0058–0082 chooses 0x7f0e11ba (res/jkv.xml, SelectionCheckView 0x7f0b2e2a)
when A0B is true, otherwise 0x7f0e11bb (res/jkw.xml, WDSRadioButton
0x7f0b2e31). At 00fe–013e, LX/0c7.A0C true selects A06 (onCreate 064c,
11c0), false selects A07 (05b4, 11c7). A missing or detached anchor
means append. The replacement is entered in the map after insertion.

**Inferred.** With stable predicates and only these updates, keeping the
last occurrence of each key in arrival order reproduces removal and insertion
without repeated view searches. Numeric handles model equality only.

**Observed offline.** Add `--privacy-lists 1,2,1` to the dynamic flags
example. The preview showed 2 then 1 before jk8.xml. With flags
`A0D,6c7d,3685,5c75=4,7f88` they preceded jk1.xml. With `none` both
were appended. **Unknown** callback timing, live selection and submission.
The preview omits bound list names, counts and checked states.

### Saved privacy list binding

**Confirmed, Android 2.26.43.72.** The [A0G callback](apk/2.26.43.72-status-privacy-saved/privacy8ZaA0G.txt)
compares A09.isChecked() to the true returned by LX/1Xl.A1Y. At 0084–00a4
a false LX/8DN.A08 or a checked A09 clears v7. Otherwise 015c–0172
preserves true when A0B is true or LX/8Za.A00 equals four. The branch
at 016e targets 00a2, which clears v7. The alternate SelectionCheckView
receives v7 with animation disabled, and the radio branch calls setChecked.
The activity mode input is independent of the 5c75 configuration predicate.

[Retained binding methods](apk/2.26.43.72-status-privacy-binding/targets.json)
show LX/8Za.A05 assigning the title (2e33) via LX/88F.A01. LX/6oe.A1Z
compares A02 to close_friends. That key with A06 false selects 0x7f1246da,
otherwise A04 supplies the title. A01 fills the emoji label and accessibility
description (2e2d). LX/82M.A00 uses the size of LX/8DN.A01() for 2e2c.
Zero returns 0x7f124735 immediately. Positive sizes select plural 0x7f1002d5.
A0C adds a spaced bullet and 0x7f1257b9 via LX/1Xl.A0x.

**Observed offline.** With dynamic privacy flags add
`--privacy-lists 1 --privacy-bindings sample.json`. Use synthetic data.
The JSON is limited to 1 MiB. Each handle needs a final snapshot.
Optional top-level zero_digit defaults to ASCII 0.

```json
{"state":{"mode":4,"other_checked":false,"suffix":true},
 "lists":{"1":{"title":"Sample","emoji":"🌿","close_friends":false,
 "use_stored_title":false,"selected":true,"members":2}}}
```

The CLI returned 2 people • Edit in en-US and localized zero, one and
two for es-ES and de-DE. Tests cover 128 input combinations.
**Inferred** stable flags and final field values per handle. **Unknown**
live state transitions, platform emoji rendering and submission. The
preview binds initial values only and leaves built-in rows unbound.

### Dynamic privacy selection callbacks

**Confirmed, Android 2.26.43.72.** [LX/8Za.A0F](apk/2.26.43.72-status-privacy-selection/privacy8ZaA0F.txt)
reads a non-null LX/8DO and, with A0I enabled, saves A0J before clearing
the controls through A09. [Related methods](apk/2.26.43.72-status-privacy-selection/targets.json)
include A08 (three ordinary controls), A0D (reset to main), Cci (clear,
check the extra radio if present and set A0J), LX/8DO.A01 and LX/07Z.A0n
(first A07 mode, default 3). At 02bc a previously true A0J invokes Cci
again, overriding the projected controls even if the extra radio is absent.

* With A0B, 003e–00e6 checks A0F if present for any mode other than 4.
  The A05 loop visits every A08-selected list and checks its mapped view.
* Otherwise 00f6–0246 delegates ordinary modes in the three-control layout
  to A04 (0 and 3 use A0c, 1 uses A0S, 2 uses A0V). Single radio uses
  A08. Unknown modes fall back to the main radio. Mode 4 searches A05 in
  model order. No selection falls back to main at 01f2. A selected item
  without a mounted view jumps from 01c4 to 01e4 without trying another.
* Field names identify checked controls. A09 as a **field** denotes the
  extra radio. The **method** A09 clears the controls and A0J.

**Observed offline.** In the preceding synthetic JSON add a top-level
`"steps":[{"action":"refresh","modes":[4],"selected":[1]},{"action":"extra"},{"action":"clear"},{"action":"restore"}]`.
Optional extra_latched supplies initial A0J (default false). Each refresh
supplies ordered modes and selected handles, independently of initial
bindings. The history has one result per step. Eight CLI configurations
with 49 steps each matched expected field and handle sequences.

**Inferred and unknown.** Predicates and mounted controls stay stable in
this preview. It models final checkmarks after each callback. Actual event
ordering, null-model loading, title changes during refresh, animations,
and submission are outside this projection.

### Privacy labels on refresh

**Confirmed, Android 2.26.43.72.** For a non-null model the dynamic
[A0F callback](apk/2.26.43.72-status-privacy-selection/privacy8ZaA0F.txt)
uses LX/8DO.A04.size() and A06.size() at 029e–02b6 and through A07.
[Retained label writers](apk/2.26.43.72-status-privacy-refresh/targets.json)
show LX/8Za.A0A binding both counts in the ordinary three-row group.
LX/82M.A01 always formats the plural, including zero. A0C appends
the spaced bullet and 0x7f1257b9. The saved-list zero prompt does not apply.

The single radio uses the first mode (default 3) and substitutes LX/8DO.A00
for 4 at 02c8. The check-view path scans for the first mode other than 4
at 0266–029e and uses A00 if none exists. LX/8Za.A0E sets A01 and
writes the following resources to A0E, A0D and A0C when those views exist.

| A01 | Title | Detail | Drawable |
|---|---|---|---|
| 1 | 0x7f124199 | 0x7f1002d6, included | 0x7f080f40 |
| 2 | 0x7f12419b | 0x7f1002d7, excluded | 0x7f080732 |
| 0 (other) | 0x7f1241a0 | 0x7f1257b9 | 0x7f080e08 |

**Observed offline.** Add the following property to the binding JSON with
the preceding steps. Each key is a zero-based refresh step index. With
flags 6901, mode 4 and suffix enabled this yields My contacts except…
and 2 excluded • Edit. The CLI checked 360 refresh cases across eight
configurations. A separate compiled table walk mapped the icons to
res/f8z.xml, four density-specific WebP files and res/f07.xml respectively.

```json
{"refresh_counts":{"0":{"included":0,"excluded":2,"fallback_mode":2}}}
```

**Inferred.** With 6c7d but without 6901 the alternate branch targets
optional single-row views absent from the fresh three-row layout. The
preview reports no_views. **Unknown** runtime flag combinations, null
model loading and actual rendering. Output describes writes per callback.

### Privacy loading before a model arrives

**Confirmed, Android 2.26.43.72.** For a null LX/8DO,
[LX/8Za.A0F](apk/2.26.43.72-status-privacy-selection/privacy8ZaA0F.txt)
0000 branches to 00e8. [LX/0bd.A04](apk/2.26.43.72-status-privacy-loading/privacy0bdA04.txt)
reads status_distribution with default zero. A0F saves that mode in A00.
In the dynamic path, 003a skips the multiple-selection loop. Modes 0–3
reach 0216. With a single row, 022a–0246 checks A08 or A0F. Mode 4
without a list targets A08 alone at 0210, and unknown modes do so at
0162. A missing A08 therefore leaves the alternate control clear. A0J
still takes precedence at 02bc. The single row reaches A0E with zero
sizes at 0152–0156, mapping mode 4 to zero.

**Confirmed.** The three-row path schedules a separate count update via
[A07](apk/2.26.43.72-status-privacy-refresh/privacy8ZaA07.txt) at 0024.
The [retained loading methods](apk/2.26.43.72-status-privacy-loading/targets.json)
show LX/8bP.run case 24 (068e) calling LX/8Za.A01. LX/0bd.A07 and A08
read the included and excluded lists. LX/8DO's constructor stores them
as A04 and A06. LX/8bd.run case 42 (0e90) passes their sizes to A0A.
The preview takes synthetic counts only and never reads preferences.

**Observed offline.** With the earlier binding JSON and flags none, try
`"steps":[{"action":"load","status_distribution":1,"counts":{"included":1,"excluded":12}}]`.
The history shows a deferred pair. Omitting counts leaves completion null.
Single layouts reject counts because the immediate writer uses zero.
Four CLI configurations covered 32 loading states and four completion
cases, including the missing preference default and invalid inputs.

**Inferred and unknown.** A supplied completion describes the later
label write, assuming unchanged controls. Actual callback timing,
interleaving with a newer model and live rendering remain unverified.

### Cached privacy mode restoration

**Confirmed, Android 2.26.43.72.** [LX/0bd.A0F](apk/2.26.43.72-status-privacy-preferences/privacy0bdA0F.txt)
0014–0058 reads a singleton status_distribution unless LX/0c7.A0G
(6c7d) or 703b is enabled. Even then a missing or blank
status_distribution_modes falls back to the singleton. A nonblank string
splits on commas, trims each part and attempts signed base-ten conversion
(LX/0Cf.A0R, LX/0Fv.A01 and LX/0Cd.A06/A07). Failed items are skipped.
LinkedHashSet preserves first occurrence order. An empty parsed result
takes 00f4 and uses zero. A0E applies the same parsing to
status_distribution_mode_usage_order with no singleton fallback.

[Preference methods](apk/2.26.43.72-status-privacy-preferences/targets.json)
A03 and A04 default to zero. In [LX/8bd.run](apk/2.26.43.72-status-privacy-loading/privacy8bdrun.txt)
0ed0–0f20, A0F and A03 supply LX/8DO.A07 and A00 respectively. A0K
0000–0078 writes the scalar, updates the previous contacts mode only for
0 or 2, then removes and appends the mode before joining history with commas.
The changed check gates the later notification, so recording the current
mode still affects recency.

**Observed offline.** Add this cache property to the earlier binding JSON
with flags 6901,703b and mounted handle 1. The preview selects 1, uses
mode 2 for the title and projects usage order 2,4,1 after recording 1.

```json
{"cache":{"values":{"status_distribution":4,"status_distribution_modes":"4,2,4","previous_my_contacts_status_distribution":2,"status_distribution_mode_usage_order":"1,2,1,4"},"selected":[1],"counts":{"included":3,"excluded":2},"record_mode":1}}
```

**Inferred and unknown.** The preview uses synthetic handles in supplied
model order. Thirty-six CLI cases compared parsing and gate selection with
a host Java reference, including blank strings, non-ASCII digits, duplicates
and overflow. Android Unicode version differences remain possible. Recording
previews A0K alone. It leaves the separate A0L mode-set writer, notification
delivery and live account state untouched.

### Saving and restoring privacy modes

**Confirmed, Android 2.26.43.72.** [LX/0bd.A0L](apk/2.26.43.72-status-privacy-mode-save/privacy0bdA0L.txt)
005e–00a6 takes the first LX/8DO.A07 entry via A01 (empty defaults to 3).
Modes 0, 1 and 2 call A0O, which invokes A0K at 002a. Mode 4 calls A0K
directly. All other first values skip the scalar update. Later standard
modes never replace the first entry for this decision.

At 00a6–00da either 6c7d or 703b enables status_distribution_modes.
The writer collects 0, 1 and 2 in encounter order. With multiple standard
modes, [LX/07Z.A1K](apk/2.26.43.72-status-privacy-mode-save/privacy07ZA1K.txt)
drops the first from the removal list. A0L 0194–01f6 then filters the
original set into a LinkedHashSet. This preserves the first standard mode
in its original position alongside all nonstandard entries. At 02b8–02d6
the writer joins with commas. An empty set writes an empty string, so
the next A0F read falls back to the scalar. When both flags are off the
stored set stays unchanged.

**Observed offline.** Add `"save_modes":[4,1,4,0,2]` inside cache in
the preceding example. With 6901,703b the preview stores scalar 4 and
set "4,1". The radio refresh restores the first selected list and uses
the previous contacts mode for its title. Forty CLI cases checked four
flag combinations against an independent ordered-set calculation.

**Inferred and unknown.** Synthetic arrays model set iteration order,
collapsing duplicates on first occurrence. Both record_mode and save_modes
project from the original snapshot independently. The restored preview
reuses supplied selected handles and counts. Contact-list conversion,
notifications, device persistence and server submission remain unverified.

### Empty audience checks

**Confirmed, Android 2.26.43.72.** The [retained checks](apk/2.26.43.72-status-privacy-audience-check/targets.json)
have two callers. LX/0bd.A0P reads A04 (scalar), A0F (ordered mode set),
A07 (included list) and LX/8UH.A08 (saved lists). It passes the scalar
to [A0U](apk/2.26.43.72-status-privacy-audience-check/privacy0bdA0U.txt)
even if it differs from the first set entry. In LX/8iW.invokeSuspend
case 19, the legacy StatusEmptyAudienceGuard snapshot at 0a68–0aa6 uses
LX/8DO.A01 only for a singleton set and otherwise returns false.

* At 0012–003a, mode 1 signals an empty included list. Mode 4 tests
  LX/83B.A01, which takes the first A08-selected list in model order,
  or an empty list if absent. LX/8DN constructs A05 via LX/8cl case 45.
  Its loop calls LX/2LF.A0x, which skips failed member conversions.
  A positive display count therefore cannot establish nonempty membership.
* A0U 003c–00a2 also checks combinations. With the dynamic layout A0I
  true, A0T at 0012 jumps to the false return at 004a. A0V returns true
  for more than one mode or more than one selected list only when 703b
  is enabled and 6c7d is disabled. A guard signal can thus indicate a
  combination conflict even when a list has members.

**Observed offline.** Supply `"valid_members":{"1":2}` inside the preceding
cache example with 6901,703b. The cached check signals the two modes and
the legacy check returns false. A separate local interpreter followed
the A0U, A0T and A0V branches for 128 synthetic inputs before and after
a mode save. Both CLI checks matched all 256 projections. The comparison
supplied list conversion outcomes and feature values as inputs.

**Inferred and unknown.** Both paths use the same synthetic list snapshot.
A zero display count implies zero converted members. Missing filtered
counts otherwise produce null when the result depends on them. These
predicates alone cannot predict delivery, actual recipients or the
composers' subsequent behavior. No contact data is needed.

### Status composer callbacks

**Confirmed, Android 2.26.43.72** ([method evidence](apk/2.26.43.72-status-privacy-composer/)).
StatusEmptyAudienceGuard.A03 takes the allowed path for a missing model.
With a model, LX/8DO.A0D (isFailClosedPrivacyPlaceholder in toString) triggers EMPTY_ALLOW_LIST before the disabled-guard
shortcut. LX/80E.<init> and toString identify the three callback slots.
LX/80D.toString identifies the outcome, legacy invalid snapshot and block flag.

LX/8i7.invokeSuspend (011e–0278) allows KnownNonEmpty and delegates Resolved
to LX/82V.A00. The constructor requires a nonempty collection. A00 returns
Valid if present, otherwise the first item (LX/07Z.A0u). Thus a later Valid
overrides an earlier Empty. Valid allows immediately. Empty shows its reason
(LX/7eV.<clinit>) if blocking is enabled. Otherwise, like Failed and a null
outcome, it prompts for legacy confirmation only for a true legacy snapshot.
The LX/8ZZ singleton goes to cleanup without these callbacks. Its meaning is unknown.

**Offline preview.** In xtask apk-translation-index --privacy-bindings, set
`cache.composer` to e.g. `{"outcome":"resolved","block_enabled":true,"results":[{"result":"empty","reason":"NO_CONTACTS"},{"result":"valid"}]}`.
Read `privacy_rows.cache.composer.callback` (here `on_allowed`).
Supply `cache.saved_composer` separately with save_modes for the restored preview.
The inputs represent already selected paths. No outcome is reused across saves.
`unknown_legacy_snapshot` is a local diagnostic when the fallback needs missing
counts. The live recipient set, validation timing and actual dialog presentation
remain **unknown**. No callbacks execute and no status is sent.

### Status audience guard entry

**Confirmed, Android 2.26.43.72** ([guard](apk/2.26.43.72-status-privacy-guard/),
[posting branches](apk/2.26.43.72-status-privacy-composer/)).
StatusEmptyAudienceGuard.A02 resets the coordinator first. It schedules
LX/8iE case 5 only when the caller requests it, a model exists, lifecycle
is at least STARTED and both 878b and 8ef4 are true. LX/2LD.A1L calls
LX/0Iz.A00, whose ordinal comparison includes STARTED and RESUMED.
LX/7mX class initialization maps A00 and A01 to those respective flags.

A03 has independent entry conditions. Missing model allows. A placeholder
shows EMPTY_ALLOW_LIST before checking 878b. A normal model reaches validation
only with 878b. A00 tests a33 only for a resolved Empty. Thus turning off
8ef4 skips the early job without changing this posting decision.

**Offline example.** Add `"guard":{"requested":true,"lifecycle":"created","model":"present"}`
to cache in --privacy-bindings with --privacy-flags 878b,8ef4,a33.
The guard projection reports early_check false, validation_enabled true
and decision null (outcome still needed). Add a nonempty results array as
in the composer example to supply a resolved outcome. Use saved_guard for
the restored projection. These independent previews assume the same model
for both entry points. The live flags, scheduling and resulting audience
are **unknown**. No jobs are launched.

### Status audience coordinator

**Confirmed, Android 2.26.43.72** ([coordinator](apk/2.26.43.72-status-privacy-coordinator/),
[selection](apk/2.26.43.72-status-privacy-guard/),
[posting](apk/2.26.43.72-status-privacy-composer/)).
StatusAudienceValidationCoordinator.A02 cancels the previous job, clears
the job and cached result and increments the generation. StatusEmptyAudienceGuard.A02
calls it even for ineligible selections and increments again on launch.
LX/8iE.invokeSuspend case 5 delays 500 ms before obtaining the deadline.
Coordinator.A00 uses LX/7mX.A03 (8e64), returning null for zero and otherwise
adding the value clamped to 1000–3000 ms to elapsedRealtime (LX/2L9.A02).
A01 subtracts a fresh clock sample and floors the budget at zero.

At 009e–00c6 the worker stores a non-null result only for the current
generation at STARTED or higher. At 07ea–07fe only that generation clears
the job. Guard.A03 at 0072–009c cancels pending work, advances the generation
and takes the slot before later processing. Taking a result does not prove
it will match the posted audience.

**Offline projection.** With 878b,8ef4 enabled, add this cache.coordinator
array to the privacy bindings. The second selection owns generation 4.
The late completion for generation 2 leaves that job intact.

    [{"event":"select","requested":true,"lifecycle":"started","model":"present"},
     {"event":"begin","generation":2,"timeout_ms":1500,"now_ms":500,"check_ms":520},
     {"event":"select","requested":true,"lifecycle":"resumed","model":"present"},
     {"event":"finish","generation":2,"lifecycle":"started","has_result":true}]

The preview starts at generation zero. Supply begin after the delay and finish
with the observed nullable outcome. Use reset for coordinator A02 or take
only for the enabled posting branch. The trace runs separately from saved
mode projections. Actual scheduling, timeout races and result reuse are **unknown**.

### Status audience result reuse

**Confirmed, Android 2.26.43.72** ([reuse evidence](apk/2.26.43.72-status-privacy-reuse/)).
StatusEmptyAudienceGuard.A03 passes the slot to LX/8iv.invokeSuspend case
33. At 0090–00d6 it compares the first LX/0y2.A0Z key to LX/7y0.A00.
LX/81b.equals compares ordered audiences, account, blocked set and the
blocklist PN lookup, allowlist fixes and LID/Orion inclusion switches.
LX/7zd.equals compares mode, custom list ID and selected set.

At 0122–02c4 a witness must belong to a current unit and name a member
of that unit. Both contact lookups must produce an identity. LX/7ze
names the fields used at 02a0–02c4. Both contacts must be saved, with
equal resolved identities and enterprise flags. The first qualifying
witness leads to KnownNonEmpty. No qualifying witness leads to A0a
full validation instead. Both branches read A0Z again (00fc and 02d6).
A changed key yields Failed(InputsChanged), including after a witness
match. The composer then uses its legacy fallback.

**Offline projection.** Supply cache.reuse or saved_reuse (with save_modes)
inside --privacy-bindings. Both represent entry after the guard. Use stable
numeric handles for equal values across samples. For example, assign this
key to initial, rechecked and evidence.key:

    {"audiences":[{"mode":4,"custom_list":9,"selected":[1,2]}],"account":8,
     "blocked":[5],"blocklist_pn_lookup_enabled":false,
     "allowlist_fixes_enabled":true,"lid_and_orion_inclusion_enabled":false}

Set evidence.witnesses to the following array for a match at index zero:

    [{"audience":{"mode":4,"custom_list":9,"selected":[2,1]},"selected":2,
      "resolved":{"jid":3,"saved":true,"enterprise":false},
      "current":{"jid":3,"saved":true,"enterprise":false}}]

The preview reports needs_validation without a match or supplied results,
and needs_recheck when the second sample is missing after validation.
These are local diagnostics. Contact lookups, key construction and live
reuse remain **unknown**. Inputs are independent of the coordinator trace.

### Status audience key construction

**Confirmed, Android 2.26.43.72** ([key methods](apk/2.26.43.72-status-privacy-key/),
[model](apk/2.26.43.72-status-privacy-composer/),
[list lookup](apk/2.26.43.72-status-privacy-audience-check/)).
LX/0y2.A0Z iterates A0G output in order. Per model LX/8DO.A01 takes the
first iterated mode via LX/07Z.A0n, defaulting to 3. A0Z scans A05 for
the first LX/8DN.A08 selected row and copies A02 independently of mode.
A0M jumps to 0040 for mode 1 (A04 allow list), 003a for 2 (A06 deny list)
and 0024 for 4 (LX/83B.A01 first selected list members, empty if absent).
Other modes return the empty set. LX/07Z.A1S removes duplicate handles.
A0Z reads LX/EMy.A00, A01 and A03 in LX/81b constructor order, mapping
88d7 to blocklist PN lookup, 7da7 to allowlist fixes and 7d9c to LID/Orion inclusion.

**Offline example.** Replace initial in the preceding reuse example with
this equivalent snapshot. The duplicate member does not affect equality.

    {"models":[{"modes":[4],"allow":[],"deny":[],
      "lists":[{"id":9,"selected":true,"members":[1,2,1]}]}],
     "account":8,"blocked":[5],"enabled":["7da7"]}

Each key read may use either representation independently. Supply ordered
models after A0G expansion and explicit switch values for that read.
For raw models see the selection expansion below. Actual flag
values and live contact resolution remain **unknown**.

### Status audience selection expansion

**Confirmed, Android 2.26.43.72** ([expansion](apk/2.26.43.72-status-privacy-expansion/),
[key builder](apk/2.26.43.72-status-privacy-key/)).
LX/8DO.A03 first checks for 5 (LX/2L7.A17) and returns that mode alone
with empty lists. Otherwise at most one distinct mode and at most one
selected row keep the original model. On split, mode 4 contributes one
unit per selected row (LX/6ol.A1P). Other modes clear custom rows.
The copy mask 7ff6 replaces the mode set and custom rows while retaining
allow and deny lists. An empty expansion falls back to the original.

LX/8c3.compare case 28 orders the intermediate models by size and mode.
LX/0y2.A0G sorts again using LX/Fez.compare case 32. LX/8de.invoke case
49 ranks modes 0, 2, 1, 4 then others. At 0208 mode 1 jumps to 021a
with register v0 equal to 2. At 020c mode 2 jumps to 0218 and copies
v1 equal to 1. LX/8dU.invoke case 0 compares first selected list IDs.
LX/Fge.invoke case 23 sorts selected raw identity strings (LX/2LE.A1H)
and joins with NUL. Later 7f0f copies preserve the key fields.

**Inferred projection.** The first sort cannot affect distinct final keys
for these models. Equal final ranks for other modes share the same initial
sort value, and equal custom list keys are interchangeable. Rust projects
only key fields, skipping unrelated model properties. Use synthetic list
and contact handles assigned in ascending Java UTF-16 order for each
domain, with distinct handles for distinct strings and no embedded NUL.
Arbitrary numeric labels can change tie order.

**Offline example.** For any reuse key, replace models with selection:

    {"selection":{"modes":[4,1,2],"allow":[3],"deny":[8],
      "lists":[{"id":9,"selected":true,"members":[6]},
               {"id":7,"selected":true,"members":[5]}]},
     "account":8,"blocked":[],"enabled":[]}

The key contains deny, allow, list 7 and list 9 in that order. Already
expanded models remain supported. Live list membership and identity
resolution remain **unknown**.

### Fresh status audience validation

**Confirmed, Android 2.26.43.72** ([validation](apk/2.26.43.72-status-privacy-fresh/),
[reason names](apk/2.26.43.72-status-privacy-composer/),
[flag](apk/2.26.43.72-status-privacy-key/)).
LX/0y2.A0a iterates A0G order. With LX/EMy.A05 (878b) off it emits Valid
for every unit. With it on, A01 uses the status audience existence query
for mode 0. A positive result is Valid and zero is NO_CONTACTS. Mode 2
checks the filtered contact list before exclusions. An empty list is
NO_CONTACTS. Modes 1 and 4 pass the allow list or first selected custom
list to A02. Empty inputs give EMPTY_ALLOW_LIST or EMPTY_CUSTOM_LIST
before lookup. Other modes return Valid.

A successful scan returns Valid. On exhaustion A01 at 0366 and A02 at
00c2 compare nonzero LX/EdX.A01 to A07 first (ALL_RECIPIENTS_BUSINESS)
then A05 (ALL_RECIPIENTS_BLOCKED). Otherwise modes 1, 2 and 4 respectively
give ALLOW_LIST_NO_VALID_RECIPIENTS, DENY_EXCLUDES_EVERYONE and
CUSTOM_LIST_NO_VALID_RECIPIENTS. These are observed counter inputs to
the preview. Their production and the live database contents are **unknown**.

**Offline example.** For the preceding expansion example, use the same key
as reuse.initial and reuse.rechecked, omit reuse.results and set cache.fresh to

    [{"lookup":"no_contacts"},{"lookup":"found"},null,null]

With 878b true the last two nonempty custom units need observations.
The preview reports needs_validation until all required slots are supplied.
Replace both nulls with {"lookup":"exhausted","total":1,"business":0,"blocked":1}
to complete the scan. The valid allow unit wins. A changed second key still
produces inputs_changed. A matching witness skips fresh lookups. No device
contacts are queried or published.

### Deny-list contact rows

**Confirmed, Android 2.26.43.72** ([predicates](apk/2.26.43.72-status-privacy-deny/),
[scan](apk/2.26.43.72-status-privacy-fresh/)). LX/0y2.A01 mode 2 takes
LX/0wc.A0V output for the key's inclusion setting. LX/0Dn.A0W removes
type 22 before the empty check and the A01 counter assignment. Rows with
no UserJid still count but skip A0W. LX/0y2.A0N keeps only UserJid values
(LX/0Dj.A00), adding each direct LX/0bF.A03 mapping once.

LX/0y2.A0W returns on the first exclusion. Denied users increment A06.
LX/CxE.invoke case 1 supplies the business check (A07), then LX/8dg.invoke
case 31 supplies blocking (A05). LX/0y2.A0X first checks the key's blocked
set. Only a miss with 88d7 enabled and type 0 (LX/0Dn.A0d) consults the
phone mapping. A mapped handle is tested against the set. Without a
mapping the local LX/1dH.A0T predicate is used. The first eligible user
ends the scan.

**Offline example.** In a mode 2 fresh slot with 878b enabled and selected
handle 1, this row is denied via its alias before business classification.

    {"lookup":"deny_rows","scan":{"non_users":[],"aliases":[[1,2]],
     "rows":[{"kind":0,"user":2,"business":true}]}}

Use distinct alias sources. Supply type and user from the same contact.
The preview leaves required missing business or phone checks unresolved.
Actual identity mapping, business lookup and database query results remain
**unknown**. The scan uses synthetic handles only.

### Selected contact rows

**Confirmed, Android 2.26.43.72** ([selected contacts](apk/2.26.43.72-status-privacy-selected/),
[scanner](apk/2.26.43.72-status-privacy-fresh/),
[blocking](apk/2.26.43.72-status-privacy-deny/)).
LX/0y2.A02 records the original list size before calling A0O in order.
A0O returns null for type 22, a failed UserJid cast or a missing contact.
Those rows remain in the denominator. For a present contact, business
and block checks at 00ec and 0106 precede the unsaved rejection at 012c.
LX/8dg.invoke case 32 calls the same A0X as the deny path.
A02 stops on the first returned pair.

At 004a–008c, LX/0wj.A0M checks A02 presence. With A02 absent,
LX/192.A01 returns LX/11T.A13. Only the 7da7 branch accepts that alternate
predicate. The legacy branch requires A02 itself. The preview calls these
states address_book, alternate and unsaved. These labels describe field
tests. The origin of A13 and live lookup results remain **unknown**.

**Offline example.** For a mode 1 or 4 unit with selected handle 3, use
this fresh slot with 878b enabled and 3 outside the blocked set:

    {"lookup":"selected_rows","rows":[{"id":3,"kind":1,"user":true,
      "contact":"alternate","business":false}]}

With 7da7 enabled this yields Valid. Otherwise the list has no eligible
recipients. Row handles must match the selected set. Keep original order
and duplicates. A missing contact observation leaves the result unresolved
when needed. Use the explicit missing value for a known null lookup.

### Status contact query

**Confirmed, Android 2.26.43.72** ([query](apk/2.26.43.72-status-privacy-query/),
[mode dispatch](apk/2.26.43.72-status-privacy-fresh/)).
LX/0y2.A01 mode 0 and LX/0wc.A0V mode 2 pass owner presence, inverted
LX/0f5.A0H and the key's 7d9c switch to LX/10w.A01. The owner is
LX/09F.Aum, supplied separately from the key's Auj. Both require
is_whatsapp_user = 1, exclude the owner when supplied, always reject
@interop and reject @lid when A0H is false. SQL NOT LIKE also rejects
null identities. Positive raw_contact_id values and -2, -3, -5 qualify.
7d9c additionally permits -4 and -7 independently of the suffix check.

Mode 0 uses EXISTS. Mode 2 parses the matching rows. A0V skips failed
parses, types 5, 2, 11 (LX/0Dn.A0h, A0j, A0i), LX/0x9.A03 matches and
failed UserJid casts. The remaining rows feed the deny scan in cursor order.
**Offline example** for a fresh slot with 878b and 7d9c enabled:

    {"lookup":"contact_query","query":{"owner":1,"include_lid":true,
      "rows":[{"id":2,"domain":"lid","registered":1,"raw_contact_id":-7,
      "parsed":{"result":"skip"}}]}}

Mode 0 finds a row. Mode 2 returns NO_CONTACTS. Supply id and domain
together or both null. Use synthetic handles consistently, including
the same handle for raw and parsed user equality. A missing parsed
observation leaves a matching mode 2 row unresolved. Actual database
contents, parser behavior and live owner and flag values are **unknown**.

### Status cursor outcomes

**Confirmed, Android 2.26.43.72** ([exception classifier](apk/2.26.43.72-status-privacy-cursor/),
[existence query](apk/2.26.43.72-status-privacy-fresh/),
[contact cursor](apk/2.26.43.72-status-privacy-query/),
[worker](apk/2.26.43.72-status-privacy-reuse/)).
LX/0y2.A01 021a branches on a failed moveToFirst to 0248. After closing,
0254 jumps to 028e (Valid). A returned row instead goes via 0246 to
0294 and only a positive getInt is Valid. A normal EXISTS query returning
zero therefore yields NO_CONTACTS. Missing input is distinct from no_row.

In the covered query ranges, LX/2qg.A06 returns only for an
IllegalStateException message containing the exact case-sensitive marker
at 0014. LX/0y2.A01 then falls through to Valid, while LX/0wc.A0V returns
its accumulated rows, including an empty list. Supply the accepted prefix
as a deny_rows scan. A missing prefix leaves validation unresolved.

LX/8iv.invokeSuspend case 33 catches SQLException as Failed before the
second key read. Corruption and cancellation are caught first and rethrown.
The outer handler signals LX/8ZZ for corruption or an unrecognized illegal
state and cancels for cancellation. By default the preview reports these terminal
conditions without predicting a composer decision. Actual failure frequency
and live worker timing remain **unknown**.

**Offline example.** In a mode 0 fresh slot on a cache miss with 878b enabled,
compare {"lookup":"cursor","observation":{"event":"exists","value":0}}
with {"lookup":"cursor","observation":{"event":"no_row"}}. Only synthetic
exception text should be used. The preview retains just the marker match.

### Early status audience evidence

**Confirmed, Android 2.26.43.72** ([worker](apk/2.26.43.72-status-privacy-early/),
[selection scan](apk/2.26.43.72-status-privacy-fresh/),
[coordinator](apk/2.26.43.72-status-privacy-coordinator/)).
LX/8iE case 5 invokes LX/8gE case 15, which schedules LX/8ih case 13.
At 151c–1670 it builds the key, flattens selected sets and requires an
account, at least one unit and at least one selected identity overall.
Every mode must be 1 or 4. LX/0Dn.A0Z requires type 18 for each selection.

LX/0y2.A02 returns the original handle of the first qualifying row. A0a
pairs it with the unit at that index. After validation the worker reads
the key again, collects non-null witnesses and at 1812–187e requires
unchanged inputs, every result Valid and one witness per result. With
878b off A0a returns no witnesses. An individually valid audience can
allow posting while another empty unit prevents evidence preparation.

**Offline projection.** Add cache.early beside reuse without explicit
evidence. Use initial and rechecked keys and units in expanded order.
For a mode 1 unit selecting handle 9, an example units array is

    [{"rows":[{"id":9,"kind":18,"user":true,"contact":"address_book","business":false}],
      "check":{"selected":9,"resolved":{"jid":9,"saved":true,"enterprise":false},
               "current":{"jid":9,"saved":true,"enterprise":false}}}]

The check describes posting-time contacts. Checks stop on a match or a
changed posting key. A miss can use fresh data as usual. saved_early uses
saved_reuse independently. Without a transfer trace the preview assumes the job completed and
the coordinator transferred its result. Scheduling and actual live contact
state remain **unknown**.

### Status audience transfer

**Confirmed** in Android 2.26.43.72. StatusEmptyAudienceGuard.A02
[resets before launch](apk/2.26.43.72-status-privacy-guard).
[LX/8iE.invokeSuspend case 5](apk/2.26.43.72-status-privacy-coordinator)
at 009e..00c6 only stores a non-null result for the current generation
at lifecycle STARTED or higher. [Guard.A03](apk/2.26.43.72-status-privacy-composer)
at 0072..009c invalidates the generation and clears the slot while taking
it. Hence a second take cannot reuse a prior result.

**Offline projection.** Supply transfer on early or saved_early. For example,
a pending check cancelled at posting has this history

    {"generation":2,"events":[
      {"event":"select","requested":true,"model":"present","lifecycle":"started"},
      {"event":"take"}]}

With 878b and 8ef4 enabled this yields discarded and leaves fresh validation
available. Each history starts empty and ends at the posting take. An
unlaunched generation or another job occupying the final slot is an input
error. A populated slot still requires the supplied rows to produce evidence
and pass posting checks. Actual event timing remains **unknown**.

### Joined status posting

**Confirmed** in Android 2.26.43.72. [StatusEmptyAudienceGuard.A03 and
LX/8i7.invokeSuspend](apk/2.26.43.72-status-privacy-composer/) handle
missing models, placeholders and disabled validation before the slot
take at 0072..009c. On the enabled path A03 passes the slot at 0116 to
[LX/8iv.invokeSuspend case 33](apk/2.26.43.72-status-privacy-reuse/).
Its outcome supplies the posting callback. The early scheduling flag
alone cannot decide that callback.

**Offline projection.** Pair guard without results with reuse in cache,
or saved_guard with saved_reuse. For example, a present model at created
with 878b enabled skips early scheduling but still allows a freshly
validated Valid audience with a stable key. An incomplete probe leaves
guard.decision null. A placeholder instead shows EMPTY_ALLOW_LIST without
evaluating early, reuse or fresh. Explicit guard results retain the
independent comparison preview. Actual lifecycle samples remain **unknown**.

### Status legacy task

**Confirmed**, Android 2.26.43.72. [LX/8iv.invokeSuspend case 33](apk/2.26.43.72-status-privacy-reuse/)
at 1f24..1f38 attempts completion with LX/8ZZ and rethrows, ignoring the
boolean return. Cancellation uses AG3 at 1f44 instead.
[StatusEmptyAudienceGuard.A00](apk/2.26.43.72-status-privacy-composer/)
at 0182..0246 routes Failed and nonblocking Empty to the legacy task
(01ee..022a for direct await, 0250..029a for the bounded path).
KnownNonEmpty, Valid, blocking Empty and LX/8ZZ branch to AG3 at 03a0.
LX/8i7.invokeSuspend at 0274..0284 routes LX/8ZZ to cleanup.

**Offline projection.** For joined guard and reuse previews, legacy_action
reports await or cancel when determined. A cursor slot can supply
{"lookup":"cursor","observation":{"event":"database_corrupt"},"received_no_result":true}
to model delivery to the guard. This yields no_callback and cancel while
preserving database_corrupt. An unrecognized illegal_state also permits
this observation. Actual delivery and the ordering of competing tasks
remain **unknown**. Without a receipt both predictions remain unspecified
for these two faults.

### Status legacy return

**Confirmed**, Android 2.26.43.72. [LX/8i7.invokeSuspend](apk/2.26.43.72-status-privacy-composer/privacy8i7invokeSuspend.txt)
009e..00da passes true only for a singleton mode 1 with an empty A04 list.
[StatusEmptyAudienceGuard.A00](apk/2.26.43.72-status-privacy-composer/privacyGuardA00.txt)
00ca..00d8 stores that initial value. At 008e..00c2 a null bounded return
cancels the legacy task and retains the initial Boolean. LX/8Ze selects
LX/8ZZ for cleanup. At 034c..0380 only a non-null LX/8Zd.A00 overwrites
the Boolean. This differs from assuming the broader LX/8iW worker check
always supplied its answer.

**Offline projection.** For joined posting with legacy_action await,
supply cache.legacy_return or saved_legacy_return. For example,
{"result":"value","value":null} retains the initial check, as does
{"result":"unavailable"}. A true or false value replaces it.
{"result":"no_result"} selects no_callback. The final decision is under
guard, while reuse retains the original validation preview. Omission
keeps the existing snapshot projection. Actual timing and whether the
worker completes before its deadline remain **unknown**.

### Status posting deadline

**Confirmed**, Android 2.26.43.72.
[StatusEmptyAudienceGuard.A03 and A00](apk/2.26.43.72-status-privacy-composer/)
compute a single deadline at A03 0176 and reuse it at A00 010c and 028e.
[Coordinator.A00 and A01](apk/2.26.43.72-status-privacy-coordinator/)
disable the limit for zero, clamp other durations to 1000 through 3000 ms
and subtract elapsed realtime at each bounded wait.
[LX/0nA.A01](apk/2.26.43.72-status-privacy-deadline/privacy0nAA01.txt)
0070..007c jumps to 00c4 for a nonpositive budget, returning null before
the block runs. Guard.A00 014c and 01ee check the legacy deferred first.
A completed one takes the direct path even after expiry.

**Offline projection.** With enabled joined guard and reuse, supply
cache.posting_time or saved_posting_time. For example,
{"timeout_ms":1000,"now_ms":50,"validation_ms":1050,"legacy_ms":1050}
skips validation and keeps the initial composer check. Replace legacy_ms
with "legacy_ready":true to use the completed snapshot or legacy_return.
Only supply legacy_ms when a bounded second await is reached and pending.
Output budgets reports the absolute deadline and remaining times. Null
means no bounded wait at that point. Positive budgets assume the supplied
observations fit the interval. Actual completion order is **unknown**.

### Status wait interruption

**Confirmed**, Android 2.26.43.72. [LX/0nA.A02](apk/2.26.43.72-status-privacy-timeout/privacy0nAA02.txt)
schedules the LX/0nC runnable with its duration at 0014..0026.
[LX/0nC.run](apk/2.26.43.72-status-privacy-timeout/privacy0nCrun.txt)
00cc..00dc constructs LX/1hj with the runnable itself.
[LX/0nA.A01](apk/2.26.43.72-status-privacy-deadline/privacy0nAA01.txt)
00b4..00c4 compares that owner by identity, returning null for its own
timeout and rethrowing a mismatch. For CancellationException reaching
[Coordinator.A01](apk/2.26.43.72-status-privacy-coordinator/privacyCoordinatorA01.txt)
00e0..00f8, [LX/0dw.A06](apk/2.26.43.72-status-privacy-timeout/privacy0dwA06.txt)
returns true without a job or delegates to BQk. True returns null,
false rethrows. The guard's direct legacy await bypasses this wrapper.

**Offline projection.** In posting_time or saved_posting_time set
validation_exit or legacy_exit to timeout, cancelled_active (A06 true)
or cancelled_inactive (A06 false). For example, a validation wait starting
at 10 with now_ms 0 and timeout_ms 1000 can report timeout and legacy_ms
1000. The first budget remains 990 and the pending second budget is zero.
A completed legacy task can instead use legacy_ready. A propagated
cancellation leaves the guard decision unset. Omit exits for ordinary
returns. These are supplied observations. Live races remain **unknown**.

### Overlapping status posts

**Confirmed**, Android 2.26.43.72. [StatusEmptyAudienceGuard.A03](apk/2.26.43.72-status-privacy-composer/privacyGuardA03.txt)
0072..009c takes the cached slot before testing the stored posting job.
009c..00d8 returns early only when BQk is true, the models compare equal
and their A01 modes match. [LX/8DO.equals and A01](apk/2.26.43.72-status-privacy-cleanup/)
compare A07 as a set but retrieve its first iterated mode separately via
LX/07Z.A0n, defaulting to 3. Reordering later modes alone preserves a match.

[Guard.A01](apk/2.26.43.72-status-privacy-cleanup/privacyStatusEmptyAudienceGuardA01.txt)
cancels the stored job and validation deferred and clears both and the model.
A03 0208..0220 registers LX/8di case 25. The constructors and
[LX/8di.invoke](apk/2.26.43.72-status-privacy-cleanup/privacy8diinvoke.txt)
23ba..23f6 show the guard, posting job and completion cause passed to
[LX/8bR.run](apk/2.26.43.72-status-privacy-cleanup/privacy8bRrun.txt)
case 47. At 05d6..05fa only the current identity clears the references.
A non-null cause also invokes LX/3q3.A1N to cancel the deferred.

**Offline projection.** Set cache.posting_history to an ordered array, for example

    [{"event":"post","modes":[1,4],"other":7},
     {"event":"complete","job":1,"failed":false},
     {"event":"post","modes":[1,4],"other":7},
     {"event":"cleanup","job":1}]

Job 2 survives the stale cleanup. The other handle represents equality of
all compared fields except A07. Job numbers count launches from one.
Use worker with a nested coordinator step for early observations. Post
owns take. Missing and placeholder reset the coordinator. **Inferred**
the stored job stays active until completion or replacement in this
projection. Live queue ordering and intermediate cancelling states are
**unknown**. No posts are sent.

### Status model equality

**Confirmed** in Android 2.26.43.72. [LX/8DO.equals](apk/2.26.43.72-status-privacy-cleanup/privacy8DOequals.txt)
001c..00e8 compares the A07 mode set, four crossposting flags, ordered
allow and deny lists, mention permission and count, previous mode, ordered
custom lists, organization target, default suppression and placeholder.
[LX/8DO.toString](apk/2.26.43.72-status-privacy-composer/privacy8DOtoString.txt)
identifies the fields. A placeholder still takes the earlier guard branch.

[LX/8DN.equals](apk/2.26.43.72-status-privacy-model/privacy8DNequals.txt)
0014..0098 compares each row including the raw A03 member string.
It does not consult the derived member list. Changes to an unselected row
therefore also affect equality. [LX/8D1.equals](apk/2.26.43.72-status-privacy-model/privacy8D1equals.txt)
0014..0028 compares A00 inside a present target. A missing target differs
from a present target with a null field.

**Offline example.** In cache.posting_history repeat the following entry
with synthetic values, then change the order of allow to launch a new job.

    {"event":"snapshot","modes":[1,4],"fields":{
      "crosspost_fb":false,"crosspost_ig":false,"auto_fb":false,"auto_ig":false,
      "allow":[2,3],"deny":[],"can_have_mentions":true,"mention_count":0,
      "previous_mode":2,"org_default_suppressed":false,
      "custom_lists":[{"row_id":1,"selected":false,"deleted":false,
        "close_friends_renamed":false,"member_jids":"a,b"}]}}

The existing post event keeps its other handle. If an active comparison
needs to relate that opaque handle to a snapshot, the preview reports
insufficient information. Real model values and live job activity are
**unknown**. The output contains effects only.

### Status snapshot conversion

**Confirmed**, Android 2.26.43.72. [LX/8DN.A01 and LX/2LF.A0T, A0y](apk/2.26.43.72-status-privacy-members/)
split the stored A03 string on comma with limit zero via LX/0Cf.A0o and
A0m. Null produces an empty list. A0y skips [blank strings](apk/2.26.43.72-status-privacy-preferences/privacy0CfA0q.txt)
and appends the original token, including any surrounding spaces.
[LX/8cl.invoke case 45 and LX/2LF.A0x](apk/2.26.43.72-status-privacy-audience-check/)
then skip null LX/0Di.A02 results. [LX/0y2.A0Z](apk/2.26.43.72-status-privacy-key/)
ultimately compares selected contacts as a set. This can yield equal
validation keys even if the original member strings compare differently.

**Offline projection.** At any key read use modes and fields from a
posting snapshot, omitting the event tag. Add account, blocked, enabled,
list_ids and contacts. For a selected mode 4 row with list_id "x" and
member_jids "a,, b,a,bad" supply {"x":5} for list_ids and
{"a":1," b":2,"bad":null} for contacts. This yields selected handles
1 and 2. A missing required observation is an error. Use stable handles
across reads in ascending Java UTF-16 order for list and canonical contact
names. Only synthetic observations are used. Live conversion is **unknown**.

### Status custom-list counts

**Confirmed**, Android 2.26.43.72. [LX/82M.A00](apk/2.26.43.72-status-privacy-binding/privacy82MA00.txt)
counts the list returned by [LX/8DN.A01](apk/2.26.43.72-status-privacy-members/privacy8DNA01.txt)
before contact conversion. [LX/8cl.invoke case 45 and LX/2LF.A0x](apk/2.26.43.72-status-privacy-audience-check/)
append every successful conversion to an ArrayList. A repeated member
therefore counts twice at both stages. [LX/0y2.A0Z](apk/2.26.43.72-status-privacy-key/)
uses set membership for validation keys. LX/6oe.A1Z and LX/88F.A01
select the localized title only for an unrenamed close_friends ID.

**Offline example.** In privacy bindings replace lists handle 1 with the
following top-level fields. Other handles can still use lists.

    "list_models":{"1":{"row_id":1,"list_id":"close_friends","title":"Test",
      "emoji":"🌿","selected":true,"close_friends_renamed":false,
      "deleted":false,"member_jids":"a,,a,miss,"}},
    "member_contacts":{"a":7,"miss":null}

This displays three members, yields two conversions and represents one
distinct contact in a key. A supplied conversion map must cover every
nonblank token. Without it a nonempty row retains an unknown conversion
count unless cache.valid_members supplies one. Null title and emoji use
empty strings in the preview. Live resolution and rendering are **unknown**.
