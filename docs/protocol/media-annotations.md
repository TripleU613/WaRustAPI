# Interactive media annotations

**Confirmed, Android 2.26.43.72.** DiL field 30 and DiM field 25 carry
9AO entries. [EwA.A03 at 0520](apk/2.26.43.72-media-image-ingress/image-projector.txt)
and [F1B.A05 at 03a2](apk/2.26.43.72-media-image-ingress/video-projector.txt)
call [A9C.A02](apk/2.26.43.72-annotations/annotation-a9c-a02.txt).
[07Z.A1L](apk/2.26.43.72-annotations/annotation-07z-a1l.txt) takes the
first 64 before filtering. The list keeps successful results in order.

[A9C.A00](apk/2.26.43.72-annotations/annotation-a9c-a00.txt) at 0008..00be
rejects over 64 vertices, either deprecated field even when zero, and
non-finite doubles. [99v.dynamicMethod](apk/2.26.43.72-annotations/annotation-99v-dynamicmethod.txt)
gives deprecated tags 1 and 2 and double tags 3 and 4. Missing axes
default to zero. No unit-square clamp is visible.

**Confirmed action dispatch.** [9AO.dynamicMethod](apk/2.26.43.72-annotations/annotation-9ao-dynamicmethod.txt)
and [9AO.A00](apk/2.26.43.72-annotations/annotation-9ao-a00.txt) map cases
2, 3, 6 and 7 to [02X constants](apk/2.26.43.72-annotation-music/annotation-02x-init.txt)
0 through 3. Field 4 is a confirmation hint.

| Case | Android path | Private projection |
|---|---|---|
| 2 | 0238..0274 reads 99g coordinates and name | Location with local geographic bounds |
| 3 | 015a..0188 validates newsletter address, 0274..02da reads 9A7 | Channel with direct field defaults |
| 6 | 00dc..0148 and 01a0..0214 inspect field 5 DiC | Music or message reference |
| 7 | 0224..0238 stores serialized fallback | Inert 99J title and tap URL only |

**Confirmed.** For channel annotations, 9A7 constructor defaults are
empty strings, content type 1 and zero ID. Ordinary forwarded context
uses different presence checks in [F2g.A05](forwarding.md). For DiC case
2, [A5F.A01](apk/2.26.43.72-annotation-music/annotation-a5f-a01.txt)
passes media ID and song ID as the first two strings to
[AHE](apk/2.26.43.72-annotation-music/annotation-ahe-init.txt).
[AHE.A03](apk/2.26.43.72-annotation-music/annotation-ahe-a03.txt)
requires both strings to be nonempty. DiC case 1 carries Dar with
a stanza ID and nested message. Field 8 of 9AO uses 9b9 link styles
1 preview, 2 truncated and 3 full URL, with preview as unknown fallback.

**Offline implementation.** The private media_display.annotations list
is omitted when empty. Malformed items are skipped independently.
The reader retains the reference ID without embedded message content.
It omits artwork credentials and never activates links or trusts a
sender's confirmation hint. No-action or unrecognized fallback records
are skipped. Tests cover list and polygon limits, malformed coordinates,
case replacement, music IDs, private JSON and wrapped image replay.

**Unknown.** Actual rendering, native treatment of opaque fallback data,
live behavior and outgoing annotations remain unverified.
