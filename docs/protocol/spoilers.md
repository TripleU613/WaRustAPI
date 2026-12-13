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
