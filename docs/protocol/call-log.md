# Received call logs

**Confirmed in Android 2.26.43.72.** [Retained methods](apk/2.26.43.72-call-log/targets.json).
The [DiW field list](apk/2.26.43.72-contact-cards/fields.txt) identifies
callLogMesssage at 69. DfP.dynamicMethod 006e gives the ordered fields
isVideo (1), callOutcome (2), durationSecs (3), callType (4) and repeated
DiX participants (5). FPs.CR7 0030..0064 checks bits 1, 2 and 8 using
DBg.A1K and 2L9.A1M. False and zero can be present. The error branches
at 025e and 026c identify the missing outcome and video flag.

DiX.dynamicMethod and BMl/BLx require jid (1) and outcome (2) for every
participant. FPs.CR7 0090..0116 processes the list in order. ECC.forNumber
and its initializer map 0 through 7 to connected, missed, failed, rejected,
accepted elsewhere, ongoing, silenced by Do Not Disturb and silenced unknown
caller. FPs.CR7 0074 and DiX.AZv default unmapped integers to ECC.A02
(connected). EAL.forNumber maps 0 through 2 to regular, scheduled call
and voice chat. FPs.CR7 01a0 falls back to EAL.A01 (regular). These are
getter fallbacks. Whether an unknown wire enum survives parsing with its
presence bit set remains unknown.

**Inferred local policy.** Rust reports the decoded sender claims privately
in the event journal. It accepts bare numeric user and LID participants
and rejects the entire log if any participant is malformed. FPs.AET writes
durationSecs at 00f2. FPs.CR7 does not read it, so Rust exposes the signed
wire value separately without using it to update local history. A reported
connected outcome is insufficient to establish that a call took place.

**Unknown.** Live behavior, server routing, eligibility and Android call
history reconciliation (FPs.CR7 017e and 01ee). The offline fixtures cover
direct and group envelopes and an encrypted own-device copy. No call
signaling, call placement or log transmission is implemented here.
