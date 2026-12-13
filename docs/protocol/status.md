# Status updates (broadcast)

Receiving WhatsApp Status. Evidence from the comparison APK build
**2.26.37.71** unless stated. Claims are **confirmed** (read from the
builder/parser), **inferred**, **observed** (seen on the wire live) or
**unknown**, as in `chat-actions.md`.

## Why this is mostly the group path

A status update is addressed `from=status@broadcast participant=<poster>` and
is encrypted with the Signal **sender-key** protocol, the same mechanism as a
group message (`docs/protocol/groups.md`). The sender-key name is built from the
**chat JID's raw string** (`LX/Cnr` factories `A00`/`A01`/`A02`, serialized by
`Cnr.A03`, **confirmed**): `<id>@g.us` for a group, `status@broadcast` for
status. Because the two are different strings they cannot collide, and the
existing `sk:{chat}:{sender}` storage key in `signal/group.rs` already keys on
the chat JID, so no new key scheme is needed.

`status@broadcast` is a canonical JID built by `LX/0hp->A00` (**confirmed**).
The incoming model `LX/Bp1` extends `LX/CjN` and compares `Bp1.A03` against the
literal `"status"` as its discriminator (**confirmed**); `CjN.A05` is the chat
JID, `CjN.A04` the sender, `CjN.A0A` the id, `CjN.A01` the timestamp.

## What is implemented

`transport/inbox.rs` `sender_key_chat` routes any stanza whose `from` is a
group **or** a broadcast, with a user/LID `participant`, into `process_group` —
the same SKDM-install-then-decrypt path groups use. Projection
(`inbox_events::chat_and_sender`) yields `ChatId::Broadcast(BroadcastId)` with
the poster in `MessageKey::sender`, mirroring how a group message carries its
sender. `BroadcastId::is_status()` distinguishes status from a user-created
broadcast list (`<id>@broadcast`), which is addressed the same way.

`ChatId` gained a `Broadcast` variant. This is additive: previously serialized
`Direct`/`Group` events still deserialize.

## Delivery receipt (implemented)

Ordinary broadcast-list delivery receipts omit the status class; see the
[dispatch, writer evidence and remaining policy gaps](broadcast-receipt.md).

`received_confirmation` emits for a supported remote decrypted status:

```
<receipt to="status@broadcast" id=<id> participant=<poster DeviceJid> class="status"/>
```

**Confirmed static / corrected 2026-10-11:** in pinned WhatsApp 2.26.37.71,
[Cp2.A06](apk/2.26.37.71-status-receipt/status-receipt.txt) loads
`const-wide/16 v10, #0xffff (-1)` at 0048. This is a signed 16-bit literal
extended to a long, not positive 65535. The original 2026-09-22 explanation
misread that literal and incorrectly added `sts="65535"` to Rust output.
[Cp2.A00](apk/2.26.37.71-status-receipt/receipt-builder.txt) compares the supplied
long with zero at 00ca and skips its sts append when <=0 at 00ce. Rust now omits
sts. [Full evidence, reproduction and checks](status-receipt.md).

The exact DEX descriptor has eight object parameters, an int and a long;
A00's 13 registers leave two locals and put arguments in v2..v12. The old
shorty-only explanation claimed nine objects and one local; the full descriptor
corrects that uncertainty. The confirmed append gates are:

| Attribute | Gate |
|---|---|
| to / id | Always |
| type | Non-null |
| participant | Non-null and unequal to destination |
| recipient | Non-null |
| sts | Supplied signed long >0 |
| meta mode child | Supplied int !=0 and type in CBs.A00 |

A06 chooses sender type only when Bp1.A05 is true; its other branch passes null.
Both branches add class=status, mode=0, null recipient and signed long -1.
[Status ownership tracing](status-ownership.md) now establishes that Bp1.A05
is fromMe. The actor compares the participant with saved own PN/LID authority
and adds type=sender only on that own-account branch; peer status has no type.
The context-free builder renders remote status. Full alternative/native status
admission remains unfinished. No meta child is
emitted because mode=0. Attribute order is to, id, participant, class for remote status; sender type
precedes participant for own status. Primary device wire forms are now covered
by the [factory/writer follow-up](message-primary-device.md).

Confirmation stays gated on Decrypted/Duplicate; unsupported stanzas are not
confirmed. Fresh status delivery/server acceptance remains unverified.

## The server never queues a status for this account (observed)

The decisive measurement, 2026-09-22. The server opens a session with an
`<ib><offline_preview .../></ib>` stanza carrying per-class counts of what it is
about to deliver. `LX/1R0->A02` reads exactly these keys from it — `message`,
`receipt`, `status`, `notification`, `call` (**confirmed**) — so status is a
first-class offline-queue class and a queued status *would* be announced here.

Every `offline_preview` this account has ever received reports **`status=0`**:

```
count=11  message=1  receipt=0  notification=9   appdata=0  call=0  status=0
count=12  message=2  receipt=0  notification=9   appdata=0  call=0  status=0
count=13  message=2  receipt=0  notification=10  appdata=0  call=0  status=0
count=29  message=3  receipt=0  notification=25  appdata=0  call=0  status=0
count=29  message=5  receipt=0  notification=23  appdata=0  call=0  status=0
count=37  message=5  receipt=0  notification=31  appdata=0  call=0  status=0
count=41  message=5  receipt=0  notification=35  appdata=0  call=0  status=0
count=4   message=0  receipt=0  notification=4   appdata=0  call=0  status=0
```

The `message` and `notification` counts move as real traffic arrives, so the
preview is live and the zero is meaningful rather than a field we never
populate. **The server never had a status to give this account**, including
across the sessions following a post the owner shared with an explicit
"Only share with" list naming only this number.

This closes the receive side conclusively: the absence is upstream of our
socket, so no decryption, routing, drain or receipt work on this client can
affect it. Combined with recipient selection being client-side on the poster's
device (`status_distribution`), the remaining explanation is that the poster's
client does not treat this account as an eligible recipient.

Note also `appdata=0`: app-state data is its own offline-queue class, which is
how a companion would learn of patches this client writes.

## Refuted: privacy tokens do not gate status delivery

Traced 2026-09-22 after the owner shared a status with **only** the lab number
and it still never arrived, which eliminated the privacy-list explanation. The
hypothesis was that a poster's client skips a recipient it holds no
`trusted_contact` privacy token for, and that the lab account was missing an
outbound token because only the receive side was implemented. **Refuted on
three independent grounds, all confirmed:**

- `SendE2EMessageJob->A06`'s `privacyTokenManager` reference is a Kotlin
  `lateinit` field check (`if-nez` then `LX/00h->A0I` /
  `throwUninitializedPropertyAccess`), sitting in a run of byte-identical checks
  for `protobufTracer`, `protobufListener`, `pqMigrationChecker`, `message` and
  `e2eEncryptionRetryCounts`. The manager is then passed as one argument into
  the `LX/DEe` bundle. There is no per-recipient lookup, branch or skip in A06.
  Whether something inside `DEe` consults it is **unknown**.
- Nothing ties tokens to status. All 14 `status_distribution` references are UI
  and preferences (`TextStatusComposerFragment`, `VoiceStatusComposerFragment`,
  `ContactPickerFragment`, `LX/6c8`, `LX/7iF`, the `LX/0YK` accessor) with no
  privacy-token code near any of them. The APK has essentially no privacy-token
  logging: one `PrivacyToken` string, in `LX/IVf->getTag`.
- **Earlier interpretation, superseded below:**
  `GeneratePrivacyTokenJob->A0G` **cannot initiate** a relationship. It calls
  `LX/0q2->A0O(jid)` for a stored token, returns on null, and returns again if
  the stored `t` is older than `LX/0q3->A01()`. It only echoes or refreshes a
  token it already holds, so a recipient could not send one first even if we
  implemented it.

**Subsequent correction (2026-10-09, APK 37.71):** the job reads outbound
issue/send timestamps from wa_trusted_contacts_send, rather than incoming token
bytes. Counterpart aggregation can use a prior issue timestamp, so this does
not prove a previously acknowledged token send. The job still requires existing
outbound state and cannot derive it from our incoming token rows. Its complete
request includes to=s.whatsapp.net. See the [job trace](identity-token-refresh.md)
for thresholds, callbacks and remaining recovery/canonicalization limits.

For the record, the token's shape is confirmed —
`<iq xmlns="privacy" type="set"><tokens><token jid=<UserJid> type="trusted_contact" t=<long>/></tokens></iq>`,
`t` from `LX/HYS.A00:J`, no other attributes — and received and sent tokens are
tracked in separate tables (`wa_trusted_contacts` with
`incoming_tc_token`/`incoming_tc_token_timestamp`, `wa_trusted_contacts_send`
with `sent_tc_token_timestamp`/`real_issue_timestamp`). **Implementing an
outbound token would not make status arrive**, so it was not implemented.

## Clearing

`clear_chat` accepts `status@broadcast` (and broadcast lists), because a status
update writes a `received:status@broadcast:<id>` row exactly as a group message
writes one under the group JID. A chat is clearable precisely when its messages
are receivable; the two key schemes are pinned together by a test so they cannot
drift apart again. Still local-only, like every other clear.

## Unknown

- Which `enc` types appear on a status stanza. Assumed `skmsg` plus an
  SKDM-bearing `msg`/`pkmsg` as in a group, since the mechanism is the same —
  **inferred**, not observed. No status update has been received live.
- Whether `Bp1.A03` is read from a stanza attribute or derived from the chat
  JID.
- The decrypted payload's form. No `statusMessage`/`statusAttribution` strings
  exist in the APK, but protobuf field names compile to numeric tags so their
  absence proves nothing. Whether a status is an ordinary `Message`
  (image/video/extendedText) or a wrapper is **unknown**.
- `LX/Cnr` has a **third** name component beyond (chat, sender), defaulting to
  `""`. What ever sets it non-empty is unknown. Our two-part key worked live for
  groups, so it is empty at least there.
- Sending a status is not implemented.

## A recipient subscribes to nothing (confirmed)

Traced 2026-09-22 after a live attempt delivered no status at all. A recipient
does **not** send anything to start receiving status updates; holding an
authenticated connection is the whole of it.

- `w:status` — **0 references**; there is no status IQ namespace.
- `StatusManager`, `StatusesViewModel`, `status_sync`, `statusSync`,
  `StatusSync`, `status_fetch` — **0 references** each.
- The only protocol `subscribe` is `LX/12s->A03`
  (`LocationSubscriptionSendMethods/subscribe`, building
  `<iq xmlns="location" type="get"><subscribe participants="true"…>`) — live
  location, not status. Other `subscribe`/`skmsg` hits are the token dictionary
  in `LX/1Rl.<clinit>`, i.e. vocabulary, not call sites.
- No status-specific offline drain: `offline_preview`/`offline_batch` are the
  generic offline-queue counters.

Recipient selection happens on the **poster's** device: `status_distribution`
(14 references, all through the local preferences accessor `LX/0YK`) holds the
privacy setting, and `statusRecipients` appears only in a local data class
(`LX/6ya->toString`). So the fan-out list is built client-side by whoever posts
(**confirmed** for where the setting lives; **inferred** that the send path
consumes it — the fan-out send itself was not traced).

The privacy token (`GeneratePrivacyTokenJob->A0G`,
`<iq xmlns="privacy" type="set"><tokens><token jid=… type="trusted_contact" t=…/>`)
is consulted from `SendE2EMessageJob->A06` on the **sending** path, so it is
generated about a contact by the party who has them saved — not something a
recipient sends to begin receiving (**inferred**).

**Consequence:** when a status does not arrive, no *subscribe* step is missing
on this client. The leading explanations are that it was posted before the
recipient was saved on the poster's handset (fan-out happens at post time and is
not replayed), or that the handset's Status privacy list excludes them.

Both of those were subsequently eliminated on 2026-09-22: the owner shared a
status with an explicit "Only share with" list naming only the lab number, and
it still did not arrive. See the refutation section below and the Live record
for where that leaves the investigation.
Whether the server additionally filters by the recipient's own server-side
address book is **unknown**, but recipient selection being client-side makes it
unlikely to matter. Our contact store is local-only regardless, so it cannot
influence delivery.

## Contact registration: the one remaining lever

This account had only ever sent `usync mode="query" context="interactive"` for a
single number — discovery ("is this number on WhatsApp"), not address-book
registration. WhatsApp's documented user-facing behaviour is that you see
someone's status only if you also have them saved, and the server can only know
this account's contacts from a sync it has actually received.

`transport::contacts::queue_full_sync` / `whatsapp-cli contacts sync` now sends
the full form. Envelope confirmed from `LX/0u7->A06`: identical
`iq xmlns="usync" type="get"` / `<usync sid index last mode context>` /
`<query>` / per-`<user><contact>+E.164</contact></user>` structure, differing
from the existence check only in mode and context. Vocabularies confirmed
(`LX/0xb`: `full`, `delta`, `query`, `download`; `LX/0xY`: `metadata`,
`registration`, `interactive`, `background`, `notification`, `message`, `add`,
`voip`, `snapshot`, `wamo`), paired by `LX/0xX`: `INTERACTIVE_FULL` is
`full`/`interactive`, and `INTERACTIVE_QUERY` is the `query`/`interactive` pair
this client already sent — which is what validates the reading.

`allow_mutation="true"` is **not** emitted: the attribute exists in the builder
but what enables it is **unknown** (the six-argument constructor hardcodes it
false).

**Live 2026-09-22:** the sync was transmitted and the server answered; the
durable action settled `Ok`.

**Refuted by measurement.** This was a hypothesis test, not an evidence-backed
fix — no APK evidence links contact sync to status delivery. After the sync was
accepted, the next session's `offline_preview` still reported `status=0`
(`count=51 message=5 receipt=0 notification=45 appdata=0 call=0 status=0`). So
registering the address book did **not** make an already-posted status
deliverable to this account.

The sync itself remains implemented and live-verified as a capability; it is
simply not the status gate.

**Why an already-live status cannot be retrieved.** A status is delivered as a
message fan-out: the poster's client computes its recipient list at post time
(`status_distribution`, client-side) and sends to those recipients. There is no
fetch or catch-up path — `w:status` has zero references and no status-specific
offline drain exists. So a recipient who becomes eligible later does not
retroactively receive a status that is still within its 24-hour lifetime, for
the same reason a group message sent before you joined is not replayed to you.
The status remaining visible on the poster's own device is its local retention,
not a server-side queue that can be re-targeted. Testing any eligibility change
therefore requires a **new** post after the change.

## Styled text statuses (implemented, receive side)

A coloured full-screen text status is an ordinary `extendedTextMessage` with
three extra fields. Numbers and wire types read from the `LX/BZF` descriptor
(**confirmed**), not from the public schema:

| field | # | wire type |
|---|---|---|
| `text` | 1 | string |
| `matchedText` | 2 | string |
| `description` | 5 | string |
| `title` | 6 | string |
| **`textArgb`** | **7** | **FIXED32** |
| **`backgroundArgb`** | **8** | **FIXED32** |
| **`font`** | **9** | enum |
| `previewType` | 10 | enum |
| `jpegThumbnail` | 16 | bytes |
| `contextInfo` | 17 | message |

**The colours are `FIXED32`, not `int32`.** The descriptor's type character is
`U+1006`, and `& 0xFF` = 6 = `FIXED32`: unsigned, wire type 5, four bytes
little-endian. Decoding them as a varint `int32` does not merely confuse the
sign of the alpha byte — it misreads the wire entirely. `canonicalUrl` (4) is
absent in this build.

Font enum `LX/C44` (**confirmed**, `forNumber`'s packed switch covers exactly
0..=8): `0` SANS_SERIF, `1` SERIF, `2` FACEBOOKSCRIPT_WA_REGULAR,
`3` BEBASNEUE_REGULAR, `4` SYSTEM_BOLD, `5` MORNINGBREEZE_REGULAR,
`6` CALISTOGA_REGULAR, `7` EXO2_EXTRABOLD, `8` COURIERPRIME_BOLD. A value
outside that range is dropped rather than mapped to an invented font.

**Implementation**: `transport::quotes` decodes the three fields into
`TextStyle { background_argb, text_argb, font }`, carried on
`MessageContent::Text`. A plain `conversation` and an ordinary chat message both
yield the default (all `None`), so nothing changes for non-status text. Tested
against a payload assembled by hand from the descriptor — FIXED32 colours
included — rather than by running the encoder.

## Media statuses (researched, not implemented)

* **Video HD is a quality-tagged variant list**: `videoMessage` (`LX/BZE`)
  carries `processedVideos` = field **27**, repeated `LX/BY7`
  (`directPath`=1, `fileSha256`=2, `height`=3, `width`=4, `fileLength`=5,
  `bitrate`=6, `quality`=7, `capabilities`=8). Quality enum `LX/C0H`:
  `UNDEFINED=0, LD=1, SD=2, HD=3, FHD=4` (**confirmed**).
* **Image HD has no quality enum**: `imageMessage` (`LX/BZD`) instead carries
  `midQualityFileSha256`=23 and `midQualityFileEncSha256`=24 beside the primary
  `url`/`fileSha256`. So HD-versus-standard for an image is *which bytes are
  uploaded as primary*, with midQuality\* as the reduced fallback
  (**inferred** — the sender's choice was not traced).
* **The HD switch is a dual upload**: `LX/9QF` case 14 holds
  `av1_video_dual_upload`, `hd_image_dual_upload`, `hd_video_dual_upload`,
  `hevc_video_dual_upload` (**confirmed** strings), so the client uploads a
  second higher-quality rendition alongside the standard one. The pairing was
  not traced.
* **Audio on a status is an ordinary `audioMessage`** (`LX/BZ0`), with no
  status-specific wrapper. It carries **`backgroundArgb` = field 20, FIXED32** —
  the same colour field and encoding as a text status, which is what makes a
  music/voice status coloured (**confirmed**). Other fields: `url`=1,
  `mimetype`=2, `fileSha256`=3, `fileLength`=4, `seconds`=5, `ptt`=6,
  `mediaKey`=7, `fileEncSha256`=8, `directPath`=9, `mediaKeyTimestamp`=10,
  `contextInfo`=17, `streamingSidecar`=18, `waveform`=19, `viewOnce`=21,
  `accessibilityLabel`=22. A sibling class `LX/BYn` also carries `ptt` and
  `backgroundArgb` and was not disambiguated.

All of the above is send-side and therefore blocked behind the fan-out below.

## Posting, liking and resharing (researched 2026-09-22, none implemented)

All outbound status operations go through one job,
`com/whatsapp/productinfra/status/sendflow/SendE2eStatusJob`, whose kind is an
`LX/C03` enum (**confirmed**, `<clinit>`): `STATUS`=0, `STATUS_ADD_ON`=1,
`STATUS_NOTIFY`=2. `A0G` emits an envelope fragment per kind:

* `STATUS` (a plain post) carries **no** extra fragment.
* `STATUS_ADD_ON` (a like / reaction) and `STATUS_NOTIFY` carry
  `<status><meta content_type="add_on"|"status_notify"/></status>`, built by
  `LX/9QF` case 13, whose permitted `content_type` set is exactly those two
  strings (**confirmed**).

A separate `<meta session_scope="status"/>` fragment also exists (`LX/BpS`
case 3, **confirmed**).

**`status@broadcast` is a group-or-broadcast JID for send purposes**
(**confirmed**): `SendE2EMessageJob->A02` gates `participant`,
`groupParticipantHash` and `includeSenderKeysInMessage` on `instance-of LX/0c3`,
one type covering groups and broadcasts, so all three are permitted on a status
send. That the fan-out therefore takes the group shape — a `<participants>`
wrapper of per-device `enc` plus one top-level `skmsg` — is **inferred**; the
assembler was not located.

**The `phash` exemption's status address condition is resolved.**
`SendE2EMessageJob->A02` throws *"cannot send e2e message to a group without a
participant hash"* unless `LX/1Yx->A04(jid, messageType)` holds, which is
`jid.getType() == 5` **and** the message type being one of
`{0x38,0x43,0x44,0x4f,0x56,0x5d,0x79,0x7d}` (**confirmed**).
The [pinned factory and type trace](broadcast-dispatch.md) now resolves
`status@broadcast` to `LX/8oR`, whose getType returns 5. Ordinary broadcast
lists resolve to `LX/9Ln`, type 3. Status therefore satisfies the address
condition; the exemption still requires one of the exact message types above.
The hash input set for other message types remains unported.

### Why none of it is implemented

Posting and liking share the same prerequisite: creating our own sender key for
`status@broadcast`, fanning the SKDM out 1:1 to **every device of every
recipient**, then `group_encrypt`-ing the content into one stanza carrying both.
Three inputs for that are **unknown**:

1. the fan-out assembler that places the per-recipient children and the `skmsg`;
2. how `status_distribution` becomes a device-level recipient list;
3. the `phash` input set when the exact status/type exemption does not apply.

The liking payload is additionally **unknown**: the `STATUS_ADD_ON` kind is
confirmed, but the protobuf it carries was not reached, so it is *not*
established that a status like is a `reactionMessage` (field 46) like a chat
reaction, nor what its `MessageKey` holds for a status target.

Building a multi-recipient sender-key stanza from inference would mean sending
an unverified fan-out from an account with suspension history. Not done.

### Resharing does not exist in this build (confirmed negative)

`repost` and `Repost` have **zero references** anywhere in the APK, as do
`forwardingScore` and `originalStatusId`. `isForwarded` appears twice, both in
`toString` of unrelated local data classes. Class and UI names are not stripped
in this build, so their total absence is strong evidence the feature is not
present — there is nothing to implement.

The nearest thing is a status *question* interaction:
`LX/BpS.<init>(VJL)` builds
`<meta interaction_type="question_reshare" [parent_server_id=<long>] [response_server_id=<string>]/>`,
with `interaction_type="question"` as the non-reshare variant (consumers
`LX/AZJ->AAK`, `LX/AZL->AAK`). That is the interactive-question feature, not a
general status repost.

### HD media

`LX/9QF` case 14 is the dual-upload flag set: `av1_video_dual_upload`,
`hd_image_dual_upload`, `hd_video_dual_upload`, `hevc_video_dual_upload`
(**confirmed** strings). "HD" is therefore a *dual upload* — the client uploads
a second, higher-quality rendition alongside the standard one — rather than a
single flag on the message. The upload pairing itself was not traced, and it is
blocked behind posting regardless.

## Live record

**2026-09-22: a status update was received, decrypted and projected.** The first
one this client has ever seen.

```
Broadcast  chat=status  sender=<poster LID>  content=Text  posted 13:31:47 UTC
```

`SenderKeys` went 1 → 2 as the poster's SKDM installed a key under
`sk:status@broadcast:<poster>`, the `skmsg` decrypted through `group_decrypt`,
the APK plaintext padding stripped cleanly, and the projection produced
`ChatId::Broadcast` with the poster in `MessageKey::sender` — the representation
built for exactly this. Every layer worked on first contact with a real status.

**What made the difference, and what did not.** The earlier finding stands: a
recipient performs no subscribe step, and there is no fetch path for a status
already in flight. Repeated `offline_preview` counts of `status=0` were accurate
— the server genuinely had nothing queued, because the poster's client computes
its recipient list at post time and this account was not on it. What changed is
that the account stopped looking unlike a normal client:

* `usync mode=full context=interactive` registered its address book
  (server-accepted), where before it had only ever sent one-number
  `query`/`interactive` existence checks;
* `<presence type="available"/>` is now announced after connecting, which this
  client had never sent at all;
* a read-only app-state fetch was performed (the server returned an empty
  `<sync/>`).

A status posted *after* those landed reached the account. Which of them was the
operative one is **not** established — they were introduced together, and
attributing the change to any single one would be a guess. What is established
is that the eligibility decision happens on the poster's device before anything
reaches the network, so it was never fixable on the receive path alone.

Note the arriving status did **not** appear in an `offline_preview` count: it
was delivered live during an open session rather than from the offline queue, so
a `status=0` preview does not mean no status can arrive in that session.



2026-09-22: the owner posted a status while the lab account held a 90-second
authenticated connection. Group and direct messages sent in the same window
arrived and decrypted; **no stanza with a broadcast `from` arrived at all**, and
no sender key was attempted for `status@broadcast`. This is a delivery absence,
not a decryption failure. A `usync` contact check for the poster settled `Ok` in
the same session, so the connection and action queue were healthy. Per the trace
above the cause is on the posting handset, so no code change was made.

Status receive therefore remains **unexercised**: the routing, projection and
`ChatId::Broadcast` representation are covered by offline tests only, and the
`enc` composition and payload form of a real status stanza are still unknown.

## Posting a status (live-verified 2026-09-24)

**A styled text status was posted from this client and appeared on the
operator's handset.** It goes out through exactly the sender-key fan-out a group
message uses, aimed at `status@broadcast`.

**The audience is named by the caller, not inferred.** A status has no
membership list to read, and `E2eStatusJobParams.A02()` does not supply one
either: it returns an explicit target set if there is one, else the devices
holding a receipt row for *this* status, else the parent status's devices for a
repost — all of which are the retry list, the same shape as the group case in
`LX/CQl`. The real audience is the account's status privacy list, which this
client does not sync, so the private JSON names it. That is WhatsApp's "share
with only…", and it keeps the client from inferring who is entitled to see
something.

The stanza carries **no `addressing_mode` and no `phash`** — neither appears on
any incoming status we have captured, and the server has not asked for one. The
own identity is included in the participant-hash membership exactly as for a
group, but never addressed.

The payload is `Message.extendedTextMessage` (**field 6**, not a bare
`conversation` — that is what distinguishes a status from a chat line), with
`text` 1, `textArgb` 7 and `backgroundArgb` 8 as **fixed32**, and `font` 9.
Those numbers come from the `LX/BZF` descriptor and were already being decoded
by the receive path, which is what `a_styled_status_round_trips_through_the_
receive_path` checks the encoder against — the decoder was written and
live-verified against a real status from the operator months before the encoder
existed, so it is an independent check rather than the encoder agreeing with
itself.

`E2eStatusJobParams` also settles a question this project carried as unknown:
its fields are named `participantUsersHash` and `participantDevicesHash`, which
identifies `SendE2EMessageJob`'s `groupParticipantUserHash` as the **users**
hash and `groupParticipantHash` as the **devices** hash.

## Correction: resharing exists, under a different name

An earlier entry in this document recorded "resharing/reposting does not exist in
this build" as a confirmed negative, on the strength of `repost`, `Repost`,
`forwardingScore` and `originalStatusId` all having zero references. **That
conclusion was wrong**: the feature is called **reshare**, and the build is full
of it — `can_be_reshared` and `audience_type` columns on `status_message_info`,
a `status_question_reshare_pointer` table, `StatusReshares(reshares=…)`,
`total_reshares_per_day` in `status_ranking`, and
`StatusPlaybackReshareHandler/reshareFailure`.

The lesson is the one the working agreement already states and this document
broke: a negative result is only as good as the names searched. "Not found" needs
the search terms recorded beside it so the next reader can see what was *not*
looked for.

## Views: status receipts (observed 2026-09-24)

After this client's first status post, the server delivered receipts of a shape
the chat path does not produce:

```
<receipt from=<viewer> id=<receipt id> [type] t=…>
  <participants message_id=<status id>/>
</receipt>
```

The status is named by `participants/@message_id`, **not** by the receipt's own
`id`. No `type` is a delivery, `read` is a view and `played` is a video watched
or a voice status heard — the same convention the chat receipts use.

`transport::status_receipts` parses and records these, keeping the furthest
state a viewer reached so that a delivery replayed from an offline queue cannot
demote a view.

**Regression and correction (2026-10-13, offline).** The offline-aggregate
receipt branch added on 2026-10-10 follows APK 37.71 `Cmk.A03`, which treats a
first `participants` child with `message_id` as an aggregate and throws on an
empty list. This shape has no entries, so from 2026-10-10 every status receipt
was refused and ended receive. It is now recognized before the aggregate branch,
recorded and acknowledged again; an aggregate *with* entries is no longer
mistaken for a status view. How the native client routes status receipts before
`Cmk.A03` is not traced. [Details](replay-safety-audit.md#review-corrections-same-day). `whatsapp-cli status-viewers` lists them offline. Recording is
one-directional: this client still sends no read receipt of its own, so learning
that somebody viewed our status does not tell anybody that we viewed theirs.

## Status privacy: the surface, traced but not wired

`LX/I4X` maps the privacy settings this build knows. Categories:
`status`, `statusview`, `last`, `online`, `profile`, `cover_photo`, `messages`,
`pix`, `channelcreation`, `channelview`. Values: `all`, `contacts`, `none`,
`known`, `contact_blacklist` (everyone except a list), `contact_allowlist` (only
a list), `match_last_seen`, `off`, `on_standard`, `with_pin`.

`LX/FCM->A00(name, dhash, allowlist)` builds a `<category>`'s attributes —
`name`, `value` (`contact_allowlist` or `contact_blacklist`) and an optional
`dhash` over the list. The audience lists themselves live in
`status_privacy_custom_list` (`list_id`, `name`, `emoji`, `is_selected`,
`member_jids`, `source_group_jids`, `allow_list_selected`).

**Unknown, and deliberately not guessed:** the IQ that carries this. Setting now
goes through `MexSetPrivacySettingsHandler` (a MEX/GraphQL path), and whether a
classic `<iq xmlns="privacy">` still reads it was not established — the two
call sites of `FCM->A00` are inside classes whose other strings show they are
Facebook's bundled multi-`run()` shells, so the enclosing stanza was not
readable from them. Until that is traced, this client does not send a privacy
request: the status audience is named per post in the private JSON instead,
which needs no server setting at all. (2026-10-13: the classic SMAX shape
`<iq type="set" xmlns="privacy"><privacy><category name value/>` was later
confirmed for the `readreceipts` category, with property 23639 choosing MEX vs
SMAX; see [read-setting-sync](read-setting-sync.md). The status-privacy setter
callers remain untraced, so this client still sends no privacy request.)

### Pinned 43.72 fetch follow-up (2026-11-05)

**Confirmed static:** GetStatusPrivacyJob builds `iq type=get xmlns=status` with
`privacy` child. This establishes a distinct native fetch, not a classic
`xmlns=privacy` setter. Its callback requires the privacy child on success;
404 logs absent settings without invoking successful settings adoption. The
bounded wrapper reads root IQ code/backoff, while the original callback reads
nested error code. Rust does not implement this fetch/adoption path.
[Source, error table and remaining setter/persistence limits](apk/2.26.43.72-status-privacy-fetch-callback/README.md).

## Likes: status reactions (implemented on receive)

A status like is an ordinary `Message.reactionMessage` (field 46) whose key
names **`status@broadcast`** as the `remoteJid` — that, not a separate message
type, is what distinguishes it from a reaction in a chat. In the APK it lands in
the `status_add_on` table with **`type = 1`**, which an `AFTER INSERT` trigger
counts into `status_interactions.reaction_count`; `type = 0` is a different
add-on kind that was not identified.

`status_receipts::like_from_payload` recognizes one and records it in the same
transaction as the message that carried it, so a like cannot survive a
rolled-back stanza. A reaction being *removed* arrives with empty text and is
recorded with no emoji rather than dropped, or the like would appear to persist
for ever. `whatsapp-cli status-viewers` lists receipts and likes together.

Note this already flowed through as a `MessageUpdated` event before any of this
existed, because the reaction path is generic over the chat; what was missing
was a place to *ask* who liked a status rather than replaying the journal.

## Image statuses (2026-09-24)

A picture status is the text payload swapped for the `Message.imageMessage` the
upload path already produces, through the same fan-out. The stanza is
`type="media"` with `mediatype="image"` on the `skmsg` `enc`, as the direct
image envelope is (`messaging::direct_media`); until 2026-09-25 it went out as
`type="text"`, which the server acknowledged anyway. Where the marker sits in a
fan-out is inferred — see `groups.md`, "a reaction is not a text stanza". Setting `image` on a status request replaces the text rather than
captioning it, and carrying both is refused — silently dropping one of them is
worse than saying no.

It needs a current media route (`--login --media-route`); routes expire, and the
upload refuses rather than guessing one. Transmitted and acknowledged
2026-09-24; handset rendering not separately confirmed.

**Not implemented:** sending a like (the target a reaction is addressed to for a
status — the poster directly, or `status@broadcast` — was not established), the
HD dual upload, and audio.

## Call counts for status ranking

**Confirmed, Android 2.26.43.72.** [0kd.A02](apk/2.26.43.72-status-call-ranking/users.txt)
and [0kd.A04](apk/2.26.43.72-status-call-ranking/totals.txt) filter call_log
on positive duration, group_jid_row_id and call_link_row_id both equal to
zero, and timestamp at or beyond the start. An end other than Long.MAX_VALUE
adds a strict upper bound. Each row contributes one audio call for video_call
0 or one video call for 1. Other values can create a zero pair in GROUP BY.
A02 resolves requested JIDs to row IDs and batches those IDs. A04 counts
the whole account. Neither query filters by direction or outcome.
[0kd.A05](apk/2.26.43.72-status-call-ranking/counts.txt) uses no upper
bound and skips both queries for an empty request.

[Hfj.A01](apk/2.26.43.72-status-call-ranking/cache.txt) uses a
[30-calendar-day start](apk/2.26.43.72-status-call-ranking/start.txt)
from [GPR.A0Q](apk/2.26.43.72-status-call-ranking/calendar.txt), which
[zeros the local clock fields](apk/2.26.43.72-status-call-ranking/midnight.txt).
Without cached call data it uses that entire window. Otherwise it adds
today's counts to [cached pairs](apk/2.26.43.72-status-call-ranking/fields.txt),
fetches the full window for missing users and keeps pairs with at least one
positive count. At 017e..0184 and 0264..0286 it adds just one cached account
total to today's [totals](apk/2.26.43.72-status-call-ranking/result.txt).
The cached entries use a [HashMap](apk/2.26.43.72-status-call-ranking/map.txt).

**Offline Rust mapping.** Supply resolved numeric row IDs and Android calendar
boundaries in milliseconds. Use local midnight 30 calendar days ago for
start and today's local midnight for today. No fixed day length is assumed.
A cache entry is a two-element array containing a requested ID and an object
with counts and total audio/video pairs. Supply entries in observed iteration
order if cached totals disagree. Missing raw call columns are null.
The command reads at most 8 MiB of JSON from stdin.

```sh
printf '%s\n' '{"start":0,"today":100,"users":[7,8],"calls":[{"user":7,"timestamp":10,"group":0,"link":0,"duration":1,"video":1}]}' | whatsapp-cli --json status-call-counts
```

The result contains account totals and one pair or null per requested position.
Identifiers stay out of the output. No store is opened. Saved call projections
lose raw flag and nullable join values, so they cannot reconstruct these inputs.
**Unknown** are live cache contents, alias resolution and final feed ordering.

## Building the status call cache

**Confirmed, Android 2.26.43.72.** [IBw.run](apk/2.26.43.72-status-call-cache/caller.txt)
06c4..06d4 reads GPR.A0Q's local midnight into v2/v3 and passes it to
[HeT.A06](apk/2.26.43.72-status-call-cache/build.txt) at 075c. At 04c6..04de
HeT obtains the 30-day start. At 04de..0548 it compares the supplied cutoff
to the cached timestamp under a monitor. Equality reuses the account total.
A miss calls 0kd.A04 and replaces the timestamp and total together.

At 0548..0608, a nonempty user list still triggers 0kd.A02 with both
boundaries. A missing user pair defaults to two zeros. HeT builds
[HWh](apk/2.26.43.72-status-call-cache/record.txt) from the per-user pair
and the same [first](apk/2.26.43.72-status-call-cache/first.txt) and
[second](apk/2.26.43.72-status-call-cache/second.txt) totals for every user.
At 0684..06ac the record enters [Hd1.A00](apk/2.26.43.72-status-call-cache/combined.txt).
See [window and merge rules](#call-counts-for-status-ranking).

**Offline Rust.** Keep one StatusCallCache per account generation. Its build
method refreshes user rows even when the total is reused. Pass the returned
snapshot's cache_entries to StatusCallCounts::ranked with the same calendar
boundaries. The CLI starts fresh each invocation. Supply the same numeric
input as above without cache entries and run
`whatsapp-cli --json status-call-counts --build-cache`. The total includes
all eligible users. Each requested position contains a pair, including
zeroes for missing users. No IDs or cache files are written.

**Unknown.** Other invalidation paths, live refresh timing and final feed
ordering. The caller supplies calendar boundaries and raw local columns.

## Daily engagement windows

**Confirmed, Android 2.26.43.72.** [HeT.A06](apk/2.26.43.72-status-call-cache/build.txt)
sets the day offset to one at 009c and passes the resulting local day start
at 011a–0164. [GPR.A06](apk/2.26.43.72-status-engagement/query.txt)
computes the three local midnights at 0000–003c. Its final arguments
at 0314–031e use [8t4.A1b](apk/2.26.43.72-status-engagement/bounds.txt)
in order, thirty days ago through yesterday. SQL BETWEEN includes both.
[GPR.A08](apk/2.26.43.72-status-engagement/sum.txt) independently includes
each window's lower bound. Grouping uses the selected jid or lid_jid.
HeT reads the nine named integer aliases per window at 0198–0304.
Dwell time uses milliseconds.

**Local implementation.** Supply resolved numeric keys, local calendar
midnights in milliseconds and daily rows. This avoids assuming that every
local day lasts 24 hours. Omitted counters become zero. The CLI preserves
requested positions, including duplicates. A missing group yields null.
An older matching row can give a real group with zero recent activity.

```sh
echo '{"day":2592000000,"week":2073600000,"thirty_days":86400000,"users":[1,2],"rows":[{"user":1,"date_time":2592000000,"counts":{"views":3}}]}' | whatsapp-cli --json status-engagement
```

**Inferred.** Wrapping signed addition models narrowing a sum to the
cursor integer. Overflow on a handset remains unverified.

**Unknown.** Final ranking weights and live refresh timing remain open.
The preview performs no database import or identity resolution.

## Status signal refresh

**Confirmed, Android 2.26.43.72.** [HeT.A05](apk/2.26.43.72-status-signals/read.txt)
reads first and last expired timestamps, user and group mentions, music,
resharing, close sharing and Facebook and Instagram counts at 0142–01ae.
A positive expiry survives unchanged. Otherwise 01b2–0252 reuses Hzj.A00 or
queries the minimum positive expiry across the entire table. The second
query has no chat filter. The method memoizes its result, including zero.
The cursor loop inserts by resolved chat key at 0290–029a.

The nullable engagement blob and its timestamp are read independently at
0252–0286. [H6W](apk/2.26.43.72-status-signals/record.txt) assigns the
last long argument to A07. [IBw.run](apk/2.26.43.72-status-call-cache/caller.txt)
at 06e8–076a selects missing records and records whose A07 precedes local
midnight. Equal or later timestamps skip recomputation even without a blob.

**Local implementation.** Supply a complete signal table as numeric key
and record pairs, or pass the saved cached_minimum. Zero is a valid cached
value. Times are milliseconds. The preview preserves requested positions.
A null windows value with refresh true means no matching daily group.
With refresh false it means the daily query was skipped for that key.

```sh
echo '{"today":2678400000,"day":2592000000,"week":2073600000,"thirty_days":86400000,"users":[1,2],"signals":[[1,{"cached_engagement_timestamp":2678400000}],[3,{"last_expired_status_timestamp":1000}]],"rows":[]}' | whatsapp-cli --json status-refresh
```

**Inferred.** Missing numeric fields and an empty minimum use zero in
the preview. **Unknown.** Memo lifetime across database changes and
final scoring remain open. This command neither reads nor writes blobs.

## Engagement cache values

**Confirmed, Android 2.26.43.72.** [HeT.A06](apk/2.26.43.72-status-call-cache/build.txt)
at 060a–06ac combines the keys from daily, group and call maps with
0Ef.A06, which adds both inputs to a linked hash set. A key without daily
counts gets the [Hd1 default constructor](apk/2.26.43.72-status-window-cache/defaults.txt)
with three zero-filled HXZ records. A key absent from all maps produces no entry.

[HeT.A08](apk/2.26.43.72-status-window-cache/write.txt) builds the
[GCi message](apk/2.26.43.72-status-window-cache/outer.txt) at 0040–02be.
Its dynamicMethod descriptor assigns fields 1–3 to the one, seven and
thirty day windows. [Hd1.A00](apk/2.26.43.72-status-window-cache/counts.txt)
sets every [GCk counter](apk/2.26.43.72-status-window-cache/daily.txt),
including zero. Text replies and quick replies precede reshares on disk.
Field 4 is an optional [GCj group](apk/2.26.43.72-status-window-cache/group.txt)
with five independently nullable integers. Field 5 is an optional
[GCh call record](apk/2.26.43.72-status-window-cache/call.txt) with user
audio, user video, total audio and total video counts. The writer sets all
four when present. At 035c–03b4 Android writes the blob and timestamp to
status_info_ranking_signals, trying update before insert.

**Local implementation.** The CLI accepts a status-refresh input plus
optional keyed group and call pairs. Supply the same resolved keys and
cutoff for every source. Output is hex in requested order, with null for
current entries and keys without any source. Duplicate positions repeat
the preview. An empty group object emits a present empty submessage.

```sh
echo '{"input":{"today":2678400000,"day":2592000000,"week":2073600000,"thirty_days":86400000,"users":[1,2],"signals":[],"rows":[]},"groups":[[1,{"total_common_groups":0}]]}' | whatsapp-cli --json status-window-cache
```

**Inferred and tested offline.** The CLI regression fixture uses protoc
with the four descriptors reconstructed as proto2. The daily fixture sets
fields 1–9 to 0–8 in each window, group fields to 0–4 and calls to 0–3.
**Unknown.** Device byte equality, source list construction and final
ranking remain unverified. The preview does not change a database.

### Common group inputs

**Confirmed, Android 2.26.43.72.** HeT.A06 at 0372–0406 filters the two
resolved lists to GroupJid before measuring positions. The first comes
from [HeT.A07](apk/2.26.43.72-status-common-groups/frequent.txt).
The [HeT.A04 scan](apk/2.26.43.72-status-common-groups/matches.txt)
counts every list item in the user's membership set and retains the
first zero-based match. Both values stay null when nothing matches.
HeT.A06 0486–04be uses [3q5.A0J](apk/2.26.43.72-status-common-groups/zero.txt)
and [6og.A05](apk/2.26.43.72-status-common-groups/fallback.txt) with a
zero fallback for the sum. A shared group in both lists contributes twice.
[HX0](apk/2.26.43.72-status-common-groups/record.txt) stores the two
counts, two positions and total in the order consumed by HeT.A08.

**Local implementation.** Supply common_groups instead of precomputed
groups. For example, frequent [7,8,8], recent [8,9] and memberships
[[1,[8,8]]] produce counts 2 and 1, positions 1 and 0 and total 3 for
user 1. Membership duplicates collapse. Include a pair with an empty
list to represent a known user with no matches. **Unknown.** The preview
does not derive either ordered list from chat history.

### Frequent group ordering

**Confirmed, Android 2.26.43.72.** [HeT.A07](apk/2.26.43.72-status-common-groups/frequent.txt)
calls [0xv.A09](apk/2.26.43.72-status-frequent/source.txt) with a null
weight provider, true and false. [0xv.A0B](apk/2.26.43.72-status-frequent/load.txt)
reuses the cached map or reads the frequent table. At 0136–018a it
narrows the type to a signed byte and puts each row under a
[resolved JID and type](apk/2.26.43.72-status-frequent/key.txt).
A later row with the same key replaces the earlier one.

[0xv.A01](apk/2.26.43.72-status-frequent/order.txt) skips
[types 22 and 23](apk/2.26.43.72-status-frequent/skip.txt) of JID
and uses Gl5.A02, the message_count column. The status path skips the
optional type multiplier. Individual zero counts are skipped before
aggregation. Signed int sums can wrap and remain present.
[3eW.compare case 30](apk/2.26.43.72-status-frequent/score.txt) compares
the second score against the first. [3eX.compare case 17](apk/2.26.43.72-status-frequent/tie.txt)
applies the same direction to the long time on equal scores.
[0Fy.A0D](apk/2.26.43.72-status-frequent/time.txt) returns zero for
a missing chat. A nonzero primary time takes the maximum with the
comparison time. Otherwise property 0x27bc selects whether to compare
the [fallback time](apk/2.26.43.72-status-frequent/fallback.txt)
(default zero) with the comparison time or use the comparison time alone.

**Local implementation.** Pass common_groups.frequent as the original
ordered array or as an object with eligible, resolved group rows in
cursor order. Supply chat times as primary (0i4.A0e), comparison (0i4.A0c)
and optional fallback (0i4.A16 via 1fL.A02). Set use_fallback explicitly.

```sh
echo '{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1],"signals":[],"rows":[]},"common_groups":{"frequent":{"rows":[{"group":9,"message_type":1,"message_count":5}],"use_fallback":false},"recent":[],"memberships":[[1,[9]]]}}' | whatsapp-cli --json status-window-cache
```

**Inferred.** For exact ties the [array sort](apk/2.26.43.72-status-frequent/array.txt)
preserves score-map order. Supply that order in tie_order when available.
Unlisted groups follow the first cursor position of a contributing type.
**Unknown.** Native map iteration and automated extraction of
the recent list remain outside this projection.

### Frequency rebuild from history

**Confirmed, Android 2.26.43.72.** [0xv.A0C](apk/2.26.43.72-status-history/rebuild.txt)
passes eight days to [0xv.A00](apk/2.26.43.72-status-history/scan.txt).
The first query at 0030 samples up to 4096 positive received timestamps
across available_message_view in descending sort ID order. The loop at
0058–0088 starts with ID zero and saves each ID before testing the time.
It stops at the first timestamp at or below wall clock minus 691200000 ms,
or keeps the last sampled ID if every row is newer.

The second query at 00fa includes all rows at or above the saved sort ID
with from_me equal to 1 and status IS NOT 6. Null status qualifies.
Incoming and unrelated chats can determine the cutoff. An outgoing row
with no positive time can contribute in the second pass. Android skips
unresolved chats and [type 5 JIDs](apk/2.26.43.72-status-history/skip.txt).
A00 at 015a–01b8 groups by resolved chat and full integer message type.
A0C [saves](apk/2.26.43.72-status-history/save.txt) the counters then
installs the map directly at 00d2–00dc. Byte narrowing only applies to
the subsequent database reload path.

[0xv.A04](apk/2.26.43.72-status-history/flags.txt) gives forward bit 0
priority over share bit 42. Either cross-app bit 44 or 45 also qualifies
a non-forward share if property 0x3e44 is active. Property 0x80f3 enables
a separate cross-app count even on forwards. Only the message count feeds
the unweighted ranking.

**Local implementation.** In common_groups.frequent pass now and history
instead of rows. Include all available rows, leaving group absent for
non-groups and ineligible chats. Supply resolved group keys. The library
exposes the boundary and auxiliary counts. The CLI previews cache writes.

```sh
echo '{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1],"signals":[],"rows":[]},"common_groups":{"frequent":{"now":900000000,"history":[{"sort_id":1,"received_timestamp":208800000,"from_me":1,"group":9,"message_type":1}],"use_fallback":false},"recent":[],"memberships":[[1,[9]]]}}' | whatsapp-cli --json status-window-cache
```

**Unknown.** Native order among equal sort IDs is unspecified. The
preview keeps input order for those ties and defaults both auxiliary
flags to false. No handset database or server properties are read.

### Recent group ordering

**Confirmed, Android 2.26.43.72.** [0Go.A02](apk/2.26.43.72-status-recent/load.txt)
at 0048–0068 checks whether unified_inbox_option equals
[COMBINED](apk/2.26.43.72-status-recent/inbox.txt) (1).
At 00ae–0116 the main list accepts existing chats passing 0cV.A07,
excludes [group state 1](apk/2.26.43.72-status-recent/excluded.txt)
and sends [secondary records](apk/2.26.43.72-status-recent/secondary.txt)
to a separate list unless combined. This projection handles existing ordinary
type 1 and 2 group records. The special type 21 check in
[0cV.A07](apk/2.26.43.72-status-recent/eligible.txt) and type 18 check in
[0Fy.A0h](apk/2.26.43.72-status-recent/last.txt) do not apply to them.

Supply group_state from 0i4.A04 and secondary_value from 0i4.A06.
[0Fy.A0W](apk/2.26.43.72-status-recent/exists.txt) excludes a
[matching state](apk/2.26.43.72-status-recent/stale.txt) unless
property 0x480b and a present A16 permit it. Supply state.j, k and s
from 0i4.A0J, A0K and A0S. J and K must match and J must be at least S.
The explicit early exit for zero S and minimum J is preserved.
A present time.fallback models a present A16, including time zero.

[0cW.A04](apk/2.26.43.72-status-recent/sort.txt) sorts a copy.
[0nS.compareTo](apk/2.26.43.72-status-recent/order.txt) puts the larger
[0Fy.A0D time](apk/2.26.43.72-status-frequent/time.txt) first, then
[Jid.compareTo](apk/2.26.43.72-status-recent/jid.txt) compares raw strings
in ascending Java UTF-16 code-unit order. Synthetic sort_key values can
preserve tie order without disclosing identifiers.

[0cV.A0I](apk/2.26.43.72-status-recent/list.txt) reads the main snapshot.
For [0cV.A09](apk/2.26.43.72-status-recent/filter.txt), disabled means
0No.A06 is false. Standard means only A06 is true and excludes explicit
false in 0i4.A0r. Marked means both A06 and A00 are true. Records matching
6pq.A09 then require explicit true. Other records use the standard check.
Removing filtered rows before the stable sort preserves the surviving order.

**Local implementation.** The original recent array remains available.
An object instead asks the preview to compute recent positions.

```sh
echo '{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1],"signals":[],"rows":[]},"common_groups":{"frequent":[],"recent":{"unified_inbox_option":1,"use_fallback":false,"allow_fallback_state":false,"visibility":"standard","rows":[{"group":9,"sort_key":"A","time":{"primary":81,"comparison":78},"state":{"j":1,"k":2,"s":0},"group_state":0,"secondary_value":0,"marked":false}]},"memberships":[[1,[9]]]}}' | whatsapp-cli --json status-window-cache
```

**Unknown.** Account-specific property values and live snapshot timing.
The caller supplies resolved chat records, visibility gates and memberships.

### Participant membership lookup

**Confirmed, Android 2.26.43.72.** [HeT.A06](apk/2.26.43.72-status-call-cache/build.txt)
at 0422–045a calls [0j7.A0L](apk/2.26.43.72-status-membership/query.txt)
for each UserJid. [0j7.A0D](apk/2.26.43.72-status-membership/lookup.txt)
first compares the user with the account phone identity, then its LID.
It substitutes [MeJid](apk/2.26.43.72-status-membership/phone.txt)
or [LidMeJid](apk/2.26.43.72-status-membership/lid.txt) before
[0Wv.A07](apk/2.26.43.72-status-membership/row.txt) supplies the lookup row.

A0L selects group_jid_row_id from group_participant_user where
user_jid_row_id equals that lookup row. It deduplicates row IDs at
0052–007e. [0Wv.A0E](apk/2.26.43.72-status-membership/resolve.txt)
resolves cached and stored IDs. A0L at 0090–00c4 discards nulls and
collects a second set, so aliases for the same group count once.

**Local implementation.** In common_groups.memberships, users pairs
each requested local key with its ordinary user row. Optional self_phone
and self_lid each pair a local key with the substitute row. Participants
pair user rows with group rows. Groups pair group rows with resolved
local group keys or null. Later mappings replace earlier ones. Users
sharing a lookup row reuse the same computed features. A listed user
without any resolved group receives total zero. Unlisted keys make no
group contribution. Existing arrays of resolved memberships still work.

```sh
echo '{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1,2,3],"signals":[],"rows":[]},"common_groups":{"frequent":[7],"recent":[],"memberships":{"users":[[1,11],[2,12]],"groups":[[71,7],[72,7]],"participants":[[11,71],[11,72]]}}}' | whatsapp-cli --json status-window-cache
```

**Unknown.** The caller supplies the account identity mapping and resolved
JID rows. The preview does not allocate rows or inspect a handset database.

## Reading cached engagement

**Confirmed, Android 2.26.43.72.** [Hfj.A0A](apk/2.26.43.72-status-cache-read/read.txt)
at 0094–00bc checks the signal, non-null blob and timestamp at or after
local midnight. At 00bc–0210 absent daily messages use defaults.
[Hfj.A05](apk/2.26.43.72-status-cache-read/daily.txt) copies nine counters
per window. The group and call submessages are optional. Group counters
retain their individual presence bits. Absent call scalars within a present
call record become zero.

A parse failure at 0216–022a leaves the key out of the hit map.
At 0238–02f2 Android selects missing keys, calls HeT.A06 and combines
the result with the hits. This differs from the timestamp-only
[background refresh](#status-signal-refresh). The ranking reader can
rebuild a current record whose blob is missing or malformed.

[GPR.A0P](apk/2.26.43.72-status-cache-read/today.txt) selects only rows
equal to today's local midnight. Hfj.A0A at 0334–0362 puts each
[HMX](apk/2.26.43.72-status-cache-read/record.txt) into a map, so the
last row wins for repeated keys. At 03b0–03f0
[Hfj.A06](apk/2.26.43.72-status-cache-read/merge.txt) adds today's nine
counters once to each historical window. Either input may be absent.
Signed integer addition wraps.

**Local implementation.** Pass the status-window-cache input as source
and numeric key and protobuf hex pairs as blobs. Repeated blob keys use
the last pair. Invalid hex fails input validation. Well-formed hex with
undecodable bytes triggers a miss. Output follows requested positions
and omits identifiers. The calls field is historical. No cache writes occur.

```sh
echo '{"source":{"input":{"today":100,"day":90,"week":30,"thirty_days":1,"users":[1],"signals":[[1,{"cached_engagement_timestamp":100}]],"rows":[{"user":1,"date_time":90,"counts":{"views":2}},{"user":1,"date_time":100,"counts":{"views":1}}]}},"blobs":[[1,"0a02ff"]]}' | whatsapp-cli --json status-cache-read
```

**Inferred.** Lookup labels describe local branches. The preview assumes
the same supplied midnight across both clock reads. Empty bytes parse as
an all-default protobuf. **Unknown.** Device parser behavior for unusual
wire encodings, midnight rollover during a read and final ranking scores.

## Stored group participants

**Confirmed, Android 2.26.43.72.** [Hfj.A0A](apk/2.26.43.72-status-cache-read/read.txt)
0418–04d6 collects keys without a group object after historical selection.
A present HX0 supplies all five boxed fields, even when individual values
are null. If any keys remain, 04f2–0552 loads frequent and recent group
participants through [HeT.A02](apk/2.26.43.72-status-inputs/participants.txt).
Its output is an ordered list of sets after [resolution](apk/2.26.43.72-status-inputs/resolve.txt).

For user keys at 058a–060e, [Hfj.A0E](apk/2.26.43.72-status-inputs/match.txt)
counts sets containing the user and keeps the first zero-based position.
No match leaves both values null. Hfj.A0A 05c0–05e8 adds the two counts
with null contributing zero. A group in both lists contributes twice.

**Local implementation.** Supply optional `stored_participants` alongside
`source` and `blobs` to `status-cache-read`. The two arrays contain resolved
numeric user keys grouped in preference order. For example,
`{"frequent":[[],[1,1],[1]],"recent":[[1]]}` gives user 1 two frequent
matches starting at position 1 and one recent match at position 0.
Supplying two empty arrays produces a zero total. Omitting the object
preserves unknown group data. This preview accepts only resolved users.

**Unknown.** Device preference decoding and final ranking equivalence
have not been checked against a running Android client.

## Call rows in status cache requests

**Confirmed, Android 2.26.43.72.** [HeT.A06](apk/2.26.43.72-status-call-cache/build.txt)
04de–05f0 builds a historical call record even for users without calls.
[Hfj.A0A](apk/2.26.43.72-status-cache-read/read.txt) 06fc–0702 passes
the selected historical records to [Hfj.A01](apk/2.26.43.72-status-call-ranking/cache.txt).
Its [current counts](#call-counts-for-status-ranking) include today's calls.
A cache hit without a call record uses the full window for that user.

**Local implementation.** Supply optional `call_log` in `status-window-cache`
or under `source` in `status-cache-read`. Use the numeric rows described
for `status-call-counts` and omit precomputed `calls`. An empty array
means a known empty log. Omission leaves the previous behavior unchanged.
The writer uses the supplied thirty-day cutoff through yesterday.
The reader leaves `calls` historical and emits `ranked_calls` with current
counts and one shared total. A missing sparse pair displays as zero.
Unrequested users can contribute to account totals.

**Inferred.** Requested order stands in for Android map iteration when
selecting the first historical total. **Unknown.** If historical totals
disagree, device order may select a different total. Final ranking scores
remain unverified.

## Signal counters for ranking

**Confirmed, Android 2.26.43.72.** [Hfj.A0A](apk/2.26.43.72-status-cache-read/read.txt)
0624–06f2 iterates signal records independently of blob validity. It copies
[H6W](apk/2.26.43.72-status-signals/record.txt) fields A06, A03, A04, A05,
A00, A01 and A02 into [H5c](apk/2.26.43.72-status-inputs/counts.txt) in
constructor order. See [signal columns](#status-signal-refresh).
The reader exposes these seven signed values in `signal_counts` for
present rows, including stale rows. Missing rows omit the object.
The last supplied signal wins per key. No timestamps enter this object.
**Unknown.** The contribution of each counter to final ordering.

## Chat times and business contacts

**Confirmed, Android 2.26.43.72.** [Hfj.A0A](apk/2.26.43.72-status-cache-read/read.txt)
074c and 094e request two maps. [Hfj.A0B](apk/2.26.43.72-status-chat-inputs/times.txt)
looks up every requested chat. [0Fy.A0D](apk/2.26.43.72-status-chat-inputs/clock.txt)
returns zero for a missing chat. A nonzero primary time is compared with
the comparison time and the larger value applies. When primary
is zero, property 0x27bc selects between the comparison alone and its maximum
with the fallback time (zero if absent).

[Hfj.A0C](apk/2.26.43.72-status-chat-inputs/contacts.txt) requests a set of
contacts and iterates only the returned entries. [0wj.A0T](apk/2.26.43.72-status-chat-inputs/business.txt)
uses [0wj.A04](apk/2.26.43.72-status-chat-inputs/wrapper.txt) to access
[11m.A00](apk/2.26.43.72-status-chat-inputs/predicate.txt). The predicate
requires a non-null 11T.A0n and a signed 11T.A0E other than zero or −1.
The string contents are unnecessary.

**Local implementation.** Add the following optional object under
`chat_context` in a `status-cache-read` request. Keys refer to resolved
users. The last supplied record wins per key.

```json
{"use_fallback":true,"chats":[[1,{"primary":0,"comparison":5,"fallback":8}]],"contacts":[[1,{"has_a0n":true,"a0e":1}]]}
```

User 1 receives `chat_timestamp` 8 and `is_business` true. A missing
contact omits the flag. Omitting the entire snapshot omits both outputs.
**Unknown.** The caller supplies the property setting and resolved contact
rows. Device equivalence and the final score remain unverified.

## Account post totals

**Confirmed, Android 2.26.43.72.** [Hfj.A0A](apk/2.26.43.72-status-cache-read/read.txt)
0972–09be calls [7PA.A0O](apk/2.26.43.72-status-post-counts/posts.txt) for
offsets 1, 7 and 30. [GPR.A0O](apk/2.26.43.72-status-post-counts/start.txt)
subtracts calendar days from local midnight. At 0022–004c each cached
[7yr](apk/2.26.43.72-status-post-counts/entry.txt) is reused only when
its start matches. The SQL at 006a sums my_posts_count_per_day from
status_ranking_global where date_time is at least the start and below
Long.MAX_VALUE. This includes today and even future rows within the bound.
The [cursor helper](apk/2.26.43.72-status-post-counts/cursor.txt)
returns a signed long with zero as the fallback.

**Local implementation.** In `status-cache-read`, supply `post_history`
with a `rows` array of date_time and my_posts_count_per_day values.
An optional `cache` object accepts day, week and thirty_days entries
with start and count fields. Each result includes the same account-wide
`my_posts` object. Without the input the field is omitted. Use a separate
PostCache per account. Integer overflow fails the preview.

**Unknown.** The preview assumes one stable calendar snapshot. Cache
invalidation by other writers and the contribution to the final score
remain unverified.

## Engagement rate preview

**Confirmed, Android 2.26.43.72.** [Hdu.A05](apk/2.26.43.72-status-rates/assemble.txt)
05ea–08ee calls HfB for three windows. [Ggz](apk/2.26.43.72-status-rates/keys.txt)
supplies the numeric feature names. [GoI.A00](apk/2.26.43.72-status-rates/ratio.txt)
converts both operands to single precision and returns zero for a nonfinite
or negative quotient. Values above one survive. The disassembly prints
unknown mnemonics for opcodes c9 and c6. The [Android instruction table](https://source.android.com/docs/core/runtime/dalvik-bytecode)
identifies these as float division and addition in two-address form.

[Clicks](apk/2.26.43.72-status-rates/click.txt),
[views](apk/2.26.43.72-status-rates/view.txt),
[likes](apk/2.26.43.72-status-rates/like.txt),
[text replies](apk/2.26.43.72-status-rates/text.txt),
[quick replies](apk/2.26.43.72-status-rates/quick.txt) and
[reshares](apk/2.26.43.72-status-rates/reshare.txt) divide by impressions.
[Average dwell](apk/2.26.43.72-status-rates/dwell.txt) divides milliseconds
by views, then divides by 1000 before widening to double.
[Reverse views](apk/2.26.43.72-status-rates/reverse.txt) divide incoming
views by account posts. [Reciprocal score](apk/2.26.43.72-status-rates/reciprocal.txt)
uses twice the view rate times the reverse rate divided by their sum.

**Local implementation.** Set `include_rates` to true on `status-cache-read`
to add the 27 values under `rates` after merging today's activity.
Without post history the null denominator yields zero for reverse and
reciprocal rates. The preview reports the values before
[Hdu.A00](apk/2.26.43.72-status-rates/insert.txt) checks the feature mask
and personalization setting. **Unknown.** Device feature selection,
model weights and final ordering.

## Numeric feature selection

**Confirmed, Android 2.26.43.72.** [Ggz class initialization](apk/2.26.43.72-status-rates/keys.txt)
constructs 92 entries. Its [constructor](apk/2.26.43.72-status-features/feature.txt)
uses arguments one, three and five for the nullable property ID, key and
personalization bit. [Hdu initialization](apk/2.26.43.72-status-features/enable.txt)
002a–007e enables keys with no property or a true property value.
[Hdu.A00](apk/2.26.43.72-status-rates/insert.txt) skips missing numbers,
disabled keys and personalized keys when A0S is set. The
[float](apk/2.26.43.72-status-features/float.txt) and
[boolean](apk/2.26.43.72-status-features/boolean.txt) helpers delegate to it.
[HYZ.A01](apk/2.26.43.72-status-features/flag.txt) maps true and false to
one and zero while preserving null.

[Hdu.A05](apk/2.26.43.72-status-rates/assemble.txt) 001c–01fa supplies
the platform, mentions, close sharing and business indicators. At
04fe–057c [group inputs](apk/2.26.43.72-status-features/group.txt) retain
zero positions but only positive totals. At 05ea–09c0 the method adds
engagement rates, impressions, post totals and call data. A missing audio
or video pair at 090c or 0956 branches to 0b46 or 0b3a. Those paths
supply a null numerator and resume at 0918 or 0962, yielding zero via
[GoI.A00](apk/2.26.43.72-status-rates/ratio.txt). An absent H1H instead
branches from 08f8 or 0942 to 0b4c or 0b40 and omits the rate.

**Local implementation.** Add `"feature_selection":{"omit_personalised":false,"enabled_properties":[28045]}`
to a status-cache-read request for the supported `numeric_features`.
Property 28045 enables the three dwell averages when personalization
is allowed. The selection also applies to the optional [categorical
features](#categorical-status-inputs). Diagnostic inputs and the separately
requested rates remain unfiltered. Omit the selection to skip both maps. The library also checks individual names with `allows`.

**Unknown.** The caller supplies the device settings. Full per-story inputs and device
weights remain open. [Per-tree scoring](#per-tree-status-scores) accepts a supplied model.

## Status activity inputs

**Confirmed, Android 2.26.43.72.** [IDr.invoke](apk/2.26.43.72-status-activity/bind.txt)
02e6–031a calls [FavoriteManager.A0I](apk/2.26.43.72-status-activity/favorite.txt).
The result requires a ready manager and collection membership.
A present subscription set uses [Fwu.A0w](apk/2.26.43.72-status-activity/contains.txt).
The [preference reader](apk/2.26.43.72-status-activity/subscriptions.txt)
uses [CLk.A00](apk/2.26.43.72-status-activity/parse.txt) to obtain the set.

At 034e–0360 the same binder passes false to
[Hfj.A08](apk/2.26.43.72-status-activity/elapsed.txt). This selects
[wall time](apk/2.26.43.72-status-activity/clock.txt) in milliseconds.
[16V.A01](apk/2.26.43.72-status-activity/mode.txt) determines whether
nonpositive timestamps yield zero or null, and whether to clamp negative
differences to zero. Conversion to seconds truncates toward zero.
[Hdu.A05](apk/2.26.43.72-status-rates/assemble.txt) 018e–01e4 inserts
the three values subject to personalization.

**Local implementation.** Supply `activity` alongside `feature_selection`
in status-cache-read, for example
`{"now_ms":5000,"clamp_elapsed":true,"favorites_ready":true,"favorites":[1],"subscriptions":[2]}`.
The arrays contain resolved numeric keys. A missing subscription set
omits the notification flag. An empty one supplies zero. Chat age requires
`chat_context`. No identifiers enter the output.

**Unknown.** The preview assumes a stable clock and supplied mode across
all requested positions. Preference parsing and final ranking remain open.

## Story summary inputs

**Confirmed, Android 2.26.43.72.** [Hfj.A09](apk/2.26.43.72-status-stories/join.txt)
00c8–00fc reads the [latest time](apk/2.26.43.72-status-stories/latest.txt),
[post count](apk/2.26.43.72-status-stories/posts.txt) and
[total](apk/2.26.43.72-status-stories/total.txt) into
[HWg](apk/2.26.43.72-status-stories/summary.txt).
[IDr.invoke](apk/2.26.43.72-status-activity/bind.txt) 017e–018a,
0226–0252, 02a2–02de and 039e–03f6 bind the
[group result](apk/2.26.43.72-status-stories/group.txt), first timestamp,
expiry comparison and story fields. Type codes 0 through 2 survive and
the default becomes 3. A positive resolved expiry enables a new-poster
test. The signed first timestamp minus expiry must be
[strictly greater](apk/2.26.43.72-status-stories/positive.txt) than
2,592,000,000 milliseconds. Missing expiry uses the account minimum
as in [signal refresh](#status-signal-refresh).

[Hfj.A08](apk/2.26.43.72-status-activity/elapsed.txt) receives true for
both story timestamps. In clamped mode [2LE.A02](apk/2.26.43.72-status-stories/clock.txt)
uses [08q.A00](apk/2.26.43.72-status-stories/adjusted.txt), which adds
the first nonzero offset (A03 then A04) to elapsed realtime, falling back
to wall time minus A02. Unclamped mode uses wall time. Chat age uses wall
time in both modes.

[Hdu.A05](apk/2.26.43.72-status-rates/assemble.txt) 0054–00da computes
the viewed fraction from total minus posts, divided by total. At
01fa–0276 a [one](apk/2.26.43.72-status-stories/one.txt) is eligible
for each cross-post source whose count equals the positive total.
At 09c0–0a1c [music share](apk/2.26.43.72-status-stories/music.txt)
selects the first [threshold](apk/2.26.43.72-status-stories/thresholds.txt)
strictly above the share. [HYZ.A00](apk/2.26.43.72-status-stories/bucket.txt)
uses the [index](apk/2.26.43.72-status-stories/index.txt) or 9 when none
is greater.

**Local implementation.** Supply optional `activity.stories` with the four
clock values and `rows` of numeric user and summary pairs. Later pairs
replace earlier ones. A matching summary adds eligible numeric inputs and
one `music_presence_bucket_0` through `music_presence_bucket_9` key.
The raw group decision and HWg type are supplied. **Unknown.** No device
comparison or final ordering has been established.

## Categorical status inputs

**Confirmed in Android 2.26.43.72.** [Hfj.A09](apk/2.26.43.72-status-stories/join.txt)
passes true at 013e for the flag stored in Hdu.A0Q. [Hdu.A05](apk/2.26.43.72-status-rates/assemble.txt)
0020 and 0a1c–0aa2 build a second map for Hex. Android stringifies
platform 2, the [integer status type](apk/2.26.43.72-status-categories/number.txt)
and the index from the same music thresholds as the numeric indicators.
[Hdu.A01](apk/2.26.43.72-status-features/string.txt) drops null and disabled
values and checks personalization. The [Ggz entries](apk/2.26.43.72-status-rates/keys.txt)
at 0b7e–0c20 are all nonpersonalized. Only locale requires property 39845.

[IDr.invoke](apk/2.26.43.72-status-activity/bind.txt) 032e–034e binds Hfj.A0V
and A0W to Hdu.A0O and A0P. [Hfj construction](apk/2.26.43.72-status-categories/viewer.txt)
selects [IDJ.invoke](apk/2.26.43.72-status-categories/resolve.txt) cases 18
and 19. The first uppercases a non-null country using the root locale.
The second takes the [prefix before a hyphen](apk/2.26.43.72-status-categories/prefix.txt),
lowercases it and applies [Hfj's aliases](apk/2.26.43.72-status-categories/aliases.txt).
These map iw to he, in to id, ji to yi, tl to fil and no to nb. The result
must [fully match](apk/2.26.43.72-status-categories/matches.txt) two or
three lowercase ASCII letters. The value und is discarded.

**Local implementation.** Add `"viewer":{"country_code":"ca","language_tag":"JI-CA"}`
alongside `feature_selection` in a `status-cache-read` request. With 39845
enabled the viewer contributes `"country_code_v2":"CA"` and `"locale":"yi"`
to each position's `categorical_features`. An empty viewer requests platform
and available story categories. The CLI limits countries to two ASCII letters
and omits both story keys when a summary is unavailable. These are local
input boundaries. Omitting viewer preserves the previous response.

**Unknown.** The preview does not obtain account settings or device
model weights. Device results for incomplete summaries remain unverified.

## Contact rank inputs

**Confirmed in Android 2.26.43.72.** [IDr.invoke](apk/2.26.43.72-status-activity/bind.txt)
0390–039a hands HMo.A0A to [Hfj.A0F](apk/2.26.43.72-status-contact-ranks/project.txt).
It [looks up the current contact](apk/2.26.43.72-status-contact-ranks/lookup.txt)
and iterates the ordered list. Each [HGY record](apk/2.26.43.72-status-contact-ranks/entry.txt)
holds a [Gfk enum](apk/2.26.43.72-status-contact-ranks/kind.txt) and a float.
Ordinal zero writes mutual contact rank to Hdu.A0D. Ordinal one writes
profile picture rank to A0E. Later entries replace earlier values of the
same kind. [Hdu.A05](apk/2.26.43.72-status-rates/assemble.txt) 019c–01b8
passes those slots to A00 separately. The [Ggz constructor arguments](apk/2.26.43.72-status-rates/keys.txt)
at 086c and 089a select properties 27345 and 27346 respectively. Only
the mutual contact value carries the personalized flag.

**Local implementation.** In `activity`, supply
`"contact_ranks":[[1,[["mutual_contact",0.25],["profile_picture",0.5]]]]`.
Each user key selects its last list. Values must fit a finite single-precision
float. A missing value contributes no key, while zero is retained.

**Unknown.** Rank production, the device's enabled properties and the effect
on final ordering have not been verified.

## Chat list positions

**Confirmed in Android 2.26.43.72.** [Hfj.A0G](apk/2.26.43.72-status-chat-lists/collect.txt)
01b2–0222 calls [Hfj.A03](apk/2.26.43.72-status-chat-lists/split.txt)
with the allow list, frequent chats, recent chats, second frequent list and
pinned set. The second call replaces the allow list with an empty collection.
[IDW.invoke](apk/2.26.43.72-status-chat-lists/filter.txt) cases 29 and 28
select direct and group entries. [Gq3.A00](apk/2.26.43.72-status-chat-lists/direct.txt)
starts with [0Dn.A0k](apk/2.26.43.72-status-chat-lists/eligible.txt),
excludes types 7 and 11 and applies [0x9.A03](apk/2.26.43.72-status-chat-lists/special.txt).
The remaining direct types are 0, 18, 22 and 26.
[0Dn.A0l](apk/2.26.43.72-status-chat-lists/ordinary.txt) selects types 1 and 2.

[HRs](apk/2.26.43.72-status-chat-lists/lists.txt) and
[IDJ.invoke](apk/2.26.43.72-status-categories/resolve.txt) cases 21–25
build indexes and membership sets. [Gq5.A00](apk/2.26.43.72-status-chat-lists/index.txt)
stores the zero-based index before advancing the counter. A repeated key
gets the last position. [HYZ.A02](apk/2.26.43.72-status-chat-lists/size.txt)
keeps a positive list size including repeated entries. Pin input is already a set.

[H0H](apk/2.26.43.72-status-chat-lists/pair.txt) stores the direct result in
A01 and group result in A00. [IDr.invoke](apk/2.26.43.72-status-activity/bind.txt)
019c–0226 binds direct lists for HWg types 0 and 3, group lists for type 1
and neither for type 2. [Hdu.A05](apk/2.26.43.72-status-rates/assemble.txt)
0276–04fe skips null positions and totals. The branches at 0ba0, 0bdc and
0be8 supply false for unbound membership tests. All 18 keys are personalized.

**Local implementation.** Supply `activity.stories.chat_lists` with
`identities` tuples of numeric key, Android type and resolved 0x9.A03 boolean.
Supply `frequent`, `frequent_v2`, `recent`, `pinned` and `allow_list` as
arrays of those keys. Duplicate identity declarations and unresolved list
keys are input errors. The projection uses each matching story's raw type.
Omitting the snapshot or the matching story leaves these features absent.

**Unknown.** The reader takes already resolved local collections. It does
not load device contacts or infer identity mappings. The on-device ranking
of a given snapshot remains unverified.

## Channel cache inputs

**Confirmed in Android 2.26.43.72.** [Hfj.A0A](apk/2.26.43.72-status-cache-read/read.txt)
075e–0944 checks property 25155 and the requested 1cO addresses before
reading `newsletter_ranking_features`. Each array item must be an object.
[1cQ.A02](apk/2.26.43.72-status-channel-cache/validate.txt) skips invalid
addresses before reading counts. For a valid channel,
[Hfj.A07](apk/2.26.43.72-status-channel-cache/parse.txt) checks presence
before calling getInt. Each [HKm object](apk/2.26.43.72-status-channel-cache/record.txt)
replaces any earlier entry with that address. The method filters the completed
map for requested keys. The exception handlers at 090a and 0920 substitute
an [empty map](apk/2.26.43.72-status-channel-cache/empty.txt).

[IDr.invoke](apk/2.26.43.72-status-activity/bind.txt) 019c–0218 binds the
record only for HWg type 2. When [09S.A1B](apk/2.26.43.72-status-channel-cache/privacy.txt)
reports an opt-out and property 30057 is enabled, Hdu.A0S suppresses
personalized features. [Hdu.A05](apk/2.26.43.72-status-rates/assemble.txt)
057c–05ea reads HKm fields A02, A00, A04, A03 and A01 in constructor order.

**Local implementation.** Supply `activity.stories.channels` with unique
`keys` pairs such as `[[1,"100@newsletter"]]`, the resolved boolean
`privacy_channels_recommendation_opt_out` and an optional JSON string
`newsletter_ranking_features`. A synthetic decoded array looks like this.

```json
[{"jid":"100@newsletter","channelNumGuestOpens28d":42,"channelNumFollow1d":3,"userFollowNum1d":0,"channelNumGuestOpens7d":1,"channelNumFollowerOpens7d":4}]
```

The reader accepts standard JSON and plain local newsletter addresses.
It follows Android [JSONObject.getInt](https://android.googlesource.com/platform/libcore/+/refs/heads/main/json/src/main/java/org/json/JSONObject.java)
and [JSON.toInteger](https://android.googlesource.com/platform/libcore/+/refs/heads/main/json/src/main/java/org/json/JSON.java)
for ordinary integer, floating-point and decimal-string inputs. A supplied
global personalization exclusion remains effective for every row.
**Unknown.** Android's permissive JSON syntax, unusual numeric literals and
address normalization outside this subset have no equivalence test. No
live channel fetch is performed. Scoring requires a supplied forest.

## Per-tree status scores

**Confirmed in Android 2.26.43.72.** [I4h.AI5](apk/2.26.43.72-status-forest/rank.txt)
0068–007e calls [I4j.AI0](apk/2.26.43.72-status-forest/score.txt) with Hex
and reads the combined double from [I9M](apk/2.26.43.72-status-forest/result.txt).
[HeC.A0C](apk/2.26.43.72-status-forest/model.txt) reads feature names, category
dictionaries and separate categorical flags at 0060–012e. The per-tree
path builds [I0X](apk/2.26.43.72-status-forest/node.txt) records and I0V
at 08cc–090c. [HaK.A01](apk/2.26.43.72-status-forest/inputs.txt) orders
values by feature name. A configured dictionary takes the string value
and looks up its code. An absent label or unknown code leaves that input
missing. Without a dictionary it looks up the numeric value.

[I0X.A00](apk/2.26.43.72-status-forest/walk.txt) starts at node zero.
A negative left child or missing feature or left slot makes the current
node terminal. An [out-of-range feature](apk/2.26.43.72-status-forest/safe_index.txt)
takes the missing branch. Numeric values below the split go left, with
equality going right. The categorical branch uses the split as an integer
index into adjacent offsets. Category membership goes right at 00c2.
A nonmember goes left at 00ba. Missing values go left only when the
node's default flag is true.

[I0V.AI3](apk/2.26.43.72-status-forest/forest.txt) adds single-precision
leaves to double accumulators in tree order. Scalar leaves update output
zero. Vector leaves index a flat float array and contribute zero outside
its bounds. [HaK.A00](apk/2.26.43.72-status-forest/transform.txt)
adds the base score for objective 1. Other objectives apply the sigmoid
to the raw sum plus the log odds of the base, substituting 0.5 for bases
outside the open interval (0,1). [HaK construction](apk/2.26.43.72-status-forest/schema.txt)
allocates at least one output. I4j.AI0 uses the name `score` for an empty
output list. Without weights it [sums](apk/2.26.43.72-status-forest/sum.txt)
the outputs. With weights it uses zero for missing entries.

**Local implementation.** Add the following fields to a `status-cache-read`
request with a valid source and blobs. This synthetic model splits on
Android platform 2. Equality selects the right leaf, giving 2 + 0.25.

```json
{
  "feature_selection": {"omit_personalised": false, "enabled_properties": []},
  "viewer": {},
  "forest": {
    "features": ["platform"],
    "feature_is_categorical": [false],
    "outputs": [],
    "base_scores": [0.25],
    "objective": 1,
    "trees": [
      {"values": [2, 1, 2], "features": [0], "left": [1], "right": [2], "default_left": [true]}
    ]
  }
}
```

Each result includes `prediction.outputs` in model order and a combined
`prediction.score`. Input validation rejects reachable cycles, duplicate
output names and nonfinite model values. The local format accepts resolved
arrays, signed short indexes, integer category codes and double weights.
**Unknown.** The reader supports [model protobuf input](#android-status-model-protobuf).
[Score adjustments](#status-score-adjustments) and [order](#status-presentation-order) use supplied inputs. There is no
claim that the example uses production weights.

## Android status model protobuf

**Confirmed in Android 2.26.43.72.** [HeC.A0C](apk/2.26.43.72-status-forest/model.txt)
0000–0014 parses a [GCl model](apk/2.26.43.72-status-model-proto/model.txt).
The protobuf-lite message descriptors list the field numbers, types and
backing fields. GCl fields 1–8 hold feature names, trees, model type,
scalar base, output names, vector bases, category mappings and categorical
flags. [GCe](apk/2.26.43.72-status-model-proto/mapping.txt) maps a feature
name to [string and unsigned integer pairs](apk/2.26.43.72-status-model-proto/entry.txt).

At 0130–0222 the [zero helper](apk/2.26.43.72-status-model-proto/zero.txt)
and [GiZ](apk/2.26.43.72-status-model-proto/objective.txt) distinguish
classifier 0 from ranker 1. The scalar base defaults to 0.5 for the
classifier and zero for the ranker. Explicit vector entries replace the
corresponding defaults. Missing entries inherit the scalar value.

The per-tree branch at 0650–090c converts [GCm](apk/2.26.43.72-status-model-proto/tree.txt)
fields 1, 3 and 4 to signed shorts for feature and child indexes. Field 5
supplies missing-value decisions. Nonempty field 8 float values take
precedence over field 2 doubles. Field 6 holds [GCf records](apk/2.26.43.72-status-model-proto/split.txt).
This branch flattens their category lists in record order without reading
the node field. [2LD.A1K](apk/2.26.43.72-status-model-proto/multiple.txt)
selects field 7 vector leaves when there is more than one output.

**Local implementation.** Pass the serialized model as `forest.proto_hex`
in place of the resolved arrays. Optional `forest.weights` still combines
the output scores. This fragment uses a synthetic ranker with a legacy
double split at platform 2, left and right leaves 1 and 2, and base 0.25.

```json
{"forest":{"proto_hex":"0a08706c6174666f726d12260a010012180000000000000040000000000000f03f00000000000000401a01012201022a0101180121000000000000d03f"}}
```

The example returns 2.25 with the Android platform input. Tests use
independent protoc fixtures for both node formats, partial base arrays,
category order, missing vectors and short narrowing. Invalid wire data
is an input error.

**Unknown.** Production model selection and device
scores have no live comparison. Model acquisition is outside this reader.

## Compact status forests

**Confirmed in Android 2.26.43.72.** [HeC.A0C](apk/2.26.43.72-status-forest/model.txt)
004a–0056 reads property 33136. At 0222–0314 and 0544–059a it checks
whether the model can use [I0W storage](apk/2.26.43.72-status-compact-forest/storage.txt).
Each tree needs equally many split indexes and left and right children,
no more default directions than split indexes and at most 16,777,216
node values. Split indexes and children must fit signed bytes. A negative
left child requires the same right child. Otherwise the right child must
equal the left plus one. Failure selects per-tree storage for the entire model.

[The walk](apk/2.26.43.72-status-compact-forest/walk.txt) uses separate
tree offsets for split records and node values. Missing inputs read one
bit from the shared default-direction array at 0112–0138. The right branch
advances the signed left child by one at 0142. [I0W.AI3](apk/2.26.43.72-status-compact-forest/score.txt)
bounds vector values to the current tree before adding them to each score.

**Local implementation.** Add `"compact":true` alongside `forest.proto_hex`
to request this representation. Only a compact request adds
`prediction.compact_used` to each result. False reports per-tree fallback.
Tests cover defaults on either side of a 64-bit boundary and a late
incompatible tree. **Unknown.** The caller supplies the property decision.
No live device selection or performance comparison has been established.

## Status score adjustments

**Confirmed, Android 2.26.43.72.** [I4h.CV0](apk/2.26.43.72-status-boost/apply.txt)
01ae–0258 reads the combined model score and the numeric feature map. It
looks up the [GuL.A02 setting](apk/2.26.43.72-status-boost/setting.txt)
(34014) if either cross_post_source or cross_post_source_ig converts to
integer 1, or groups_frequent_pos_v2 is present. Zero is a valid position
for this check. The key mapping follows Ggz static assignments 0b32,
0b5e and 0544 respectively.

**Confirmed.** CV0 02fa–076a iterates JSON keys, caps accepted rules at
32, skips nonfinite boost_value entries and limits each expression to
500 UTF-16 units. The exception handlers return to the next key for
malformed entries. [HQC](apk/2.26.43.72-status-boost/keys.txt) filters
Ggz names by the categorical flag. [HcJ.A01](apk/2.26.43.72-status-boost/parse.txt)
and [A00](apk/2.26.43.72-status-boost/term.txt) limit nesting to 32
including the root. Parentheses group comparisons. Lowercase `not` binds
more tightly than `and`, which binds more tightly than `or`. Operands
are numeric feature names or signed decimals. Comparisons support
`==`, `!=`, `<`, `<=`, `>` and `>=`.
[Gks.A00](apk/2.26.43.72-status-boost/condition.txt) returns false for
a missing operand even with inequality. Negating that result succeeds.
CV0 02a8–02d8 sums matching values in iteration order. At 0770–07b0 it
uses the adjusted score only for a nonzero adjustment and a finite result,
retaining the original named predictions.

**Local.** Both forest formats accept an optional JSON string in
`boost_config`. For example, add this field to the forest object.

```json
{"boost_config":"{\"cross_post_source == 1\":{\"boost_value\":0.25}}"}
```

Rust parses the supplied string once per forest, preserving object order.
Invalid JSON produces no adjustments. The reader uses standard JSON and
decimal values. Android-specific lenient JSON syntax is unverified.
**Unknown.** The production configuration, handset comparisons and
device comparison remain open. See [presentation order](#status-presentation-order).

## Status presentation order

**Confirmed, Android 2.26.43.72.** [I4h.CV0](apk/2.26.43.72-status-boost/apply.txt)
07ce–0844 passes the score map to [ICA.compare](apk/2.26.43.72-status-order/compare.txt).
It checks [type 11](apk/2.26.43.72-status-order/special11.txt) before
[type 7](apk/2.26.43.72-status-order/special7.txt). An ordinary row
with a score compares above one without. [I9M.compareTo](apk/2.26.43.72-status-order/score.txt)
uses Java Double.compare on the adjusted combined value. Equal or absent
scores fall back to the signed [HeD.A08 value](apk/2.26.43.72-status-order/secondary.txt).

[07Z.A1O](apk/2.26.43.72-status-order/sorted.txt) performs a stable
[object array sort](apk/2.26.43.72-status-order/array.txt). The
[returned view](apk/2.26.43.72-status-order/view.txt) reads through
[NBe.get](apk/2.26.43.72-status-order/read.txt), which maps position
i to [size minus one minus i](apk/2.26.43.72-status-order/index.txt).
Consequently type 11 appears first, then 7, then ordinary rows by descending
score and descending secondary value. Exact ties reverse input order.

**Local.** With JSON output, pass one `order_keys` entry per requested
position in `status-cache-read`, including duplicates. For example,
`[{"jid_type":0,"secondary":4},{"jid_type":0,"secondary":4}]` gives
`presentation_position` values 2 and 1 without a model. Output rows
stay in input order. The library returns zero-based indices in display
order. It accepts mixed scored and unscored rows. The CLI can combine [saved predictions](#status-prediction-reuse) with new scores.

**Unknown.** ICA returns positive for either argument order when both
rows have the same special type. Rust treats these as tied to keep a
consistent comparator. Whether those duplicates occur on a handset,
when a live device forces a refresh and device parity remain open.

## Status prediction reuse

**Confirmed, Android 2.26.43.72.** [I4h.CV0](apk/2.26.43.72-status-boost/apply.txt)
001c–0038 starts with a [copy of A07](apk/2.26.43.72-status-score-cache/copy.txt)
when the boolean is false and an empty map when true. It collects
positions whose HeD.A0C keys are absent before scoring starts. At
00b4 it skips calculation entirely for an empty miss list. A missing
Hex feature record at 01aa skips that position. Successful results
replace the value at the corresponding key at 07b4, so the final
successful write wins for repeated misses. The method [publishes a
snapshot](apk/2.26.43.72-status-score-cache/publish.txt) at 07ce–07da.
[I4h.AZn](apk/2.26.43.72-status-score-cache/read.txt) reads the combined
score or returns null. [I4h.CV1](apk/2.26.43.72-status-score-cache/reuse.txt)
sorts against A07 directly, with no model evaluation.

**Local.** The optional JSON input `score_cache` contains `entries`,
a list of local user key and prediction pairs. A prediction uses the same
`outputs` and `score` fields as the reader returns. Last entry wins.
Use `force_refresh: true` to ignore those entries. In ordinary reads a saved
prediction bypasses the supplied model and any adjustments. The CLI still
projects requested feature maps for inspection. Each row reports
`score_source` as `cached`, `computed` or `missing`. With no scoring model, missing
predictions remain absent. This snapshot is independent of daily engagement
cache hits. The library can retain the updated map across refreshes.
The CLI uses one in-memory snapshot per invocation.

**Unknown.** Device refresh triggers, cache lifetime beyond this ranker
instance and production feature availability have not been verified.

## Fallback status scores

**Confirmed, Android 2.26.43.72.** [I4h.CV0](apk/2.26.43.72-status-boost/apply.txt)
010c–015e selects I4i if the tree model loader returns null.
[IDJ.invoke](apk/2.26.43.72-status-categories/resolve.txt) 049c–04e2
passes string property 13646 (0x354e) and the integer in 195.A01.
[195 construction](apk/2.26.43.72-status-logistic-settings/lazy.txt)
assigns that lazy field case 27. [1XC.invoke](apk/2.26.43.72-status-logistic-settings/offset.txt)
case 27 enters 0756 and reads property 11493 (0x2ce5) through the
[integer getter](apk/2.26.43.72-status-logistic-settings/property.txt).
Case 28 belongs to a different field.

The [I4i constructor](apk/2.26.43.72-status-logistic/coefficients.txt)
reads double coefficients from a JSON object. A JSON exception anywhere
in the loop discards the entire map. [I4i.AI0](apk/2.26.43.72-status-logistic/predict.txt)
0014–0096 converts each numeric input to float, widens to double,
multiplies by the corresponding double weight or zero and adds the
intercept last. Missing coefficients therefore yield a prior of 0.5.

[Hex construction](apk/2.26.43.72-status-logistic/resolve.txt) 0012–0048
copies HMX.A00 and A02 from Hdu.A07. [Hdu.A05](apk/2.26.43.72-status-rates/assemble.txt)
0734–0752 pairs A07.A02 with [Ggz.A0S](apk/2.26.43.72-status-rates/keys.txt),
the thirty-day impressions key. The [click ratio](apk/2.26.43.72-status-rates/click.txt)
uses A00 as numerator. AI0 0096–0106 adds thirty-day clicks to the sigmoid
prior, then divides by thirty-day impressions plus the constructor offset.
The denominator uses wrapping Java int addition. A negative or nonfinite
result becomes zero. Named outputs are empty. The same score adjustment
rules run afterward.

**Local.** In JSON for `status-cache-read`, supply `feature_selection` and
`"logistic":{"coefficients":"{}","denominator_offset":5}` to select this
path. With two clicks and five impressions, the score is 0.25. Supplying
both forest and logistic fails validation. Order keys and saved scores
work with either model.

**Unknown.** Live coefficients, the offset and the loader outcome depend
on runtime state. Rust iterates numeric inputs in sorted key order.
Floating-point rounding can differ if Android iterates in another order.

## Model output weights

**Confirmed, Android 2.26.43.72.** [I4h.A00](apk/2.26.43.72-status-output-weights/lookup.txt)
0000–0044 reads HIM.A02 and HIM.A00. [1Xl.A11](apk/2.26.43.72-status-output-weights/key.txt)
appends the underscore separator and signed integer to the model name.
[GuL.A01](apk/2.26.43.72-status-output-weights/setting.txt) supplies
property 37858 (0x93e2). The model key selects an object from this setting.

I4h.A00 006e–00b6 skips NaN values and distinguishes a deliberately empty
object from a failed lookup. [I4j.AI0](apk/2.26.43.72-status-forest/score.txt)
0058–00cc sums all outputs when no weight map is returned. With a map,
it multiplies in double precision and gives missing entries zero weight.
These cases yield different combined scores for the same named outputs.

| Selected entry | Combined score before adjustments |
|---|---|
| Missing, wrong type, or nonempty with no usable entries | Sum of outputs |
| Empty object | Zero |
| Usable entries | Weighted sum, including zero for missing names |

**Local.** Either forest format accepts a direct `weights` object or the
following `weight_config` field. The reader rejects simultaneous use.
It accepts numeric strings in the setting and rejects infinite weights.

```json
{"weight_config":{"model_name":"example","version":2,"settings":{"example_2":{"view":0.7,"like":0.3}}}}
```

**Unknown.** Device model names, versions, settings and nonfinite server
configurations have not been verified.

## Contact rank cache

**Confirmed, Android 2.26.43.72.** [Hfj.A0D](apk/2.26.43.72-status-contact-cache/read.txt)
0010–0030 reads enable flag 27337. Property 27340 at 004a supplies
retention in days. [2L8.A03](apk/2.26.43.72-status-contact-cache/days.txt)
widens the signed day count before multiplying by 86,400,000. Hfj.A0D
011a–0124 subtracts that duration from the adjusted clock. The query at
019a–01aa includes records updated exactly at the cutoff.
[HwZ.onDailyCron](apk/2.26.43.72-status-contact-cache/refresh.txt)
03c8–0418 uses the complementary strict less-than deletion condition.

Hfj.A0D 00d0–00f6 uses the resolved mapping once and falls back to the
original key if it has no mapping. At 020a–0258 it reads the stored float,
skips unresolvable chat keys and looks up each numeric signal code through
[Gfk](apk/2.26.43.72-status-contact-ranks/kind.txt). The stored codes
are 0 for mutual contact and 1 for profile picture. At 0284–02c8 it
projects the resulting lists back onto the original keys. The existing
[contact rank projection](#contact-rank-inputs) keeps the last value of
each kind in cursor order.

**Local.** The reader accepts either resolved lists or a snapshot under
`activity.contact_ranks`. The adjusted clock in the snapshot is independent
of the activity wall clock. Aliases use local integer keys, last pair wins.
For this example user 1 sees a mutual contact rank of 1.5 when the feature
is enabled. The record lies exactly on the inclusive boundary.

```json
{"enabled":true,"now_ms":86400100,"retention_days":1,"aliases":[[1,2]],
 "rows":[{"chat":2,"signal_type":0,"value":1.5,"update_ts":100}]}
```

**Unknown.** Live mappings, property values, refresh timing and device
database order remain unverified. The preview takes supplied data and
performs no database writes.

## Daily contact refresh

**Confirmed, Android 2.26.43.72.** [HwZ.onDailyCron](apk/2.26.43.72-status-contact-cache/refresh.txt)
0014–007e checks property 27337 and elapsed time since
`contact_suggestion_signals_last_fetch_time_ms`. The [preference
reader](apk/2.26.43.72-status-contact-refresh/previous.txt) defaults to zero.
Equality with property 27338 in days passes. An empty batch list at
00c4 exits before cleanup. Ordinals 4 and 8 at 00fc–016e select mutual
contact and profile picture respectively. The routine converts each
integer value to a single-precision float and skips unresolved users.

The [linked map](apk/2.26.43.72-status-contact-refresh/map.txt) preserves
first occurrence. [ICF.A00](apk/2.26.43.72-status-contact-refresh/sort.txt)
sorts with [case 42](apk/2.26.43.72-status-contact-refresh/compare.txt)
at 02be, comparing the second [list size](apk/2.26.43.72-status-contact-refresh/count.txt)
to the first. Repeated entries count separately. At 0184 the method
[takes the first 50](apk/2.26.43.72-status-contact-refresh/take.txt)
before mapping aliases. At 02f4–037a the update key is chat and signal
type. Later values replace earlier ones. At 03c8–0418 stale records are
deleted using the retention property and a new clock reading.

**Local.** Supply `refresh` inside the [contact snapshot](#contact-rank-cache).
The example is due at equality. The second entry for user 7 replaces the
first. Times are milliseconds. The caller provides resolved alias pairs
for the write and read steps using the same snapshot.

```json
{"check_ms":86400000,"interval_days":1,"write_ms":86400001,"cleanup_ms":86400002,
 "batches":[{"ordinal":4,"entries":[[7,12],[7,15]]}]}
```

**Unknown.** Device scheduling, service responses, alias changes during
refresh and persistent transaction outcomes remain unverified. This local
preview consumes supplied rows only and does not update preferences.
