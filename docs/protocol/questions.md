# Android text questions

**Confirmed in build 2.26.43.72.** [DiW fields](apk/2.26.43.72-contact-cards/fields.txt)
identify questionMessage as 101. [DXv.dynamicMethod](apk/2.26.43.72-wrapped-media/DXv-dynamicMethod.txt)
places the nested message at 1. [FQp.C9P](apk/2.26.43.72-questions/FQp-C9P.txt)
saves the built message, clears the builder and writes the question wrapper.
[FQH.C9d](apk/2.26.43.72-questions/FQH-C9d.txt) checks setting 0x4411, then
examines the nested extended text and conversation presence bits at 005c
through 0084. Selector 22 goes to FQH.A00, which reads setting 0x3b8e.
The accepted branch at 0122..0150 passes the inner message to F2D.A05 and
the usual reader. See [method index](apk/2.26.43.72-questions/targets.json).

**Inferred Rust policy.** The private event retains a Question label and
uses the existing text decoder for the body, presentation, quote and expiry.
The quote stores a message reference only. The outer authenticated chat,
sender, ID and timestamp remain authoritative. An expiration without a
usable timestamp or a past deadline keeps the event opaque. Only a single
wrapper around a single text root is eligible, with optional message context
at each message level. Malformed, mixed and nested wrappers stay opaque.
The literal aa 06 05 0a 03 0a 01 3f represents a one-character question.

**Unknown.** Live rollout, effective selector list and native UI behavior.
Tests use offline direct, group and encrypted own-device fixtures. Other
inner types, question replies, responses and transmission are outstanding.
