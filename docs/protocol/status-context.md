# Status context

Android 2.26.43.72. Extract class methods with xtask apk-smali and
--signatures. Reproduce field numbers using xtask apk-proto-fields.

**Confirmed.** [DiB.dynamicMethod](apk/2.26.43.72-spoilers/status-context.txt)
maps 60 to rankingVersion, 69 to statusAudienceMetadata and 79 to
posterStatusId. [F2g.A05](apk/2.26.43.72-status-context/reader.txt) at
2730..277e copies present version and poster values to AQc.A09 and A0D.
[F2d.A05](apk/2.26.43.72-status-context/writer.txt) writes those fields
at 06c8 and 0882. [DeO.dynamicMethod](apk/2.26.43.72-status-context/audience.txt)
maps fields 1 through 4 to type, list name, list emoji and organization ID.
[EB9.forNumber](apk/2.26.43.72-status-context/numbers.txt) and
[its initializer](apk/2.26.43.72-status-context/values.txt) assign 0 to
unknown, 1 to close friends, 2 to custom list and 3 to organization.
F2g falls back to unknown on unrecognized codes. At 277e..282e it checks
for close friends or custom list and gate 0x4664 before storing list data.

**Offline implementation.** The private events reader stores audience
declarations on status broadcasts independently of display eligibility.
No membership, ranking or access decision follows from these fields.
A malformed audience leaves an independently valid ranking version intact.
Older event JSON can omit status_context. Debug output redacts both records.

**Regression.** [Status layouts](status-previews.md) can carry DiW.130
alongside DiW.6 and optional DiW.35. The generic single-root check lost
DiW.6 field 17 when a layout was present. Only after validation of the
status route and unique text and layout fields does Rust read the text
context directly. Ordinary chats still reject the extra layout. Tests
cover field order, selection, forwarding, reshare overrides, quoted
questions, private JSON replay and suppression on spoilers.

**Unknown.** Organization-specific display, runtime gate values, outbound
status construction and live behavior remain unverified.
