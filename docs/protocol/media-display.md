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
