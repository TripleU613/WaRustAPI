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

### Reminder decisions

**Confirmed in Android 2.26.43.72.** The [alarm scheduler](apk/2.26.43.72-calendar-reminders/schedule.txt)
(`LX/8Tu.A05`, 0018–006c) checks property 0x559c, the reminder flag and a positive
offset in seconds. It subtracts offset × 1000 from the event start in milliseconds
using signed Java long arithmetic. Only a trigger strictly after the adjusted
clock reaches scheduling. This preview starts after the [caller](apk/2.26.43.72-calendar-reminders/before.txt)
has selected an eligible event. Editing and removing device alarms remain outside it.

**Confirmed in the same build.** After lookup, [LX/8bm.run](apk/2.26.43.72-calendar-reminders/fire.txt)
0062–00fa checks cancellation and reminder settings first. It allows the exact
trigger plus [eleven minutes](apk/2.26.43.72-calendar-reminders/tolerance.txt)
(`LX/8bm.<clinit>`). A second clock reading must be at or before the event start.
The routine then skips muted notifications before checking archived chats.
No lower time bound appears in these checks. The CLI takes resolved chat flags
and two clock readings so a clock tick between comparisons remains testable.

Run `whatsapp-cli --json calendar-preview` with one JSON object on stdin.

```json
{"kind":"reminder_schedule","event":{"start_ms":1000000,"has_reminder":true,"offset_sec":900},"enabled":true,"now_ms":99999}
```

This returns `schedule`. At 100000 ms the same input returns `trigger_not_future`.

```json
{"kind":"reminder_fire","event":{"start_ms":1000000,"has_reminder":true,"offset_sec":900},"canceled":false,"now_ms":760000,"start_check_ms":760000,"muted":false,"archived":false}
```

This returns `continue`. One millisecond later the grace check returns `too_late`.
**Unknown on device.** Later display checks, OS alarm behavior and actual notification delivery remain unverified.

**Confirmed edit and removal paths in 2.26.43.72.** For two event messages,
[LX/8Tu.C4X](apk/2.26.43.72-calendar-reminders/edit.txt) invokes A01 for the
old start alarm. After separate start handling it calls A02 on the old reminder
and A07 on the replacement. [C4j](apk/2.26.43.72-calendar-reminders/remove.txt)
also invokes A01 and A02 for removed events. [A02](apk/2.26.43.72-calendar-reminders/cancel.txt)
checks the feature, old reminder flag and positive offset before attempting cancellation.
[A07](apk/2.26.43.72-calendar-reminders/before.txt) branches on the message key.
Only one branch directly invokes A05. The other enters
[A04](apk/2.26.43.72-calendar-reminders/incoming.txt). A scheduling preview alone
cannot establish what happens for an incoming edit.

### Reminder changes and attendance

**Confirmed in Android 2.26.43.72.** [LX/8Tu.A07](apk/2.26.43.72-calendar-reminders/before.txt)
and [A04](apk/2.26.43.72-calendar-reminders/incoming.txt) both reject elapsed
events, cancellation, a state other than `7M3.A03 == 02X.A00`, and inactive reminders.
[LX/89h.A0A](apk/2.26.43.72-calendar-reminders/elapsed.txt) compares the optional end
or, if absent, the start against the first clock. Equality passes. Scheduling uses
its own clock. The preview expects stable property 0x559c throughout a callback.

**Confirmed callback path.** A04 passes case 5 to [LX/87y.A01](apk/2.26.43.72-calendar-attendance/lookup.txt).
That method requests [LX/8dg.invoke case 42](apk/2.26.43.72-calendar-attendance/attendance.txt)
at 184e. It takes the first response matching the identity predicate in map order.
[The enum](apk/2.26.43.72-calendar-attendance/response.txt) maps A02 to Going,
A03 to Maybe and A04 to NotGoing. Going and Maybe return true, NotGoing returns
false, and missing or Unknown uses property 0x520d. The two Boolean helpers
LX/2LB.A1Z and LX/2L6.A1b box and unbox the callback value.

[LX/8dD.invoke case 5](apk/2.26.43.72-calendar-attendance/callback.txt) calls A05
on true. On false, it calls A02 only if the captured flag is true.
[A07](apk/2.26.43.72-calendar-reminders/before.txt) supplies false while
[LX/8Tu.C4O](apk/2.26.43.72-calendar-attendance/update.txt) supplies true for
change code 41. **Inferred** the latter represents an attendance update.
The preview takes the resolved entry. It does not look up user identities.

Example stdin for `whatsapp-cli --json calendar-preview` follows.

```json
{
  "kind": "reminder_change",
  "enabled": true,
  "change": {
    "action": "attendance_update",
    "current": {
      "event": {"start_ms": 10000, "has_reminder": true, "offset_sec": 2},
      "canceled": false, "eligible_state": true,
      "eligibility_ms": 7000, "schedule_ms": 7999
    },
    "response": {"attendance": "NotGoing", "include_unknown": true}
  }
}
```

This requests `cancel_current`. Use `add` or `edit` with an optional `incoming`
response for the initial decision. Omit `incoming` for the direct branch.
An edit also takes `previous` in the same shape as `event`. Removal takes only
`action: remove` and `previous`. The output separates the old cancellation
request from the replacement decision. **Unknown** whether the device has
a matching alarm to cancel. Start alarms remain separate.

### Event start alarms

**Confirmed in Android 2.26.43.72.** [LX/8Tu.A08](apk/2.26.43.72-calendar-start/initial_start.txt)
routes locally authored events to [A06](apk/2.26.43.72-calendar-start/schedule_start.txt)
after [LX/89h.A0A](apk/2.26.43.72-calendar-reminders/elapsed.txt) checks elapsed
time. A06 submits the start timestamp with `EVENT_START_ACTION`. When the end
is present, elapsed time uses that end, so the start may already have passed.
Neither A08 nor A06 checks the advance reminder flag, offset, feature setting,
event cancellation or invitation state. An upstream filter could still suppress
this call.

[A03](apk/2.26.43.72-calendar-start/incoming_start.txt) checks elapsed time and
uses the [same RSVP lookup](#reminder-changes-and-attendance) for incoming events.
[LX/8dD.invoke case 6](apk/2.26.43.72-calendar-attendance/callback.txt) at 056a
calls A06 for an accepted response. A negative response calls
[A01](apk/2.26.43.72-calendar-start/cancel_start.txt) only when the captured
flag is true. [C4O](apk/2.26.43.72-calendar-attendance/update.txt) sets it for
code 41. [C4X](apk/2.26.43.72-calendar-reminders/edit.txt) takes false from
LX/1Xl.A1X, which returns register v1 initialized to zero at 0000. Both C4X and
[C4j](apk/2.26.43.72-calendar-reminders/remove.txt) request cancellation of the
original event start before processing any replacement.

Use `whatsapp-cli --json calendar-preview` with the same change snapshot as for
reminders and a separate start alarm clock. For example, this event has no
advance reminder and reaches the start scheduler exactly at the end boundary.

```json
{
  "kind": "start_change",
  "now_ms": 12000,
  "change": {
    "action": "add",
    "current": {
      "event": {"start_ms": 10000, "has_reminder": false, "offset_sec": 0},
      "end_ms": 12000, "canceled": false, "eligible_state": true,
      "eligibility_ms": 9000, "schedule_ms": 9000
    }
  }
}
```

At 12001 the result changes from `schedule` to `elapsed`. **Unknown on device.**
The preview models alarm requests only. OS acceptance, notification display and
the outcome of submitting a past timestamp remain unverified.

### Event start notifications

**Confirmed in Android 2.26.43.72.** After resolving the event and chat,
[LX/8bn.run](apk/2.26.43.72-calendar-notifications/fire.txt) checks cancellation,
then computes `Math.abs(start_ms - now_ms)` at 0070–0096. The subtraction wraps
as a Java long. The absolute value of the minimum long remains negative.
[LX/8bn.<clinit>](apk/2.26.43.72-calendar-notifications/tolerance.txt) converts
eleven minutes to milliseconds. Both exact boundaries pass. The advance
reminder handler checks a deadline instead. Muted notifications take precedence
over archive state at 00a8–00c6.

Example stdin for `whatsapp-cli --json calendar-preview` follows.

```json
{"kind":"start_fire","start_ms":1000000,"now_ms":340000,"canceled":false,"muted":false,"archived":false}
```

This returns `continue`. One millisecond earlier returns `outside_window`.
**Unknown on device.** Further [display processing](apk/2.26.43.72-calendar-notifications/display.txt)
and actual notification delivery remain unverified.

### Notification channel and current attendance

**Confirmed in Android 2.26.43.72.** [LX/8bn.run](apk/2.26.43.72-calendar-notifications/fire.txt)
at 00ce and [LX/8bm.run](apk/2.26.43.72-calendar-reminders/fire.txt) at 0106
check [LX/00c.A02](apk/2.26.43.72-calendar-display/sdk.txt), which compares
SDK_INT against 26. Earlier releases and settings outside LX/1dS supply an
empty string. Otherwise a null A0F result selects `other_notifications@1`.
A non-null value passes through, even if empty. The diagnostic reports the
source only. It never requires a channel identifier.

For locally authored messages the runnable calls its display helper directly.
Incoming messages use [LX/87y.A01](apk/2.26.43.72-calendar-attendance/lookup.txt)
again. [LX/8dM.invoke](apk/2.26.43.72-calendar-display/callback.txt) tests the
result at 0038 for starts and 0118 for reminders before calling
[LX/8bn.A00](apk/2.26.43.72-calendar-notifications/display.txt) or
[LX/8bm.A00](apk/2.26.43.72-calendar-display/reminder_display.txt).
Use the RSVP at alarm time, which may differ from the scheduling snapshot.

Supply optional `display` to either fire preview. This example for
`whatsapp-cli --json calendar-preview` selects the fallback channel and skips
the display call because the current response is NotGoing.

```json
{
  "kind": "start_fire", "start_ms": 10000, "now_ms": 9000,
  "canceled": false, "muted": false, "archived": false,
  "display": {
    "sdk_int": 26, "channel_capable": true, "channel_present": false,
    "incoming": {"attendance": "NotGoing", "include_unknown": true}
  }
}
```

The output includes `display` only after `continue` with settings supplied.
**Unknown on device.** Whether Android shows a notification after the helper
is invoked remains unverified.

### Calendar notification builder

**Confirmed in Android 2.26.43.72.** [LX/8bn.A00](apk/2.26.43.72-calendar-notifications/display.txt)
and [LX/8bm.A00](apk/2.26.43.72-calendar-display/reminder_display.txt) both return
at the 0014 or 0020 null checks when the chat record or its
[LX/2L8.A1L label](apk/2.26.43.72-calendar-builder/label.txt) is missing.
An empty label passes. Both attach the event key under
`show_event_message_on_create_bundle`. The start path sets A0L to `event`
and passes 84 to Bhc. The reminder path uses `reminder` and 135.
These numeric IDs are shared across events. The separate notification tag is
outside this preview.

[LX/F3q.A0P](apk/2.26.43.72-calendar-builder/title.txt) and
[A0O](apk/2.26.43.72-calendar-builder/text.txt) independently call
[A05](apk/2.26.43.72-calendar-builder/truncate.txt) on the label and formatted
body. It keeps at most 0x1400 UTF-16 units, including a possible unpaired
high surrogate. Rust counts the retained units and checks whether the next unit
is a low surrogate. This preserves the cut position without emitting invalid
Unicode or disclosing text.

To inspect these decisions add the following object as `display.content` in
either fire preview. Omit `incoming` for a local event.

```json
{"record_present":true,"title":"Team","body":"Meeting"}
```

The optional builder result only appears if the helper runs. A ready result
describes the supplied inputs. **Unknown on device.** Actual localized body
formatting, OS acceptance and display remain unverified.

### Default English notification labels

**Confirmed in Android 2.26.43.72.** [LX/8bn.A00](apk/2.26.43.72-calendar-notifications/display.txt)
and [LX/8bm.A00](apk/2.26.43.72-calendar-display/reminder_display.txt) call
[LX/1ac.A00](apk/2.26.43.72-calendar-labels/format.txt) with
[LX/02X](apk/2.26.43.72-calendar-labels/codes.txt) values 7 and 9 respectively.
The start branch uses resource 0x7f121ab5. The reminder branch compares the
offset to one day converted to seconds, using [LX/0Zn](apk/2.26.43.72-calendar-labels/units.txt)
A02 and A08. Equality selects 0x7f121a77. Other positive offsets select
0x7f121a7e. The time argument uses the event start, formatted as `h:mma`.
Check the three default resources with `aapt2 dump resources` on this build.

With the notification caller's zero presentation mode, the formatter titlecases
the first Java char, then [LX/CMU.A01](apk/2.26.43.72-calendar-labels/shorten.txt)
shortens text over 1,024 UTF-16 units to 1,020 units followed by an ellipsis.
[LX/CMU.A02](apk/2.26.43.72-calendar-labels/prefix.txt) prefixes 🗓 and a space.
The result can thus occupy 1,027 units at the exact boundary. The separate
5,120-unit builder limit still applies to supplied preformatted strings.

For either fire preview, replace `display.content.body` with an object like
`{"event_name":"Workshop","utc_offset_minutes":330}`. Supply the effective
offset at the event start. The resulting `builder.label` reports the resource
ID and any early truncation or split surrogate. The CLI omits the label text.

**Unknown on device.** Default English resources are the only localized
templates implemented here. The preview does not resolve a device time zone
or guarantee identical Unicode casing across Android and Rust versions.

### Plain event summaries

**Confirmed in Android 2.26.43.72.** [LX/1ac.A00](apk/2.26.43.72-calendar-labels/format.txt)
reads the LX/09F.BVC result at 000c before dispatching on the action at 001c.
The preview takes this resolved predicate as `is_self`. Cases 0 through 6
select distinct resources for each identity. The default English wording
differs only for creation. Resource suffixes below follow 0x7f12 and can
be checked with `aapt2 dump resources` on the same APK.

| Case | Action | Self | Other |
|---|---|---|---|
| 0 | created | 19b7 | 19b8 |
| 1 | updated | 19d3 | 19d4 |
| 2 | canceled | 1993 | 1994 |
| 3 | going | 1a9a | 1a9b |
| 4 | going_with_guest | 1a9d | 1a9e |
| 5 | not_going | 1aa1 | 1aa2 |
| 6 | maybe | 1a9f | 1aa0 |
| 7 | started | 1ab5 | 1ab5 |
| 8 | name | none | none |

Creation uses [LX/0Fe.A04](apk/2.26.43.72-calendar-summaries/date.txt) with
date pattern key 0xab. Supply the formatted date as `date_label`. The clock
uses the effective offset at the event start. [LX/B3t.A03](apk/2.26.43.72-calendar-summaries/local_hour.txt)
passes the local hour to [LX/B3s.A00](apk/2.26.43.72-calendar-summaries/grammar.txt),
which leaves English text unchanged. The plain output path uses the
[same titlecase, shortening and calendar prefix](#default-english-notification-labels)
as start notifications.

Example JSON stdin for `whatsapp-cli --json calendar-preview` follows.

```json
{"kind":"event_summary","event_name":"Workshop","is_self":false,"action":{"type":"created","date_label":"Thu","start_ms":0,"utc_offset_minutes":330}}
```

The output reports resource `0x7f1219b8` and UTF-16 length metadata.
For other actions supply just the type inside `action`. **Unknown on device.**
The preview leaves localized date patterns, additional caller text limits and
rich TextView rendering unverified.

### Calendar date patterns

**Confirmed in Android 2.26.43.72.** [LX/0Fe.A04](apk/2.26.43.72-calendar-summaries/date.txt)
uses the default time zone and date key 0xab (171). [LX/0Pj.A02](apk/2.26.43.72-calendar-dates/resource.txt)
calls [A01](apk/2.26.43.72-calendar-dates/lookup.txt), which queries
[LX/0Pq.A00](apk/2.26.43.72-calendar-dates/string.txt). The following rows
come directly from `assets/cldr_strings.pack` with SHA-256
`e731f6ad7a19bdd5fe9a8a94a87c612ef8240bb54615976779f811563d768c9b`.

| Locale | Key entry byte | String byte | Pattern | Example |
|---|---:|---:|---|---|
| en | 32657 | 179883 | d MMM | 1 Jan |
| en-US | 42266 | 180531 | MMM d | Jan 1 |
| en-ZA | 44126 | 179882 | dd MMM | 01 Jan |

To reproduce, extract that single asset outside the repository.
[LX/0Pr constructor](apk/2.26.43.72-calendar-dates/index.txt) uses
[little-endian shorts](apk/2.26.43.72-calendar-dates/short.txt) and
[integers](apk/2.26.43.72-calendar-dates/integer.txt). The header contains
268 locales, index base 2959, encoding 0 and string base 179374. From byte
11, each 11-byte row has a seven-byte padded tag and a four-byte offset
relative to the index base. The first two shorts at that offset count simple
and plural entries. Scan the simple entries starting four bytes later. Each
is a two-byte key, four-byte relative string offset and two-byte byte count.

For `whatsapp-cli --json calendar-preview`, use this input to derive the local
date and time from one instant. Supply the offset in minutes at event start,
including daylight saving. The original `created` action accepts a supplied
date for any other pattern.

```json
{"kind":"event_summary","event_name":"Workshop","is_self":true,"action":{"type":"created_local","locale":"en-US","start_ms":0,"utc_offset_minutes":-60}}
```

This selects Dec 31 at 11:00PM. The result contains length and resource
metadata only. **Inferred** the default Java Gregorian calendar cutover and
three-letter English month abbreviations match the target device. The Rust
month/day calculation matched desktop Java GregorianCalendar for epoch days
−150000 through 150000. **Unknown** device-specific month abbreviations,
time-zone rules and other locale fallback behavior.

**Confirmed explicit English rows in 2.26.43.72.** Scanning all 268 locale
tables for simple key 171 yields these fifteen English tags. The CLI accepts
each tag exactly as shown. Each group shares the same pattern bytes.

| String byte | Pattern | Locale tags |
|---:|---|---|
| 179883 | d MMM | en, en-AE |
| 180531 | MMM d | en-AS, en-GU, en-MH, en-MP, en-PR, en-UM, en-US, en-VI |
| 179882 | dd MMM | en-BW, en-BZ, en-MT, en-ZA, en-ZW |

### English date inheritance

**Confirmed in Android 2.26.43.72.** The APK contains 91 English locale
rows, including the parent. Fifteen define simple key 171 directly. The other
76 inherit the parent's `d MMM`. For example, en-GB contains regional data
but lacks its own 171 entry.

1. [LX/0Pj.A00](apk/2.26.43.72-calendar-inheritance/request.txt) loads
   `cldr_strings` with true. [LX/0GL.A00](apk/2.26.43.72-calendar-inheritance/load.txt)
   forwards this argument at 043e.
2. [LX/0GL.A01](apk/2.26.43.72-calendar-inheritance/parents.txt) at 004e skips
   the non-CLDR en-US branch. At 01b8 it considers the language tag before
   the two-letter region at 00f2. Both must match the requested script.
   [LX/0P8.A02](apk/2.26.43.72-calendar-inheritance/script.txt) returns
   the empty script for these English tags without explicit scripts.
3. [LX/0Pr constructor](apk/2.26.43.72-calendar-dates/index.txt) records
   matching row offsets by parent-list index and loads them in order.
   Later regional entries replace matching keys. An absent regional key
   leaves the language entry intact.

Use `created_local` with `en` or `en-XX` where XX is a two-letter uppercase
region. A missing region table also leaves the parent date pattern intact.
The parser accepts canonical tags only. **Unknown on device.** This covers
date key 171 in CLDR mode. Other language families, script tags and the
separate non-CLDR translation path remain unverified.
