# Incoming stickers

Evidence applies to APK **2.26.37.71**, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
This does not update the older comparison build's obfuscated names.

## Confirmed schema

`BZc` (Message) field 26 references `BZC` (StickerMessage); capitalization
matters. `BZC.dynamicMethod` allocates a 23-entry name array at `002e..0036`.
`6al.A1W` (`0000..000a`) supplies bookkeeping `bitField0_` at slot zero;
`Ayq.A11` (`0000..0060`) supplies slots 1–9. `BZC.dynamicMethod`
(`0042..00de`) supplies the remaining names. Its descriptor literal at
`00de..00e2`, passed to `newMessageInfo` at `00e6..00ec`, has a ten-integer
header followed by 22 scalar field/type/presence entries. Joining those entries
with the complete helper-produced array confirms this wire layout:

| Field | Name | Type |
| --- | --- | --- |
| 1 | url | string |
| 2 | fileSha256 | bytes |
| 3 | fileEncSha256 | bytes |
| 4 | mediaKey | bytes |
| 5 | mimetype | string |
| 6 | height | uint32 |
| 7 | width | uint32 |
| 8 | directPath | string |
| 9 | fileLength | uint64 |
| 10 | mediaKeyTimestamp | int64 |
| 11 | firstFrameLength | uint32 |
| 12 | firstFrameSidecar | bytes |
| 13 | isAnimated | bool |
| 16 | pngThumbnail | bytes |
| 17 | contextInfo | message |
| 18 | stickerSentTs | int64 |
| 19 | isAvatar | bool |
| 20 | isAiSticker | bool |
| 21 | isLottie | bool |
| 22 | accessibilityLabel | string |
| 24 | premium | int32 |
| 25 | emojis | string |

Fields 14, 15 and 23 are absent from this descriptor. Array positions are not
wire tags: the skipped numbers, integer `premium` and scalar string `emojis`
come from the descriptor, not assumptions about their names. Nested context's
complete current-build type is not traced here; only the existing context
projection's quote/expiration subset is used.

**Confirmed key domain:** `1qB.<clinit>` loads `WhatsApp Image Keys` into
`v7` at `0028..0034`. Its `sticker` / `STK` constructor branch at
`02a0..02be` passes that same `v7`, then saves type `A0t`. Stickers therefore
reuse the image HKDF domain. Exact-string xref for `WhatsApp Sticker Keys`
returned no references; this search alone would not prove the domain.

## Implementation and limits

**Offline implemented:** ordinary URL-bearing WebP stickers use `media-list`,
`media-open`, sealed `received_media()` references and `download_media()` behind
the existing comparison opt-in. Image-domain encrypted hash, MAC, padding,
plaintext hash and length checks apply; verified ciphertext is encrypted at rest.
The existing downloader's approved HTTPS hosts, one-shot reservation, 8 MiB
limit, expiration checks and account binding remain enforced. The CLI selects
visual playback for stickers. Synthetic tests establish descriptor decoding,
wrong-domain/corruption refusal, cached retrieval without a connection, sealed
reference projection, mixed-message refusal and quote/view-once exclusion.
Their plaintext is a crypto fixture, not evidence of a renderable WebP.

**Unknown/live unverified:** no incoming sticker stanza or handset/viewer result
has been captured. Animated WebP is accepted without separately validating its
frames; actual display/playback is unverified. Lottie-marked WAS payloads support [private export](wrapped-media.md). [Pack metadata](sticker-packs.md) is available offline. DirectPath-only retrieval, sticker sending, avatar/AI
semantics and timestamp units are not implemented or established here. A missing
URL refuses with `invalid media URL`; URLs/keys are not exposed by references.

**Recorded tooling limitation:** `xtask apk-proto-fields --class 'LX/BZC;'`
refuses this class with 22 fields against 13 directly visible names, because it
does not expand the two array-fill helpers. The refusal is correct; it is not
proof that the schema is unavailable. Reproduce the trace with `xtask apk-smali`
for `BZC.dynamicMethod`, `6al.A1W`, `Ayq.A11` and `1qB.<clinit>` against the
identified APK. Bulk dumps remain private under ignored `lab/`.

## Historical WebP preflight (2026-11-06)

Pinned43.72 Di4 normal fields/FPx parser confirm core sticker tags despite the
new audio oneof. The WebP-only receiver now compares whole MIME case-insensitively
within ASCII rather than stripping parameters/whitespace; invalid metadata and
Lottie cannot authorize cached plaintext or a new GET. Embedded audio, full Java
Unicode folding and native empty-file transfer remain unverified.
[Evidence and regression scope](apk/2.26.43.72-media-sticker-ingress/README.md).

## Declared display attributes (2026-12-12)

**Confirmed static.** In APK 2.26.43.72, [Di4.dynamicMethod](apk/2.26.43.72-media-sticker-ingress/sticker-descriptor.txt)
writes height and width into slots 8 and 9 at 006a..0084, isAnimated into
15 at 00c0..00cc and isAvatar and isAiSticker into 19 and 20 at 00f0..0108.
The descriptor at 0144 uses one oneof pair and one presence word. Subtract
those three slots to get the zero-based normal field ordinal, then read
the corresponding tag, type and presence triple. The tags are 6 and 7
(uint32), 13, 19 and 20 (bool). The last two follow the gap at 14–15.
This agrees with the separate BZC trace for 2.26.37.71 above.

**Implemented offline.** Rust Sticker maps those five fields into
StickerAttributes on an admitted MediaEntry. The optional sticker object in
`media-list --json` and its read-only HTTP response preserves explicit zero
and false. Missing values stay absent. These declarations do not establish
actual dimensions, playback or authorship. Text labels and emoji stay private.
The text CLI and sealed reference remain unchanged.

The literal-wire fixture in `sticker_projection_reference_and_cached_retrieval`
checks the complete JSON projection from the encrypted store, including redaction.
`sticker_display_fields_preserve_presence` checks missing and partial metadata
and the unsigned width limit. **Unknown live.** No handset sample has verified
these fields or the embedded audio branch.

**Confirmed consumer.** In the same build [FPx.A00](apk/2.26.43.72-media-sticker-ingress/sticker-projector.txt)
reads height and width at 01a2..01ae and copies animation at 027a..0282.
At 0246..026e it combines Lottie (bit 0), AI (bit 1) and avatar (bit 2)
into 9JS.A02. AI and avatar can coexist. Rust exposes their independent
wire values and preserves presence instead of copying the packed Java
storage representation. The WebP receiver still excludes Lottie.

## Embedded sound metadata (2026-12-12)

**Confirmed static, APK 2.26.43.72.** [Di4.dynamicMethod](apk/2.26.43.72-media-sticker-ingress/sticker-descriptor.txt)
puts Dhn at object slot 25 and terminates the descriptor with (26,60,0),
a message in oneof zero. [FPx.A00](apk/2.26.43.72-media-sticker-ingress/sticker-projector.txt)
checks audioCase 26 and casts the member to Dhn at 0348..0358. This is
nested inside the sticker, distinct from outer Message field 26.
[Dhn.dynamicMethod](apk/2.26.43.72-media-audio-ingress/audio-descriptor.txt)
at 00ba and its [decoded names](apk/2.26.43.72-media-audio-ingress/audio-fields.txt)
give the ordinary audio tags, including uint32 seconds at 5 and directPath at 9.

FPx normalizes empty hashes to missing at 037a..03a6. In the non-channel
branch at 0450..04ba it requires a key and location, checks the key length
against 32 and checks each supplied hash independently. The fresh path
compares fileLength as a signed long against zero at 04be..04ce. This
excludes a uint64 with bit 63 set. At 04dc it invokes
[0jZ.A08](apk/2.26.43.72-media-audio-ingress/audio-mime-selector.txt).
Exact AAC, MP4, AMR, MPEG and Ogg Opus matches return aac, m4a, amr, mp3
and opus respectively. FPx reads seconds at 05be. No PTT check occurs here.

**Implemented offline.** Rust decodes the single known oneof member as an
optional nested Audio. The media list projects declared bytes, format and
optional seconds as sticker.audio for the fresh encrypted shape. A missing
location, unsupported format, invalid length, wrong key/hash size or
view-once flag omits the sound summary. A structurally malformed protobuf
can still invalidate the envelope. The main selector, length, key and
player remain those of the WebP. A nonempty location is a structural check
only. No nested location, waveform, hash, key or label is returned.

**Unknown live.** This projection does not reproduce the 0304..0330
feature gate, URL policy, channel/update branches, stale-key reconciliation,
audio retrieval or synchronized playback. No live sound fixture is available.
The literal Dhn regression covers nested selection, redaction, directPath,
view-once exclusion and image-key separation. The boundary regression
covers all five exact formats, signed length and optional hash handling.

## Private sticker display

**Confirmed, Android 2.26.43.72.** [Di4.dynamicMethod](apk/2.26.43.72-media-sticker-ingress/sticker-descriptor.txt)
at 0144 and [FPx.A00](apk/2.26.43.72-media-sticker-ingress/sticker-projector.txt)
establish the fields below. The [oneof-aware decoder](apk-analysis.md#oneof-cases)
also reads this layout directly.

| Di4 field | FPx.A00 offsets | Android handling |
|---|---|---|
| 11 firstFrameLength | 01f4..020c | Positive Java int only |
| 12 firstFrameSidecar | 020c..023e and 0338..0348 | At most 10,240 bytes |
| 16 pngThumbnail | 02ac..0304 | Gated, nonempty, at most 65,536 bytes, DBg.A1T check |
| 18 stickerSentTs | 0282..029a and 0332 | Signed long, absent falls back to zero |
| 22 accessibilityLabel | 023e..0246 | Copied into 8tC.A0R |
| 24 premium | 0272..027a | Raw integer in 9JS.A00 |
| 25 emojis | 029a..02ac | Present string copied to 9JS.A09 |

**Offline implementation.** Only an admitted, unconcealed sticker event can
carry sticker_display. The optional private record retains explicit zero and
empty text separately from omitted fields. Duplicate or malformed strings
are skipped independently. The reader checks byte limits before copying
data. The thumbnail uses the same local PNG or JPEG signature check as
status previews. The sidecar and thumbnail types recheck their limits when
deserializing private events. Neither supplies a download location.
Debug output hides the metadata. The redacted media-list response and
sealed selectors stay unchanged.

**Verified offline.** Tests exercise direct and wrapped roots, encrypted
journal replay, a 64-bit timestamp, exact limits and overflows, and exclusion
of ambiguous, concealed or view-once inputs. **Unknown.** Timestamp units,
premium semantics, native preview feature availability, rendering and live
receipt remain unverified.

### Display flags and key time

**Confirmed, Android 2.26.43.72.** The [retained methods](apk/2.26.43.72-sticker-display/)
connect the Di4 descriptor at 0144 with FPx.A00. At 0246..0272 the
projector starts with Lottie (field 21), adds bit 1 for AI (20) and bit
2 for avatar (19), and stores the result in 9JS.A02. At 027a..0282
animation (13) goes to 9JS.A04 independently. At 009a..00b0 a presence
check on mask 0x200 gates field 10. DBe.A1C at 0000..000a multiplies
the signed long by 1000 and writes 8tC.A0G. This conversion does not
apply to field 18, the separate sticker send timestamp.

**Inferred units and offline behavior.** Rust interprets the scaled key
time as milliseconds and reproduces signed long overflow. Private events
omit missing declarations, including the packed value when all three
flags are absent. Older records remain readable. Tests exercise all
eight flag combinations, explicit false, zero, negative and overflowing
times, plus a wrapped sticker in the encrypted journal. The media list
and download selector keep their existing representations.

**Unknown.** Handset rendering and the use of this key time in live
refresh decisions remain unverified.
