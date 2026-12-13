# Android calendar events and invitations

**Confirmed static, APK 2.26.43.72** (build 264307238,
[manifest](apk/2.26.43.72-calendar/manifest.json)).
[DiW](apk/2.26.43.72-contact-cards/fields.txt) separates event 75,
encrypted response 76, cover image 85 and invitation 122.

## Events

[DhP.dynamicMethod](apk/2.26.43.72-calendar/event-fields.txt) at 00bc
assigns context 1, canceled 2, name 3, description 4, location 5,
join link 6, start 7, end 8, extra guests 9, scheduled call 10,
reminder flag 11 and offset seconds 12.
[FOx.CR7](apk/2.26.43.72-calendar/event.txt) at 0054..00ee checks
name, cancellation and start presence. [2L9.A1M](apk/2.26.43.72-calendar/2L9-A1M.txt)
tests a nonzero mask. [EpW.A00](apk/2.26.43.72-calendar/EpW-A00.txt)
delegates to [A01](apk/2.26.43.72-calendar/EpW-A01.txt), which throws
on false. An explicit false cancellation passes. At 00fa..0128
TimeUnit.SECONDS.toMillis converts the optional end and required start.
The independent flags at 038a..03da preserve the reminder offset in seconds.

[Name](apk/2.26.43.72-calendar/2LC-A0z.txt) and
[description](apk/2.26.43.72-calendar/3q5-A0l.txt) use
[0Cf.A0R](apk/2.26.43.72-calendar/0Cf-A0R.txt) to trim both ends via
[Character whitespace or space](apk/2.26.43.72-calendar/0Fv-A01.txt).
Checks against properties 0x183f and 0x1840 depend on runtime values.
At 01ba..01ec the [DhQ](apk/2.26.43.72-location/DhQ.txt) coordinate
presence bits must agree. Labels can be present without coordinates.
[G0Z.A0U](apk/2.26.43.72-calendar/G0Z-A0U.txt) compares the
[URI classification](apk/2.26.43.72-calendar/G0Z-A0Q.txt) to 0x21.
[Route excerpts](apk/2.26.43.72-calendar/routes.txt) identify the
call.whatsapp.com and call host comparisons at 02e4 and 091c.

## Invitations

[DhX.dynamicMethod](apk/2.26.43.72-calendar/invite-fields.txt)
at 00b8 places context at 1, ID 2, title 3, preview 4, start 5,
caption 6, canceled 7, end 8, call link 9, cover handle 10, location
name 11, update microseconds 12 and status 13.
[FPi.CR7](apk/2.26.43.72-calendar/invite.txt) requires property 0x67fa
at least 2 for this branch. At 0058..0080 it requires nonempty ID and
title. At 0080..00d4 [EC5](apk/2.26.43.72-calendar/EC5-forNumber.txt)
maps [values 0 through 6](apk/2.26.43.72-calendar/EC5-values.txt)
with unknown fallback. Field 7 is separate. At 00dc..0112 nonpositive
times become absent and positive values pass through unchanged.
At 0150..0170 local context can [override status](apk/2.26.43.72-calendar/7gG-A00.txt).
At 01a8..01dc [DBg.A1T](apk/2.26.43.72-orders/preview.txt) checks
the thumbnail before attachment.

**Implemented offline.** Private snapshots keep pre-override invitation
status and the original number. Tests cover direct and group messages,
encrypted own-device copies, duplicate delivery, Java time saturation,
presence, partial coordinate rejection, expiry, previews and status fallback.

**Inferred local policy.** Accept only the two traced call host forms
with HTTPS and whatsapp schemes respectively. Links stay inert. Apply
bounded coordinates and shared quote and expiration checks to nested
locations. No timers, calls or responses are dispatched.

**Unknown** are effective feature and length settings, full URI routing,
invitation time units beyond the observed reader, membership overrides
for a live account, handset display and synchronization of later edits.

## Calendar preview

**Confirmed, Android 2.26.43.72.** [F2D.toString](apk/2.26.43.72-calendar-projection/context.txt)
moves A0W into v28 at 0044 and labels it isHistorySyncMessage at 0170.
It loads A0C into v7 at 00cc and labels it bundleSenderContext at 02f4.
[FPi.CR7](apk/2.26.43.72-calendar-projection/invite.txt) 0150–0170 requires
both the history flag and a non-null bundle sender context before testing
[7gG.A00](apk/2.26.43.72-calendar-projection/override.txt). Only ordinals
4 through 6 pass. [7gG initialization](apk/2.26.43.72-calendar-projection/status.txt)
identifies those as deleted, left and removed from the invite list. The
replacement A08 is unknown. This condition concerns parser context.
It does not itself query membership.

**Confirmed.** [FOx.CR7](apk/2.26.43.72-calendar-projection/event.txt)
0054–008c, 0134–017a and 02ce–0378 compare trimmed Java String.length
against properties 0x183f for name and 0x1840 for the other labels.
The checks use UTF-16 units and accept equality. A missing or empty
name fails check 28. Description, location name and address use checks
22, 23 and 24 respectively when present.

**Local.** Run `whatsapp-cli --json calendar-preview` with one input on
stdin. The text branch returns the first failure among those four checks
or null. Other event requirements are outside this preview. The invitation
branch reports original and displayed status. Below feature level 2,
displayed is null. Stored events are unchanged.

```json
{"kind":"event_text","name":"Picnic","name_limit":6,"detail_limit":40}
```

```json
{"kind":"invitation","status_code":5,"feature_level":2,"history_sync":true,"bundle_sender_context":true}
```

**Unknown.** Effective property values, which history messages carry the
bundle context and device rendering remain unverified.
