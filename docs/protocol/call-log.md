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

## History candidates

**Confirmed in Android 2.26.43.72.** [FPs.CR7](apk/2.26.43.72-call-log/FPs-CR7.txt)
0116–0158 uses a user chat or the user fallback at 01cc. [0Nv.A0B](apk/2.26.43.72-call-history/id.txt)
prefixes the message ID with `call:`. [F5A](apk/2.26.43.72-call-history/key.txt)
holds user, prefixed ID, transaction ID −1 and direction. [0kd.A07](apk/2.26.43.72-call-history/lookup.txt)
binds ID, resolved user row, direction and transaction in that order and
moves to the last matching record. Group context is [set separately](apk/2.26.43.72-call-history/A0N.txt).

[EGQ.A00](apk/2.26.43.72-call-log/EGQ-A00.txt) switches on
[ordinal](apk/2.26.43.72-call-history/ordinal.txt) for participants and the
[overall result](apk/2.26.43.72-call-history/A0J.txt). Wire values 0–7
become 5, 2, 3, 4, 6, 0, 2, 2. CR7 01ae–01e8 supplies
[call types](apk/2.26.43.72-call-history/A0K.txt) 0, 1 and 2.
At 01ee–0202 a hit copies the prior [offerSilenceReason](apk/2.26.43.72-call-history/labels.txt)
after [invariant checks](apk/2.26.43.72-call-history/A02.txt). A miss goes to
0236 and supplies [zero](apk/2.26.43.72-call-history/A0M.txt). At 0222–0248
F2D.A0X selects the candidate when true, otherwise the prior row or null.

**Inferred Rust mapping, offline tested.** `CallHistoryRow::from_message`
projects the candidate before that choice. Direct chats use the contact.
Groups require a sender contact. Broadcasts are excluded. Use one prior row
from the same account with an already validated reason. Tests vary each key
column independently and check ordered participant results, outgoing direction,
missing group sender and omission of sender duration.

`events --call-history` counts candidates in the consumer's next bounded batch.
Add `--json` for private details. This uses no prior row, so the reason is zero.
The CLI rejects `--summary` and `--ack` with this flag. It writes no call history.

**Unknown.** F2D.A0X provenance, full identity resolution and live persistence.
Rust uses the available server timestamp and leaves a missing timestamp null.
