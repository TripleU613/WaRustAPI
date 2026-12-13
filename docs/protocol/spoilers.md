# Android spoiler messages

**Confirmed in Android 2.26.43.72.** [Retained methods](apk/2.26.43.72-spoilers/targets.json).
[DiW field 118](apk/2.26.43.72-contact-cards/fields.txt) is spoilerMessage.
FR3.C9h checks 27O.A00 (message flag 0x800000000000), serializes the inner
message separately, moves its message context out and writes the wrapper.
[DXv.dynamicMethod](apk/2.26.43.72-wrapped-media/DXv-dynamicMethod.txt)
places the nested message at field 1. Exd.A01 02c4..02ec checks setting
0x56cd before extracting it. DxD.A01 0124..0156 visits the inner message.
F3w.A04 024e..0278 selects wrapper case 24 when rewriting context.

**Inferred support.** Rust accepts one text, extended text, image or video
inside a single wrapper. The private event retains the Spoiler variant.
Reply attribution and disappearing-message expiry use the existing inner
context checks. Media lookup repeats the wrapper and descriptor checks
against the saved record. A changed spoiler flag invalidates the reference.
View-once flags, nested wrappers and mixed roots remain unsupported.

**Display contract.** Full private events include concealed text or captions.
Clients should hide those fields and previews until the reader chooses to
reveal them. Debug output and event summaries omit the body. Media lists
mark concealed attachments with spoiler=true in the CLI and JSON. Ordinary
items omit the field. Explicit media-open and media-save still reveal or
export content. The flag is a presentation instruction, not access control.

**Unknown.** Live rollout, exact native inner-type eligibility and UI reveal
persistence. Tests cover offline text and encrypted own copies, cached image
retrieval across restart, video descriptor validation and view-once rejection.
Sending is unimplemented.

## Status text

**Confirmed, Android 2.26.43.72.** [FWj.CR9](apk/2.26.43.72-status-previews/reader.txt)
0050..00b2 reads extended text context and tests bitField1 mask 0x40000.
The [DiB descriptor](apk/2.26.43.72-spoilers/status-context.txt) maps
presence bit 50 to boolean 73 (isSpoiler). When true, the reader checks
property 0x56cd and throws Dxl if disabled. No field 118 wrapper is needed.
The [extended text descriptor](apk/2.26.43.72-status-previews/extended.txt)
places context at 17 and fixed32 text and background colors at 7 and 8.
FWj reads font 9 via [ECJ](apk/2.26.43.72-spoilers/ECJ-values.txt), with
the same nine known values as the older C44. A missing font skips assignment.
The reader falls back to sans serif for an unrecognized enum that reaches
its switch. Rust applies the [status-specific fallback](status-context.md#text-status-presentation) only on status routes. At 0040..004a the reader
limits the body to 65536 [code points](apk/2.26.43.72-spoilers/status-limit.txt).
The Rust journal already limits the entire encoded payload to 65536 bytes,
so a decoded body cannot exceed that character bound.

**Inferred and tested offline.** For extended text on the status broadcast,
a true marker yields Spoiler.Text with the same style, reply target and
expiration checks as ordinary text. The private event contains the body.
No separate card or quoted status is projected outside the concealed content.
Plain-text decoders return no text for this flag, including when building
quotes. An explicit false preserves ordinary behavior. The status_spoiler tests exercise literal
wire fixtures, serialization, redaction, expiry and routing.

**Unknown.** Effective rollout, live behavior and Android reveal state.
Historical events already written to the journal are not migrated.

## General message and media context

**Confirmed, Android 2.26.43.72.** The [field scan](apk/2.26.43.72-spoilers/spmedia.refs.txt)
identifies two additional readers beyond FWj. [F2g.A05 excerpt](apk/2.26.43.72-spoilers/message-flags.txt)
2a1a..2a40 and 2a92..2a98 uses DiB.isSpoiler to set or clear
0x800000000000 on the general message. This is the bit checked by 27O.A00.
[EfR.A01](apk/2.26.43.72-spoilers/status-flags.txt) 007e..00a0 and
015c..016c updates the separate status flag 0x100000. Its
[five callers](apk/2.26.43.72-spoilers/EfR.callers.txt) include FWi.A00
for images, FWg.CR9 for audio and FWf.CR9 plus FWk.A01 for videos.
The same status helper runs in FWj.CR9 for text. Reproduce the scans
with xtask apk-field-refs on LX/DiB; isSpoiler_ Z and apk-callers on
LX/EfR; A01. See the [retained readers](apk/2.26.43.72-spoilers/targets.json).

**Inferred, offline.** Preserve concealment for extended text on direct,
group and broadcast routes and for ordinary image, audio and video roots.
The journal and cached reference lookup classify media from the same
saved context. Duplicate media roots are rejected before protobuf merging.
Conflicting wrappers, unsupported marked media and concealed caption edits
stay opaque. A false marker never cancels a separate spoiler wrapper.
The context_spoiler tests exercise cached image retrieval after reopening,
flag changes, video boundaries and view-once exclusion. The ordinary audio
test checks decryption with the context marker present.

**Unknown.** Native eligibility for each chat type and combinations of
other wrappers with these flags. No live capture or journal rewrite.
