# Group invitations and album headers

**Confirmed in Android 2.26.43.72.** [Readers and descriptors](apk/2.26.43.72-collections/).
DiW.dynamicMethod at 05b0 maps presence bits 22 and 66 to fields 28 and 83.
FPj.CR7 checks the first mask and FPV.CR7 checks bit 2 in bitField2.

Dgf.dynamicMethod at 007c assigns group JID, invitation code, expiration,
name, JPEG, caption, context and group type to fields 1 through 8.
FPj.CR7 copies expiration unchanged. Its call to 1dx.A16 takes the first
500 Java string units. E9j.forNumber maps 1 to PARENT and 0 to DEFAULT.
FPj substitutes DEFAULT for unknown numbers. A rejected preview does
not discard the invitation.

DeR.dynamicMethod at 005c has caption 1, image and video counts 2 and 3,
and context 17. FPV.CR7 boxes each count only when its presence bit is set.
If both Android settings 0x2150 and 0x2151 are off it returns type 88.

**Offline Rust behavior.** Private events preserve wire captions even though
FPV does not copy them here. Counts are declarations. The reader never
allocates media slots from them. The invitation code stays private and
inert. Invalid group IDs and mixed roots are rejected. Nested contexts
use the existing quote and disappearing-message checks. A cut surrogate
becomes a replacement character. The existing thumbnail signature and
size checks approximate the Android validator.

**Unknown.** Live delivery, current settings, exact preview validation and
Android handling of malformed group IDs. This decoder does not join groups,
assemble child media, send either message or emulate Android feature flags.
