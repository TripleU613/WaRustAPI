# Groups

Evidence from the comparison APK build **2.26.37.71** (`GroupXmppMethods`
`LX/0Xm`, `CreateGroupApiHandler` `LX/AWf.A00`, `LX/9Ms.A0Z`,
`GetGroupInfoProtocolHelper.A00`), gathered 2026-09-20. Claims are
**confirmed** when read from the node builder, **inferred** when they follow
the public protocol and the APK only shows the surrounding vocabulary,
**observed** when seen on the wire live, and **unknown** otherwise. Live
results for group *messages* are recorded in this file (see "Stanza shape" and
"Live record"); the group *management* requests in the table below remain
un-live-verified except where the Live record says otherwise.

All requests are `iq` stanzas with `xmlns="w:g2"` and a fresh `id`. Requests
about an existing group are addressed `to=<group>@g.us`; group creation and
leaving are addressed to the group server (`LX/9Lp.A00`, the `g.us` JID).
Every element and attribute name below is either a dictionary token or a
plain string, so the existing encoder needs no change. Replies are settled by
the durable action queue (`transport/actions.rs`).

| Action | Type | Body | Evidence |
|---|---|---|---|
| Create | set, to `g.us` | `<create subject="…" key="<client id>"><participant jid="…"/>…</create>` | `LX/AWf.A00` 0x053e..0x0602: `key`, `create`, `subject`, participants list (confirmed). Optional children the client adds from settings (`description`, `ephemeral`, `member_add_mode`, `membership_approval_mode`, `announcement`, `locked`) are not sent here. The same method can instead issue the MEX `CreateGroup` query behind a flag; the classic form is used. |
| Info | get, to group | `<query request="interactive"/>` | `GetGroupInfoProtocolHelper.A00` names `interactive` and reads `group_response`; the `query`/`request` element names are tokens (inferred shape). |
| Subject | set, to group | `<subject>text</subject>` | `LX/0Xm.A0E` (confirmed). |
| Description get | get, to group | `<query request="description"/>` | `LX/0Xm.A0G` (confirmed). |
| Description set | set, to group | `<description id="<client id>" [prev="<old id>"]><body>text</body></description>`; delete: `<description delete="true" prev="…"/>` | inferred from the public protocol; the APK's `description`/`body`/`id` vocabulary appears in `LX/AWf.A00` for creation. |
| Add participants | set, to group | `<add><participant jid="…"/>…</add>` | `LX/0Xm.A03` (confirmed; it may wrap participants in `privacy` with `transparency_acknowledged="true"` for LID-addressed contacts, not sent here). |
| Remove participants | set, to group | `<remove><participant jid="…"/>…</remove>` | `remove` is a dictionary token; shape inferred from the public protocol. |
| Promote / demote | set, to group | `<promote><participant jid="…"/></promote>`, `<demote>…</demote>` | `LX/9Ms.A0Z` (confirmed). |
| Leave | set, to `g.us` | `<leave><group id="<group>@g.us"/></leave>` | `LX/0Xm.A0C` (confirmed). |
| Invite link get | get, to group | `<invite/>` | `LX/EnG.A00` queries `invite` among other children (inferred). |
| Invite link revoke | set, to group | `<invite/>` | inferred from the public protocol. |
| Join by code | set, to `g.us` | `<invite code="…" transparency_acknowledged="true"/>` | `LX/0Xm.A00` (confirmed). |

Reply parsing (`group_response`, inferred from the public protocol): a
`group` element with `id`, `subject`, `s_t` (subject time), `s_o` (subject
owner), `creator`, `creation`, and `participant` children carrying `jid` and
an optional `type` of `admin` or `superadmin`; `invite` replies carry `code`.
All of these names are dictionary tokens.

Group messages (`from`=group JID, `participant`=sender device JID) are now
decrypted using the Signal sender-key protocol.

**Stanza shape — now observed live (2026-09-22).** Two real incoming group
stanzas were captured on the lab account:

```
message type=text from=<group>(Group) participant=<sender>(Lid) participant_pn=… addressing_mode=… expiration=… sts offline notify t
  enc v=2 type=msg        <- sender key distribution (first message from that member only)
  reporting
  enc v=2 type=skmsg      <- the group message itself
```

and a later one carrying **only** `enc v=2 type=skmsg`. So a single stanza does
carry both a member's `msg` and its `skmsg` together, which the APK evidence had
only made **inferred**; it is now **observed**. Supporting APK evidence: the node
model permits several `enc` children (`LX/0hs->A0N(name)` returns a List of all
children with that tag, **confirmed**), one `enc` node is one-of
`EncTypeIndividual` (`msg`/`pkmsg`) or `EncTypeSenderKey` (`skmsg`) — never both
(`LX/ADy->A0T` schema union, **confirmed**) — and `LX/ADy->A0O` selects an enc
child by matching type `"skmsg"` rather than assuming a single child
(**confirmed**). The implementation selects each child by type and applies an
SKDM found in the same stanza before decrypting that stanza's `skmsg`.

Requiring exactly one `enc` child, as a first implementation did, drops the
combined stanza permanently: the sender key is never installed, so every later
`skmsg` from that member is undecryptable too.

**SKDM receive** (`senderKeyDistributionMessage` = **field 2**, observed live
2026-09-22: the `msg` child of a real group stanza decrypted to a payload whose
only field number was 2). An earlier implementation used field 18, which is
`liveLocationMessage`; it matched nothing, so the sender key was never installed
and no group message could decrypt. After a `pkmsg`/`msg`
child decrypts, its plaintext is scanned for field 2; if present and its
`groupId` matches the stanza's group, the raw
`axolotlSenderKeyDistributionMessage` bytes go to
`process_sender_key_distribution_message` (wacore-libsignal 0.7.0), storing the
updated `SenderKeyRecord` at `sk:{group_jid}:{sender_non_ad_jid}` in
`Table::SenderKeys`. The SKDM-bearing child advances that member's ordinary
direct Signal session (`comparison-direct:<selected PN or LID>`), so the session, pinned
identity, any consumed one-time prekey and the sender key all commit together.
A direct (non-group) message carrying field 2 is handled the same way.

**Participant identity**: `participant_pn` carries the member's phone JID when
`participant` is a LID (`LX/ADw->A02` reads it as a `UserJid`, **confirmed**;
it is the group analogue of `sender_pn`). `participant_lid`, `sender_lid` and
`peer_recipient_pn` also exist in this build. When the attribute is absent, a
LID participant may use the `authenticated-lid:` checkpoint the direct path
writes. A held LID session takes priority over a PN alias; an unmapped LID can
also use its held LID session. Without either mapping or session, its SKDM child
is skipped and only a previously stored sender key can decrypt the `skmsg`.
See the dated session-selection correction below.

**skmsg receive**: `signal::group::receive_group` calls `group_decrypt` with the
key in effect (the one an SKDM in the same stanza just installed, else the
stored one), then strips the APK's E2E plaintext padding exactly as the direct
path does (1..=16 bytes, each equal to the pad length). Without padding removal
the trailing bytes corrupt the protobuf field scan. If no key is available the
stanza is preserved as Unsupported without acknowledgement. One OCC check
against the pre-decryption value guards the single final sender-key write.

**Delivery receipt.** `received_confirmation` builds
`<receipt to=<group> id=<id> participant=<sender>/>` for a decrypted group
message. Shape from `LX/Cp2->A00` (**confirmed**; the earlier `LX/1q7->A08` lead
was a dead end — that method is `XmppSendMessage/validateStanzaKeyForAckOrReceipt`,
a validator that only logs): `to` and `id` always, `type` omitted for a plain
delivery receipt, `recipient`/`sts` omitted, and `participant` emitted exactly
when it is non-null and differs from `to`. That last rule is why the direct path
never carries the attribute and the group path does.

**Confirmed static / implemented 2026-10-11:** ordinary receipt Cp2.A04,
status receipt A06 and read holder A07 all supply a DeviceJid to Cp2.A00 /
CmC.A06. Existing companions retain their device. A bare PN/LID user reaches
its primary device factory: PN device zero writes JID_PAIR, LID device zero
writes AD because 0e1.getAgent returns one. The prior claim that copying the
incoming attribute always matched native output was incorrect. The shared
confirmation builder now selects these primary forms for direct destination
and group/status participant, without changing user/namespace/device/agent.
[Exact factory, writer closure and durable-read checks](message-primary-device.md).
The previously unexamined Cp2.A04 route is now traced; full native message-class
admission and alternate/broadcast routes remain separate. For sender-key storage,
actual nonzero devices remain preserved, as corrected on 2026-10-07.

The receipt is gated on `Decrypted`/`Duplicate`, so an Unsupported stanza is
never confirmed and the server may redeliver it; the inbox dedupes redeliveries
by `received:<group>:<id>`.

**Event projection**: decrypted group messages project as typed `NewMessage`
events with `ChatId::Group(from)` as the chat and the `participant` JID as the
sender (`inbox_events::chat_and_sender`). The same resolver serves the text,
quoted-reply and reaction paths, so all three work in groups. A stanza with a
group `from` but no `participant`, or a `participant` with a non-group `from`,
stays opaque. A quoted reply is attributed to `contextInfo.participant` — the
quoted message's author, who in a group is often a third member rather than the
replier — falling back to the stanza sender when that field is absent. In a
direct chat the two agree, so this did not change direct behavior.

**Implementation**: `crates/whatsapp-api/src/signal/group.rs` (SKDM parsing,
receive, padding strip, commit helpers); `crates/whatsapp-api/src/transport/inbox.rs`
(`group_sender` routing, `participant_session_jid`, `process_group`, SKDM
extraction in the direct path); `crates/whatsapp-api/src/transport/inbox_events.rs`
(`chat_and_sender`). Tests cover the DB key format, SKDM extraction (field 2
present, absent, empty), the no-sender-key Unsupported path, bad padding, group
text projection, malformed group stanzas, and a full offline SKDM→skmsg round
trip (`create_sender_key_distribution_message` + `group_encrypt` on a synthetic
sender side, through `process_skdm` → `receive_group` → unpad → field scan).

**Live-verified (2026-09-22).** The operator created a group on their handset,
added the lab number and sent to it. Two group stanzas were received and, after
the field-2 correction, both decrypted: the sender key was installed from the
combined stanza's `msg` child and both messages projected as `NewMessage` events
keyed by `ChatId::Group`. Store after: `SenderKeys` 1, `Inbox` 3 -> 5.

The two stanzas were first refused by the then-current code and the server does
not redeliver a queued stanza, so they were recovered offline from their
preserved captures with `lab-inbox --replay-captures`, which re-runs preserved
message captures through the normal `inbox::process` path (dedupe, atomic
commit, no network, no receipts). Sending a group message is still not
implemented.
Storage note: sender keys use the `sk:{group}:{sender_non_ad}` schema in
`Table::SenderKeys`, keyed by group and member only — a `SenderKeyRecord` holds
multiple chains internally, so the rotation/distribution id is not part of the
key. The unused `RecordKey::SenderKey` variant in `signal/mod.rs` describes a
different (`k:…:{distribution_id}`) layout and is not what this path writes.

## Sending: the crypto half is built and round-trip verified

`signal::group` now has the sender side of the sender-key protocol, which group
sending and every outbound status operation both need:

* **`prepare_own_sender_key(chat, own, previous)`** creates (or advances) this
  device's own sender key for a chat and returns the distribution message to
  encrypt 1:1 to each recipient device. The distribution message is a `Message`
  carrying `senderKeyDistributionMessage` at **field 2** — the number confirmed
  live on the receive side, where an earlier implementation used 18 and matched
  nothing. The chat's raw JID string keys the sender-key name (`LX/Cnr`), so a
  group key and a `status@broadcast` key never collide.
* **`encrypt_group_payload(chat, own, key, plaintext)`** produces the `skmsg`
  ciphertext and the advanced record.
* **`pad(plaintext)`** applies the APK's E2E padding (1..=16 bytes, each equal
  to the pad length) — the exact inverse of the `unpad` the receive path uses.

Both return the updated record separately from the ciphertext, and the doc
comments state the rule the caller must honour: **persist only after the send is
accepted**. A distributed-but-unsent key leaves recipients holding a chain we
never use; a used-but-unpersisted key cannot decrypt our own later messages.

The round-trip test runs our send path into our receive path: mint a key,
publish its distribution message, install it via `process_skdm`, encrypt a
padded payload, then `receive_group` it and assert the plaintext is byte-identical
to the original. Encrypting per-recipient uses the existing
`direct::prepare_payload`, already live-verified for ordinary messages.

## Sending: the stanza structure (traced, built, never sent)

`transport::groups::sender_key_stanza` assembles:

```
<message to=<chat> id=<id> type=<type>>
  <participants>
    <to jid=<device>><enc v="2" type="pkmsg"|"msg">…</enc></to>   x N
  </participants>
  <enc v="2" type="skmsg">…</enc>
</message>
```

**Confirmed** (2.26.37.71):

* `<participants>` wraps an already-built child list (`LX/BpZ.<init>(VL)`,
  bounded to [1, 0x987356]).
* Each child is **`<to>`** carrying a **`jid`** attribute: `LX/Cp3->A08` builds
  and returns that list with element name `"to"` at all three of its
  construction sites, and `LX/Cp3->A0A(jid, encList)` sets `jid` then appends
  each enc as a child.
* Enc type strings come from `LX/Cp3->A06`, the outgoing mapper:
  `0=msg, 1=pkmsg, 2=skmsg, 3=frskmsg, 4=msmsg` — the exact inverse of the
  `LX/C9c->A00` reader the receive path already matches.

**Inferred:** that the top-level `skmsg` is a *sibling* of `<participants>`
rather than nested within it. `LX/Cp3->A08` returns only the `<to>` list and its
caller places the other enc; `LX/Cp3->A02` — invoked with an *empty* recipient
list, consistent with a non-per-recipient enc — is the candidate but was not
read.

**Deliberately not emitted**, because their conditions were not established:
`phash`, `addressing_mode`, `device_fanout`, `category`, `t`, `expiration`,
`recipient`/`recipient_pn`, and the per-`<to>` `peer_recipient_lid` and
`eph_setting` (`LX/Cp3->A07` gates the former on `DeviceJid.isPrimary()` plus an
`LX/0DO` device resolved through an inverse LID map). Those strings all appear
in `SendE2EMessageJob->A06`, but which apply to a plain group or status send is
unknown, and a test asserts none of them is emitted so a later guess cannot slip
in silently.

The builder is covered by a structural test and a wire-codec round trip.
**It has never been transmitted.**

## Sending: what still blocks an actual send

The crypto is done; the **envelope** is not. Still **unknown**:

1. the per-recipient child element inside `<participants>` — `LX/BpZ.<init>(VL)`
   appends an already-built list, so the element name comes from whoever builds
   that list, which was not located;
2. where the top-level `<enc type="skmsg">` sits relative to `<participants>`;
3. the `message` node's own attribute set for a group or status send;
4. how the recipient set becomes a device-level list, and whether our own other
   devices are included;
5. what sets `includeSenderKeysInMessage` — every send, or only on rotation;
6. whether `phash` is required for a status (a JID-type-5 exemption exists; see
   `status.md`).

`participant_hash` is implemented and independently vectored, so (6) is a
routing question rather than a cryptographic one.

## Sending a group message — the earlier envelope trace

### Earlier envelope findings

Researched 2026-09-22 against 2.26.37.71. Recorded here so the dead ends are
not re-walked; **nothing below is implemented** and one required input has no
known algorithm.

**`<participants>` wrapper — confirmed.** `LX/BpZ;-><init>(VL)`:
`A0m("participants")` builds the child, `LX/0hp->A07` bounds the list to
[1, 0x987356], the list is iterated and each element appended verbatim via
`LX/8kZ->A1A`, then merged as a `smax:any` fragment by `LX/8kY->A0Z`. Because it
appends an already-built `List` of nodes, **the per-recipient child element name
is not in this class and is unknown** — the caller supplies it, and the caller
was not located.

**`enc` builders — confirmed but separate.** `LX/BpT;-><init>(VI)` builds
`<enc v="2">`; `LX/BpZ;-><init>(VLLLL)` builds a second `enc` whose three
attributes are set inside `LX/9QF->A00`, `LX/Ayo->A1B` and `LX/Ayo->A1C`, none
of which were read. Each `Bp*` class emits an isolated `smax:any` fragment
(root `LX/Bph->A01()`) that something else merges, and **the assembler that
places the per-recipient children and the top-level `skmsg` together was not
found**. The obvious shape — one top-level `skmsg` beside a `<participants>`
wrapper of per-device `pkmsg`/`msg` — is therefore **inferred**, not confirmed.

**Participant hash is required — confirmed.** `SendE2EMessageJob` validation
strings: `"cannot send e2e message to a group without a participant hash"`,
`"groupParticipantHash cannot be set to an empty string"`,
`"groupParticipantHash cannot be set if participant is set"` (so `phash` and a
targeted single-`participant` send are mutually exclusive), and
`"groupParticipantHash cannot be set if the primary jid is not a group or
broadcast list"`. Emission is `LX/BpS;-><init>(VLI)`:
`A1Q(frag, "phash", value)` gated on `LX/0hp->A06(value, 0, 10, …)`, a bounds
check capping it at **10 characters** (confirmed).

**The `phash` algorithm is confirmed** (`LX/1jL->A02(Collection<Jid>)`, traced
2026-09-22) and implemented as `transport::groups::participant_hash`:

```
sorted   = sort([jid.getRawString() for jid in collection])   // natural String order
digest   = SHA1(concat(sorted))                               // no separator between entries
phash    = "1:" + Base64(digest[0..6], NO_WRAP)               // standard alphabet
```

SHA-1, not SHA-256. The six-byte truncation encodes to exactly eight Base64
characters with no padding, which with the two-character `"1:"` prefix is
exactly the ten characters `LX/0hp->A06(value, 0, 10, …)` bounds `phash` to in
the emitter — the width matching the emitter's own bound is independent
corroboration of the derivation. The implementation is tested against vectors
computed separately with Python's `hashlib`/`base64`, not by running the
implementation.

The hash is lazily cached per participant set in the APK (`A0J` caching field
`A01`, `A0L` caching `A02`), recomputed only when cleared — so it is per
member-list, not per send.

**What still blocks a group send: the membership set.** `A02` does not
normalize; it hashes whatever `getRawString()` yields, so the caller chooses the
JID form. The APK keeps two hashes over two different maps (`A0A.keySet()` and
`A0B.keySet()`), matching `SendE2EMessageJob`'s `groupParticipantHash` /
`groupParticipantUserHash` pair and its `useParticipantUserHash` flag — but
**which map is device-keyed versus user-keyed, and whether the sender itself is
included, are unknown**. A wrong membership set yields a wrong six-byte prefix
and a refused send, so `participant_hash` takes the set from its caller and
nothing here picks one.

**Sender-key re-send policy — flags confirmed, trigger unknown.**
`SendE2EMessageJob` strings: `"cannot use group encryption without including
sender key in message"` (an `skmsg` send requires sender keys in that same
send), `"includeSenderKeysInMessage cannot be set if the primary jid is not a
group or broadcast list"` (an explicit per-send flag), `"forced sender key
distribution can only be used with target devices "`, and `"missing sender key
distribution message "`. **What triggers a rotation, and whether the SKDM goes
to every device on every send or only on change, is unknown.**

**Node attributes — names confirmed, mapping inferred.** `LX/1Dz->A0H` lists,
in order: `lid`, `msgid`, `remote_chat_jid`, `participant`, `remoteJid`,
`phash`, `count`, `timestamp`, `smid`, `edit`, `counter_abuse_token`,
`addressing_mode`, `refresh_lid`. That method looks like a key/value record
rather than the XMPP node builder, so treating these as node attribute names is
**inferred**. `addressing_mode` is confirmed present in `SendE2EMessageJob->A06`
adjacent to `phash`; a `device_fanout="false"` fragment (`LX/BpS`) and a
`multicast` fragment (`LX/BpT`) also exist.

Sending would additionally need per-device fan-out, which is the open piece of
checklist item 8 — contact device lists are already fetched and verified
(`transport/devices.rs`) but are not yet used to address a send.

## Live record

2026-09-20 ~02:19 EDT: the first `create` (subject and one participant, as in
the table) was written after activation; the server answered
`stream:error code=503` and closed the stream, so the action stays `sent`
with no reply. Nothing else in the management table above is live-verified;
group *message* receive since has been — see the 2026-09-22 entry below.

## Outbound fan-out — where the recipient set comes from (2026-09-22, 2.26.37.71)

`SendE2EMessageJob` **does not compute the recipient set**. Its constructor
signature `(VLLLLLLLLLLLLLLLLLLIIIJJJJJZZZZZZZZZZ)` takes it, along with every
policy flag, as a parameter: reading the constructor's `iput` sequence gives the
field for each argument, and the caller `LX/DNu->run` supplies them all. The
useful names survived obfuscation:

| Field | Source at the `LX/DNu` call site |
| --- | --- |
| `targetDeviceRawJids: HashSet` | caller-supplied device set (empty on a normal first send) |
| `groupParticipantHash` / `groupParticipantUserHash` | caller-computed, both passed |
| `useParticipantUserHash` | `(chat instanceof LX/0c3) && targetDeviceRawJids.isEmpty()` — true for a normal group send |
| `includeSenderKeysInMessage` | `Ceo.A0d \|\| <caller boolean>`; **not** computed in the job |
| `useLidForEncryption` | `Ceo.A0h` |
| `useOneOneEncryptionOnPHashMismatch` | `LX/0DE->A0m(chat) \|\| LX/0DE->A0Q(chat)` |
| `forceSenderKeyDistribution` | caller boolean |
| `multiDeviceFanOut` | caller boolean |

Mapping method: the invoke passes `{v23..v64}`, so call-site `v55..v64` are the
ten booleans and ctor `v61..v70` receive them in the same order; the ctor
prologue moves `v63→v9`, `v65→v10`, `v66→v24`, `v68→v8`, `v69→v1` before the
`iput`s that name the fields. **Confirmed** by reading both methods.

Inside `A06` the flags are used as
`A01 = includeSenderKeysInMessage ? (v17 ? 1 : v16 ? 2 : 0) : 0` (`0b70..0b88`),
a three-way sender-key mode whose two upper inputs are still unnamed, and a
separate large-recipient branch logging `SendE2EMessageJob/one-time-sender-key`
when the recipient count reaches the `LX/AzZ->A0a` threshold and an AB gate is
on.

### Negative result: `messageRecipientDevicesProvider` is not the resolver

`LX/CQl->A00` reads `LX/0Z4->A04(key)` → `LX/0Z5`/`LX/0Z6`/`LX/0ZE`, whose own
string constants name them: tables `receipt_device` and
`message_add_on_receipt_device`, cache `MESSAGE_DEVICE_RECEIPTS_CACHE`, columns
`receipt_device_jid_row_id` / `primary_device_version`. It returns the devices
that already hold a **receipt row for this message** — prior send targets, for
retries and add-ons — and `A06` reaches it only inside the
`counterAbuseTokenGate.A01(message)` branch. **Do not re-trace it.** Its one
relevant branch is `instanceof LX/BuQ` → `E2eStatusJobParams.A02()`, which is
where a *status* post's recipient list comes from; that is the thread to pull
for posting, not for groups.

So the fresh recipient set is the ordinary one — the chat's participants
expanded to their devices — which is what
`transport::group_send::plan` builds from the saved `w:g2` snapshot and the
saved `usync devices` lists.

### Addressing mode — confirmed and observed

`A06` `12d0..1322`: `addressing_mode` is `"lid"` when
`groupParticipantsManager.A0k(chat)` or `LX/0DE->A0W(chat)` holds, `"pn"`
otherwise, and `13d8..13fc` emits it when it is non-null and the chat JID is not
itself the LID form — so a `g.us` chat always carries it.

**Observed** 2026-09-22: every stanza from the operator's group carried
`addressing_mode="lid"` with a LID `participant` and a `participant_pn`
alongside. `lab-inbox --inspect` now prints the value, so this is re-checkable
without decrypting anything.

`phash` is `groupParticipantHash` verbatim (`A06` `1300`) and is emitted only
when that caller-computed field is non-null. We omit it: the membership-set
question above is still open, and a wrong six-byte prefix is worse than an
absent one. Omitting it forfeits the server's stale-list correction; it does not
fabricate one.

### Own LID

**Confirmed** `LX/0iS->A12`: the `<success>` login stanza carries a `lid`
attribute, read through `DeviceJid`/`getUserJid`, whose absence the client
reports as `reg-lid-chatd-lid-expected-but-null`. A LID-addressed group names us
by it, so `lab-transport --login` now records it
(`transport::group_send::record_own_lid`); without it no fan-out can name its
own sender key correctly.

### What is implemented

`lab-transport --login --message <json>` with `group` instead of `to` in the
private JSON performs, on one connection: `w:g2` info query → snapshot;
`usync devices` for every other member; `encrypt` key query for the devices
without a session; per-device SKDM encryption; `skmsg` encryption of the padded
text; a single atomic commit of every session, identity and our own sender key
together with the send intent; then one write and one `ack`. It refuses when a
member has no device list rather than sending a message that would reach only
part of the group.

### Live record

2026-09-22: one fan-out was transmitted and **server-acknowledged**. The
connection reported `own LID recorded by the login result`, then
`device lists ingested=2, partial_errors=0, accepted=true`,
`addressing_mode=lid, recipients=2, devices=2, without_device_list=0`,
`key query for 2 device(s) type=result`, and finally
`fan-out server_acknowledged`. That establishes server acceptance of the stanza
shape — `<participants>` of `<to jid=…>` each carrying its own `enc`, beside a
sibling `skmsg`, with `addressing_mode="lid"` and **no** `phash` — and of the
per-device SKDM. It does **not** establish that a recipient handset displayed
the message; the operator has not confirmed that.

The live run settled the `<participants>`-sibling placement of the `skmsg`,
previously *inferred* from `LX/Cp3->A08` returning only the `<to>` list.

It also shows that a send **without** `phash` was accepted **once**, for a
three-member group whose membership we had fetched seconds earlier in the same
connection. That is not evidence that `phash` is generally optional: the server
may simply have found the `<to>` set consistent with what it knew. Treat it as
"accepted once, membership freshly fetched", not as a rule.

### The acknowledged send did not decrypt on the recipient (2026-09-22)

The operator reported **"waiting for this message"** — WhatsApp's placeholder for
a stanza it stored but could not decrypt, i.e. a device that holds no sender key
for our chain. What the saved evidence establishes:

* **The stanza was accepted, not tolerated.** The `ack` carries
  `class="message"`, no `error`, and two attributes we had never seen:
  a version 2 `phash` and `count="2"`. `lab-inbox --inspect` now prints an
  `ack`'s `class`, `phash`, `count` and `error`, since an acknowledged send that
  is undecryptable on the handset otherwise gives no clue which list was wrong.
* **`count` matched.** We addressed two devices; the server counted two.
* **The server's participant hash is version `2:`, not the `1:` form
  [`participant_hash`] implements.** Solving for it offline against the three
  known member LIDs — every subset, sorted/unsorted/reverse, bare and
  `@lid`-suffixed, joined with no separator/comma/newline, SHA-1, SHA-256 and
  MD5, with and without the group JID prefixed — reproduced **none** of it at
  first. (A wider sweep did, below.)
* **Our distribution message is well formed.** Generated bytes are 77 bytes,
  version byte `0x33` (legacy v3), protobuf fields 1 `id`, 2 `iteration` (0),
  3 `chainKey` (32), 4 `signingKey` (33) — the same shape we successfully parse
  from real incoming stanzas.
* **No retry receipt** arrived in a 40-second listen window after the send.

**The leading explanation, and it is not yet confirmed:** every member's saved
device list holds **only the primary**, with `companions_verified: false` and
`unverified_reason: "no signed index list"` — we hold no pinned primary identity
for these LID contacts, so `LX/11T.A07` verification kept the primary and
dropped any companion. A member reading WhatsApp on a linked device (Web,
Desktop, a second phone) would therefore have received no SKDM at all and would
show exactly "waiting for this message". That would also explain a version-2
participant hash computed over a device set we cannot reproduce.

**The operator answered: the placeholder is on the phone itself.** That kills the
companion-device explanation — the primary is precisely the device we addressed.

### What the structure check then eliminated

With the recipient known to be a device we addressed, the stanza itself was
re-checked against the APK, and every remaining structural doubt was closed:

* **`<participants>` is confirmed, not inferred.** `LX/BpZ;-><init>(VL)` holds
  the literal. An earlier note claimed the name could not be found by string
  search because it is a binary token; that claim was wrong — the string has 31
  references.
* **`<to jid=…>` carrying per-participant encs is confirmed from an
  unobfuscated job.** `SendLiveLocationKeyJob->A0G` builds exactly this shape to
  distribute live-location sender keys: one attribute `jid` per child, element
  name `"to"`, children from `LX/Cp3->A03`, all wrapped in a node named
  `"participants"`. It is a `<notification type="location">` rather than a
  `<message>`, but the fan-out container is the same and it is readable without
  deobfuscation.
* **The outgoing `<enc>` attribute set is confirmed.** `LX/Cp3->A09` emits `v`
  and `type` always, then `count`, `mediatype`, `native_flow_name`, `duration`,
  `decrypt-fail="hide"`, `state="false"` and `session_type="pq"` only under
  their own conditions — none of which apply to a plain first send. Ours emits
  `v="2"` and `type` and nothing else, which is the correct minimal case.
* **The SKDM `groupId` string matches.** The receive-side guard's own comment
  records that a real incoming SKDM's group id parses to the same user and
  server as the stanza's group, differing only in the wire-encoding `kind` —
  i.e. their string is the plain `…@g.us` we also send.
* **Our sender-key chain is self-consistent across a republish**, covered by
  `a_republished_sender_key_still_decrypts_later_messages`.

So the stanza shape, the enc attributes, the distribution-message bytes and the
chain arithmetic are all accounted for. **What was left is `phash`** — and the
ack had handed us the server's own value for this group.

### The version 2 participant hash, solved

Searching locally for a construction that reproduces the server's six bytes —
every subset of the known membership, four JID renderings, four orderings, five
separators, four digests, with and without a group or count prefix — produced
exactly **one** match, and it answers all three questions this document had left
open since `participant_hash` was written:

| Question | Answer |
| --- | --- |
| Which membership set? | **Every member, the sender included.** |
| Which JID form? | The **AD form** `user.agent:device@server`, with `.0` and `:0` written out — not the display form, which omits them. |
| Which digest? | **SHA-256** for version `2:`, where version `1:` is SHA-1. |

The rest matches version 1: sort the rendered strings, concatenate with no
separator, take the first six digest bytes, Base64, prefix `"2:"`.

This was a local search against one known-correct target, not probing the
server. `transport::groups::participant_hash_v2` implements it, with vectors
computed independently over synthetic identities — the real value and the
identities behind it stay in private lab state.

`transport::group_send::plan` now computes it over the whole membership and the
fan-out sends it.

**The server confirmed the derivation independently.** A second send carried our
computed hash, and its `ack` came back with `count="2"` and **no `phash`** — the
correction the first ack had contained is gone, which is the server saying our
claimed membership matches its own. The derivation is therefore not just a
reproduction of one observed value; the server has now validated a hash we
computed ourselves.

That second send also differed in one unavoidable way: the sessions established
by the first send meant its distribution encs went out as `msg` rather than
`pkmsg`, and no key query was needed.

**It was also still "waiting for this message" on the handset.** So the phash was
not it either, and with the structure, the enc attributes, the SKDM bytes and the
hash all accounted for, the remaining difference had to be in how the `<to>` JID
itself goes on the wire.

### A `<to>` names a device, and a device is an AD-JID

**Observed** 2026-09-22, decisive: on every incoming group stanza the server
stamps, `participant` decodes as an **AD-JID** — the form carrying explicit agent
and device bytes — with `device=0`, while the group `from` beside it decodes as a
plain JID pair. `lab-inbox --inspect` now prints that distinction, so it is
re-checkable.

Our `Jid` only reaches for the AD encoding when the agent or device is non-zero
(`is_ad`), so a member's **primary** device — agent 0, device 0 — was being
encoded as a plain *user* JID. `<to jid=…>` in `A08` is built from a
`DeviceJid`, and the version 2 participant hash is likewise computed over the AD
rendering with the zeros written out, both pointing the same way: a device
address is AD-shaped everywhere. A server that cannot resolve a `<to>` to a
device has nowhere to deliver that distribution enc, which is exactly the
observed symptom — the `skmsg` arrives, the sender key never does, and the ack
is unaffected because its `count` is the server's own participant count rather
than an echo of our list.

`sender_key_stanza` now renders every `<to jid=…>` in AD form regardless of
device, asserted on the decoded stanza after a wire round trip.

**It did not fix it either.** A third fan-out, with AD-form `<to>` JIDs and
fresh `pkmsg` sessions, was acknowledged with the same clean `count="2"` and the
handset still shows the placeholder.

### Where this stands: three corrections, three eliminations

Each of the three changes below was evidence-backed and is worth keeping — the
stanza is closer to what the APK builds than it was — but **none of them was the
cause**, and the doc should not read as though any of them were:

| Change | Evidence | Result |
| --- | --- | --- |
| `addressing_mode="lid"` | confirmed in `A06`, observed on every inbound stanza | still undecryptable |
| `phash` (version 2) | solved against the server's own value, and the server stopped correcting us | still undecryptable |
| `<to jid=…>` in AD form | observed: the server stamps `participant` as an AD-JID | still undecryptable |

Constant across all three: the `ack` is clean (`class="message"`, no `error`,
`count="2"`), and **no retry receipt has ever arrived** across five receive
windows. That silence is unexplained and is itself evidence — a phone that
cannot decrypt should be asking us to re-send.

Two hypotheses remain, and they are the only unexplored ones:

1. **LID sessions have never been proven with this recipient at all.** The one
   live-verified direct message to this person was PN-addressed. `LX/CPQ->A00`
   (**confirmed**) sets `useLidForEncryption` true exactly when
   `groupParticipantsManager.A0k(chat)` holds — the same predicate that makes
   `addressing_mode` `"lid"` — so encrypting under a LID address is right for
   this group, but right and *working* are different claims. The phone already
   held a PN-keyed session with us before any of this; what it does when a known
   identity opens a second session under a different addressing form is exactly
   what `AxolotlDifferentAliceBaseKeyRequirement` exists for, and we have not
   checked it.
2. **The retry-receipt silence has a mechanical cause**, possibly the same one:
   a retry receipt is addressed to the sender, and if the phone identifies us by
   PN from that earlier session while the group stanza says LID, the receipt may
   be going somewhere we are not looking.

The discriminating experiment avoids the fan-out entirely: send a **direct**
message to the recipient's **LID** through the path that is already
live-verified for their PN. Same `prepare_payload`, same `pkmsg`, same person;
only the addressing form changes. If it decrypts, LID sessions work and the bug
is elsewhere in the fan-out. If it does not, the bug is found without touching
groups. `MessageRequest::recipient` now accepts a LID for exactly this.

### LID sessions work — the fan-out's own delivery is the remaining suspect

**Live, 2026-09-22:** a direct message addressed to the recipient's **LID**,
through the 1:1 path already verified for their phone number, with a fresh
`pkmsg` session — the operator confirmed it arrived readable.

So LID-addressed Signal sessions decrypt on that handset. Our prekey fetch by
LID, our session establishment against a LID address, our `pkmsg` and our
padding are all correct for this recipient. The first of the two remaining
hypotheses is therefore **eliminated**, and it eliminates a great deal with it:
the only thing the fan-out does that a working direct message does not is put
the distribution `<enc>` inside `<participants>` rather than sending it as its
own message.

### Out-of-band distribution

`includeSenderKeysInMessage` is a per-send constructor flag. Historical local
experiments added the private JSON `skdm_delivery` choices below. **Qualification,
2026-11-04:** this flag does not establish the native producer used when false.
APK43.72 SendLiveLocationKeyJob distributes through a location notification,
not a plain direct message; it cannot justify ordinary reaction distribution
shape. [Retained API/job trace](apk/2.26.43.72-ack-api-variants/README.md).
The experimental private message JSON takes `skdm_delivery`:

* `participants` (default) — one `<enc>` per device inside the group stanza's
  `<participants>`, the form built so far;
* `direct` — one ordinary direct message per device carrying the distribution,
  each acknowledged before the group stanza is sent, with `<participants>`
  omitted entirely.

`sender_key_stanza` therefore accepts an empty fan-out and omits
`<participants>` rather than refusing, which is the shape a send with
`includeSenderKeysInMessage` false produces.

The point of `direct` is that it replaces the one unverified step with a step
that is now live-verified end to end. If the group message decrypts under it,
the bug is in how the server treats our `<participants>` block; if it still does
not, the distribution is arriving and the recipient is rejecting its *contents*,
which is a different search entirely.

### The receive side, read (2026-09-22, 2.26.37.71)

Out-of-band distribution did **not** work either: both distribution messages were
acknowledged individually on the verified 1:1 path, the group stanza followed,
and the handset still shows the placeholder. So the reading of `LX/Cm3->A05`
(`StanzaHandlerUtil/processSenderKeyDistributionMessage`) matters — it is the
code that has to accept what we send:

* The sender address comes from `LX/COU->A00`. If it yields null the handler
  logs `could not extract sender address` and **drops the distribution
  silently**. This is a live candidate for why the out-of-band attempt did
  nothing: a direct stanza has no `participant`, and whether `COU.A00` can
  resolve a sender from one was not established.
* Both SKDM fields are required (`bitField0_ & 1` and `& 2`, i.e. `groupId` and
  `axolotlSenderKeyDistributionMessage`).
* The `groupId` is compared against the stanza's chat **only when that chat is a
  group** (`LX/0DE->A0m`); for a non-group stanza the check is skipped and
  processing continues. A mismatch logs
  `group id on message and group id in ciphertext do not match`.
* The sender key is filed under `LX/Cnr(senderAddress, groupId, "")` — the
  group id taken from **the SKDM protobuf**, not the stanza, and an empty
  **bucket**. (Buckets are real: `LX/Cp3->A03` adds a `bucket` attribute to the
  enc when `senderKeyBucketingConfig` supplies one. We send none, so `""` on
  both sides.)
* Outcomes are logged as `StanzaHandlerUtil/processSenderKeyDistributionMessage/
  status/<n>`: 0 success, `0xfc11` incomplete, `0xfc13` legacy, `0xfc18` other.

**Our distribution message is not what is being rejected.** `LX/DRv`'s parsing
constructor accepts version `3` exactly — below it throws `Legacy message:`,
above it `Unknown version:` — and requires all four of `id`, `iteration`,
`chainKey` and `signingKey`. WhatsApp's own serializing constructor writes the
same `0x33` version byte. Ours is `0x33`, 77 bytes, with all four fields. So the
format is **eliminated**: a delivered SKDM of ours would parse.

That leaves two live candidates, and neither is guesswork any more:

1. **The `<participants>` enc is not delivered to the device.** Everything about
   our stanza that can be checked against the APK now matches, and the ack's
   `count` is the server's own participant tally rather than an echo of our
   list, so it cannot confirm delivery either way.
2. **`LX/COU->A00` cannot resolve a sender address from a non-group stanza**,
   which would make the out-of-band attempt a no-op rather than a refutation.

Both are answerable with full visibility on **both** ends — a second instrumented
account in a group with the first — which is the next thing to set up. None of
this account's spare lab numbers is registered, so that needs a decision rather
than another send.

Noted and deliberately not chased yet: the group has disappearing messages on
(inbound stanzas carry `expiration`, and `notification type=disappearing_mode`
was captured). That will not stop decryption, but a non-ephemeral payload in an
ephemeral chat is the next thing to get right once something does decrypt.

### Phantom sessions

There is a consequence to fixing this late. Each earlier send created our half of
a Signal session with those devices, but if the distribution encs were never
delivered the peer created nothing. We would keep emitting `msg` against a
ratchet they never established, which can never decrypt however correct the rest
becomes.

The private message JSON therefore takes `fresh_sessions`, which drops the
saved *session* for each fan-out target and establishes a new one from a fresh
prekey bundle. It keeps the pinned peer identity and still refuses a changed one,
so it resets a ratchet and nothing else. It is deliberately explicit rather than
automatic: it is only legitimate with positive evidence that the peer never
received what was encrypted under the old session.

**Still unknown:** the version-2 `phash` construction, whether our own companion
devices belong in the fan-out, what sets `includeSenderKeysInMessage` in
`LX/Ceo`, and the membership set behind `phash`.


## The fan-out works; one device asks for a retry (2026-09-24)

The post-send window caught what five earlier attempts never did. From a fresh
account (profile `l`) into the operator's four-member group, the send reported
`addressing_mode=lid`, a computed `phash`, `recipients=3, devices=3`, a key query
for all three, and `fan-out server_acknowledged`. Holding the connection open for
45 seconds then preserved **one** frame:

```
receipt type=retry  participant=…650@lid/device=0
  retry count=1 v=1   <registration> 4 bytes
```

**Two of the three addressed devices sent nothing back, and only the operator's
handset asked for a retry.** A recipient that cannot decrypt sends a retry
receipt; the two silent ones therefore decrypted the message. So the stanza, the
sender key, the `skmsg` and the per-device distribution are all working — what
five sends from the previous account looked like ("nobody can read it") was one
device's problem seen through a single reporter.

This also explains the silence before it: we were closing the connection the
moment the `ack` arrived, so every retry receipt was sent to a socket we had
already dropped.

### What the receipt asks for, and what we do about it

`retry count=1 v=1` with the recipient's current registration id is WhatsApp's
standard "I could not decrypt that, send it again" and the sender is expected to
answer — re-encrypting to that device, and for a group re-sending the sender-key
distribution with it (`forceSenderKeyDistribution` in `SendE2EMessageJob` is the
flag for exactly this). The registration id lets the sender notice that the
peer's identity changed and fetch a fresh bundle rather than reusing a dead
session.

**We have never answered one.** That is both why this particular message stayed
unreadable and, plausibly, part of why earlier accounts looked abnormal: a client
that is asked to re-send and never does is not behaving like a client.

Implementing the response is the next step and it is ordinary protocol
behaviour, not an extra live experiment.


## Resolved: the payload was padded twice (2026-09-24)

**Group sending is live-verified.** The operator confirmed a fan-out from
profile `l` reads correctly on their handset. Send, sender key, distribution and
`skmsg` all work.

The cause was ours, in our code, the whole time.
`direct::prepare_payload` has always applied the APK's E2E padding itself
(`LX/Cb1.A00`: 1..=16 bytes, each equal to the count). The group send padded the
sender-key distribution **again** before handing it over. The recipient strips
one layer and is left with 1..=16 junk bytes on the end of the `Message`
protobuf.

That one bug accounts for every confusing observation in this document:

| Observation | What it actually was |
| --- | --- |
| "Waiting for this message" | the leftover bytes corrupted the SKDM, so no sender key installed |
| "Your version of WhatsApp doesn't support it" | the sender key worked; the leftovers corrupted the *message* payload |
| Two of three devices decrypted one send | protobuf ignores trailing bytes that happen to spell a valid unknown field, and rejects ones that do not — the padding is **random**, so each device each send was a coin flip |
| One send worked, the next did not | same coin flip |
| Every structural correction changed nothing | `addressing_mode`, the version 2 `phash` and the AD-form `<to>` are all genuinely correct and none of them was the cause; the envelope was being fixed while the contents were corrupt |

Padding is now the encrypting layer's job on both paths:
`encrypt_group_payload` applies it exactly as `prepare_payload` does, and no
caller pads. `the_group_path_pads_exactly_once` drives a bare protobuf through
the group path and requires it back byte for byte, so a second layer cannot
return unnoticed.

**The lesson worth keeping:** an intermittent, device-specific,
"sometimes it decrypts" failure in a protobuf payload is a padding or framing
bug, not a protocol one. Two accounts were spent looking at the envelope.


## Replies and reactions in a group (2026-09-24)

Both are the same fan-out carrying a different payload, so nothing about the
stanza changes — only the `Message` inside it.

A **reply** is `extendedTextMessage` with a `contextInfo` naming the quoted
message (`stanzaId`, `participant`, `quotedMessage`), which the receive path has
decoded since the direct-chat work.

A **reaction** needed a new builder. `reactions::payload` deliberately leaves
`key.participant` unset, because in a direct chat the chat and message id
identify the message on their own. In a group they do not: the same id from two
members is two different messages, and `participant` is exactly the field the
receive path reads to attribute one. `reactions::group_payload` sets it, and
refuses a direct chat so the two cannot be confused.

The private JSON expresses both through one `quote` object, distinguished by
whether it carries an `emoji`. A reaction is also the one message with no body
of its own, so the "exactly one of text/image/voice_note" rule now expects zero
for it — a reaction with a body, or a reply without one, is rendered as
something else entirely by the recipient.

Both were transmitted live and acknowledged on 2026-09-24; handset rendering was
not separately confirmed.

### Correction: a reaction is not a text stanza (2026-09-25)

"Nothing about the stanza changes" was wrong for reactions. The direct path has
always sent a reaction as `type="reaction"` with `enc decrypt-fail="hide"` and
`<meta content_type="add_on"/>` (`LX/BpS` case 1, observed on the official
client's own reactions; without the `meta` a recipient did not display ours).
The group reaction went out as a plain `type="text"`. It was acknowledged, which
only says the server accepted the envelope, not that a handset rendered it.

`sender_key_stanza` now takes a `StanzaContent` (`Text`, `Reaction`,
`Media(kind)`) and applies the same markers as the direct envelope for that
content. **Inferred:** they go on the top-level `skmsg` `enc`, the one holding
the content; the per-device encs carry only the sender-key distribution and stay
minimal. `LX/Cp3->A09` is the shared `enc` builder that emits `mediatype` and
`decrypt-fail` under their own conditions; which of a fan-out's encs those
conditions select was **not traced**. A group reaction with these markers has not
yet been confirmed on a handset: one (`❤️`) was sent and
acknowledged on 2026-09-25 from profile `l`, with no retry receipt in the window.

### Retry answers now keep the original stanza's shape (2026-09-25)

A retry resend reuses the original message id, and the recipient matches it to
the message it is holding, so it has to be the *same* stanza apart from the
single `<to>`. It previously always carried `addressing_mode` and `phash` — also
on a status, whose original carried neither — and always `type="text"`. It now
reuses exactly the type, markers and attributes the original send used.

Two robustness fixes in the same window: frames that arrive while a retry's key
fetch is in flight (for example a second device's retry) are queued and handled
instead of discarded, and one device's failed answer is reported and skipped
rather than ending the window for the rest — the send itself was already
acknowledged. Frames that arrive while the send waits for its own replies
(membership, device lists, key query, distribution acks) are now preserved to the
receive path's content-hashed capture keys, so `lab-inbox` can open them.

### A refused participant is not a member (2026-09-25)

**Observed** 2026-09-22: a `group create` reply listed a `<participant>` carrying
an `error` attribute. `parse_group` counted it, so the snapshot said two members
while the next `group info` said one, and the fan-out then had nobody to address.
Such entries are now skipped.

### Group reactions still do not render (2026-09-25)

The operator reports that neither the `👍` (`l-react-1`, sent as `type=text`)
nor the `❤️` (`l-react-2`, sent as `type=reaction` with the add-on markers)
appears. Typing indicators into the same group do appear, so the connection and
addressing are fine. What was checked, all **observed** from saved captures:

* **Payload layout matches the official client's.** The operator's own group
  reaction decodes as `Message{46}`, `ReactionMessage{1,2,4}`,
  `MessageKey{1,2,3,4}` with a LID `participant` — the same fields ours sets
  (`reactions::shape`, printed by `lab-inbox --inspect`).
* **Stanza matches.** Their incoming reaction is `type=reaction`, `skmsg` with
  `decrypt-fail=hide`, `<meta content_type=add_on>` — what we now send.
* **Target is right.** `AC742884…` is a group text from the operator's LID
  (`participant_tail` in the inspector), 90-day disappearing timer, ~29 h old
  when reacted to, so it had not expired.
* **The ack differs.** Every group text fan-out was acked `count="3"`. The
  `type=reaction` send was acked with **no `count`** and with
  `addressing_mode="lid"` echoed. `l-react-1`, sent as `type=text`, was acked
  `count=3` like a text. What an absent `count` means for a group ack was **not
  established**: the handler first traced (`LX/DMA->run`) turned out to be the
  status ack path, which parses `addressing_mode` as `pn`/`lid` and `count` as
  an integer but says nothing about groups.
* No delivery receipt came back for either reaction; the texts and the reply
  did get receipts. Whether the official client receipts reactions at all was
  not checked, so this is not by itself evidence of non-delivery.

`decrypt-fail="hide"` means a reaction the phone cannot decrypt is dropped
silently, with no retry receipt, so decryption failure cannot be ruled out from
our side.

**Fresh-target retest (2026-09-25):** a `👍` to a message the operator had sent
seconds earlier (`l-react-3`) was acked the same way — no `count`,
`addressing_mode="lid"` — with no retry receipt in the 45-second window, and it
did not appear on the handset. So a stale or expired target is ruled out. In
the same session the operator's own reaction to our `l-reply-1` arrived, which
confirms that group reply rendered. The reaction cause remains **unknown**.

### Root cause: a group reaction must not carry distributions (2026-11-01)

**Observed live**, two of our own accounts (`l` sends, `q` listens), one test
group. Our comparison path rotates the sender key every send, so every group
stanza carried `<participants>` with a `pkmsg` sender-key distribution. Group
texts in that shape were delivered and decrypted (twice, each with a delivery
receipt). Group reactions in that shape were ACKed and **delivered to nobody**:
`q`'s raw captures held no reaction at all, which explains the ACK without
`count`. Controlled variants, one change at a time:

| Variant | Delivered to `q` |
| --- | --- |
| `type=reaction`, `decrypt-fail`, `meta` after `enc`, with `<participants>` | no |
| same without `meta` | no |
| same without `meta` and without `decrypt-fail` | no |
| `meta` before `enc` | no |
| same payload with `type=text` | yes (decrypted) |
| `type=reaction` + markers, distribution sent first as a direct `pkmsg`, **no `<participants>`** | **yes**, `kind=reaction`, decrypted, delivery receipt |

So the server drops a group `type=reaction` that carries `<participants>`.
`sender_key_stanza` now refuses that shape; the comparison group send always
delivers a reaction's distributions out of band first, and since 2026-11-01 the
normal group outbox does the same for the devices that still lack the chain
(each direct distribution ACKed before the reaction; offline-tested, not yet
live through the normal outbox). Note: "delivered" in the table above means
decrypted by our own receiving client (account `q`), not by a handset; the only handset test of out-of-band distribution (2026-09-22) still showed a placeholder and remains unexplained. **Not established:** how the official client
avoids the case (it normally reuses an already distributed sender key, so a
reaction rarely needs one) and whether the rule covers other add-ons
(poll votes, edits). Handset rendering of a fixed reaction is still to be
confirmed on a phone.

### Outgoing `add_on` meta is correct for ordinary groups (2026-11-01)

**Confirmed static, 2.26.37.71:** the outgoing message `meta` builder is
`DEZ.AR2(Cac, CaB, Civ)` (the `Civ` stanza writer). It writes
`content_type="add_on"` at `06da..06e8` only when `!0DE.A0V(chat)` and the
message is a `1iZ`, and again at `08be..08d0` when `!0DE.A0W(chat)` and the
message is a `7CL`. `0DE.A0V` is `A0Y || A0W`: `A0Y` is JID type 22 or 23,
`A0W` is type 28 (interop group). An ordinary `g.us` group is type 1
(`1bn.getType`, [group-reaction-mapper](group-reaction-mapper.md)), so the
official client **does** send the add-on meta there. **Negative result:** our
group reaction's `meta content_type=add_on` is not the cause of the missing
render; omitting it would diverge from the APK. **Not established:** that
`1iZ` is exactly the reaction class (inferred from this branch), and the
remaining `meta` attributes `DEZ.AR2` may add for a reaction (`thread_origin`,
`receiver_account_kind`, …), whose conditions were not followed. The ack's
missing `count` is still the strongest unexplained signal; a two-account
receive test (one of our accounts reacting, the other receiving) would show
whether the server fans the reaction out at all.

## A group payload addressed to one device (2026-09-28)

**Observed:** a group stanza from the operator carried a per-device `msg` and
no `skmsg`. The `msg` decrypted to `Message` fields `[35, 70]` — field 70 is
`messageHistoryBundle` (`xtask apk-proto-fields` on `LX/BZc`, the `Message`
descriptor), the group-history share a member's phone sends a newcomer. It is
not a key distribution, so the inbox found no group key to commit and returned
`Unsupported` without saving, acknowledging or receipting it — which is why the
server redelivered it at every login.

Now, when a group stanza has no `skmsg` and its per-device payload is not a
distribution, that payload is recorded as the group message: the member's
session and any consumed prekey commit, the group sender key is left as it was,
and the normal delivery receipt follows. Verified offline by replaying the
preserved capture (`lab-inbox --replay-captures`: 1 newly decrypted). The
history bundle's own contents (an encrypted media reference) are not fetched
or applied.


## Group pairwise PN/LID session correction, 2026-10-07

**Inferred from APK addressing; observed offline:** `participant_pn` is a contact
alias, not a ratchet selector. The existing direct-path authenticated recovery evidence
([LID receive note](messaging-transport.md#lid-senders-decrypt-with-the-lid-session-2026-09-28))
shows LID session addressing, while the earlier note attributes `LX/ADw.A02`
reads the group participant PN alias. The earlier group implementation always
selected that PN session, even when a different LID session already existed.

After the explicit authenticated identity policy recovered a direct capture in
an isolated store, a group pairwise capture still reported a missing/invalid
one-time prekey. Selecting its held LID session recovered it: **one newly
decrypted, 35 already committed, zero still unsupported** on replay of the
original captures. The missing-prekey result was produced by our wrong session
selection; it did not establish that the required key was globally absent.
The original account database stayed byte-for-byte unchanged. No receipt,
network request, key invention, identity reset or plaintext export occurred.
This is authentication/decryption of a captured group payload, not handset
confirmation or proof that it is a fresh human reply.

**Implemented:** LID participants prefer a held LID session; a mapped prekey
message establishes its session under the LID, as direct receive already does.
A normal `msg` falls back to PN only when no LID session is held. An unmapped
LID may use a held LID session; absent both mapping and session, it is still
skipped. PN participants retain PN selection. There is no fallback on a failed
MAC: that would risk advancing an unrelated ratchet. The selected session,
identity, SKDM and inbox still share the existing atomic commit.

Regression coverage exercises actual generated group prekey decryption with
an incompatible PN session beside the valid LID session; it also covers PN
fallback, mapped new prekeys, unmapped held sessions and malformed PN aliases.
Companion-device addressing remains as before; full device-specific receive
routing is not established by this primary-device recovery.


**Observed offline, subsequent canonical recovery:** after preserving the
original configuration/state and selecting the APK-compatible incoming policy,
the real saved account recovered the pending direct and group captures
(two newly decrypted, 34 duplicates, zero unsupported). The local account
identity and all send IDs/reservations were preserved; previous peer state is
archived atomically. No receipt/network request occurred in replay.


**Negative static result / attribution correction:** scoped disassembly of
current comparison APK 2.26.37.71 (SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`)
shows `LX/CPQ.A00(ZL)` as a cached message-policy boolean helper with fields
`0bA`, `0Fs` and a concurrent map. It does not construct a Signal session
address. The older direct note's unversioned `CPQ.A00` citation must not be
used as confirmed 37.71 addressing evidence. The original reference build
and a replacement static producer anchor remain **unknown**. The group
session-choice correction is independently **observed offline** by successful
message authentication against the original server captures; its APK routing
producer still needs re-anchoring by strings/callers rather than class-name
reuse. The inherited `ADw.A02` alias citation was not independently retraced in
this change. No claim here derives a mandatory field from its mere existence.

## Saved group notifications and inspection correction (2026-10-07)

**Confirmed/static** for APK 2.26.37.71, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`:
Fbq.<init> 0006..0014 registers literal `w:gp2` through EGu. ADw.A0G
0004..001a checks notification, reads group route and notify metadata, type
w:gp2, timestamp/offline fields, and builds 9P6/9PA at 0146..016e.
This is a parsed notification holder, not the final membership application.
9PA's four constructors are compiler-merged variants; its name alone cannot
identify one meaning. A holder trace is retained privately.

The exact groups_dirty anchor uniquely resolves 0yv.A09. Its branch at
2912..298e iterates child `group` nodes, reads each `jid`, logs/continues on a
missing JID, and accumulates JID/reason pairs. At 6548..6570 it queues
FetchTruncatedGroupsJob with that list, an empty HashSet and final params value 3 (the job constructor stores it as params, not a guessed wire reason).
Thus groups_dirty is a refresh instruction, not a complete member snapshot.
The job's exact request fields and response application remain **untraced**;
a blind generic group-info request is not established by this partial trace.
[Scoped label/parser/dirty evidence](group-notification-evidence.txt) retains
these instructions. Full raw handler (over 6,000 lines) stays in ignored lab.

**Confirmed local defect:** lab-inbox --inspect's lexical type filter excluded
all digits, so a real w:gp2 capture printed type=none. The correction permits
only this exact APK literal in addition to the existing bounded alphabetic
filter. It does not permit arbitrary numeric-containing type strings, IDs or
addresses. Tests cover recognized types, w:gp2, unknown w:gp3, numeric address,
long/Unicode/newline values and absence. CLI/API inspection metadata is updated;
no handler, ACK, query, membership write or verification decision is added.

**Observed/offline:** inspection of the saved profile l after the rebuilt CLI
exposed 26 group-notification shape lines, comprising create with no attributes,
create with key/type attribute names, and groups_dirty. That count is the
inspector's distinct shape-line output, not 26 independently delivered groups:
its set includes ID/time metadata and historical/duplicate captures. No group
address, key/type attribute value, subject, member or raw notification body was
printed. Private before/after logs are under
lab/accounts/l/document-receive-check-2026-10-07/inbox-inspection*.log.
The full saved history was inspected, not just the latest receive window.

Other preserved shapes include mex/update[op_name] and psa campaign[id,duration],
surfaces, messages[campaign_id] and psa_wakeup[psa_push_id]. Fbs.<init>
0006..0014 statically registers psa. No op_name, campaign or push ID values were
examined or applied. Their payload semantics and ACK policy remain **unknown**.
Exact GroupNotification string search found no literal reference; groups_dirty
found the real handler, refuting any inference of absence from the first search.
0yv has no A00 override in the scoped method lookup; inherited ACK construction
must still be traced before implementing notification acknowledgements.

**Historical client boundary (2026-10-07):** groups::ingest consumes settled group action
replies; connection dispatch does not apply w:gp2 notifications. The original
notifications remain encrypted captures. Generic incoming outcome=Unsupported
does not prove every side handler is absent (encrypt/devices have separate
handlers); code inspection establishes this particular group gap. Next work is
the evidenced groups_dirty job/request/commit path and create application with
route/membership/duplicate guards. No saved account keys, sessions or identities
were replaced and no network request occurred during this inspection.

**Confirmed/static job boundary:** FetchTruncatedGroupsJob.<init> stores
round, maxNumberOfRounds, params, groupsToFetch, successfullyProcessedGroups
and batchContext at 0036..004e; it requires chat connection (0018..0028).
A0G drops a stale job with null batchContext (0004..0018), calculates a
participant budget, bounds it with feature 0x187b (0082..0098), and selects
between 9x2.A00 and 9qZ paths behind feature 0x344e then 0x2a35
(01bc..0208). The alternate path's enum branches choose operation labels
per_group_dirty_recovery_truncatable, per_group_dirty_recovery,
get_participating_groups_paginated or inactive_group_migration
(0252..0274,0310..0322). Their serializer/request fields are still untraced.
Current feature values are unknown; a wire operation cannot be selected just
from its presence. Later rounds retain processed groups and queue another
job (0446..0492); implementing unbounded refresh/retries would not reproduce
that bounded state. Our general action queue's uncertain reservations must
remain intact when this protocol is added.

**Tooling unknown:** A0G's memory-budget arithmetic contains DEX opcodes cd/ce
at 003c..0044, displayed as opaque by the current disassembler. Their precise
instruction rendering/formula has not been asserted here. Raw job dump and
callers remain local; [scoped evidence](group-notification-evidence.txt)
includes constructor, relevant feature/operation branches and next-round setup.
The inherited notification ACK writer, batch context definition, concrete wire
serializers, membership/application guards and crash/deduplication behavior
are the next trace boundaries. No server query was guessed from this finding.

**Negative dispatch search:** apk-callers for the concrete 0yv.A09 returned
zero callers. This does not refute its override-based use: the inherited
0yO notification dispatch is the remaining caller/ACK trace boundary. The
scoped A00 lookup found no matching method in 0yv, consistent with inheritance,
not proof that an ACK is absent from the APK.

Validation: 568 workspace/all-feature tests, 24 default-feature CLI tests,
42 final all-feature CLI tests, strict CLI all-target/all-feature Clippy,
CLI reference regeneration/test, formatting and repository hygiene (374 local
links) passed. Rebuilt-CLI saved-account inspection exposed the previously
hidden group type without network I/O, replay or notification application.


## Dirty refresh request and inherited dispatch trace (2026-10-07)

**Confirmed/static, APK 2.26.37.71**, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
[Scoped method evidence](group-refresh-request-evidence.txt) preserves the
context, concrete request constructors, arithmetic and inherited ACK boundary.
This follow-up resolves the preceding serializer and opaque-opcode unknowns;
it does not establish current feature settings or implement notification handling.

`8lX.<clinit>` maps ordinal 0/A04 to PER_GROUP_DIRTY_RECOVERY (0000..0014),
1/A05 to PER_GROUP_DIRTY_RECOVERY_TRUNCATABLE (0014..0028), 2/A02 to
GET_PARTICIPATING_GROUPS_PAGINATED (0028..003c), and 3/A03 to
INACTIVE_GROUP_MIGRATION (003c..0050). The previously traced `0yv.A09`
`groups_dirty` branch (6548..6570) uses A05, so its context is specifically
truncatable dirty recovery. Constructor `params=3` is a stored job argument,
not evidence of a wire attribute. Its supplied round is not traced upstream.

**Confirmed/static participant budget:** `FetchTruncatedGroupsJob.A0G`
0020..0046 converts `Runtime.freeMemory()` to double, multiplies by the
literal double 0.15, divides by double 60, then narrows to int. 0046..0052
floors this memory-derived budget at 10000; 0082..0098 caps it using feature
0x187b. The formula before the feature cap is therefore
`max(10000, int(freeMemory * 0.15 / 60))`. This is APK code, not a measurement
of our account, a known server limit or a recommendation for our runtime.
The disassembler now names cd/ce at 003c/0042; its previous opaque rendering
was a tooling limitation, not an unknown Dalvik operation.

**Confirmed/static IQ branch:** the job creates `AaH(iqId, context,
groupJids)` at 0288..028e, obtains its lazy packet at 02d2..02ea and sends via
`0h8.A0T` at 02ee..030c. `AaH.<init>` 0006..0022 stores these values and
selects `Aib` case 25; `AaH.toString` explicitly names them.
`Aib.A01` creates the lazy wrapper. `Aib.invoke` case 25 (0546..05a6)
constructs one `9QE(groupJid, 11)` per entry, then
`EJy(iqId, context, entries, 4)`. `9QE.<init>(VLI)` selector 11
(0010..0018,003e..004a, shared 0018..003e) builds `group` with `jid`.
`EJy.<init>(VLLLI)` selector 4 (0144..0214) builds:

- an `iq` root, a `to` attribute containing `9Lp.A00`, `xmlns=w:g2`,
  `type=get`, and an ID through `8ka.A0a`;
- a `query` child with `context` selected from
  `per_group_dirty_recovery`, `per_group_dirty_recovery_truncatable`,
  `get_participating_groups_paginated`, `inactive_group_migration`;
- the per-group children, after `0hp.A07(entries, 1, 10000)`.

`8kV.A0l` 0000..0010 confirms the root tag; `8kX.A0T` 0000..0012
confirms `type=get`. `9Lp.<init>` constructs an empty-user JID and
`getServer` returns `g.us`; its exact raw-string encoder has not been traced
here. `8ka.A0a` 000a..0028 calls the ID guard with 0..9007199254740991
and `false`, then emits `id` at 0028..0038 when the guard returns true.
**Unknown:** the full ID/list guard semantics (including error behavior),
actual generated ID, current list size, complete response parser and
membership/application guards. Passing bounds to a guard is not proof of its
refusal behavior. **Negative:** `9qZ` has only a constructor in the scoped
lookup; its presence as a dependency is not the concrete request serializer.
`EJy.A00` is a getter, not the constructor recovered above.

**Confirmed/static MEX branch:** feature 0x344e then 0x2a35 selects
`9x2.A00` at job 01bc..0208. `9x2.A00` 001a..0068 creates each entry with
`group_jid` and `query_context=INTERACTIVE`. Its ordinal mapping
(0068..008a,00f2..0102) selects the uppercase enum name for
`request_context`; 0098..00b2 assembles `groups` and `request_context`.
00b2..00d2 builds the `QueryBatchGetGroups` operation with caller
`whatsapp-android-mex`, class `8z9`, and dispatches through `1xk.A0a`;
00d4..00ea installs an `AjS` callback. **Unknown:** operation/document ID,
complete MEX envelope, response validation and active feature values. These
strings do not establish a HTTP route or justify guessing a GraphQL request.

**Confirmed/static inherited handler ordering:** `0yO.A01` invokes the
virtual `A09` at 0206..020c, explaining the earlier zero exact callers of
concrete `0yv.A09`. On the traced normal path it subsequently checks the
pending `CUu` and map state, then calls `0yO.A00` at 02c0..02c6.
`0yO.A00` branches on handler `BPe`: one path queues `CZF` through
`18B.A0C` (0012..0050), the other calls `0h8.A0N` (0052..006c).
`0h8.A0N` passes `1B3.BPe()` into `A07`. `A07` optionally records
`ccq_android_ack_bypassed` telemetry (0000..0058), then calls `1q7.A03`
(0058..0068) and sends through `A0S` (006e..0074).

**Negative/unknown ACK boundary:** `1q7.A03` reads `Cb1` metadata, calls
`A08`, then creates an Android message with selector 0x4c (0028..0038).
It is not the binary ACK serializer. That selector's send handler and the
`Cb1` to wire-node mapping remain untraced. Current `BPe` values, exception
paths and complete pending/map behavior are unknown. Do not implement group
notification ACK attributes from this intermediate object or infer that every
notification receives an unconditional immediate ACK.

**Current client boundary:** no dirty-refresh request, notification application
or new ACK was added here. Saved captures, identities, keys and reservations
remain intact; no account was opened and no live request was made for this
trace. The next implementation needs the actual response/application and
wire ACK evidence, with durable-before-ACK, membership and duplicate guards.
Validation: 32 xtask tests and strict all-target xtask Clippy passed; the rebuilt
tool names both instructions at the actual APK method offsets.

Final checks for this change: generated CLI reference test, all five OpenAPI
coverage/HTTP/library-symbol checks, formatting, staged whitespace and repository
hygiene (379 local links) passed. These are local checks, not live group refresh
validation.


## Batch response and current-build ACK writer (2026-10-07)

**Confirmed/static, APK 2.26.37.71**, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
[Scoped response/ACK evidence](group-refresh-response-evidence.txt) extends the
preceding trace; no account was opened and no query/ACK was sent.

**Resolved request guard semantics:** `0hp.A06` validates Java string length,
not a numeric value. At 001c..002a it obtains `String.length()` and compares
that length to the supplied lower bound; 0054..0072 checks the upper bound.
The ID builder's 0..9007199254740991 arguments are therefore string-length
bounds. Null with optional=false logs and returns false (0000..0016).
An out-of-bound non-null string logs then returns true (002e..0054,
005c..0072). `0hp.A07` similarly logs null then returns false (0000..0012),
but an out-of-range non-null child list logs then returns true
(0022..0064,0064..0098). `00K.A0D` constructs/logs an AssertionError and
returns (0000..0016); it does not throw that error. This refutes interpreting
these writer diagnostics as mandatory refusal guards. A non-null empty list
can still produce an empty query. Receiver validation is a separate path.

**Resolved service spelling:** `Jid.getRawString` 0000..0016 delegates user
and server to `0D1.A01`. That helper returns the server directly when the user
has length zero (0010..001e), otherwise joins user, `@`, server. Combined with
`9Lp`'s empty user and `g.us` server, the batch IQ destination renders as
`g.us`, not an invented user at that domain.

**Confirmed callback selection:** the job's `Aov` selectors 10 and 11 both
reach the default batch parser branch (the packed switch has cases 0..9).
`9R2.<init>` stores the two parser callbacks as A01/A00 and delegates to
`AWW.<init>`. Inherited `AWW.C8f` calls A01 then passes a `9R6` result to its
completion callback; `BmU` calls A00 then passes `9R3`. `BjL` passes `9R4`
containing `HFb`. A search for concrete `9R2.C8h` had no method body, not
proof that the class or callback dispatch was absent. This was also a defect
in our disassembler's empty-result diagnostic, corrected below.

**Confirmed batch response parser:** `Aov.invoke` default branch
0016..0366 handles `AaH` plus the returned stanza. `8kX.A0W` requires the
`iq` tag and retrieves the request template (`EJy.A00`), not the response body.
The success branch reads template `to` and `id`, then corresponding response
attributes (007e..0118); `8lB.A0L`'s string/JID paths perform expected-value
comparison when provided (01da..01ea,0300..036e). It separately checks type
against `result` (0118..0144). It requests children at path `groups/group`
(0144..017c), with decoder `AZM` selector 15 and bounds 1..10000.

`8lB.A0O` traverses the parent path, decodes each matching child and skips
null decoder results (000a..008a), then validates the count of decoded results
(008a..00da). Missing path/count failures return null with a diagnostic;
this is stricter than the request-writer assertion behavior above. It does not
establish that every raw group child must decode successfully.

`AZM.AAK` selector 15 (041c..050c) requires `group`, reads optional
`create_ctx` from e2ee_migration/regular/rtc and `key`, then dispatches the
`GroupInfo|TruncatedGroupInfo|GroupForbidden|GroupNotExist` union using
AZK/AX9/AXA/AXB. `Aov` iterates decoded `Asn` values through `9rm`
(0182..01ca), and returns `A9t` carrying a result list and map (01cc..01ec).
The client-error path names `IQErrorBadRequest|IQErrorRateOverlimit`
(0266..02c6); the subsequent server-error path uses `AZN` selector 6
(02ee..0344). Failed parsing accumulates BatchGetGroupInfoResponseSuccess,
ClientError and ServerError diagnostics before throwing (0228..0366).
Exact codes, all union validators and server wait interpretation remain
**unknown**; the strings alone do not authorize retries or a refusal reset.

**Confirmed model boundary:** `9PN.A74` and `9PP.A74` call `ADs.A0C`
with mode 3, using Aou callbacks 23/24 and 21/22 respectively, then append
the converted result. `9PO.A74` decodes its A02 string as a group ID and
stores its A01 string in the map; the exact semantic mapping of that string
is not established here. `ADs.A0C` reads `id`, then `truncated`; a true
truncated value reads `size` and creates `A9s` without a full `AAO`
(000c..0078). The nontruncated path builds `AAO` then `A9s`
(02dc..02f0). Thus a truncated result is not a complete membership snapshot.
The complete nontruncated participant/attribute parser remains to be traced.
Creation-time arithmetic at 00be is still opaque opcode 9d in our tool;
its scale is not asserted from that rendering.

Aou cases 21/23 share 0764..0792: they call `0yw.A0W` only when the
A9s.A03 flag is false and A9s.A00 contains an AAO. Cases 22/24 report a
participant-attribute-parser diagnostic (0792..07cc). `0yw.A0W` builds
LID/PN mappings from two AAO pairs, calls A0r if nonempty, conditionally A0s
behind feature 0x36fe, and forwards a nonempty A0M map to `0r0.CRs`.
**Negative:** this method is not a complete group membership commit; no
transaction or full group snapshot update was established in its 0000..009e
body. Membership replacement, dirty-state clearing, crash/deduplication and
these feature values remain **unknown**.

**Resolved ACK writer:** the 37.70 `Cns` anchor has no matching class in
37.71 and no exact A05 callers. An exact field-read search for
`Cb1.A06:String` returned 25 sites, including `Cp2.A05` in classes7.dex
at absolute DEX offset 0x6aa2a0. There are four exact Cp2.A05 callers:
0y0.A00, 0y2.A02, Cgl.A01 and 1q7.A07. `0y0.A00`'s selector 76/0x4c
at 00f0 resolves to 11c2..11d2, calls `0y2.A02`, which passes Cb1.A04
and Cb1 into `Cp2.A05` (0008..0014), then writes via `1Rd.A04`.
The earlier `0yG.handleMessage` search was a dead end: its cases 1..8
cover callback/timeout handling, not the selector-76 outbound writer.

`Cp2.A05` builds `ack` with optional ID, destination, class, type,
participant, recipient and edit, followed by any additional Cb1 attributes
and optional child (0036..00f8). Notification type is preserved; only the
receipt/delivery combination strips type (0004..002e,0116..011c).
Participant is included whenever non-null here; do not copy the separate
receipt writer's participant-versus-destination suppression into this ACK.
Edit is omitted when empty or literal 0. Missing ID/class logs a diagnostic;
our own runtime may enforce stronger local validation, which must be named
as our policy. The inbound stanza-to-Cb1 producer is still untraced here;
`0zd.A03` is a read/played readreceipts-feature helper, not that producer.

The ACK serialization boundary is now established, but which group events
are fully and durably processed remains unfinished. Unknown notifications
must remain captured. The next implementation needs the complete group
response-to-snapshot/dirty-state path and authenticated original-route
validation before enabling application and acknowledgements.

Final local checks for this trace: generated CLI reference, five OpenAPI
coverage/HTTP/library-symbol tests, formatting, staged whitespace and repository
hygiene (383 local links) passed. No live group notification application was
validated.


## Truncated snapshot protection and completion boundary (2026-10-07)

**Confirmed/local bug and correction:** `parse_group` accepted a reply with
`truncated=true` as a complete snapshot. `record_info_reply` and queued
`apply_reply` then replaced the saved members, potentially emitting false
participant removals or replacing the subject with missing data. Both paths
now reject a truncated reply with a specific refresh diagnostic before any
snapshot/event write. `parse_group` returns None for such an element. A saved
settled action retains its response and lacks the ingestion marker; reopening
and another local ingestion remain diagnosable rather than reporting completion.
No automatic request, retry, reservation reset or notification ACK is added.

**Evidence:** APK 2.26.37.71 SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
`ADs.A0C` 002e..0078 returns id/size before building full group data, as
recorded in the preceding [response evidence](group-refresh-response-evidence.txt).
[Application evidence](group-refresh-application-evidence.txt) adds both
`A9s` constructors: `(VLL)` sets A03=true and AAO=null (000e..001a), while
`(VLLL)` sets A03=false and stores full AAO (000c..0018).
`8lQ.A01` separates A03=true entries from full ones (016a..018e); full
entries reach `8lQ.A00`, which requires AAO (0004..000c) and throws
"Expected group data info but got null" at 01b6..01c4. This independently
confirms that truncated results cannot replace full membership.

**Local policy:** absent `truncated` or case-insensitive false permits full
parsing; case-insensitive true is rejected. Any other or non-text value is
rejected as an invalid truncated flag. The latter is stronger than Java
Boolean.parseBoolean's false-for-other-strings behavior, not a server rule.
The `size` attribute is not treated as a member list. Full empty-member results
remain parseable; this guard does not infer truncation just from an empty list.
The complete APK membership/attribute parser is still unfinished.

Reproduce without an account or network:
`cargo test --locked -p whatsapp-api --all-features truncated_replies_preserve_members_events_and_saved_action_after_restart`.
This regression seeds two members, submits a flagged partial result containing
one member through both direct and saved-action paths, reopens the actual
encrypted store, and checks exact snapshot equality, one original creation
event, retained reply and absent ingestion marker. A second test covers
absent/false/mixed-case/invalid flags. Existing full-result tests continue to
cover normal replacement and events. `group list` exposes the refusal through
its existing ingestion path; `actions` inspects the saved action. Refresh must
be an explicit supported operation until the APK batch flow is implemented.

**Confirmed/static completion handoff:** the job creates `AjR` selector 12,
not the earlier guessed Au1 callback. `AjR.invoke` 0e62..0f62 handles `9R6`
with A9t, reports nonempty errors, passes its result list/context/round/params
to `8lQ.A01` (0f14..0f2e), combines the error map with returned pending map
and processed set, and completes AzY (0f30..0f5e). `8lY.<init>` stores
A00=first map, A01=second map, A02=processed set. Searches for A03.invoke
and Au1.invoke returned no method bodies. A03's recovered constructor stores
two integers; it is not evidence of an invoke callback.

`8lQ.A01` distinguishes legacy and later-round/context paths. It applies full
entries separately, preserves truncated JID/size pairs in the pending map
(02ec..0312), and constructs 8lY with pending map plus processed set
(0314..0326). Some contexts enqueue FetchTruncatedGroupsJob (029a..02bc).
The full-round and participating-groups context conditions must be retained;
this is not a reason to auto-query indefinitely or clear a partial batch.

**Confirmed/static, still partial application trace:** `8lQ.A00` passes
AAO fields into `0yw.A0U` at 0184..018a and later invokes `246.A02`
(018e..01b4). The full underlying commit/membership transaction is still
untraced. `0yw.A0t` calls 8lc.A01, 8l2.A00, 8l3.A01, per-group 8ld.A00
and 1BZ.A0L; those database semantics remain **unknown**. Do not label it
proven dirty-state deletion from the method name or call alone.
`0yw.A0u` is labelled onGroupSyncSucceeded and compares stored group JIDs
against the passed set (0034..008a), then reaches feature-gated absent-group
operations behind 0x2c53 (008a..0108). This broader reconciliation cannot be
copied onto an arbitrary partial batch. Exact deletion/state semantics and
active feature value remain **unknown**.

No saved account was opened or live query was sent for this correction. The
live occurrence of a truncated reply against our client is unverified.
Validation: 571 workspace/all-feature tests, 24 default-feature CLI tests,
strict workspace/all-target/all-feature Clippy and warning-free Rustdoc passed.

Final checks: generated CLI reference, all five OpenAPI coverage/HTTP/library
checks, formatting, staged whitespace and repository hygiene (387 local links)
passed. The added non-text-flag regression also passed independently.


## Atomic queued group ingestion (2026-10-07)

**Confirmed/local defect and correction:** queued group replies used separate
transactions for applying the snapshot/events and marking the action ingested.
A stop between those commits left the earlier action eligible for reapplication;
concurrent callers also checked that marker outside the write transaction.
A newer intervening reply could then be overwritten by reapplying an older
saved result. This is our persistence gap, not a WhatsApp requirement.

`ingest_reply_in` now checks the marker, applies the reply and saves the marker
under one store write transaction. Snapshot replacement and its journal events,
invite-code changes and leave deletion all use that same transaction. The
immutable stored request is loaded before the write lock so invite/leave do not
nest transactions. A rejected truncated response still rolls back without a
marker. Direct `record_info_reply` continues to save snapshot/events atomically;
it has no queued-action marker. No socket query, receipt, server retry or new
request ID was introduced.

**Confirmed/offline regression:**
`ingestion_snapshot_invite_leave_and_marker_rollback_together` exercises a
saved successful info, invite and leave reply in turn. It aborts the actual
transaction after both application and marker writes, reopens the encrypted
store and checks the original snapshot, original event count and missing marker.
Normal ingestion then applies the retained reply once. Another reopen preserves
the marker and does not repeat the application or event. The subject-update
case proves event rollback, the invite case proves request-derived mutation,
and leave proves deletion rollback. This is transaction-abort/reopen coverage,
not a claim of disk-full or process-kill fault injection.

Reproduce without an account/network:
`cargo test --locked -p whatsapp-api --all-features ingestion_snapshot_invite_leave_and_marker_rollback_together`.
The existing `group list` command invokes ingestion; `actions` retains the
original queued action inspection path. No additional command is needed.
Ordering between distinct replies and complete notification application remain
unfinished; an atomic commit alone does not establish freshness or membership
validation for all inbound group shapes.

**Confirmed/static helper follow-up, APK 2.26.37.71**, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
[Scoped helper evidence](group-completion-helper-evidence.txt) resolves two
parts of the previous `0yw.A0t` boundary. `8lc.A01` iterates supplied groups,
requires an existing 0DV, tests 0Da.A1A and `0bA.A0m`, then calls `8lc.A00`
(0008..0076). The predicates and downstream operation remain **unknown**;
this is not established as dirty-state deletion. `8l2.A00` selects group-like
JIDs via `0DE.A0n` and `0Fs.A0A == 1`, then enqueues
MemberSuggestedGroupsSyncJob for their raw JIDs (002a..009c). This is a separate
member-suggestion sync job, refuting the assumption that every A0t helper is a
simple dirty-marker clear. The value-1 predicate's meaning remains **unknown**.

`0yw.A0U` labels its entry onGroupInfoFromList (0004..000e), checks
admin/superadmin role strings from a map in the scoped 01c4..021a branch,
and includes many additional feature/state/system-message operations. Its
remaining field mapping, membership transaction and full parser are **unknown**;
this partial trace does not justify directly copying the whole method into
our smaller snapshot model. Raw full dumps remain local. Further static work
is still available; this is not an external blocker.

No saved account was opened or live request sent for this change.

Validation: 572 workspace/all-feature tests, 24 default-feature CLI tests,
strict workspace/all-target/all-feature Clippy, warning-free Rustdoc, generated
CLI reference, five OpenAPI checks, formatting, staged whitespace and repository
hygiene (390 local links) passed. Group notification handling remains incomplete.


## Typed participant map and duplicate roles (2026-10-07)

**Confirmed/static, APK 2.26.37.71**, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
[Scoped participant evidence](group-participant-evidence.txt) contains the map
parser, typed reader, factory and metadata helper boundaries.
`ADs.A0C` invokes `ADs.A05` for the member map at 01a6..01ac when its
mode's low bit is set; mode 3 from 9PN/9PP satisfies that branch. It derives
size from the returned map unless a size attribute parses (01ae..01d0).
This is a map-cardinality fallback, not proof size must match raw child count.

`ADs.A05` gets participant children (000a..0026), reads jid as UserJid and
skips a null typed result (002e..0046). **Refuted concern:** skipping missing
or uncastable participant JIDs is also APK behavior; it is not evidence by
itself that our snapshot must reject every such element. `0hs.A0A` uses a
cached JID attribute or the Jid companion parser, calls isProtocolCompliant,
logs noncompliance, and proceeds to the class cast (0000..00b0). Failed casts
log and return null (00b8..00f6). The compliance check is not an unconditional
refusal guard. Full companion factory and subclass compliance rules remain
**unknown** in this trace.

`1xf.A1H` constructs LinkedHashMap (0000..000c); `ADs.A05` uses Map.put at
016c..0172. Repeated typed JIDs therefore replace the prior value while
retaining first insertion position. The parser defaults missing type to an
empty string (0058..0074). No allowed-role enum check is present in that
scoped extraction; roles beyond the ordinary admin/superadmin vocabulary are
not assigned new semantics here.

**Confirmed class hierarchy:** APK class_def superclass indices establish
DeviceJid extends Jid directly (classes.dex 0x152e40), while PhoneUserJid
extends UserJid (0x152c00), which extends 0Cy (0x152be0). DeviceJid is not a
UserJid subclass through that branch. These offsets are class_def headers,
not method offsets. A local Python ZIP/DEX header read used class_defs_off
at header 0x64, 32-byte class definitions, superclass_idx at entry +8, and
type/string ID tables at header 0x44/0x3c. The output also locates 9Lm
extending 0ZX (classes6.dex 0x105c80); its full ancestry is not established.

**Confirmed/local mismatch and correction:** our Vec accepted any raw
participant jid string and retained duplicate entries. It now parses through
our existing Jid type, keeps supported user-like non-device identities, and
replaces a duplicate's role at its original position. Missing, unparseable,
non-user, empty-user or agent/device identities are skipped. This is our
supported user-level representation; it does not claim full equivalence to
every APK JID subclass or compliance predicate. Error-bearing participants
remain excluded by the separately observed create-refusal rule from 2026-09-22.
A later refused duplicate does not erase a previously accepted member.
Absent role still uses None in our model, representing the APK's empty default.

`member_map_uses_user_identities_and_last_duplicate_role` is a synthetic
fixture grounded in the typed-cast/LinkedHashMap branches. It combines a typed
PN and LID, a repeated text PN with a new role, an error-bearing duplicate,
missing/invalid/non-user/device/agent JIDs, then checks the saved unique members
and GroupCreated journal participant count. Existing refusal and full-reply
persistence tests continue to pass. No saved snapshots were rewritten or
backfilled: this behavior applies to subsequently ingested replies.
Reproduce with `cargo test --locked -p whatsapp-api --all-features
member_map_uses_user_identities_and_last_duplicate_role`. `group list` retains
the existing operator inspection path. A dedicated role-change event is not
implemented; role changes update the snapshot, while the existing event model
only describes subject and participant additions/removals.

**Confirmed/static extra fields, still incomplete:** ADs.A05 additionally
reads lid as UserJid (0074..008a), display_name with a StringUtils predicate
(008a..00a8), phone_number as UserJid (00a8..00f6), join_time accepted only
when a parsed long is positive (010e..0142), and group_history_sent through
0CM.A0P (0142..0160). A PN predicate and equality trigger a diagnostic for
phone_number with a PN jid (00bc..00f4), rather than a demonstrated refusal.
0DE.A0e/A0X, display-name filtering, history-flag conversion and the 32q
result factory remain **unknown**. Do not use these attribute names alone to
manufacture PN/LID bindings or change Signal identity pins.

**Negative producer correction:** ADs.A07 is not the primary member parser.
It gates on 8kV.A1V, builds username mappings from participant jid/username,
creator/creator_username, s_o/s_o_username and description
participant/participant_username (0026..0094). ADs.A06 gates on the same
predicate, reads creator as UserJid and creator_country_code, converts with
C9h.A00, then creates CTQ when both exist (0000..005e). The feature predicate,
country-code interpretation and complete alias application remain **unknown**.
These optional producers do not establish a mandatory registration/device field.
No alias, name, history state or country metadata is added to runtime snapshots
in this change. Full notification/batch application remains unfinished.

No saved account was opened or live request sent for this change; live
participant-map behavior against this client remains unverified.

Validation: 573 workspace/all-feature tests, 24 default-feature CLI tests,
strict workspace/all-target/all-feature Clippy, warning-free Rustdoc, generated
CLI reference, five OpenAPI checks, formatting, staged whitespace and repository
hygiene (393 local links) passed. No live participant-map validation occurred.


## Notification metadata producer and initial refresh round (2026-10-07)

**Confirmed/static**, APK **2.26.37.71**, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
[Scoped disassembly and exact caller results](group-notification-input-evidence.txt)
connect the earlier ACK writer to the base handler's incoming metadata producer.
Reproduce with `target/debug/xtask apk-smali <apk> --class 'LX/0yO;'
--method BFC`, then `LX/CmG;`, `LX/CSu; --method A00` and
`LX/FpD; --method run`. These are offline development utilities, not network
commands or HTTP routes.

`0yO.BFC` first checks its accepted message-code array (000a..0020). It reads
the incoming stanza through `1B3.AtB` (0020..003a), obtains the
`loggableStanzaId` bundle long (003e..0052), and calls `CmG.A02` with that
stanza, null second argument, and the long (0052..005a). It constructs
`FpD` selector 9 and calls `run` (005c..0070). `FpD.run` selector 9 begins
at 0768: it reads the first child at index zero and its tag, records diagnostic
metadata by stanza ID, then directly invokes `0yO.A01` at 07e2..07e8 when
the handler's A09 executor is null. With an executor it schedules `Fpc` selector
3 (07f2..0804). **Unknown:** that alternate runnable's full body, actual message
code chosen by the upstream group parser, and current executor/feature state.
This extends the previously confirmed application-before-ACK trace without
claiming every upstream route is now recovered.

`CmG.A02` supplies class `notification`, null explicit from, null failure reason
and null default type to `CmG.A00` (0000..0016). `A00` therefore reads typed
`from` from the incoming stanza (0000..0014), required `id` (0014..0020),
typed `participant` (0020..0030), and `type` with the supplied null fallback
(0030..003c). These become CSu A02/A08/A01/A09 respectively; class becomes
A06 (0046..005a). CSu.A00 forwards these fields to Cb1's constructor
(0012..004a). A missing type is not manufactured as `w:gp2`.

**Confirmed/static distinction:** this notification wrapper does not read
`recipient`, `category` or `edit`. The separate `CmG.A03` receipt wrapper reads
those attributes, supplies class `receipt` and default type `delivery`, then
writes CSu A03/A05/A07. The common Cp2 ACK writer's ability to serialize these
fields does not prove that notifications echo them. Do not copy all root
attributes into a future group notification ACK. Exact Cb1 constructor search
found one caller, CSu.A00 (classes7.dex invoke offset 0x5b6174); CmG.A02 has
three callers, 0yO.BFC, 1RV.A06 and D34.B38. The latter two are not traced here.

**Confirmed/static normal control flow:** in `0yv.A09`, v6 is initialized to
zero at 11a6..11a8 before the fallback tag chain. A reverse normal-edge
predecessor traversal from the groups_dirty selector at 2912 visited 119
instructions and found that initialization as the sole reaching v6 definition.
The traversal uses instruction byte starts/ends, signed relative jumps in
code units (target = start + 2 * signed displacement), conditional fallthrough,
switch case/default targets, no fallthrough after return/throw/payload, and
stops a path at its first v6 destination write. It excludes exception edges;
exception-handler coverage is **unknown**, not a claim about all execution.

Each non-null group `jid` is paired with Integer.valueOf(v6) at 2976..2988;
a missing jid logs and skips (2966..2976). After iteration, 6548..6572 creates
an empty processed set, context 8lX.A05 (dirty-truncatable), null maximum rounds,
initial round v6=0, and params=3, then queues FetchTruncatedGroupsJob. The integer
in each pair is confirmed zero on this path; its semantic meaning remains
**unknown**, so it must not be described as a reason code. Static construction
also queues an empty list if all child JIDs are absent; subsequent job empty-list
behavior has not been established. No JID-validation requirement follows merely
from this raw string extraction.

**Negative search results:** 0zH.A05 is a message-class metadata producer,
not the notification wrapper. 12s.A01 constructs an outgoing location notification,
not the group receive parser. 0h8.A02 normalizes primary DeviceJid addresses in
existing Cb1 metadata; it is not the initial incoming stanza parser. These scoped
methods were inspected after exact CSu A06/A02 field-writer searches (31/34
write sites respectively). Other sites and the complete upstream dispatch remain
**unknown**. The needed runtime work is still durable group-refresh scheduling,
correlated batch response application and supported notification acknowledgement.
No account store was opened, request sent, identity changed or saved message
replayed in this research change.

Validation: all five OpenAPI checks, generated CLI reference, whitespace and
repository hygiene passed. No runtime behavior changed or live validation occurred.


## Apply queued replies during receiving (2026-10-07)

**Confirmed/local bug:** `connection::drive` consumed IQ replies after
`actions::record_reply` without invoking group projection. The only production
caller of `groups::ingest` was CLI `group list`, so the receive session could
report a settled action while snapshots/events remained absent until inspection.
The socket path now projects the selected newly settled group action immediately.
This uses the already documented parser and atomic snapshot/event/once-only commit.

**Confirmed/static motivation:** APK **2.26.37.71**, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`,
`8lQ.A01` separates truncated and full results, and `8lQ.A00` invokes
`0yw.A0U` at 0184..018a for full state.
[Existing application evidence](group-refresh-application-evidence.txt) establishes
callback-driven application, not complete equivalence to our subset snapshot.
This change adds no new wire fields, requests or guessed APK response semantics.

**Confirmed/local durability:** action settlement atomically creates an encrypted
`groups-pending-ingestion:<action-id>` boolean marker only for the ten supported
group action kinds. Projection atomically removes that pending marker with the
snapshot/events and `groups-ingested:<action-id>` once-only marker. An interrupted
projection can be recovered at the next session's start. Already consumed markers
are cleared without reapplication. Startup scans pending markers created by this
settlement behavior; it does not backfill the account's historical settled actions.
No sent action is requeued, and original query/request IDs remain unchanged.

Truncated or otherwise invalid group replies retain their encrypted saved response
and pending marker. The session logs the secret-free group validation reason and
continues receiving; a rejected snapshot does not block another group's projection.
Storage or other unexpected errors still stop the session. `group list` retains
its explicit diagnostic behavior for historical unsupported replies, and also
clears a session pending marker when it successfully applies the same action.
The local marker is a recovery mechanism, not an APK field or automatic refresh
request. `actions` inspects settlement, `group list` inspects supported snapshots,
and `events --summary` inspects their durable journal entries.

**Confirmed/offline tests:** injected receive link sends a queued info IQ, accepts
a synthetic full reply, and verifies that snapshot/member state exists before any
CLI ingestion. Calling ingest afterward returns zero, and the query is never
reserved again. A store reopen between settlement and projection verifies one
recovery despite a separate truncated response, repeat recovery returns zero,
and the truncated reply remains saved/pending. Existing transaction-abort tests
for snapshot, invite and leave now also verify pending-marker deletion rolls back
and that CLI ingestion clears it. Reproduce with `cargo test --locked
-p whatsapp-api --all-features session_pending_projection`,
`settled_group_reply_updates_snapshot`, and
`ingestion_snapshot_invite_leave_and_marker_rollback_together` as filters.

**Observed/live:** one new group-info action for the already configured group
was queued after inspecting the action/chat outboxes: zero queued actions and zero
pending chat intents, with one previously sent two-factor action left unresolved.
A bounded 30-second `listen` session using the existing authenticated-receive
configuration and no send-outbox flag exited zero. The selected action settled
`ok` with no error code, with a saved group element. The four-member snapshot's
updated_at fell inside that window (12.37 seconds after local queueing), and
subsequent `group list` reported zero actions left to apply. This establishes
automatic supported snapshot projection for this live info reply, not just IQ
acceptance. Two saved groups were inspectable; no queued actions remained. The
previously sent two-factor action remained sent; no chat intent was transmitted.

Private evidence is retained in ignored, mode-0600 files under `lab/accounts/l/`:
`group-session-preflight-actions.json`, `group-session-preflight-outbox.json`,
`group-session-actions-queued.json`, `group-session-query-id.txt`,
`group-session-live.log`, `group-session-actions-after.json`,
`group-session-selected-action.log`, `group-session-list-after.log`, and
`group-session-snapshots-after.json`. Reusing the saved ID is inspection only;
do not create another action to repeat this completed validation. No identity,
key, configuration or historical account migration was performed.

**Confirmed/local tooling correction:** default-feature CLI checks replaced
the target/debug binary, so the first post-session inspection lacked experimental
commands. Rebuilding with `cargo build --locked -p whatsapp-cli --features
experimental-transport` restored inspection; the same completed action was
inspected without a second live connection/query.

**Unknown:** live interruption/recovery and truncated automatic projection have
only offline fixtures. Unsolicited w:gp2 groups_dirty scheduling, batch response
handling, notification ACKs and full APK metadata application remain unfinished.

Validation: 575 workspace/all-feature tests, 24 default CLI tests, strict
workspace/all-target/all-feature Clippy, warning-free Rustdoc, CLI reference
regeneration and formatting passed. Bounded live snapshot projection passed;
unsolicited group notification completion remains open.

Final OpenAPI checks (five), staged whitespace and repository hygiene
(399 local links) also passed.


## Batch partition and bounded follow-up rounds (2026-10-07)

**Confirmed/static**, APK **2.26.37.71**, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
[Partition, raw bytes and executor evidence](group-refresh-partition-evidence.txt)
resolves two gaps in the earlier dirty refresh trace. No live batch request was
sent, and no saved account was opened.

**Confirmed tooling limitation and correction:** xtask already named add-int
(opcode 0x90) and knew its two-code-unit width, but its 23x operand formatter
covered only opcode 0xa0 among binary operations. `FetchTruncatedGroupsJob.A0G`
00fe..0102 consequently printed add-int without registers. The formatter now
covers the existing-width range 0x90..0xaf, preserving all three unsigned register
bytes; mnemonic coverage remains unchanged, and unknown names remain unknown.

Three independent groupsToFetch field references anchor the method instruction
base to classes6.dex 0x673d44: 0x673e02 minus 0xbe, 0x6740ae minus 0x36a, and
0x6741e6 minus 0x4a2. Reading APK ZIP classes6.dex at base + 0xfe gives
`90 01 04 02 37 91 0d 00`: add-int v1,v4,v2, followed by if-le v1,v9,+0xd.
The literal fixture verifies operands, comparison displacement, next instruction
offset and width independently of the formatter. Unsigned high-register fixtures
cover all binary opcodes in that format; every truncated literal prefix is also
decoded without panic. Reproduce with `cargo test --locked -p xtask
decodes_group_fetch_partition_sum_registers`, then re-dump the job's A0G method.

**Confirmed/static partition rule:** A0G 00be..014c walks (JID, integer) pairs,
accumulating that integer in v4. With nonzero accumulated v4, it compares the
prospective sum v4+v2 to the derived participant budget v9. A strictly larger sum
flushes the current list and starts a new list containing the current pair; the
branch at 011a jumps to 00dc, resetting v4 to zero; it does not add that
inserted pair's estimate to the new accumulator. Otherwise it appends and adds
v2. The final nonempty list is appended. Do not silently substitute conventional
packing that counts the new first pair in v4: the bytecode's reset differs, and
its rationale is **unknown**. For example, estimates 7000/4000/7000 with budget
10000 produce lists [7000] and [4000,7000] in this loop despite the latter's
mathematical sum being 11000. This is a static trace example, not an assertion
of live limits or a server bug. 6ak.A1I writes the current pair into the supplied
one-element array and passes it to 01d.A06, which constructs an ArrayList through
a 0Kr collection wrapper. Complete 0Kr internals remain **unknown**.

0C6.A1F copies a multi-element Collection into an ArrayList and preserves the
sole entry of a singleton List; its empty branch returns the empty singleton.
For the ArrayList produced by this job, it does not reverse the partition list.
0C6.A0u checks isEmpty, returns get(0), and throws NoSuchElementException with
`List is empty.` when empty. The job therefore selects the first partition,
not all partitions at once. Non-Collection fallback conversion in A1F remains
untraced and is not needed for this concrete ArrayList path. A groupsToFetch
input that produces no partition reaches that empty-list throw; the earlier
static dirty extractor's empty input does not imply a valid empty wire query.
There is no demonstrated fixed group-count batching cap in this loop. Zero initial
values do not hit the nonzero-sum split predicate. The
integer is used as a participant-cost estimate; complete producer/value semantics
remain incomplete beyond the traced dirty zero and truncated size inputs.

**Confirmed/static remaining work:** 036a..03b8 removes original pairs whose
JIDs occur in the current processed collection. For each remaining pair it looks
up the result's pending size map and uses 8kV.A06 with the old value as fallback
(03d4..0404). 8kV.A06 returns Number.intValue when non-null and the supplied
fallback otherwise; it is replacement, not a maximum or increment.

When maxNumberOfRounds is null (0404..040c), 04a2..04f4 sums the current job's
input integers, performs Java integer division by 10,000, adds one, multiplies
that value as double by literal 1.15 (0x3ff2666666666666), narrows to int, then
adds one. For nonnegative nonoverflowing estimates, the bound is
`int((sum / 10000 + 1) * 1.15) + 1`, with integer division inside the brackets.
The source performs 32-bit arithmetic; this expression is not a claim about
unchecked mathematical sums or malformed negative estimates.

If remaining work is nonempty and current round is less than that bound
(0420..0436), it queues a new job with round+1, the bound explicitly boxed,
remaining pairs, processed-set union and unchanged params (0474..04a0).
An initial all-zero dirty list therefore computes bound 2 and can schedule
rounds 1 and 2 after round 0, subject to the intervening outcomes and completion
branches. This is a static upper-bound derivation, not proof of three live
requests. Error/rate-limit
handling and some collection/processed-set helpers remain **unknown**. The
recovered rule can guide implementation; automatic dirty batch scheduling is
still unfinished.

**Confirmed/static alternate executor:** Fpc.run selector 3 at 0072..009a
loads the base handler, incoming stanza, Cb1 metadata, child tag and message
code, then calls 0yO.A01 at 0092..0098. This resolves the alternate runnable
body left unknown in the prior producer trace: both direct and scheduled paths
reach the same already documented application-before-ACK method. Upstream group
message-code assignment and active executor/feature values remain **unknown**.

Validation: 576 workspace/all-feature tests, 24 default CLI tests, strict
workspace/all-target/all-feature Clippy, warning-free Rustdoc, generated CLI
reference, five OpenAPI checks, formatting and repository hygiene passed.
Client wire behavior is unchanged by this disassembler/research change.


## Classic batch queue and complete response projection (2026-10-07)

**Confirmed/static request**, APK **2.26.37.71**, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
[Existing serializer evidence](group-refresh-request-evidence.txt) anchors
EJy constructor selector 4 at 0144..0214 and 9QE selector 11: IQ to g.us,
xmlns w:g2, type get, query context per_group_dirty_recovery and group children
with jid. `groups::queue_refresh` emits that classic shape through the existing
durable one-shot action queue. `whatsapp-cli group refresh --chat <group-jid>
--chat <another-group-jid>` is the offline operator entry point; an authenticated
session transmits it once. Inputs must be distinct concrete group identities
and number one to 256. New batch targets also follow the pinned43.72
[concrete group admission](#prospective-native-batch-group-admission-2026-11-07),
including its modern/legacy length and leading-digit rules. That256-group
ceiling is explicitly **local**, not an APK/server limit; no APK memory/partition/
round policy is silently approximated by it.

**Confirmed/local complete-result application:** group-refresh is the eleventh
supported group action kind. Settlement uses the existing pending projection
marker, and session receiving/startup recovery applies full results.
[Response evidence](group-refresh-response-evidence.txt) identifies groups/group
with AZM selector 15. Our implementation supports a single groups container whose
complete group snapshots correspond exactly once to every original query JID.
It rejects missing/extra/duplicate/unexpected identities, unsupported children,
truncated flags and group-level error attributes/children, validating the full
batch before writing. All full snapshots, events, once-only marker and pending
marker removal share the existing transaction. Refused IQ outcomes follow the
action queue's existing saved-error behavior without projecting snapshots.

**Local limitation, not a server rule:** the APK recognizes a wider full/truncated/
forbidden/not-exist union and can apply supported full results while scheduling
remaining work. This intermediate complete-result path rejects the whole partial
batch instead. It preserves all prior state and the encrypted reply/pending marker,
with a diagnostic, rather than inventing group deletion or dropping a size-only
result. Mixed-union projection, bounded subsequent rounds and unsolicited
groups_dirty scheduling/ACK remain required follow-up work. No resend, implicit
new request ID, MEX feature guess or blanket notification acknowledgement occurs.

`actions --show <action-id>` inspects the saved batch request/reply; `group list`
inspects resulting snapshots and exposes rejected historical ingestion. API
contract `/v1/groups/refresh` is CLI-only, x-live false for offline queueing; no
HTTP route was added. Existing listen performs the explicitly authorized network
transmission.

**Confirmed/offline fixtures:** literal serializer vocabulary comes from the
APK constructors, with synthetic IDs/subjects. Two-group full results produce
two subject events in one commit. Truncated second result, missing/duplicate/
unexpected identities and an error-bearing result preserve both prior snapshots
including update timestamps and event count; the reply and pending marker stay
inspectable. Repeat complete ingestion is zero and reserve_pending yields no
replayed query. Empty, duplicate, server-only and non-group inputs reject before
queueing. Reproduce with `cargo test --locked -p whatsapp-api --all-features
batch_refresh_applies_only_complete_correlated_snapshots_atomically`. The error
fixture is a local unsupported-shape guard, not proof of a specific APK error code.


**Observed/live complete batch:** after preflight showed zero queued actions and
zero eligible chat intents, one two-group refresh was queued for the two existing
stored groups. The existing authenticated-receive configuration and saved identity
were reused in a bounded 30-second listen session without --send-outbox. It exited
zero. The action settled ok with no error code; its encrypted saved reply contained
one groups container and two group elements. Both matching snapshots updated
within that receive window, with member counts one and four. Subsequent group list
applied zero actions, confirming automatic projection rather than deferred CLI
application. No queued actions remained; the existing unresolved two-factor action
remained sent. No chat intent was transmitted, local identity/key was reset, or
original send/request ID changed.

Private mode-0600 evidence is retained under ignored lab/accounts/l:
group-batch-preflight-actions.json, group-batch-preflight-outbox.json,
group-batch-queued-actions.json, group-batch-action-id.txt, group-batch-live.log,
group-batch-actions-after.json, group-batch-selected-action.log,
group-batch-list-after.log and group-batch-snapshots-after.json. Inspect the saved
ID; do not queue a fresh action merely to repeat this completed validation.
The live CLI executable was copied to a temporary local path after the explicit
experimental build so concurrent default-feature tests could not replace the
binary used for this test/inspection. No private fixture or account data is
committed. Live mixed/error/truncated batch projection remains **unverified**.

Validation: 577 workspace/all-feature tests, 24 default CLI tests, strict
workspace/all-target/all-feature Clippy, warning-free Rustdoc, generated CLI
reference, five OpenAPI checks, formatting and repository hygiene passed.

Final staged whitespace and repository hygiene (407 local links) passed.


## Mixed batch projection and outcome inspection (2026-10-07)

**Confirmed/static**, APK **2.26.37.71**, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
[Union validators and constructor mapping](group-refresh-union-evidence.txt)
extend the earlier AZM/Aov trace. AXA.AAK requires group, selects id through
8kU.A1V, bounds that string with 10/50 and requires error exactly 403
(0058..0092), constructing 9PO (0092..009c). AXB follows the same structure
with error exactly 404. 9PO's constructor puts id in A02 and code in A01; its
already traced A74 puts them in the per-group error map. This establishes
GroupForbidden/GroupNotExist classification, not deletion or retry authority.
Complete string-length/JID validation equivalence remains unfinished.

AX9.AAK requires id, then primitive-long size (0058..0094) with lower bound
from 3c8.A0k (boxed zero) and upper bound 0x4e1f=19999, then exact text
truncated=true (0098..00c2), constructing 9PN. It is not optional-size parsing
in this generated union validator. The separately documented ADs converter's
size fallback does not prove an absent size is accepted by AX9. Full AZK
validation is large and remains incompletely traced; no equivalence claim is
made from its eventual 9PP construction.

**Confirmed/local correction:** the c3ea9d0 batch implementation refused all
mixed results, so a valid full group could not update beside a supported
truncated/error group. The current parser first validates complete request
correlation for the whole batch, then classifies each supported item. It commits
full snapshots and their events, plus an encrypted RefreshOutcome and once-only
projection markers, in one transaction. Recognized 403/404 items increment
forbidden/not_found counts and preserve any existing snapshot. Exact lowercase
truncated=true requires an explicit decimal integer size in 0..19999; its JID/size is
stored in the outcome rather than replacing membership. Missing/invalid/negative/
out-of-range sizes, unknown error codes, child-error shapes and missing/extra/
duplicate/unexpected identities still reject the whole batch without changes.
This stricter correlation guard is **local**, not an asserted APK requirement.

`group-refresh-result:<action-id>` stores the outcome beside the authenticated
saved reply. Its full/truncated/error counts describe projection, independently
of actions' outer IQ status (a result containing group@error can settle ok).
`groups::refresh_outcome` exposes the saved typed result offline.
`whatsapp-cli group refresh-status --id <action-id>` prints only aggregate counts
and automatic_follow_up=false; JSON prints null when no report is saved. It
prints no group JIDs or truncated size values. `actions --show` retains the
existing masked request/reply inspection. A missing report does not mean success:
inspect actions to distinguish pending, refused, unapplied or a historical batch
consumed before report storage was introduced. No old marker is removed and no
historical snapshot is backfilled to manufacture an outcome.

**Confirmed/offline:** a synthetic four-group batch carries full, truncated size
19999, forbidden 403 and not-found 404 results. An injected transaction abort
rolls back the full subject/event and report; successful projection/reopen retains
counts 1/1/1/1, updates only the full snapshot, emits exactly one subject event,
and repeats consume zero without sending. Boundary fixtures accept sizes 0 and
19999 and reject absent/-1/20000/nonnumeric sizes. The saved raw reply remains
unchanged. Existing rejection fixtures now use unknown error 500; supported 403
is no longer described as an unsupported batch variant.

**Unknown/live and remaining work:** no live mixed/error/truncated batch has
been received for this change. The previous live two-full-group result does not
prove those variants or report persistence. No live request was repeated or saved
account opened. Supported truncated work is durable in the outcome, but bounded
follow-up scheduling, complete full-union metadata, root rate-limit/wait handling
and automatic groups_dirty notification scheduling/ACK remain unfinished.
The outcome is a projection report, not proof refresh completed for every group.

Validation: 579 workspace/all-feature tests, 24 default CLI tests, strict
workspace/all-target/all-feature Clippy, warning-free Rustdoc, regenerated CLI
reference, five OpenAPI checks, formatting and repository hygiene passed.
The first workspace run caught a stale CLI reference after the help wording
changed; regeneration and a complete workspace rerun passed. No live mixed
validation occurred.

## Opt-in bounded refresh continuation (2026-10-07)

**Confirmed static:** APK 2.26.37.71 (SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`)
job A0G `036a..03b8` retains unprocessed inputs in original order,
`0420..0436` requires nonempty pending work and a round below its bound, and
`04a2..04f4` derives bound 2 for initial zero estimates. See
[group-refresh-partition-evidence.txt](group-refresh-partition-evidence.txt).
EJy selector 4 and enum 8lX.A05 select
`per_group_dirty_recovery_truncatable`; the default manual context stays
`per_group_dirty_recovery`.

**Implemented, offline tested:** `group refresh --chat <group-jid> --follow-up`
(or `groups::queue_refresh_follow_up`) explicitly opts into rounds 0, 1 and 2.
Supported correlated results create at most one distinct next read action per
round. The projection, journal events, report, continuation context and child
queue insertion commit together. A transaction abort leaves no child; committed
projection cannot create another child when recovered or inspected after restart.
Unanswered/sent actions are never replayed. Refusals and unsupported results
create no continuation. Full and recognized 403/404 groups leave the pending set;
this conservative terminal handling does not claim the APK error/wait helper has
been fully traced.

Pending ordering comes from the original request, followed by its unsent inputs,
not the reply's order. Returned truncated sizes replace the selected estimates.
Only the first partition is queried per round. **Local policy:** budget 10000
uses the APK floor, rather than inventing its runtime heap or unknown feature
187b cap. The first group may itself exceed the budget, as in the APK branch.
This is not a server limit or proof of identical APK partitioning at runtime.

`group refresh-status --id <action-id>` reports counts plus
`automatic_follow_up`, `round`, `next_action`, `pending` and `exhausted`.
`next_action` means queued, not sent or completed; inspect that ID separately.
At round 2 pending inputs remain encrypted and `exhausted=true` stops the chain.
The command prints no group identities or estimates. Older reports default
missing continuation metadata; pending counts for old noncontinuing reports
are reconstructed from their saved truncated inputs without writes. Completed historical markers are never removed
or backfilled to produce new requests.

**Unknown/unverified:** live truncated continuation, current APK memory/feature
selection, automatic `groups_dirty` scheduling/ACK, MEX, the APK error/rate-limit
helper branches and full metadata reconciliation remain open. No live query was
repeated for this change. Tests cover reversed response ordering, partition
carry-forward, rollback, encrypted-store reopen, once-only projection, bounds,
recognized terminal exclusions and refusal/uncertain non-replay.

## Automatic supported dirty notifications (2026-10-07)

**Confirmed static:** APK 2.26.37.71 SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`:
Fbq labels `w:gp2`; ADw.A0G selects notification/type w:gp2;
0yv.A09 `2912..2990` reads groups_dirty/group@jid, skipping null JIDs,
and `6548..6572` queues the zero-estimate, round-zero truncatable job.
0yO.A01 applies before acknowledgment. CmG.A02/A00 extracts
from/id/type/participant; Cp2.A05 emits the corresponding ACK fields.
[Notification shape](group-notification-evidence.txt) and
[metadata/application evidence](group-notification-input-evidence.txt) are
existing scoped traces; no new upstream message-code/feature claim is made.

**Implemented, offline tested:** authenticated `listen` captures the incoming
node first, then `groups::handle_dirty_notification` supports exactly one
`groups_dirty` root child. It atomically queues the existing bounded refresh
pipeline and an encrypted deduplication marker scoped by source/notification ID.
Only after commit does it return `ack` with to/id/class=notification/type=w:gp2
and optional participant. It deliberately does not echo recipient/category/edit,
which the APK notification wrapper does not read. ACK writes may repeat when
the same supported notification is redelivered; its group query never duplicates.
A reused source/ID with changed supported group ordering or participant refuses
without ACK. Extra unrelated root attributes are not part of that comparison.

**Local restrictions, not server requirements:** nonempty ID <=128 bytes,
parseable source/optional participant, one to 256 listed nodes, only group nodes,
concrete unique non-device group JIDs. Missing jid nodes are skipped as in the
APK. Invalid/unsupported or empty remaining lists stay captured without ACK and
produce a redacted reason. The APK can create an empty job that subsequently
throws; we do not manufacture a bare all-groups query. Storage failures propagate
and stop receiving. The local deduplication/strict validation policies do not
claim identical APK redelivery semantics.

`actions` exposes the `refresh dirty groups` queued intent. Its ID is accepted
by `group refresh-status`; bounded reports and subsequent child IDs use the
same inspection path. Protocol reads queue even without `--send-outbox`.
The injected-link test cuts the ACK socket write after inspecting the committed
queued action, reconnects, sends that original unsent query once, redelivers the
notification, then completes projection without CLI ingestion. Separate encrypted
store reopen tests prove an already-sent query is not replayed after duplicate
notification delivery. Unsupported-shape and conflicting-input tests create no
new action. This is offline fault injection, not live or process-kill proof.

**Unknown/unverified:** full group notifications, MEX/feature selection, APK
error/wait helpers and complete metadata reconciliation remain open. Static and
offline implementation checks opened no account or network connection; the
subsequent bounded live result below establishes only the supported full-result
dirty path.

**Negative test finding:** our generic JID parser accepts bare server names, so
`bad` is not a malformed-JID fixture. The invalid-participant test uses an invalid
device suffix instead. This does not add a participant subclass restriction beyond
the APK wrapper's generic typed JID extraction.

**Observed live (2026-10-07):** one bounded 45-second canonical authenticated
receive session started with zero queued actions and zero chat intents. Login and
activation succeeded; two w:gp2 incoming notification log lines were recorded.
One new `refresh dirty groups` action settled `ok` and its saved projection report
showed automatic_follow_up=true, round=0, complete=1, truncated=0, forbidden=0,
not_found=0, pending=0, next_action=null, exhausted=false. Thus one supported
notification triggered a correlated query and full in-session projection without
manual queueing or CLI ingestion. Notification ACK socket writing did not fail
in the clean session; this is not a separate server confirmation of the ACK.
Do not infer that both w:gp2 lines were supported dirty notifications or that
live deduplication was exercised. No incoming user message was logged. The
previously unresolved two-factor action stayed sent. No outgoing chat was sent,
identity/key/request config changed, or completed query repeated.

Private evidence remains ignored with mode 0600:
`lab/accounts/l/dirty-preflight-actions.json`, `dirty-preflight-outbox.json`,
`group-dirty-live.log`, `group-dirty-actions-after.json`, `group-dirty-report-0.json`.
Live truncated continuation, duplicate/conflicting notification inputs and ACK
failure recovery remain unverified; their tests are offline. This observation
supersedes only the earlier lack of live supported-dirty input/query projection.

Validation: 586 workspace/all-feature tests, 24 default CLI tests, strict
workspace/all-target/all-feature Clippy, warning-free Rustdoc, regenerated CLI
reference, all five OpenAPI checks, formatting and whitespace passed. Initial
invalid-JID test fixture failure was corrected as explained above; the full
workspace rerun passed.

## Subject notification freshness research (2026-10-07)

**Confirmed static:** APK 2.26.37.71 SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
[Scoped regenerated evidence](group-subject-freshness-evidence.txt) traces
0yv.A09 subject/s_t/s_o/s_o_pn at 102c..1096 and the freshness branch at
4484..44b8. It reads a separate 118 cache backed by group_notification_version,
not the ordinary full-group snapshot. 117.A01 writes the supplied timestamp to
subject_timestamp (0026..003e), updates/inserts that version row, then schedules
Q4N selector 16 after the transaction. Its cache invalidation runnable was initially untraced; the follow-up below resolves it.
118.A00 queries that table, creates zero defaults when absent, and caches the
four-version value. PaC.<init> stores the first long (subject_timestamp from
118.A00) in A03 at 0006..000a, confirming the field compared by 0yv.A09.
**Refuted shortcut:** ordinary snapshot s_t alone is not
shown to be the APK's notification freshness state.

The branch skips when the cached version is strictly greater than the incoming
s_t; equality is allowed through. Parent/subgroup mismatches can queue explicit
participant_me_not_included_change_recovery (453c..455c). Normal handling also
has group-type branches, system-message writes and new_subject recovery
(4b00..4b14), so it must not be implemented as an unconditional subject overwrite.
The separate 0yw.A0B helper is parent propagation, not the main subject writer.
0yv.A05 calls 0yw.A0r only when a typed logical identity predicate passes and a
PN alias is present; the downstream mapping operation remains untraced. No
identity binding or pin replacement is justified by this partial alias trace.

**Unknown:** complete freshness cache population/invalidation, group-type enum
semantics, alias-map effects, system-message equivalence and relevant timestamp
units/overflow at the remaining arithmetic operations. Opcode 9d is multiplication
in [AOSP's bytecode specification](https://source.android.com/docs/core/runtime/dalvik-bytecode),
and the follow-up below verifies literal APK bytes before adding its mnemonic. Subject notification application
remains unimplemented; no saved account opened or live request sent for this trace.
The new release recipe makes these methods reproducible for future comparisons.


## Subject cache invalidation and timestamp decoding (2026-10-07)

**Confirmed static:** APK 2.26.37.71, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
[Cache lifecycle evidence](group-subject-cache-lifecycle-evidence.txt) closes the
post-commit path from `117.A01` 0096..00aa. Selector 16 is stored as `Q4N.$t`;
the constructor stores the second object argument (118) in A00 and first (group)
in A01. `Q4N.run` routes selector 16 to 000a; 000a..0020 casts those fields and
calls `118.A01(group, cache)`. That method synchronizes on the version map and
removes the group entry at 0006..000c. It invalidates the cached record rather
than replacing it. The next miss can use the already traced `118.A00` database
read. This connects the writer, runnable and reader without guessing a cache
update value.

`118.A02` 003a..0096 inserts all four supplied versions and initializes
participant_version to zero, under `INSERT_GROUP_NOTIFICATION_VERSION`
009a..00a8. For the `117.A01` update-miss path, subject retains the supplied
incoming timestamp while the other three arguments are zero. An existing row
update changes only subject_timestamp; it does not zero unrelated versions.
The insertion is now a seventh hash-pinned recipe topic with its own anchor
and Rust ownership path, so changes can appear in release comparison.

**Confirmed static arithmetic:** independent reading of DEX class/method/code
tables located `0yv.A09` literal extents in classes.dex: 03ea..03f2 at 0x7553de
loads 1000 into v90 then multiplies; 4572 at 0x759566 and 475a at 0x75974e
multiply by the incoming subject timestamp. Their later consumers use the
scaled value for subgroup subject_ts or message construction. The notification
cache writer still receives the original v5/v6 timestamp at 4824..482a.
The factor of 1000 is confirmed; interpreting the wire value as seconds and
those consumers as milliseconds is **inferred** pending their complete type
contracts. Division at 3ffa/0x758fee belongs to a different handler branch,
not proof of subject division.

The decoder now names the complete standard 23x binary family (90..af) using
[AOSP's opcode table](https://source.android.com/docs/core/runtime/dalvik-bytecode).
A regression fixture uses the independently extracted literal bytes, retains
register pairs/unsigned operand indices, and checks instruction boundaries.
This improves structural evidence, not arithmetic execution or a notification
handler. Unknown/native instructions outside this family stay visible.

**Unknown/unimplemented:** all other version writers, population after full
refresh, event/system-message parity, typed group branching, alias changes,
wire timestamp range/overflow policy and subject notification application.
No identity replacement, subject ACK, network request or saved-account access
was performed. Cache invalidation is now traced; full cache lifecycle is not.

The real before/after cached comparison found one added insertion topic, one
changed notification disassembly (new arithmetic names), and five unchanged
code topics. Manifest, inventory and tokens were unchanged; targets metadata
changed. Both sides have the same APK hash, so this is tooling/evidence expansion,
not an observed upstream behavior change.


## Complete-reply group classification and subject alias boundary (2026-10-07)

**Confirmed static:** APK 2.26.37.71 SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
[Classification and alias evidence](group-type-alias-evidence.txt) records
`ADs.A01` 0000..0064: parent child → 1, default_sub_group → 3,
general_chat → 6, linked_parent → 2, otherwise 0, in that precedence order.
`8kZ.A1Z` and `1xi.A1U` establish existence tests, not Boolean text/attributes.
`ADs.A0C` calls A01 at 0248..024e when constructing the complete group result;
truncated handling returns earlier. `ADs.A03` 0000..002a separately extracts
linked_parent@jid as a typed group identity. Its absence or invalidity does
not alter A01's presence-based classification.

Rust `GroupSnapshot` now persists `group_type` and `linked_parent` through the
shared complete-response parser, including direct info/fan-out and full batch
results. `group list --json` exposes both. Types serialize as ordinary, parent,
linked_subgroup, default_subgroup and general_chat. Historical encrypted rows
and invite-only stubs deserialize both fields as null: no old row is guessed
ordinary or rewritten just to infer classification. A fresh complete reply
with no type child establishes ordinary. Supported parent identities are
concrete non-device g.us JIDs; other parsed namespaces stay absent, an explicit
local supported-subset policy. No new type-change event or subject-notification
ACK/application is added. Tests cover mixed-tag precedence regardless of
order, false text, misleading attributes, invalid/missing parent identities,
truncated refusal and persistence alongside historical rows across reopen.

**Confirmed static alias producer:** `0yv.A05` conditionally passes logical
user→phone-user singletonMap to `0yw.A0r` (0014..0022). A0r delegates to
`17H.A03` (0010..0016), which copies to HashMap and calls `0Xw.A0P` (001c..002c).
A0P preserves ordered key/value pairs in 1VC and calls A0O (005c..0062).
A0O has message-store readiness and feature checks before mapping; it resolves
both JID row IDs, excludes nonpositive/equal pairs (0166..01a2), delegates
mapping storage to `0Xx.A02` in a transaction (0248..0264), updates map caches
through A04 (0284..0292), and schedules callbacks before commit (037c..03b6).
This establishes a contact JID mapping path. It does **not** establish Signal
identity-key replacement or ratchet selection. The previous untraced alias boundary advances
to `0Xx.A02`/`0Xw.A04` and callback bodies, which remain **unknown**.

**Negative distinction:** `CnI.A03` and `CoO.A02` write group types while
processing protobuf history data, with separate presence/overwrite branches.
They are not binary group-reply producers. Their values must not substitute
for A01's precedence. A full field-write scan found 21 sites for `0Ze.A04`
across constructors, caches, subgroup/history producers; only the selected
paths were read here. `0Fs.A0A` reads A04 or returns zero on cache miss; that
zero does not prove that an unclassified historical Rust snapshot is ordinary.
Full subject branching, cache population, history type merging and alias-map
side effects remain unfinished. Static work opened no saved account and made
no live request.

The API Group schema is corrected to the actual list JSON shape (`members`
with nullable `role`, wire timestamps, creator/invite and local updated_at),
replacing the earlier descriptive participants/admin/created_at shape that
was not serialized by this CLI. No HTTP route is claimed.

**Observed static remapping negative:** the new four-anchor classification topic
matched both ADs.A01 and AZK.AAK. Inspection of AZK.AAK found a broader group
schema reader referencing these same tags, not evidence of an identical
classification helper. The tool cannot choose from co-occurrence alone and
correctly reports ambiguous; proposal writing stays blocked for that topic.
The baseline's reviewed ADs.A01 selector remains exact/hash-pinned. Seven older
topics remain unique. Source/caller review is required when re-anchoring a new
release; no fallback to the old obfuscated class is justified.


**Observed live:** one bounded 30-second canonical authenticated receive session
followed a preflight with zero queued actions and zero chat intents. One new
info query for an already-stored group settled `ok`; its fresh complete reply
projected a four-member snapshot with group_type=ordinary and linked_parent=null.
The second, unqueried historical snapshot stayed group_type=null, demonstrating
that no classification was guessed from old storage. Clean session exit 0;
afterward zero queued actions/chat intents remained. The previously unresolved
two-factor action remained sent. No chat was queued/sent by this test, no request
identity/config was rotated, and no completed query was replayed. This verifies
ordinary complete-reply projection only: parent/default/general/linked types and
subject-notification handling are not live verified.

Private 0600 evidence stays ignored: lab/accounts/l/type-preflight-actions.json,
type-preflight-outbox-pending.json, type-preflight-groups.json,
type-before-listen-actions.json, type-info-queued.txt, type-info-selection.json,
group-type-live.log, type-after-actions.json, type-after-outbox.json,
and type-after-groups.json. The static remap proposal test also exited 1 and
created no file for the two-candidate ambiguity.

## Subject contact storage and alias transaction closure (2026-10-07)

**Confirmed static:** APK 2.26.37.71, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
[Subject storage evidence](group-subject-storage-evidence.txt) advances the
`0Y9.A0t` boundary. It fetches the contact, writes `0Da.A0b` (0074..007c),
then calls `0gt.A0V` and `0gq.A0E`. A0V explicitly writes that value as
`display_name`, along with `phone_label`, `is_whatsapp_user` and
`history_sync_initial_phash`, before calling A0S (0014..007a). A0S resolves
applicable user counterparts; A0D constructs `wa_contacts` / `jid IN (...)`,
delegates the update to `0gr.A02`, invokes `0WV.BIN` with the same values,
and marks/closes its transaction (0044..00a6). A0E invalidates a different
cached contact object and, for qualifying users, its counterpart entry.
It is cache invalidation, not the full event/message callback implementation.
`9R1.A0J`, `AzB.A0L`, `0gr.A02` and `0WV.BIN` remain **unknown** internally.

In `0yv.A09`, an existing contact whose helper-produced current name equals
the incoming value reaches 48ae..48ba without the changed-name write/system-
message construction, then reaches the subject version commit at 4824.
`0WD.A0L` delegates through A0X/A0D and extracts `1aT.A01`; A0D has
source-type/JID branches, substitution and empty-name fallback. Its A0E/A0C/A03
producers and source-type enum meanings remain **unknown**. Treating this as
an unconditional comparison with raw stored `display_name` is not established.
Changed names use 47ce..47d4 and distinct typed message
branches at 482c..48ae. A missing contact instead constructs/stores a new
group contact with `display_name`, a scaled timestamp string in `phone_label`,
and further initialized fields (48ba..4ab0), then requests `new_subject`
refresh (4b06..4b14). Parent/default-group propagation and system-message
types therefore cannot be replaced by an unconditional snapshot assignment.
Wire time-range/overflow behavior and complete system-message parity remain
**unknown/unimplemented**. No receive subject handler was added here.

[Alias transaction evidence](jid-map-transaction-evidence.txt) closes the
previous `0Xx.A02`/`0Xw.A04` boundary. A02 writes `lid_row_id=Azo.A01` and
`jid_row_id=Azo.A00` to `jid_map`, plus supplied `sort_id` or an incremented
maximum initialized from the table/JID IDs (0054..0158). It requests conflict
mode 5 at 00a8; the wrapper's exact SQLite behavior remains **unknown**.
Only inserts with result different from -1 enter the returned success list.
Independent literal DEX bytes `16 02 ff ff` at classes.dex A02+00ba establish
signed -1; the current disassembler's `#0xffff` is a bit-pattern rendering.
The success list controls subsequent cache changes and rollback cleanup.
A04 maps LID row ID to PN row ID and removes the reverse-map entry for that
PN (0006..002a), under the shared monitor. This is row-ID/contact mapping,
not a traced Signal key replacement.

**Confirmed constructor resolution:** A0O+0384 references classes.dex method
34865 with full `(Object,Object,Object,int)V` signature. Its definition is
classes3.dex method 22384 at 0x41ea54, assigning third argument→A00,
second→A01, first→A02. Three other constructors have identical `VLLLI`
shorties but different parameter types and field assignments; reading an
arbitrary shorty match would invert the receiver/maps. Selector 49 uses
`3RD.run`'s default 000a, outside cases 0..48, and compares old/new PN→LID
maps, reporting absent/equal/different via `22j.A0L` with distinct constants.
Those constants' application meaning and downstream listener bodies remain
**unknown**; equality does not establish key equality.

**Confirmed commit/rollback:** `0ZN.A04` registers Cpf selector 1;
`0ZN.A03` registers selector 2. `0Gy.A02` dispatches `Bb1` after successful
outer completion, whereas A01 dispatches `Bax` after rollback/failure. Cpf
Bb1 selector 1 and Bax selector 2 run the saved Runnable through `8kU.A1P`.
Thus the map-difference callback is registered before commit and runs after
successful completion; DNd selector 18 runs on rollback, iterates successful
rows and calls `0Xw.A07`, removing both affected cached directions. Cleanup
invalidates entries; it does not restore old values in memory. A new database
read can recover the committed prior mapping. Complete nested-transaction,
callback-exception and downstream notification behavior is not established.

Three new anchored recipe topics preserve the contact writer, ordered alias
producer and alias storage helper. All account state remains untouched;
these are static source findings, not live subject/alias validation or a new
HTTP/control capability. Rust subject application and alias side-effect parity
remain unfinished.

## Subject typed branches and signed timestamp contract (2026-10-07)

**Confirmed static:** APK 2.26.37.71 SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
[Selected source](group-subject-types-evidence.txt) and the new release topics
close three boundaries without claiming a completed receive handler.

`0hs.A09` 0000..000a directly calls `Long.parseLong` and returns the signed
long. Its error construction names the attribute and tag and throws B7l
(000a..0056). `0hs.A08` supplies a caller default only when an attribute is
absent; otherwise it invokes A09. The subject handler uses required A0L/A09
at 1044..1054, not the optional A08 default path. A0L 0000..004e returns
the attribute when present and constructs a required-attribute B7l error when
absent. There is no unsigned range
check in this parser. Negative values and the signed 64-bit boundaries are
accepted by Java parsing, while malformed/overflowing numbers do not yield a
parsed long. No separate subject acceptance/range or multiply-overflow policy
has been established. Existing Rust unsigned snapshot parsing is our supported
subset; it is not an APK/server requirement. Seconds-to-milliseconds use for
subject still has only the previously recorded factor-1000 evidence.

`0Fs.A0A` 0000..002e checks 0DE.A0m, loads the initialized chat map via A02,
and returns `0Ze.A04` when a row exists; otherwise it returns zero. A02's
047c..0488 selects database column `group_type`; 0aa4..0ab4 reads that column
with getInt and stores A04. The supplied type is persistent chat metadata,
not inferred from the subject string. The other cache initialization branches,
0DE predicate internals and complete database update lifecycle remain unknown.

`0yv.A09` reads that type at 4774..477c and distinguishes values 3 and 1
at 477c..478c. These agree with the separately traced default-subgroup/parent
reply values. Value 1 sets v19=1; value 3 keeps v8=1 and resolves the local
parent through 0a6.A06 at 4b28..4b40. Other types clear v8 and use null parent
at 4b44..4b4a. On a changed existing name, 47d4 branches on v19: the parent
path performs propagation and cache work and reaches the version commit;
the other path creates a system message. Value 3 uses BoJ and the literal
kind 0x6b at 4844, while the ordinary path uses Bo3 and kind 1 at 487a.
`1bh.<init>` writes its integer argument into A00 after initializing common
message fields. This ties the literals to system-message kinds, rather than
inventing an enum from allocation order. Same-shorty 1iz/Bo8 constructor
variants remain distinct; their complete signatures/dispatch are not resolved
by these listings. Message storage, parent propagation side effects, common
message-key formation and full subject event parity remain unfinished.

`Bo3.A0f/A0g` return its A00 subject; A0i/A0j replace it. Its separate A01
field is written by the main handler at 4898; the complete register provenance
and downstream readers are not traced, so its semantics remain unknown. `BoJ.A0x/A0y` store new/old parent information through
Aym.A1I, with selectors 1/4 and diagnostics requiring each to be set once.
Aym's list representation and complete system-message persistence are unknown.
No subject notification is acknowledged or applied by this change.

The fifteen-topic recipe adds the timestamp parser, cache getter, ordinary
message and parent message sources. The timestamp diagnostics initially matched
0hs.A06 (integer), 0hs.A09 (long), and 8lB.A0L (reference result); matching strings
alone was ambiguous. A checked `method_shorty: JLL` constraint selects the long
parser without reusing its old class name. Shorties collapse references to L,
so they do not prove full-signature or overload equivalence. The two string-free
helper topics still require manual review on the next APK release.

Validation of these research changes: cached comparison took 0.0227 seconds,
with four added topics, two signed-annotation-only changes and nine unchanged
code topics. The same APK core export remains byte-identical. The 20-file
430,619-byte group snapshot reproduces exactly. Remap finds thirteen unique and
two unanchored topics and exits 1 without writing a whole-recipe proposal.
A deliberately wrong VLL constraint rejects all three parser candidates with
no_matching_shorty and creates no proposal. Invalid parameter-void and shorty
without method configurations refuse before APK processing. These are offline
observations; no saved account opened or live request sent this turn.

## Subject-recovery MEX dispatch and local guard (2026-10-07)

**Confirmed static:** APK 2.26.37.71 SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`;
[source evidence](group-info-recovery-evidence.txt) preserves dispatch, arguments,
context translation, local guard and selector-0 callback excerpts. No live request
or saved-account access occurred in this trace.

`0yv.A09` invokes `0Xm.A0H` with reason new_subject and mode 2 for a new contact,
and participant_me_not_included_change_recovery/mode 2 for parent mismatch.
A0H constructs A9r with both boolean arguments false and calls A0F. Only modes
5/6 take its separate synchronized in-flight-set admission branch (0020..00b8);
its duplicate diagnostic is not evidence that every group lookup is deduplicated.
A9r.<init> stores reason=A01, mode=A00, first flag=A03 and second flag=A02.
The flags' complete downstream semantics remain unknown.

`0Xm.A0F` consults `8km.A02` before sending (0014..002c); refusal logs skip and
returns. It then records a separate A0G timestamp, and branches on 0DE.A0W:
qualifying interoperability JIDs schedule 3RD selector 39, while the normal
branch calls 0Xo.A02 and submits its returned request through 15s.A01, attaching
9Np selector 0 (009a..00d4). Predicate internals and the interoperability runnable
remain unknown. The normal branch is **MEX QueryGroupInfo**, not our current
classic IQ group-info builder. Static source does not justify labelling those
transports equivalent just because classic group queries have worked live.

`0Xo.A02` constructs group_jid/getRawString and query_context, operation
QueryGroupInfo, namespace whatsapp-android-mex and response class 2FU. A group
present in 0Xp.A00's set overrides the reason with
MISSING_PARTICIPANT_IDENTIFICATION; that set's population/lifecycle is unknown.
Otherwise its checked string switch translates:

| Input reason | MEX query_context |
| --- | --- |
| interactive | INTERACTIVE |
| lid_migration | LID_MIGRATION |
| new_subject | NEW_SUBJECT |
| ack_group_mismatch | ACK_GROUP_MISMATCH |
| send_failure | SEND_FAILURE |
| subgroup_conflict_recovery | SUB_GROUP_CONFLICT_RECOVERY |
| accept_invite_conflict_recovery | INVITE_CODE |
| phash | PHASH |
| participant_change_recovery | PARTICIPANT_CHANGE_RECOVERY |
| prefetch | PRE_FETCH |
| all other non-null reasons | UNKNOWN |

In particular, participant_me_not_included_change_recovery has no explicit
switch case and reaches UNKNOWN unless the set override applies. Full MEX envelope/document identifier, response schema,
transport serialization and a Rust implementation remain **unknown/unimplemented**.

`8km.A02` synchronizes on its owner and uses SystemClock.elapsedRealtime, with
literal 0xea60 (60,000 milliseconds). Existing per-group timestamp+60,000 greater
than now returns false; equality/expiry permits admission and records now.
6al.A1R 0000..0010 boxes the supplied long and puts it in the supplied map
under the supplied group, closing that write rather than inferring it from
the caller alone. Feature
0x6f63 gates pruning expired map entries, not the actual duplicate/time check.
This is an APK-local monotonic-time guard, **not a server-directed cooldown**.
Clock overflow/boot lifecycle and complete map initialization
remain unknown.

9Np's constructor stores selector, group, A9r and owner. Selector 0 success casts
2FU, calls 0Xm.A02 cleanup, gates projection on 0yw.A0x, then passes 0Xo.A03's
conversion to 0yw.A0X (0aec..0b42). The error path extracts a numeric code,
performs cleanup, treats 0x1ad (429) specially by updating the separate A0G time,
and schedules Ahb selector 11 with the error code. The cleanup, result conversion,
Ahb behavior and server wait interpretation remain untraced. This does not
establish a retry duration or authorize replaying uncertain requests.

Five new release topics preserve recovery dispatch, common dispatch, context
construction, rate guard and argument storage with Rust ownership paths. The
string-free guard/constructor need manual relocation, just like earlier helper
topics. Callback excerpts are partial, not a complete port of every 9Np branch.

The expanded group recipe now has twenty topics (25 files/448,127 bytes), with
sixteen unique remaps and four unanchored helpers. A cached same-APK comparison
completed in 0.0204 seconds: five new topics, fifteen unchanged. These are source
coverage additions, not five upstream protocol changes. The release report
preserves unmatched helpers rather than inventing anchors or type meanings.


## Participant cache and versioned hashes (2026-10-07)

**Confirmed static, APK 2.26.37.71**, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
The selected methods are preserved in the [versioned MEX bundle](apk/2.26.37.71-mex/targets.json).
This follows the previously traced `0bA.A0i` delegation through `1jL.A04`,
`290.A02` and `1jL.A0U`. They update member caches and alias ordering;
**this trace does not establish a database transaction**.

`1jL.A04` checks the first LID-like primary (`0DE.A0Z`): mode A00 == 0 and
non-incognito group predicate produce the diagnostic “trying to add a lid
participant when is not an incognito CAG” through `0AH.A0g`, then the normal
path calls A0T. There is no explicit refusal/throw branch here; the logger's
internals are not established. The previously selected `0yw.A00` reconciliation
sets cache mode to 2, so this guard does not justify rejecting all LID additions.
A0T copies stored A07 device keys into an immutable set and forwards metadata
to A00 with refresh false; it finally refreshes even an empty addition batch.

`1jL.A00` looks up an existing row through A0G(primary, false). Existing rows
receive role, flag, join timestamp, string and A03 updates; A02 history changes
only when incoming history is nonnull. **Existing A07 device collections are
preserved**, whereas a new `1uU` receives the supplied device set. PN predicates
route new rows to A0B; other accepted LID-like/interop/bot types route to A0A
with mode-dependent bot behavior. Mode-zero bot construction can return an
uncached row. `0DE.A0P` accepts numeric types 26/27, null false.

A0G routes LID-like/interop values to A0A, bots there when mode != 0 or its
boolean argument is true, and otherwise to A0B; null returns null. A01 removes
PN rows from A0B and other rows from A0A, decrementing the bot counter on an
actual bot removal. A0U batches removals and refreshes once if any row changed.
A0R calls A05, then refreshes user hashes under a separate A09 monitor. A05
refreshes device hashes and related caches under A0G's monitor. Separate locks
and delegation order do not prove atomic durable group application.

A0R/A02 hash raw **user keys**: A0B is the PN namespace, A0A is the other
namespace. This resolves the earlier uncertainty over whether these maps were
device-keyed. A0N/A0O instead collect DeviceJids from each stored row's A07
values (`1uU.A00`), extracting `1tn.A03` into a HashSet. Hash collection input
and membership selection are separate stages.

`290.A02` obtains PN/LID mappings through `0Xw.A0K` and synchronizes available
counterpart ordering. `2l0.A00` reads the ordinal from `28z`'s ConcurrentHashMap;
`28z.A00` puts a boxed integer there. These are cache ordinal reads/writes,
not demonstrated database writes. The complete lifecycle/meaning remains
unknown; [exact helper evidence](mex-member-alias-order-evidence.txt) is preserved.

| Version | Selected source | Rendering and digest |
| --- | --- | --- |
| 1 | `1jL.A02` | Raw strings, SHA-1 |
| 2 | `AzR.A03`, feature 0x415b false | `user.0:device@server`, SHA-256 |
| 3 | `AzR.A03`, feature 0x415b true | `user:device@server`, SHA-256 |

All three sort by Java String natural **UTF-16** order, concatenate without
separators, retain the first six digest bytes and use standard Base64 without
wrapping, prefixed by the version and colon. AzR's V2 branch writes literal
agent zero; it does not render the input's agent. V3 delegates to
`DeviceJid.getRawStringWithNoAgent`, which still writes device zero explicitly.
`Ayj.A19` names SHA-256 and A18 uses Base64 flag 2. The collection hash does
not deduplicate rendered strings: distinct agent-qualified device objects may
render identically. APK caller HashSet construction is a separate operation.

**Observed implementation correction:** prior Rust V1 sorted UTF-8 rather
than UTF-16. Prior V2 rendered the actual agent and deduplicated rendered
strings. An independent host-Java corpus exposes 2 V1 and 89 V2-set mismatches
among 114 synthetic cases under those old rules. These are model/Unicode
probes, not observed failures of the current account. Existing ASCII/agent-zero
historical fixtures still pass. The corrected pure module
[participant_hash.rs](../../crates/whatsapp-api/src/transport/participant_hash.rs)
provides duplicate-preserving V1 and device V2/V3 functions. The old
`participant_hash_v2` convenience API deduplicates **Rust model addresses before
rendering**, retaining its set policy. Existing groups module paths re-export
these APIs. Rust address equality is not established as full Java DeviceJid
subtype/equality parity.

The offline inspection command is:

```sh
cargo run -p xtask -- group-participant-hash-inspect --input /private/members.json --version 2
```

Input is a private JSON array of strings, bounded to 64 KiB and 1024 entries.
Version 1 hashes raw strings; versions 2/3 parse existing Rust model addresses,
not the strict APK UserJid converter or an APK DeviceJid validator. Optional
`--as-set` deduplicates raw strings for V1 or model addresses for V2/V3. Output
contains offline_only, version, as_set, input_count, hashed_count and the
explicitly requested hash, without identifiers. Invalid input returns a
content-free diagnostic, including an input index for invalid model addresses.
No account or HTTP route is involved; API metadata is x-live false.

[Host Java oracle](ParticipantHashOracle.java) transcribes the selected hashing
branches, uses Collections.sort and explicit UTF-8, and accepts structured
address fields to avoid claiming APK parser execution. The [114-case fixture](../../crates/whatsapp-api/fixtures/mex/2.26.37.71-participant-hash-reference.json)
covers six modes each: three versions, collection/set. Compile the oracle with
`javac -cp lab/releases/android-json-reference/classes -d lab/releases/android-json-reference/classes docs/protocol/ParticipantHashOracle.java`;
run `java -cp lab/releases/android-json-reference/classes ParticipantHashOracle`
with one fixture case JSON per physical input line and compare output keys with
its expected object. Host Temurin 21.0.12.1+1 is a reference, not Android/APK
execution. The APK uses default-charset getBytes; Android runtime charset parity
and unpaired surrogate handling are not established by these valid-scalar probes.
Actual CLI execution matched all 684 reference modes; six invalid/oversized/
unsupported-version probes refused with empty stdout and no private marker.

**Observed packaging correction:** default xtask initially failed because
hashing lived in the feature-gated groups module; all-feature checks had missed
this. Pure hashing is now an unconditional module, with compatible re-exports.
Default xtask build/tests and default API hash tests pass without enabling live
transport features or changing dependencies. Workspace all-feature tests
(636), strict Clippy, warning-free Rustdoc, default CLI tests and CLI reference
regeneration also passed. Repository hygiene verified 631 local links and
2081024 bytes across all four checksum bundles.

**Unknown / unfinished:** active feature 0x415b value, complete own/companion
device selection, full cache/database application, cross-device synchronization
and live MEX settlement. `group_send::plan_over` still hashes primary members
before device resolution; the historical primary-device ACK sample does not
establish complete inventory parity. Automatic sends remain V2. The explicit
sender-key builder accepts prefixes 1/2/3 (length guard retained); this is not
feature negotiation or a full Base64 validator. No private account state was
opened, no new number configured and no live request sent in this chunk.

The versioned snapshot now has **86 selected methods / 91 files / 337088 bytes**.
All 66 prior methods remain byte-identical; twenty additions are source coverage,
not upstream changes. Manifest/inventory/tokens remain unchanged. The
[actual cached comparison](apk/mex-cache-hash-diff.json) took **0.052231 s** against
ignored baseline Git **875ed8f**. Owners connect the selected hash methods to
the pure module. String-free cache/ordinal helpers still need manual relocation;
complete APK/native coverage and automatic release remapping remain unfinished.


## Saved device hash planning (2026-10-07)

**Confirmed static, APK 2.26.37.71**, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
[Versioned selected sources](apk/2.26.37.71-groups/targets.json) preserve the
following getters, hash namespace selection and outgoing caller branches.

`1jL.A0I/A0K` return cached non-PN/PN device hashes under A0G's monitor;
A0J/A0L lazily hash raw non-PN/PN user keys under A09. `0bA.A0H(group, lid)`
selects A0I for true, A0K for false; A0I(group, lid) selects the corresponding
user getters A0J/A0L. This connects the prior device/user cache trace to actual
hash lookup rather than treating the names as proof.

In `SendE2EMessageJob.A06` +0698..06da, the one-to-one-on-phash-mismatch branch
loads useParticipantUserHash, useLidForEncryption and both stored hash strings.
At +08e6..094e, a qualifying group without an explicit participant and with
A03 false compares either the current user hash against groupParticipantUserHash
or current device hash against groupParticipantHash. On mismatch it invokes the
DVd callback and chooses a different encryption-mode result; exact callback
side effects and complete mode meanings remain **unknown**. At +1300 and +13bc..13ca, the outgoing phash attribute
uses the stored **groupParticipantHash**, not the separate user-hash string.
The mismatch gate does not automatically rewrite that field.

**Confirmed negative boundary:** `DNu.run` +2d88..2dc4 does not simply hash
current group membership. Ayp.A0c obtains `0Z4.A02(message)`, 6ak.A1J copies
that set, DNu.A00 adds Apw plus a gated 8nJ-selected set, and AzR.A03 hashes it.
The neighboring branch +2cd4..2d18 computes the separate user hash after 0DE.A0F.
The complete A0e/message-branch conditions, Apw device subtype and 8nJ gates
are not fully traced. Ceo.A00 likewise uses explicit A0c targets when present,
otherwise reads 0Z4.A02. These are message-specific inputs, not evidence to
reuse receipt-cache rows as a fresh contact resolver.

`0Z4.A02` feature 0x4731 true calls 0Z5.A05(message), which copies keys from
its 7hf cache; false calls 0Z5.A0O(message key). The latter is **abstract** in
0Z5: this search does not establish its concrete implementation. Previous
receipt-device table findings remain scoped; these selected helpers do not
prove fresh complete group/own inventory. The three direct callers of
0bA.A0H found across the APK are status job parameters, the multi-device session
requirement and SendE2EMessageJob.A06; getters' six caller records each also
include cache refresh/equality/hashCode/toString. These searches establish
reachable consumers, not successful live fan-out.

A separate explored `1jL.A0W` clears the PN map and copies only entries passing
0DE.A0e; other entries log the selected “trying to add a lid participant” error
and skip. It does not refresh hashes in this method. This is not the earlier
A04 diagnostic, nor proof that all group conversion forbids LIDs.
[Exact A0W and abstract-method negative evidence](group-device-selection-boundaries.txt).

**Observed local bug:** the planner already addressed saved recipient companion
devices but computed phash over only primary member addresses. A two-member
synthetic group with one recipient companion therefore had two hash inputs
but three known device addresses. Corrected `group_send::plan` now hashes
saved recipient devices plus its known own primary, with model-address set
preparation before V2 rendering. Independent Python SHA-256/Base64 gives
`2:Fhoy7LxL` for own .0:0 plus peer .0:0 and .0:3, versus primary-only
`2:79jEAyGD`. A saved companion addition changes the candidate hash; reordered
or repeated identical devices do not. Primary-only historical vectors retain
the same hash. This implements the cached-recipient portion of the APK device
hash requirement, **not complete own-account inventory**.

Own companion fan-out remains unknown; own_devices_unknown is still true.
No contact-usync query invents own-account coverage. A missing recipient list
contributes only its primary placeholder to the partial diagnostic plan and
remains in without_device_list; the send caller refuses that list before
reserving/transmitting the message. A foreign owner/device in a saved member
list now refuses with a content-free diagnostic rather than hashing/addressing
another user. Signed-list verification and filtered-out advertised companions
are unchanged. The model uses saved retained devices; a list's presence alone
does not prove all advertised devices were verified or all account inventory
is current. Active feature 0x415b remains unknown; automatic hashes stay V2.
Status planning shares the candidate calculation but the status stanza still
emits no phash. Full normal public-outbox group fan-out remains unfinished.

**Implemented offline inspection:**

```sh
whatsapp-cli --profile <saved-profile> group fanout-inspect --chat <saved-group-jid> --own <own-pn-or-lid>
```

This reads existing snapshots/lists without applying replies, queueing queries,
reserving sends or contacting WhatsApp. It emits offline_only, addressing_mode,
recipients, devices, without_device_list, own_devices_unknown,
participant_hash_version and participant_hash_device_count. Required own must
match the group's addressing form and membership. Default output hides
identifiers and the candidate hash; `--hash` explicitly reveals only the private
candidate hash. No-device/snapshot/addressing failures remain distinguishable
content-free diagnostics; invalid supplied addresses are not echoed. Existing
live lab group-send logs now show hash-device count and own inventory unknown.
Its device query uses the already traced APK message sync context rather than
interactive, for both group and status send preparation. This is a request
context correction, not a new retry or server requirement.

**Unknown / unverified:** own account-sync device inventory and fan-out,
full fresh-vs-retry producer selection, APK concrete abstract-method branch,
active hash feature, full durable group application and live corrected
companion-group sending. No canonical account was opened or mutated and no
new send ID, registration request or live message was generated in this chunk.

**Observed validation:** 639 workspace all-feature tests, 24 default CLI tests,
strict workspace Clippy, warning-free Rustdoc, formatting and regenerated CLI
reference passed. Actual CLI execution on an isolated encrypted synthetic store
reported one recipient, two target devices and three hash inputs; default output
had no identifiers/hash, --hash returned 2:Fhoy7LxL, repeated inspection retained
its counts, and a malformed private address refused without partial stdout or
value echo. No canonical account was opened. Repository hygiene checked 637
local links and 2405965 bytes across all four independent checksum bundles.

The group snapshot expands from 20 to **34 selected methods / 39 files /
773068 bytes**, preserving all twenty older method texts. Fourteen source
coverage additions are not upstream protocol changes. Its [cached diff](apk/group-device-inventory-diff.json)
took **0.045388 seconds**, against ignored baseline Git **0e216b2**.
Manifest/inventory/tokens remain unchanged; string-free helpers retain explicit
manual relocation requirements. Complete APK/native remapping is still unfinished.


**Send preparation follow-up (2026-10-07):** device requests now process every
selected recipient batch once, excluding unrelated pending contacts. Top-level
refusals, per-user errors and omitted requested users stop before message
reservation even when cached lists exist. Candidate fanout-inspect output is
still offline saved-state information, not proof that live preparation passed.
[Scoped batching, durable query inspection and remaining limits](messaging-transport.md#scoped-device-batches-and-completeness-2026-10-07).

## Sender-key device storage correction (2026-10-07)

**Confirmed static**, APK 2.26.37.71 Cnr constructors/A03: its sender-key tuple
retains recipient and device IDs, raw chat and an extra variant string. Rust
previously flattened every device into the primary row, including an explicit
regression expecting that. The storage selector and libsignal names now retain
the actual sender device on SKDM, decrypt, own-key prepare and encrypt paths.
Existing primary names and flattened historical rows remain in place. They are
not copied to companions or treated as proof of historical companion ownership.
Missing companion SKDM stays unsupported with the existing diagnostic/capture
path. Use existing `lab-inbox --inspect` and `store inspect` to examine preserved
captures and table counts; neither repairs a missing distribution. Do not remove
capture/event markers or rewind ratchets to manufacture reprocessing.

**Offline tested:** independent primary/device-3/device-4 crypto chains for PN
and LID survive encrypted-store reopen and individual atomic advances. A primary
record cannot decrypt a companion ciphertext. **Observed live:** a bounded
20-second receive-only check ended cleanly with pins, devices, actions, outbox
and receipts unchanged; no new query or chat send was added. This does not prove
live companion/group decryption. C9B A/B variants, complete PN/LID routing,
identity-triggered sender-key rotation and distribution-flag cleanup remain
unimplemented/unverified. [Source and callback trace](cross-device-sync.md#primary-save-callbacks-and-device-sender-key-storage-2026-10-07).


Sender-key cleanup trace (2026-10-07, **confirmed static** APK 2.26.37.71):
0jc.A19 deletes one translated chat/account-type/device/bucket tuple;
0kX.A00 and 0kT.A02 preserve chat, bucket and sender device during translation.
This does not establish blanket remote incoming-key deletion. Account-provider
selection is partly traced; feature/alias authority and distribution-history
parity remain unknown/unimplemented. The comparison CLI distributes an existing
SKDM to every target but has no sent-sender-key history; redistributing is not
identity-triggered rotation. No live request or identity adoption occurred.
See [evidence and next implementation](cross-device-sync.md#scoped-sender-key-removal-and-recipient-translation-2026-10-07).


Own sender-key exposure/rotation (2026-10-07): the comparison sender reserves
exact recipient-device exposure with key/session/send state. An authenticated
remote primary change marks indexed own keys pending in the same archive/event
transaction; the next new authorized group/status intent rotates with OCC and
private old-key archival. Incoming chains and uncertain intents are retained.
`peer-identity` exposes redacted pending_sender_key_rotations counts; zero does
not establish historical coverage. APK 37.71 D4x.A00/0jc.A19 motivate this local
subset; full bucket/alias/companion and normal actor group parity remain
unimplemented, and live rotation is unverified.
See [evidence and limits](cross-device-sync.md#durable-own-sender-key-exposure-and-rotation-2026-10-07).


Directory bundle selection (2026-10-07): shared parser now compares user/server/
agent/device without conflating wire-encoding kinds, refuses duplicate requested
user rows and optional one-time keys, and refuses contradictory outer errors.
These local ambiguity guards precede identity/session preparation; other batch
devices remain valid. Existing peer-keys inspection reports invalid_reply and
blocks refresh while preserving its selector and pins. APK 37.71 B7H.A06/CQc.A00
provide address/signature context; exact duplicate policy is not attributed to
the APK. [Evidence and tests](peer-identity.md#exact-directory-bundle-selection-2026-10-07).


Missing group sender-key correction (2026-10-07): supported nonempty skmsg with
no sender key is now Undecryptable, reaching the existing once-only retry queue;
it is no longer silently Unsupported. Empty/structured skmsg with a stored key
cannot be reported Decrypted or delivery-confirmed. Byte/Text ciphertext views
are consistent across direct/group receive. Real-crypto late-key recovery and
direct/group loop write-cut fixtures preserve captures, ratchets and retry
reservations. Handset retry shape is observed; APK 37.71 Cp2.A05 is ACK evidence,
not a confirmed missing-key retry count policy. Fresh live group recovery remains
unverified. [Evidence and limits](messaging-transport.md#missing-group-sender-key-recovery-2026-10-07).


SKDM-only group control deduplication (2026-10-07): real Signal regression
reproduced Undecryptable after a previously accepted control was redelivered
across reopen. Newly authenticated controls now commit sender_key_distributed
markers with key/session state and return Duplicate without another decrypt.
They carry no user protobuf/event/read receipt; lab-inbox --inspect labels them
redacted. APK Message field 2 is existing schema evidence; this private marker
is a local atomicity fix, and APK internal duplicate policy is unknown. No
historical marker synthesis or ratchet rewind; fresh live control redelivery
remains unverified. [Evidence and regression](messaging-transport.md#durable-sender-key-only-group-controls-2026-10-07).

## APK group-mode storage and initialization follow-up (2026-10-07)

**Confirmed static, APK 2.26.37.71:** participant-row mode is initialized by
B7i.A00 chat predicates and later updated by five 1jL.A00 write instructions.
The contact mode is persisted as wa_group_admin_settings.addressing_mode; loader
0lO.A01 normalizes case-insensitive pn to pn, other returned values to lid.
This is distinct from selecting a namespace from homogeneous membership.
The Rust snapshot/planner does not yet carry complete mode/category provenance;
comparison CLI own-PN selection remains unfinished. No automatic migration or
send was added. See the [producer, storage and negative-result trace](cross-device-sync.md#group-mode-producers-storage-and-cache-classification-2026-10-07).

## Group recipient validation before device sync (2026-10-07)

**Confirmed locally:** comparison CLI group sending caught every error from
`group_send::plan`, then extracted raw member targets as a fallback. This was
intended to handle a first send with no device lists. It also swallowed mixed
namespace, wrong own-address and absent-own-membership refusals. In particular,
a PN snapshot while the sender held own LID could yield our own PN as a remote
device-query target. That is a Rust routing bug, not a server requirement.

The regression first extracted the predecessor CLI fallback without changing
its logic. A synthetic mixed-membership test failed because that helper returned
targets despite the planning refusal. No network request was used for this test.

**Correction:** public `group_send::recipients_for_group` reads saved membership
and shares the planner's routing validation: supported chat context, homogeneous
namespace, matching own identity, own membership and at least one other member.
It sorts/deduplicates remote targets and excludes own primary before device
lookup. It needs no device list, touches no keys and does not queue or transmit.
CLI calls it after the group-info fetch and before any device synchronization
reservation. The final plan after device sync still validates exact list owners,
companion authority and device availability before encryption/send reservation.
Refresh of a stale device list remains possible for valid routing; an existing
list is not a prerequisite for its initial query. No generic error fallback
remains and no refusal/uncertain intent is reset.

**Evidence boundary:** APK **2.26.37.71 B7i.A00/1jL.A0Y** mode classification
and **D4x.A00** own-address selection remain the recorded context. This change
makes the existing local membership guard consistent before/after sync. It does
not implement those full APK predicates, cached contact mode or automatic own-PN
selection. Existing supported membership-derived mode and own-LID CLI requirement
remain; complete mode integration is still unfinished.

**Offline checks:** mixed membership, absent own member and PN membership with
own LID now refuse without yielding targets or changing checkpoints/pending
queries. PN/LID first-query fixtures work without device lists, exclude own,
deduplicate peers and agree with the final plan once the existing synthetic
verified lists are installed. Existing companion authority, foreign-device,
missing-list, participant-hash and routing tests remain applicable. Actual live
PN group sending and wrong-route rejection remain **unverified**. No draft/group
message was sent merely to demonstrate the correction.

**CLI/API:** this changes the existing `lab-transport` group-send behavior; no
new command, flag, network attribute or HTTP route is added. Library
`recipients_for_group` is an offline read used by that CLI path, not a network
resolver or an identity-adoption operation.

Group-routing validation: 675 workspace/all-feature tests, 24 default CLI tests,
strict Clippy, warning-free Rustdoc and regenerated CLI/API checks passed. Rebuilt
CLI read-only inspection left outbox, actions, receipts, devices and pins unchanged.
The private evidence index is lab/releases/group-routing-inspection/active.json;
no login, device query, group send or identity replacement was manufactured.

Group-mode category continuation (2026-10-07): concrete APK JID types distinguish
g.us, temporary temp groups, interop.g.us, status and broadcast lists. These
are separate from both group classification and binary encoding kind. See the
[resolved predicates and scope](cross-device-sync.md#concrete-jid-kinds-in-group-mode-classification-2026-10-07).

Group-type persistence continuation (2026-10-07, **confirmed static APK 37.71**):
existing-chat updates write group_type through transactional database helpers;
missing chats are left absent. Selected subgroup/zero-update callers and secondary
type-4 model writes are retained without inventing complete-reply enum values.
A0Y's outer A0n guard is narrowed again by A0A/A0m, excluding interop type 28
from the type-3 branch. Runtime contact/type synchronization remains incomplete;
no account/network request. [Evidence and unknowns](cross-device-sync.md#persisted-group-type-updates-feeding-sender-mode-2026-10-07).

## Addressing-mode producers and separate parser rules (2026-10-07)

**Confirmed static, APK 2.26.37.71**, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`.
The [exact attribute-reference and caller scans](group-addressing-producer-evidence.txt)
found 14 `addressing_mode` const-string instructions, five callers of
0Y9.A0s and eight callers of ADw.A0B. These scans find direct references,
not all data-flow consumers or a complete source-to-runtime graph.

**Complete reply negative result:**
[ADs.A0C](apk/2.26.37.71-core/group-mode-complete-reply.txt) does not
directly read the addressing_mode attribute. It constructs
[AAO](apk/2.26.37.71-core/group-mode-complete-model.txt) from participant,
subject, creator, type and other helpers; this is not proof that no helper
or downstream callback influences mode. The candidate ADs.A0D is a description
helper (0008..001a), not mode parsing. AAO contains obfuscated integer/Boolean
fields; no authoritative addressing-mode mapping is inferred from their types.
The existing Rust complete-reply snapshot must not acquire a guessed mode
merely because a group was fetched successfully.

**Exact generated attribute grammar:**
[ADw.A0B](apk/2.26.37.71-core/group-mode-attribute-validator.txt) builds
allowed strings `lid` and `pn`, then asks 8lB.A0N for the addressing_mode
attribute (0004..0034). Null fails the model conversion; a nonnull result
constructs EIw with discriminator 0xb (003c..004a).
[8lB.A0N](apk/2.26.37.71-core/group-mode-enum-validator.txt) obtains a
String through A0L and uses List.contains, returning null on absent/rejected
value (0012..0034). Therefore case variants are not accepted by this enum
membership rule. Full A0L path/default/error behavior remains untraced here.
[EIw](apk/2.26.37.71-core/group-mode-attribute-model.txt) stores the mode
string in A01 and raw node in both its own A00 and base 8lP.A00. The selected
class has only a constructor body; an invoke body search was negative. The
exact caller scan includes 9Qh (two constructor sites), 9Qi, 9Qj, 9Qk and generated
AZK/AZL/AZM validators. Selected 9Qi context calls it after remove/linked_groups
validation and stores the returned wrapper in A02 (0132..0138). AZM.AAK also
delegates directly. These contexts establish a shared schema helper, not a complete group-info mode producer or cached contact write.
Other callers and application callbacks remain **unknown**.

**Specific info errors:**
[0yw.A06](apk/2.26.37.71-core/group-mode-info-error.txt) distinguishes
403/0x193, 404/0x194 and other codes (0000..0012). Other codes only log and
return. 403 logs not-a-participant and calls A0q on the singleton group with
true (00ee..0120). 404 reads cached group type; type 1 or exact supplied
context `subgroup_conflict_recovery` reaches A0q with false (0068..00a0).
Otherwise only source enum 8lX.A03 plus feature 0x725e enables the diagnostic
marking-inactive-group-as-migrated and 0Y9.A0s(group, `lid`) (00a0..00ec).
The source enum's meaning, feature's runtime value and full A0q cleanup are
not established. A 404 alone does not authorize setting mode, migrating
membership, resetting keys or retrying a failed group action.

**PN conversion condition:**
[0bA.A07](apk/2.26.37.71-core/group-mode-to-pn.txt) enters conversion only
when the held 1jL row's A0Y is true (mode 2, 0006..0022). For each held member
it resolves a mapping through 0Xw.A0J; missing mappings skip that member
(0072..0086). It obtains PN-side devices through 0bN.A0B. An empty device
collection allows primary-device construction only when A9T.A01 is true;
otherwise it skips that conversion (00a6..012e). It calls A0a with selected
old/new members if either collected list is nonempty (0180..019e).
Only A9T.A00=false permits the subsequent literal `pn` contact update,
followed by 0bE.A0E (019e..01ce). No converted members returns zero earlier.
Exact A9T policy inputs, atomicity, A0a side effects and cache invalidation
remain untraced. This does not prove every PN group is complete. In particular this is not a
fallback from an unknown historical classification.

**Other LID setters:**
[2x2.A00](apk/2.26.37.71-core/group-mode-contact-lid.txt) reads the held
contact mode; when it is absent or not exactly `lid`, it calls A0s with `lid`
(001c..0058). The trigger/callers are unknown; there is no server attribute
read in this method.
[28q.A0F](apk/2.26.37.71-core/group-mode-nonmember-cleanup.txt) is labelled
NonMemberPnToLidGroupCleanupMigrationTask by its diagnostics. It obtains chat
candidates, partitions into batches of 500, retrieves membership, and skips
candidates when BGY returns true. It collects a selected PN set through
0hd.A02 and, when nonempty, changes database metadata through 0VS.A05 with
literal 8, calls A0a with an empty replacement set, then sets mode `lid`
(0156..01ac). Literal-8 meaning, BGY and 0hd.A02 predicates, migration
scheduling and complete exception/transaction behavior remain unknown.
Do not translate this selected cleanup path into unconditional membership
removal or a live account migration. The already retained 0yw.A0y is the fifth
A0s caller and remains the separately documented explicit migration path.

**Incoming grammar differs:**
[DEw.CF0](apk/2.26.37.71-core/group-mode-incoming-parser.txt) reads the
message root's addressing_mode with null default (0044..0050), defaulting
group-like A0n routing to `lid` unless `pn`.equalsIgnoreCase(attribute) is
true (0068..006c / 023c..0250). Thus this message-parser branch is more
permissive than ADw's exact enum membership. It packages the selected mode
with username, PN/LID/participant/recipient metadata in DFc; this method
does not directly call the contact setter. Complete downstream provenance,
DFc field layout and guest-account semantics remain unknown. Neither parser
is evidence to adopt peer identity keys, guess aliases or rewrite cached
contact modes merely from an authenticated message envelope.

**Outgoing handoff confirmed** (2026-10-13 correction: this is the hand-off of
the server's ACK of an outgoing message, not of the outgoing request; its
caller chain is `1Qy.A02` ACK parser `0572..0578` → `1Dz.A10`
"message-received-by-server" → `1Dz.A0H`, see
[unknowns](unknowns.md#outgoing-revoke-and-edit-2026-10-13)):
[1Dz.A0H](apk/2.26.37.71-core/group-mode-outgoing-bundle.txt) writes its
supplied addressing_mode string to Android Message.data at 00dc..00ee and
refresh_lid Boolean at 00ee..0104. This closes the earlier inference that
this method was a key/value handoff. It does not validate those values or
establish a wire writer/refresh policy. Rust sender planning still uses its
membership-namespace subset, not full authoritative contact-mode lifecycle.
No account access, network request, runtime cache migration, session/pin
replacement, new send or change to a saved request ID occurred in this trace.

Addressing-mode trace validation: 58 xtask tests, regenerated CLI reference and
five API checks passed. Core checksum bundle: 129 topics / 304 methods,
134 files / 1,900,193 bytes (2 MiB bound). Verified cached comparison took
0.151473 seconds: eleven new topics, all 118 prior topics unchanged; manifest,
inventory and tokens unchanged. Scan/caller appendix remains outside the bundle.
No runtime migration, automatic error recovery or live validation is claimed.

## Group pairwise session device correction (2026-10-07)

**Confirmed local bug:** sender-key storage preserved the actual participant
index, but participant_session_jid flattened every group participant to its
primary JID. A companion distribution therefore searched or advanced the
primary pairwise ratchet even when its exact companion session was held.
The selector regression failed by returning the primary; a real Signal
companion distribution regression failed Unsupported before the correction.

**Confirmed APK address evidence**, build 2.26.37.71 SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`:
[B7H.A06](apk/2.26.37.71-core/sender-key-address-build.txt) copies
DeviceJid.getDevice into B76. [B7H.A00 reverse conversion](group-pairwise-device-evidence.txt)
reads that device field and reconstructs the DeviceJid. Cnr independently
retains the sender-key device. These establish device-specific names, not
complete incoming companion enrollment or identity-replacement policy.

**Negative old-citation re-anchor:** retained 37.71 CPQ.A00 is a cached Boolean
message classifier. It consults 1gc, message subclasses, group type and
0bA.A0k; it does not choose a pairwise PN/LID session or device. It cannot
support the older CPQ ratchet-selection citation. Complete inbound factory,
companion ADV/identity binding, hosted agents and companion pkmsg replacement
remain **unknown/unported**. The selected source appendix is outside the core
checksum bundle; the previously retained B7H.A06 topic remains unchanged.

The local receiver now selects the participant's exact PN/LID companion for
an ordinary `msg` only when both its exact session and identity pin already
exist. It does not use primary/alias fallback for that companion. Unpinned,
missing-session, prekey-bootstrap/replacement and nonzero-agent paths remain
unsupported by this pairwise selector. This is our explicit supported subset,
not an asserted WhatsApp requirement. Primary PN/LID routing and its existing
fallback/policy are unchanged. A skipped companion pairwise child does not
prevent an independently usable saved sender-key child from decrypting.

Tests cover primary-only rows, session-without-pin, another companion device,
prekey input and nonzero agent without store mutation. The encrypted control
fixture now runs for primary/device-3 PN and LID senders, exercising actual
pairwise decryption, sender-key installation, durable non-user control markers,
no read receipt/event, and duplicate handling after encrypted-store reopen.
No historical primary chain is copied or reassigned to a companion; no saved
ratchet or event marker is rewound to manufacture a successful receive.
Use the existing lab-inbox --inspect and store inspect paths for captures and
table counts. Full companion bootstrap and fresh live companion decryption
remain required work; this correction does not claim that work complete.

Companion pairwise refusal diagnostics name unsupported prekey or nonzero-agent
routing. Missing held/pinned state reports only session_held and identity_pinned
Booleans; no user/device address, key bytes, ciphertext or message content.

Group companion correction validation: 677 workspace/all-feature tests, 24
default CLI tests, strict all-target/all-feature Clippy, warning-free Rustdoc,
regenerated CLI reference/API checks and the experimental CLI build passed.
The selector regression returned a primary before the fix, and the encrypted
companion control fixture returned Unsupported before the correction.

Rebuilt-CLI offline inspection left outbox, actions, receipts, device state and
peer pins unchanged. Private evidence index:
lab/releases/group-device-inspection/active.json. No login/query/group send or
new companion identity was manufactured. Fresh live companion decryption and
full companion bootstrap remain unverified.


## ACK dispatch and uncompressed write boundary (2026-10-08)

**Confirmed static**, APK 2.26.37.71 SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`:
0y0.A00 reads Android Message.arg1 at 00ce..00d2. Its sparse-switch at
00f0 maps 76 to 11c2 and 129 to 1a7a. Case 76 passes Cb1 to 0y2.A02;
case 129 directly calls Cp2.A05 with Cb1.A04 and the same Cb1 at
1a8a..1a94, then passes Cb1.A00 to 1Rd.A04. The latter branch logs
WriterThread/write/send-message-ack. These are two ACK dispatch paths, not
server response codes or a new notification type. The complete method and
exception tables are retained; no switch target is inferred from line order.

0y2.A02 likewise calls Cp2.A05, forwards the resulting node and Cb1.A00
into 1Rd.A04, and logs send-stanza-received. 1Rd.A04 performs a loggable-ID
lookup through 0hk.A01 and optional CjJ.A05, then calls 1Qe.Ck7 with flag 1
at 0016..0026. No node-attribute transformation appears in this method.
The metadata helpers' full side effects remain **unknown**.

1Qe.Ck7 tests flags & 2 at 0006..0012. With flag 1 that compression test
is false: it writes a leading zero byte at 004c..0056, then invokes 1Qe.A01
with the supplied node. The compressed branch instead prepends byte 2 and
uses DeflaterOutputStream. Allocation sizing comes from 1Qg.Ank, with a
8192-byte fallback; this is an allocation hint, not a wire limit. It then
passes encoded bytes to 1Nj.A01 with an empty auxiliary byte array and the
next AtomicLong counter, writes the result and flushes at 00ec..0124.
The native/framing helper's full behavior is not newly established here.

After serialization, 1Rd.A00 only enters its onReceiptSent branch for root tag
receipt. ACK nodes have root tag ack even when their class is receipt, so this
selected postwrite method does not enter that branch for an ACK. The branch's
active listener state and complete receipt side effects remain **unknown**.

**Confirmed Rust comparison:** Encoder's initial output contains flag byte zero,
and supported dirty-notification ACK construction supplies id/to/class/type
and optional participant. The traced APK write boundary passes the constructed
ACK to the existing serializer without a visible destination/type rewrite.
This supports the existing uncompressed ACK boundary; it does not establish
byte-for-byte JID packing or full notification application equivalence.
No APK-backed Rust correction was found in this trace. The historical saved
w:gp2 ACK terminal capture has unknown origin and cannot establish that this
writer caused a current disconnect. The latest receive-only window stopped
cleanly. No saved account was opened or live request sent for this static work.

Five writer topics are added to the reviewed group recipe, with exact method
shorties. Full selected group topic exports now include exception tables so
future catch-only changes remain visible in cached file comparisons. This
coverage expansion is not automatic obfuscation relocation or full APK
translation; unanchored network/framing helpers still need manual review.


**Observed export and comparison:** the expanded group baseline is 39 topics /
43 methods / 44 files / 928771 bytes, within the 2 MiB limit. The checksum-
verified cached diff against Git 80f5636 took 0.039709 seconds: five additions
and 34 changed topic files. Removing only new exception-table/catch annotation
lines from each old topic produces exactly its previous instruction text.
Inventory, manifest and tokens are unchanged; targets adds writer coverage and
exception metadata. These changes are source coverage on the same APK, not
changes between vendor releases. [Retained comparison](apk/group-ack-writer-coverage-diff.json)
records the baseline and timing. The actual recipe export completed successfully;
bulk/raw APK data remains local.


Reproduction: quote class descriptors in shell commands. The bundle's
[group ACK writer](apk/2.26.37.71-groups/group-ack-writer-dispatch.txt),
[object dispatch](apk/2.26.37.71-groups/group-ack-object-dispatch.txt),
[network write](apk/2.26.37.71-groups/group-ack-network-write.txt),
[postwrite](apk/2.26.37.71-groups/group-ack-postwrite.txt) and
[frame serializer](apk/2.26.37.71-groups/group-ack-frame-serialize.txt)
retain the complete reviewed methods and exception tables. Two helpers have no
exact string anchors; no automatic mapping to a new release is assumed.

**Validation:** all 59 xtask tests, actual bounded recipe export, cached checksum
comparison, old instruction-text equivalence, regenerated CLI reference,
experimental API-symbol check and formatting passed on system Rust 1.99.0.
Runtime Rust code is unchanged; full workspace tests/Clippy were not repeated
for this static evidence chunk. No live request was needed or made.

Repository hygiene passed: 928 local links, tracked-file budgets, package
licenses and 3,996,167 bytes across five checksum-verified APK bundles.

Subsequent primary LID trace resolves DEw.CF0 -> DFc's 13 constructor field
bindings and the nonrejecting missing-alias logger join. See
[nullable alias evidence](peer-identity.md#primary-lid-route-and-nullable-aliases-2026-10-09).
Other guest, contact-mode and downstream consumer unknowns remain unchanged.

## Change notifications applied to the saved snapshot (2026-11-01)

**Confirmed static, 2.26.37.71** `0yv.A09` (`GroupNotificationHandler`): a
`w:gp2` notification's child selects the change. `add` (`0406`), `remove`
(`0fb4`), `promote` (`0ac4`) and `demote` (`0730`) carry `<participant jid=…>`
children read by `A5V.A01`; `subject` (`102c`) carries `subject`, `s_t`, `s_o`
(and `s_o_pn`). The APK then updates its group store (`0yw`).

`groups::apply_change_notification` (called by `listen` before the ACK) applies
those five and [selected settings](#group-setting-notifications) to an existing `group:<jid>` snapshot: members added/removed,
`promote` sets role `admin`, `demote` clears it, subject fields replaced. A
[create notification](#group-create-notifications) may initialize a missing group. [Description and timer changes](#group-description-and-timer-notifications) require known fields. [Parent-side notices](#parent-side-community-notices) enter the journal. Remaining gaps include
[unresolved default membership during integrity deletion](#group-deletion-notifications) and the APK's role names beyond `admin`.
Offline-tested only; no live change notification has been applied yet.


### Unique group-info recovery projection (2026-11-05)

**Confirmed local defect / corrected offline:** ambiguous queued group-info
replies can no longer bypass normal-send validation through restart recovery.
Shared projection rejects multiple group elements; missing queued group data
stays unapplied. Prior snapshot, pending marker and reply remain preserved.
[Red/green recovery, direct-recorder control and native/local scope](normal-group-outbox.md#unique-group-info-projection-across-recovery-2026-11-05).
Valid single groups still apply once. No query replay or live account operation.

### Unusable group-info identity stays pending (2026-11-05)

**Confirmed local defect / corrected offline:** missing/nontext ID in a selected
group-info element no longer consumes its pending projection as a successful
no-op. Recovery preserves reply, prior snapshot, checkpoints and journal.
[Red/green cases and bookkeeping boundary](normal-group-outbox.md#unusable-group-info-identity-preserves-pending-projection-2026-11-05).
No network retry, cache fallback or live account operation.

### Current group-info MEX timer boundary (2026-11-05)

**Confirmed static, APK43.72:** GetGroupInfoProtocolHelper.A00 builds
QueryGroupInfo GraphQL input; the selected non-Pando dispatch serializes a
w:mex IQ and forwards the new operation's32000ms default to0Sf.A0W. The
helper's30-second initializer calculation is discarded, not timer evidence.
[Complete selected writer/dispatcher methods, branch gates and unknowns](apk/2.26.43.72-group-info-mex-timeout/README.md).
Rust's classic group IQ remains an inferred separate shape; neither its
30-second local preparation limit nor all group-info deadlines gain native
parity from this MEX trace. No runtime policy or live operation changed.

### Missing participant-identification context lifecycle (2026-11-05)

**Confirmed static, APK43.72:** the MEX override set is stored in preferences.
0zu.A02 adds a group when the selected marker child is present; absence does
not clear it.0co.A03 ->82U.A0Y ->0wE.A0e/A0b carries the group-info boolean
to an add/remove operation before later group processing.
[Persisted-set methods, exact register mapping, ingress gates and unknowns](apk/2.26.43.72-group-missing-identification/README.md).
Rust already exposes the explicit MEX context vocabulary; automatic lifecycle
and fully admitted ingress parity remain unported. No runtime/live operation.


### Missing-identification numeric handler boundary (2026-11-05)

**Confirmed static, APK2.26.43.72:** marker consumers0w9/19k construct
BaseNotificationHandler with numeric registrations209/189. The base checks
that integer before processing IncomingStanza; factory construction alone does
not establish wire notification type or authorization. Runnable selector paths
and the upstream integer producer remain unknown. No runtime port or live
operation. [Retained constructors, base handler, factory excerpts and limits](apk/2.26.43.72-group-missing-identification/README.md).


### Current notification type mapping and picture gap (2026-11-05)

**Confirmed static, APK2.26.43.72:** EL2 maps w:gp2 to209 and picture to189;
1rN.A05 reads IncomingStanza type and passes that code as Message.arg1 via
2Ai.A00. Marker admission remains feature/group/child dependent; picture uses
set/delete. Rust has w:gp2 ACK handling but no picture consumer/ACK or automatic
missing-identification lifecycle. Native deferral and state ordering still need
reconciliation before porting. [Retained map, consumer and limits](apk/2.26.43.72-group-missing-identification/README.md).


### Picture notification base ACK (2026-11-05)

**Confirmed static / locally implemented:** current19k picture handler has only
constructor/A09 and no base A07 deferral calls;8aj selector1 returns processing
to0v6.A01. Rust now emits the shared base ACK for picture after durable capture.
Malformed envelopes log/no-ACK and leave receive running; redelivery is ACKed
again. Photo updates and missing-ID lifecycle remain unported, with no automatic
queries or live validation. Actor regression verifies capture-before-write, exact
participant routing, redelivery, ping after refusal and reopen persistence.
[Source and limits](apk/2.26.43.72-group-missing-identification/README.md).


### Group notification storage failures stop before ACK (2026-11-05)

**Confirmed local defect/fix:** the actor no longer logs a failed group snapshot
update then emits w:gp2 ACK. Store/transaction errors now surface first; wire
skip behavior is unchanged. Red/green actor regression proves no ACK after a
corrupt-snapshot read, unchanged saved bytes and durable capture across reopen.
No automatic replay/repair or live operation. [Full correction and APK boundary](notification-ack-audit.md#group-notification-storage-failures-stop-before-ack-2026-11-05).


### Group envelope admission precedes membership updates (2026-11-05)

**Confirmed local defect/fix:** invalid group ACK envelopes previously changed
saved membership before refusal. The actor now validates the existing envelope,
commits the supported change, then writes ACK. Missing/empty ID and unusable
participant regressions preserve exact snapshot bytes and receive continuity;
a valid control commits before ACK and survives reopen. Store faults remain
visible; groups_dirty retains its own path. [Evidence, red/green test and limits](notification-ack-audit.md#validate-group-ack-envelope-before-membership-mutation-2026-11-05).


### Public group-change admission matches receive (2026-11-05)

**Confirmed local defect/fix:** the receive actor now validates the ACK envelope
first, but direct public groups::apply_change_notification callers still could
mutate membership from missing/empty ID or unusable participant envelopes. The
public helper now calls the existing notification_ack validator before store
access. An invalid recognized envelope returns its existing InvalidInput; an
unrecognized or dedicated groups_dirty form returns false. The helper does not
write an ACK, capture traffic, query state or adopt keys. Its valid supported
change behavior and storage-error propagation remain intact.

The existing change_notifications_update_only_a_saved_snapshot test was expanded
with three refused envelopes. It failed on the old missing-ID path; after the
fix each refusal preserves exact saved bytes and journal head. Existing valid
add/remove/role/subject controls remain. The outgoing-group distribution race
fixture now includes a synthetic notification ID so it exercises admitted wire
shape; its membership/chain/device guards and expectations were not relaxed.
The preceding actor regressions continue to cover receive continuity,
commit-before-ACK and corruption/reopen. No new size/identity policy or live
operation was added. This is the reusable admission counterpart to the
[receive-order correction](notification-ack-audit.md#validate-group-ack-envelope-before-membership-mutation-2026-11-05),
using the same pinned notification-key evidence and existing local bounds.


### First group event owns the supported change (2026-11-05)

**Confirmed static / locally fixed:** APK43.72 0Tp.A0D/0w9.A09 selects first
child as the event. Rust previously applied every outer sibling; unsupported+
remove could remove membership and add+remove applied two changes. The helper
now selects only the first event, retaining inner participant iteration and
existing ACK/envelope/store guards. Red/green regression preserves unselected
membership and standalone valid updates. Extra metadata siblings are permitted;
full native event/timestamp/alias parity is not claimed.
[Checked selection evidence](apk/2.26.43.72-group-event-selection/README.md).


### Dirty group event with metadata siblings (2026-11-05)

**Confirmed static / locally fixed:** current0w9 selects first-child groups_dirty
without requiring exactly one outer child. Rust previously skipped refresh for
metadata siblings and could generic-ACK without scheduling. Dedicated dirty
handling now selects the first event; generic ACK stays suppressed for it.
Existing durable queue/dedup/envelope/inner-list guards remain. The expanded
queue-before-ACK regression covers metadata sibling, sole ACK ownership and
reopen without another reservation. Missing-identification state remains unported.
[Evidence and limits](apk/2.26.43.72-group-event-selection/README.md).


### Dirty list filters named group entries (2026-11-05)

**Confirmed static / locally fixed:**0w9.A09 calls0Tp.A0N(group), which selects
matching children and skips others. Rust's whole-list rejection on unrelated
children suppressed valid refresh/ACK. It now filters group entries; selected
identity/duplicate/device, empty-work, envelope and256-total-child guards remain.
Red/green queue-before-ACK/reopen regression includes metadata with an unusable
jid beside a valid group. Unknown-only remains unsupported.
[Exact helper and limits](apk/2.26.43.72-group-event-selection/README.md).


## Current status job wire rendering and pre-submit markers (2026-11-06)

**Confirmed selected pinned static / research / unknown authority.**
[Complete43.72 SendE2eStatusJob paths and selected attribute/envelope helpers](apk/2.26.43.72-status-wire-submission/README.md)
bind persisted part stanza hash, pre-submit per-device wire-attempt marker,
root attribute conditions, optional child metadata andEng/Eoh submission.
The wire marker writes literal0 for exactuuid/part/device rows with NULL/negative
receipt-device timestamp before submission; it is not delivery evidence.

The renderer selects to/from from key ownership/edit8, emits nonzeroedit and
presence-dependentphash/bucketing/addressing fields, and conditionally emits
device_fanout=false. Its flag/metadata producers remain incomplete, so no new
Rust field/default is added. Optionalmeta session_scope/status_h/status_ots are
child attributes, with feature/value selection still open. Large-stanza code
logs and builds an envelope; it does not establish a hard native payload limit.

The job submits Messagewhat0/arg1=8/Eng with expectedEoh via0Sf.A0B. Feature-controlled
A0P waits300000ms or uses unboundedFuture.get, with explicit timeout cleanup and
rethrow. Actual writer/ciphertext transactions, callback authority and full
postwrite effects remain untraced. Existing Rust stanza limits/timeouts and
reservations stay intact. Current emitter tests remain local controls, not full
43.72 status rendering proof. No live operation or replay expansion.

- **2026-11-06 submit follow-through:** status future registration, original-device0 key normalization and null-valued callback completion are now retained. [Callback meaning and writer gap](message-ack.md#status-submit-future-completes-callbacks-without-carrying-acceptance-2026-11-06). No emitter/runtime change.

- **2026-11-06 final writer follow-through:** selected status Eng reaches prepared message construction, transport-counter consumption and framed output. [Pinned trace and uncertainty boundaries](message-ack.md#status-final-writer-consumes-the-transport-counter-before-output-2026-11-06). No runtime change.

### Dirty ACK envelope storage/reopen and constructor boundary (2026-11-07)

**Confirmed existing behavior / new integration proof:** actual dedicated dirty
handling and generic notification ACK admission reject malformed LID from/
participant after capture, without actions or checkpoint/account/pin/session/
outbox/journal changes. Text/typed cases preserve identical snapshots after
reopen and repeated handling; no generic fallback ACK rescues a dirty refusal.
The valid queue-before-ACK/dedup control remains. No new runtime guard added.

**Confirmed static, pinned43.72:** complete1bc/0nW.A02/0Dl.A02 corroborate
modern and legacy group constructor grammar. Selected0w9 dirty scheduling
collects raw group@jid strings via0Tp.A0M instead of constructing GroupJid at
that point. Constructor evidence alone therefore does not settle the downstream
raw-string queue-to-request admission. Existing supported short legacy group IDs
are not globally tightened. [Complete exports, regression and limits](apk/2.26.43.72-group-dirty-constructor-boundary/README.md).
No live account operation or native blanket ACK parity claim.

### Current dirty worker typed admission before dispatch (2026-11-07)

**Confirmed static, pinned43.72:**0w9 schedules FetchTruncatedGroupsJob with
context7e9.A05=PER_GROUP_DIRTY_RECOVERY_TRUNCATABLE. A0L parses each selected raw
group string with1bd.A01, requiring1bc, before choosing MEX (flags0x344e/0x2a35)
or the stanza path. Selected MEX uses full group_jid plus INTERACTIVE and the
uppercase request context; selected stanza dispatch uses lowercase context and
32000ms. The raw scheduling-to-typed-request gate is now bound; complete
serializer/callback/persistence and effective flags remain separate. Existing
Rust broader legacy compatibility is not relabeled native-complete or globally
changed; historical work is not rewritten/replayed.
[Complete worker/parser/dispatch and bounded scheduler excerpt](apk/2.26.43.72-group-dirty-worker-dispatch/README.md).
No live operation or runtime policy change.

### Current dirty stanza concrete serialization (2026-11-07)

**Confirmed static, pinned43.72:**8UL's8cm selector10 creates Dyu11 group
children and BVu4. The concrete constructor/helpers build iq/get, to=g.us,
xmlns=w:g2, supplied id and query@context with group@jid children. This matches
the selected fields already built by Rust refresh_node; no wire change follows.
Generated ID bounds check string length rather than numeric value, and child
count diagnostics alone do not prove hard rejection. Native assertion/enum
failure policy, encoded attribute order, legacy group compatibility and complete
callback/persistence remain separate.
[Exact selected constructors, helper chain and reproduction](apk/2.26.43.72-group-dirty-stanza-serializer/README.md).
No live account operation or runtime change.

### Prospective native batch-group admission (2026-11-07)

**Confirmed construction mismatch/fixed offline**, baseline `b9c004f3`: new
batch refreshes accepted generic group IDs that pinned43.72's worker rejects
before dispatch. The failing-before public API regression queued0@g.us rather
than refusing it. The [worker/parser chain](apk/2.26.43.72-group-dirty-worker-dispatch/README.md)
binds FetchTruncatedGroupsJob.A0L ->1bd.A01 ->1bc before either MEX or stanza;
[complete constructor predicates](apk/2.26.43.72-group-dirty-constructor-boundary/README.md)
provide the modern/legacy rules. This does not infer server acceptance from
client construction or claim every group operation has this same admission.

A shared require_batch_group now applies the existing native-aware g.us
constructor predicate at new refresh query construction, direct public refresh
entry and supported groups_dirty preparation. Modern users require1..20 ASCII
digits without leading zero. Legacy prefix uses the pinned PN predicate
(5..20 ASCII digits, nonzero-leading,10 prefix only when1008); suffix is exactly
10 ASCII digits with first1..9. Concrete namespace/no-device checks remain.
This is scoped to new batch requests; generic Jid parsing, stored projections
and other group command compatibility are unchanged. Generated continuations
pass the same construction guard inside their existing transaction.

Malformed new dirty lists are rejected by pure preparation before queue/marker
mutation, keeping the capture and returning no dedicated or generic fallback
ACK under the existing local unsupported-content policy. Public batch queue
calls return fixed group InvalidInput without state/journal mutation. Existing
queued payloads, IDs, outcomes and historical report rows are not migrated,
rewritten, reset or replayed by this patch. This prospective gate alone does
not prove every historical action has been validated against the current APK.
New redeliveries with unsupported group identities can remain unacknowledged
under the existing local policy; native malformed-job/base-ACK lifecycle remains
separate. No source snapshot is silently repaired.

The new regression covers both public refresh modes, leading-zero/zero/21-digit
modern inputs and malformed legacy prefix/suffix cases. It checks no writes,
then captures equivalent dirty notifications and verifies no queued action or
ACK fallback, unchanged capture and event head, encrypted reopen and no pending
request. Positive controls cover modern1/20-digit and valid ordinary/1008-prefix
legacy forms. Existing queue-before-ACK, follow-up partition/round/error, snapshot
correlation and actor ACK-cut/restart controls remain; their shortened synthetic
legacy IDs now use valid10-digit suffixes. Negative fixtures and historical
short-ID inspection remain unchanged. No new request family or live operation.

Validation: full workspace/all-feature suites passed, including 1,422 library
tests and actor/group follow-up controls. Strict all-target/all-feature Clippy,
CLI-reference regeneration, OpenAPI library-symbol test, APK coverage,
formatting, whitespace and staged hygiene passed. Existing pinned evidence was
reused; no fresh live account operation or server acceptance claim.


## Saved batch target admission (2026-11-07)

**Confirmed (Rust regression; pinned static evidence).** Both batch and single-action reservation now apply the concrete group-target predicate to queued `group-refresh` rows before their `sent` transition. This extends the prospective constructor guard to historical payloads. The APK basis remains `FetchTruncatedGroupsJob.A0L -> 1bd.A01 -> 1bc` before request dispatch; see [worker evidence](apk/2.26.43.72-group-dirty-worker-dispatch/README.md) and [constructor evidence](apk/2.26.43.72-group-dirty-constructor-boundary/README.md).

Missing query/targets, non-group children and unconstructible group targets produce a redacted local error. A stored-input fault propagates and rolls back the reservation transaction, including earlier valid rows in the same batch. No payload rewrite, server-refusal classification, provenance backfill or uncertain-action reset occurs. Already-sent rows are skipped. The reopen regression first failed with an invalid legacy target being reserved; it now checks both entry points, exact checkpoint/journal preservation, and an uncertain-row control alongside a valid request reserved once.

**Unknown:** this target check does not prove all arbitrary historical stanza fields, final frame identity, native wire ordering, or server acceptance. No live operation was performed.

## Saved community links

**Confirmed in Android 2.26.37.71.** [ADs.A01 and ADs.A03](group-type-alias-evidence.txt)
classify a complete reply by child presence and extract the typed parent JID
separately. A default subgroup or general chat may carry a parent address
even though its classification takes precedence over linked_parent.
The parent tag wins over all three. See the [complete reply trace](#complete-reply-group-classification-and-subject-alias-boundary-2026-10-07).

**Inferred Rust projection.** Run `whatsapp-cli group communities` with the
usual store options for counts. Add `--json` to include group JIDs. This reads
the encrypted group namespace in one transaction and never ingests queued
actions. It omits subjects, members and invite codes. The library entry point
is `whatsapp_api::transport::groups::communities`.

Only a saved parent can receive a child. Parents and children sort by JID.
A parent with no known children stays visible. Ordinary groups without sibling associations are omitted.
Historical rows and invite stubs without a classification count toward
unclassified. A mismatch between the stored group JID and its key fails
the read. Each unresolved subgroup gets one reason.

| Reason | Local evidence |
|---|---|
| missing_address | No supported canonical parent group JID |
| missing_snapshot | No saved record at that address |
| unclassified_parent | Parent address resolves to an unclassified row |
| not_parent | Address resolves to a different group type |
| self_link | Subgroup points to itself |

**Offline tested.** Fixtures cover children arriving first, all three
subgroup kinds, an empty parent, conflicting tags, unsupported identities,
reopening, moving a child and refusal of a mismatched key.

**Unknown.** Local records can be incomplete or stale. This join does not
establish current membership, announcement privileges or server ordering.
See [parent notifications](#community-parent-notifications) for supported changes. Community creation remains unimplemented.

## Complete group settings

**Confirmed in Android 2.26.43.72.** [8B4.A0C](apk/2.26.43.72-group-settings/reply.txt)
takes a size-only path at 002e..0078 for truncated replies. The complete
path constructs 87m at 0322. At 0286..0296 it uses [A01](apk/2.26.43.72-group-settings/kind.txt)
and [A03](apk/2.26.43.72-group-settings/parent.txt) for the classification
and parent address, consistent with the earlier 2.26.37.71 trace.

* At 0130..019c and 0208..0244 the 13 presence checks use
  [6ok.A1a](apk/2.26.43.72-group-settings/presence.txt) and
  [0Tp.A0F](apk/2.26.43.72-group-settings/child.txt). The first matching
  child suffices even with false text. This covers locked, announcement,
  incognito, no_frequently_forwarded, suspended, support, allow_admin_reports,
  allow_non_admin_sub_group_creation, group_history, auto_add_disabled,
  hidden_group, capi and limit_sharing_enabled.
* [8B4.A0A](apk/2.26.43.72-group-settings/join.txt) checks group_join
  under membership_approval_mode for state equal to on.
  [8B4.A0B](apk/2.26.43.72-group-settings/default.txt) checks a parent's
  [default_membership_approval_mode attribute](apk/2.26.43.72-group-settings/attribute.txt)
  for request_required. These decisions are independent.
* At 0244..0274 and 02a6..02ee the parser reads [child bodies](apk/2.26.43.72-group-settings/text.txt).
  Only [lowercase true](apk/2.26.43.72-group-settings/boolean.txt) enables
  limit_companion_sharing_enabled. Member add and link modes compare exactly
  with all_member_add and all_member_link. Missing children default to false
  at 0336..0346.
* [8B4.A02](apk/2.26.43.72-group-settings/history.txt) delegates the history
  mode to [837.A01](apk/2.26.43.72-group-settings/share.txt). admin_share
  maps to 1, all_member_share and all_member_share_toggle_on to 2, and
  absent or unknown values to 0.

**Inferred Rust mapping.** `group list --json` exposes these observations
as settings. `group communities --json` includes them on each parent and
child, including unresolved children. A historical row or invite stub lacks
the entire object. A fresh complete reply replaces it, including explicit
false results for absent flags. A settings-only refresh emits no membership
or subject event.

**Offline tested.** Synthetic replies cover misleading attributes, duplicate
children, byte and text modes, historical rows, reopening, truncated refusal
and clearing previously present flags.

**Unknown.** Settings can go stale between complete replies. Beyond the
[offline notification tests](#group-setting-notifications), runtime role checks and live behavior
remain unverified.

## Complete group descriptions

**Confirmed in Android 2.26.43.72.** [8B4.A0C](apk/2.26.43.72-group-settings/reply.txt)
at 01d4..01f4 uses bit 2 of its parser mask to decide whether to invoke
[8B4.A04](apk/2.26.43.72-group-description/group-description.txt).
A04 reads the first description, body and delete children. Its 0028 branch
jumps to 0086 when body is absent, where [0Tp.A0Q](apk/2.26.43.72-group-description/description-attrs.txt)
checks the description's attributes. The resulting cases are distinct.

| Input | Android result |
|---|---|
| No description, or no body and no attributes | [11i.A05](apk/2.26.43.72-group-description/description-empty.txt) with null strings and time zero |
| No body but attributes present, including a deletion | Empty string, metadata retained, no ID |
| Body and delete children together | Error |
| Body child with no byte data | Error |
| Empty body data | Empty string, metadata retained, no ID |
| Nonempty body data | Exact text, optional ID and metadata |

[0Tp.A0I](apk/2.26.43.72-group-settings/text.txt) decodes with 08u.A0C
(08u class initializer 01da..01ee, UTF-8). A04 at 00a0..0112 reads
[t with default zero](apk/2.26.43.72-group-description/description-time.txt)
via [Long.parseLong](apk/2.26.43.72-group-description/description-long.txt),
then [typed participant and participant_pn](apk/2.26.43.72-group-description/description-jid.txt).
The [11i constructor](apk/2.26.43.72-group-description/description-fields.txt)
keeps ID and body in A04 and A03 respectively.

**Inferred Rust mapping.** Complete snapshot reads enable this branch.
`group list --json` returns a description object with body, id, timestamp,
participant and participant_pn. A null object means a legacy record or local
stub. The supported user addresses are non-device identities. Neither address
updates contact mappings. The community index omits description data.

**Offline tested.** Fixtures cover UTF-8, exact whitespace, missing and
empty content, conflicting children, invalid signed timestamps, redacted
errors, reopen, replacement and rollback of a malformed batch.

**Unknown.** Runtime participating-group masks, unusual JID classes,
exact replacement of all malformed byte sequences
and live results remain unverified.

## Group reply field selection

**Confirmed in Android 2.26.43.72.** [7Nt.A7r](apk/2.26.43.72-group-reply-fields/group-full-first.txt)
and [7Nv.A7r](apk/2.26.43.72-group-reply-fields/group-full-second.txt)
pass mask 3 at 0034 and 0032 respectively. The participating-groups path
has a separate source. [0wE.A09](apk/2.26.43.72-group-reply-fields/group-mask-merge.txt)
combines pending values with bitwise OR. [0wE.A08](apk/2.26.43.72-group-reply-fields/group-mask-source.txt)
reads A03 at 0006, supplies the mask to the [8RC constructor](apk/2.26.43.72-group-reply-fields/group-mask-init.txt)
at 015c and selects participants and description independently.
[8RC.CK4](apk/2.26.43.72-group-reply-fields/group-mask-read.txt) forwards
A00 at 0032..0096 in one branch and checks both bits itself at 025a..02ce
in the other.

[8B4.A0C](apk/2.26.43.72-group-settings/reply.txt) at 019c..01f4 and
0346..0352 omits both size and the participant map when bit 1 is clear.
Otherwise [0HF.A00](apk/2.26.43.72-group-reply-fields/group-size.txt)
parses size as a signed integer with map length as the fallback for absent,
empty or invalid text. Bit 2 controls [description parsing](#complete-group-descriptions).
At 01f4 the parser also calls [8B4.A00](apk/2.26.43.72-group-reply-fields/group-duration.txt)
regardless of the mask. It reads expiration on the first ephemeral child
via [0Tp.A05](apk/2.26.43.72-group-reply-fields/group-int-default.txt)
and [0Tp.A06](apk/2.26.43.72-group-reply-fields/group-int.txt).
Missing or malformed values return zero.

**Inferred Rust mapping.** GroupReplyDetails::parse accepts a caller-supplied
mask and never writes a group. It distinguishes skipped description parsing
from a requested empty record. The existing complete snapshot paths use
FULL. The stored size is a point-in-time observation and may differ from
the member list after later changes. `group list --json` reports size and
ephemeral_expiration as null on old rows and invite stubs. Reading a duration
does not schedule message deletion.

**Offline tested.** Fixtures cover independent bits, higher bits, skipped
malformed descriptions, duplicates, refused members, signed values, overflow,
truncation, historical rows, reopen and replacement.

**Unknown.** The observed traces do not establish a single mask for every
sync or the live property selection. Rust uses ASCII decimal parsing.

## Group invitation restrictions

**Confirmed in Android 2.26.43.72.** [8B4.A0C](apk/2.26.43.72-group-settings/reply.txt)
at 01fc..0208 calls [8B4.A0D](apk/2.26.43.72-group-growth-lock/growth-parse.txt)
independently of the participant and description bits. A0D checks the
[group kind](apk/2.26.43.72-group-settings/kind.txt) before the first
growth_locked child. Its parent branch jumps directly to 0076.

| Input | Android record | Rust settings.growth_lock |
|---|---|---|
| Parent, regardless of children | null | null |
| Other group without growth_locked | level 0, time 0 | `{"level":"unlocked"}` |
| First child type is exactly invite | level 1, supplied expiration | `{"level":"invite","expiration":123}` for value 123 |
| Missing or unknown type | null | null |

At 005e..0076 [0Tp.A07](apk/2.26.43.72-group-growth-lock/growth-long.txt)
uses [required attribute access](apk/2.26.43.72-group-growth-lock/growth-required.txt)
and [signed long parsing](apk/2.26.43.72-group-description/description-long.txt).
The [0iP constructor](apk/2.26.43.72-group-growth-lock/growth-construct.txt)
retains level and expiration. The chat insert path
[0jg.A00](apk/2.26.43.72-group-growth-lock/growth-store.txt) at 0062..0096
writes growth_lock_level and growth_lock_expiration_ts for a non-null
record without converting its time.

**Inferred Rust mapping.** `group list --json` and `group communities --json`
expose the last reply state. A historical settings object lacking this field
returns null. An invalid invite expiration prevents snapshot replacement.
The separate locked flag and ephemeral_expiration remain independent.

**Offline tested.** Fixtures cover all four masks, first-child precedence,
parent exclusion, missing and overflowing times, signed limits, reopen,
legacy JSON, a transition to unlocked and rollback of a malformed batch.

**Unknown.** No time unit, automatic expiry, current permission or live
notification behavior is inferred from the stored value.

## Group setting notifications

**Confirmed in Android 2.26.43.72.** The [0w9.A09 disassembly](rea/2.26.43.72-notification-sync-obligations/handler-overrides.txt)
selects the [first event](#first-group-event-owns-the-supported-change-2026-11-05)
and reads the outer timestamp at 03f0..041e.

* At 1036..1092 locked reads a signed threshold with default zero.
  Unlocked clears the flag. At 3e0c the stored boolean comes from the
  event choice independently of the threshold.
* At 1092..10c6 announcement and not_announcement select true and false.
  At 3eb6..3efc a saved version strictly greater than the event v_id skips
  the update. Equality qualifies. At 402a the boolean changes, and the
  unchanged branch at 4110 also reaches 3f16 for version storage.
  [0zS.A00](apk/2.26.43.72-group-setting-events/announcement-version-read.txt)
  loads announcement_version into [SNS.A00](apk/2.26.43.72-group-setting-events/announcement-version-fields.txt).
  [0zP.A00](apk/2.26.43.72-group-setting-events/announcement-version-save.txt)
  writes it by group. [8B4.A0C](apk/2.26.43.72-group-settings/reply.txt)
  reads a_v_id at 0178..0184 with default zero.
* At 1a6c..1ac4 and 48ae..48dc growth_locked calls
  [8B4.A0D](apk/2.26.43.72-group-growth-lock/growth-parse.txt) on the outer
  notification and ignores null. Growth_unlocked constructs level zero.
  [0wE.A0p](apk/2.26.43.72-group-setting-events/group-growth-update.txt)
  checks for an existing group and schedules the update. The optional
  [system message](apk/2.26.43.72-group-setting-events/group-growth-event.txt)
  is a separate side effect.

**Inferred Rust mapping.** The existing group snapshot stores announcement_version
alongside its flag. Legacy settings start at zero. Missing settings stay absent.
Complete replies establish the initial settings. Invalid numeric metadata
leaves the row intact and follows the existing acknowledgement path for a
valid envelope. No native system message or threshold UI is synthesized.

**Offline tested.** A simulated receive actor checks all six events before
releasing each acknowledgement write. Cases include a version-only advance,
an equal-version change, invalid values, immediate duplicates and an older
announcement after reopening.

**Unknown.** Live delivery and alternate feature branches remain unverified.
Lock and invitation updates use arrival order. The announcement version
comparison does not protect those settings from out-of-order delivery.

## Group join approval notifications

**Confirmed in Android 2.26.43.72.** [0w9.A09](rea/2.26.43.72-notification-sync-obligations/handler-overrides.txt)
at 03f0..041e multiplies outer `t` by 1000 with signed long arithmetic and
uses 08q.A00 when the product is zero. At 1ac4..1b5a the
`membership_approval_mode` branch selects the first nested `group_join`.
Only exact `on` and `off` states qualify. At 1b5a..1c42 it skips the
write when SNS.A01 is strictly newer and persists
`group_join_request_timestamp` in the separate group_notification_version table.
See the [row reader](apk/2.26.43.72-group-setting-events/announcement-version-read.txt)
and [SNS constructor](apk/2.26.43.72-group-setting-events/announcement-version-fields.txt).
The path through 490a..49d8 writes the boolean to 11T.A1C on change.

**Inferred Rust mapping.** Save the timestamp alongside the flag, initially
zero for legacy rows. A complete reply replaces the flag but keeps this
event timestamp. The parent default remains independent. Invalid event
content leaves settings intact while a valid envelope can still be acknowledged.

**Offline tested.** A simulated actor checks the encrypted snapshot before ACK
completion, including equal and stale times, unchanged state at a later time,
duplicate delivery, conflicting children, malformed input and reopening
followed by a full refresh.

**Unknown.** Live behavior and Android side effects for linked groups remain
unverified. The zero or absent time fallback uses the confirmed clock or
local time. Android can also use NTP. Redelivery without a timestamp can
therefore receive a fresh time and cannot be reliably ordered.

## Group member mode notifications

**Confirmed in Android 2.26.43.72.** [0w9.A09](rea/2.26.43.72-notification-sync-obligations/handler-overrides.txt)
reads each selected event through [0Tp.A0I](apk/2.26.43.72-group-settings/text.txt).
A missing byte body returns null. Each update requires metadata, looks up
the group and compares the existing mode before writing.

| Event | Android comparison and destination |
| --- | --- |
| `member_add_mode` | 1ca6..1dd4 compares exactly with `all_member_add` and writes 11T.A07. |
| `member_link_mode` | 1f82..1fc0 compares exactly with `all_member_link`. [0wE.A0u](apk/2.26.43.72-group-member-modes/link-update.txt) updates 11T.A08 at 0104. |
| `member_share_group_history_mode` | 1fc2..1ffc calls [837.A01](apk/2.26.43.72-group-settings/share.txt). [0wE.A0h](apk/2.26.43.72-group-member-modes/history-update.txt) writes 11T.A0B at 0104, including mode zero. |

**Inferred Rust mapping.** Apply in arrival order to saved settings after
envelope validation. A nonmatching body clears the corresponding all-member
flag. History uses the same mapping as full replies. Missing and unknown
bodies yield `unknown`. These are observations of group policy. Individual
privileges and Android system messages are outside this projection.

**Offline tested.** The simulated receive actor checks text and bytes,
case and whitespace mismatches, both all-member history spellings, empty
and unknown history, duplicates and unchanged unrelated settings before
ACK completion. Reopening retains the final modes.

**Unknown.** Live delivery and parity with all metadata rejection paths.

## Group moderation notifications

**Confirmed in Android 2.26.43.72.** The [0w9.A09 handler](rea/2.26.43.72-notification-sync-obligations/handler-overrides.txt)
dispatches three pairs of events.

* At 10c6..110e, `no_frequently_forwarded` and `frequently_forwarded_ok`
  select true and false. At 41c8..425e Android compares and writes 11T.A1A.
* At 1252..12c8, `suspended` and `unsuspended` pass the new state and
  whether `can_auto_file` is present, including a literal "false".
  [0wE.A0x](apk/2.26.43.72-group-moderation/suspension-event.txt)
  updates the group, then checks [0jY.A0Y](apk/2.26.43.72-group-moderation/default-subgroup.txt)
  for group type 3 and repeats the update for the [resolved parent](apk/2.26.43.72-group-moderation/parent.txt).
  [0bC.A0l](apk/2.26.43.72-group-moderation/suspension-write.txt) at
  0078..0080 skips unchanged suspension. On transition it writes 11T.A19
  at 0114. At 00e0..0108 flag 0x3a03 gates 11T.A0C (1 absent, 2 present).
* At 2050..2096, `allow_admin_reports` and `not_allow_admin_reports`
  call [0w9.A04](apk/2.26.43.72-group-moderation/admin-reports.txt).
  [00E.A14](apk/2.26.43.72-group-moderation/feature-flag.txt) must return
  true for 0xe6f before the 11T.A17 write at 00b4.

**Inferred Rust mapping.** Use a nonzero settled property for 14851 or
3695. Without that evidence the transition leaves `can_auto_file` unknown
and report toggles leave the saved setting alone. Full replies reset the
optional transition value to unknown. Only an existing, classified parent
whose key matches the saved link is eligible. Both rows share one transaction.
A duplicate can repair a refreshed parent without rewriting the subgroup.

**Offline tested.** The actor checks forwarding, suspension and unknown
flags before acknowledgement. Store tests cover unsettled and enabled
properties, presence versus content, both directions, duplicate handling,
parent repair and isolation of ordinary linked subgroups.

**Unknown.** Android MobileConfig defaults, overrides and live delivery
remain unverified. Rust records the settings without Android UI side effects.

## Group description and timer notifications

**Confirmed in Android 2.26.43.72.** [0w9.A09](rea/2.26.43.72-notification-sync-obligations/handler-overrides.txt)
at 0ff8..102a passes the outer notification twice to
[8B4.A04](apk/2.26.43.72-group-description/group-description.txt).
It reads body and ID from the nested description. The second argument supplies
timestamp and participant identities. At 3970..3984 and 3af6..3b0a both
parent and ordinary paths compare the [11i.A03 body](apk/2.26.43.72-group-description/description-fields.txt).
Only changed text reaches [0bC.A0o](apk/2.26.43.72-group-content-events/description-update.txt).
[0wj.A0G](apk/2.26.43.72-group-content-events/description-write.txt) then
skips replacement when A04 (ID) compares equal, including two null IDs.

At 11b4..1252, `not_ephemeral` supplies zero and `ephemeral` requires
[integer expiration](apk/2.26.43.72-group-content-events/timer-required.txt).
Flag 0x1be5 selects the branch that also parses the
[optional trigger](apk/2.26.43.72-group-content-events/timer-optional.txt).
At 13f8..1442 and in [0wE.A0t](apk/2.26.43.72-group-content-events/timer-event.txt)
negative values become zero. [7ss.A00](apk/2.26.43.72-group-content-events/timer-check.txt)
requires an existing group and a different duration before
[0bC.A0m](apk/2.26.43.72-group-content-events/timer-write.txt) writes 11T.A03.

**Inferred Rust mapping.** Require the corresponding saved field. Use
a settled nonzero property 7141 for the trigger branch. Missing configuration
selects the plain duration path. Ignore invalid selected values while keeping
the valid envelope acknowledgement path. These updates do not schedule message deletion.

**Offline tested.** The receive actor checks both description comparisons,
author and time selection, conflicting children, deletion, missing and
overflowing expiration, negative duration, disabling, duplicates and reopen.
Store tests exercise malformed and valid triggers with the property enabled.

**Unknown.** Live behavior, native configuration defaults, author mapping
side effects and Android system-message presentation remain unverified.

## Community parent notifications

**Confirmed in Android 2.26.43.72.** [0w9.A09](rea/2.26.43.72-notification-sync-obligations/handler-overrides.txt)
selects `link_type=parent_group` at 1548..1578 and
`unlink_type=parent_group` at 189a..18ca. [0w9.A03](apk/2.26.43.72-community-links/group-set.txt)
collects non-null [A02 results](apk/2.26.43.72-community-links/group-entry.txt)
from direct group children. A02 requires a typed JID and nonempty subject.
Malformed subject_ts falls back to zero. For these fixed-role records
[89S.equals](apk/2.26.43.72-community-links/entry-equality.txt) distinguishes
JID, subject and time. Each path requires exactly one distinct result.

* Link at 444a..4506 builds the receiving group as type 2 and passes it
  with the parent to [0wE.A0J](apk/2.26.43.72-community-links/link.txt).
  [8bT.run](apk/2.26.43.72-community-links/link-task.txt) at 1a16..1a32
  updates the [group type](apk/2.26.43.72-community-links/type-save.txt)
  and [parent association](apk/2.26.43.72-community-links/link-save.txt).
* Unlink at 18ca..192c excludes reason 3 (`integrity_delete_parent` at
  19f8..1a10) and type 6 (general chat). [0jY.A0T](apk/2.26.43.72-community-links/unlink.txt)
  schedules [8bk.run](apk/2.26.43.72-community-links/unlink-task.txt).
  At 085a..0870 it [removes the link](apk/2.26.43.72-community-links/unlink-save.txt)
  by subgroup and resets type to zero.

**Inferred Rust mapping.** Require a classified receiving snapshot and
reject self-links. Update its classification and parent address in a single
write. A missing parent stays unresolved in [community inspection](#saved-community-links).
The descriptor does not create or rename a parent. Unlink uses the receiving
subgroup as its key. No version or prior-parent comparison was found in this
path, so an older unlink arriving after a relink can clear the newer link.

**Offline tested.** The simulated actor checks the snapshot and community
index before ACK completion, including missing subjects, self-links, duplicate
and conflicting descriptors, ignored reasons, replay, relinking and restart.
A general chat retains its parent on unlink.

**Unknown.** Live delivery, Android system notices and
parent-side membership updates remain unverified.

## Community sibling notifications

**Confirmed in Android 2.26.43.72.** [0w9.A09](rea/2.26.43.72-notification-sync-obligations/handler-overrides.txt)
at 1578..15f4 reads direct group descriptors with [A02](apk/2.26.43.72-community-links/group-entry.txt)
and wraps them with the presence of `hidden_group`. The linked hash set uses
[7y3.equals](apk/2.26.43.72-community-siblings/hidden-equality.txt), which compares
both the descriptor and flag. At 1660..1756 a resolved parent leads to
[0jY.A0S](apk/2.26.43.72-community-siblings/link-set.txt) and a separate
[0bC.A0k](apk/2.26.43.72-community-siblings/hidden-update.txt) write to
11T.A12 for each distinct wrapper. The hidden loop remains reachable when
the parent lookup fails. Unlink at 1a10..1a48 and 4522..456e calls
[0ja.A06](apk/2.26.43.72-community-links/unlink-save.txt) for each target
without the group-type reset used by parent notifications.

The parent-side `sub_group` branches at 12f4..137a and 180c..1898 build
system notices 0x6e and 0x6f. No direct membership write was identified
there. See [journal projection](#parent-side-community-notices).

**Inferred Rust mapping.** Accept first-event sibling changes from a saved
default subgroup. Ignore self, parent and invalid descriptors. The final
distinct wrapper determines a known group's hidden flag. Preserve the
snapshot classification and apply all changes in one write transaction.
The community index reports an ordinary group with a sibling association
as a linked subgroup. Without a classified snapshot, retain just the
encrypted association until unlink or a complete reply. Such entries
have null settings and confer no sending authority. No parent address
is inferred when absent. Unlinks use the subgroup key in arrival order.

**Offline tested.** The actor test covers a mixed batch before ACK,
repeated hidden flags, replay, reopening, full-reply replacement, missing
parent, unlink and rollback on a corrupt later row.

**Unknown.** Live ordering, notices and hidden status for unfetched groups.

## Parent-side community notices

**Confirmed in Android 2.26.43.72.** [0w9.A09](rea/2.26.43.72-notification-sync-obligations/handler-overrides.txt)
at 12f4..137a and 180c..1898 builds 21H (0x6e) for link and 21K (0x6f)
for unlink when the type is `sub_group`. Each receives the actor, timestamp
and [ordered set](apk/2.26.43.72-community-links/group-set.txt) of type-2
[descriptors](apk/2.26.43.72-community-notices/notice-descriptor.txt).
[89S.equals](apk/2.26.43.72-community-links/entry-equality.txt) compares
subject time before [21G.A14](apk/2.26.43.72-community-notices/notice-groups.txt)
copies ID, subject and group type into [GroupNode](apk/2.26.43.72-community-notices/notice-node.txt)
with a final zero. [1z6.A12](apk/2.26.43.72-community-notices/notice-list.txt)
replaces the list in iteration order. Two different times may therefore
produce identical displayed descriptors.

**Inferred Rust mapping.** A validated first event commits a typed
`SyncEvent::CommunityNotice` and its replay marker together before ACK.
The marker uses account generation, parent route and notification ID.
A group snapshot is unnecessary. No group, association or participant
record is created. Full `events` output includes private subjects and
structured identities. Use `events --summary` for the kind alone.
The outer time uses the same fallback as join approval.

**Offline tested.** A simulated actor checks journal visibility before
ACK completion, ordered duplicate handling, link and unlink, redacted
debug formatting, absence of membership, replay across restart and
reuse of the same notification ID on a different route.

**Unknown.** Live delivery, native deduplication and UI behavior remain
unverified. The journal marker is a local persistence choice.

## Group create notifications

**Confirmed in Android 2.26.43.72.** [0w9.A09](rea/2.26.43.72-notification-sync-obligations/handler-overrides.txt)
at 04c2..051c requires the first child of create to be group.
At 2966..298a [0Dn.A06](apk/2.26.43.72-group-create-event/create-id.txt)
selects [A05](apk/2.26.43.72-group-create-event/create-group-jid.txt)
for ordinary group IDs and appends the group domain. At 2990..2a26 the
handler reads creator, creation, subject, subject time and announcement
version. [838.A01](apk/2.26.43.72-group-create-event/create-members.txt)
calls [8B4.A05](apk/2.26.43.72-group-create-event/create-map.txt)
to build an ordered participant map. At 2aba..2ad8 size defaults to
the string zero and uses Integer.parseInt. At 2b72..2b82 the larger of
size and map count wins. At 2cd4..2cec the companion sharing flag tests
child presence. The [82T record](apk/2.26.43.72-group-create-event/create-record.txt)
goes to [0wE.A0f](apk/2.26.43.72-group-create-event/create-store.txt)
at 2d14. Its new-chat writes include 0c24..0c68. The handler also saves
subject and announcement versions at 2d1a..2d36.

**Inferred Rust mapping.** Require the bare ID to match a concrete group
route. Reuse the full snapshot parser, including truncation rejection,
description validation and exclusion of refused participants. Retain
supported times in seconds. Leave subject owner absent and auto-add disabled
flag false because the selected constructor does not read them. Only a
missing row or exact empty invite stub qualifies. Keep the saved invite code.
The existing snapshot writer emits GroupCreated for a missing row or
normal deltas when completing a stub. Store a generation, group and
notification ID marker in the same transaction so replay cannot restore
a removed row. Malformed content leaves a valid envelope eligible for ACK.

**Offline tested.** Actor fixtures cover first-child selection, route mismatch,
invalid size and announcement version, conflicting data, refused and duplicate
participants, journal visibility before ACK, reopening and late creation.
Store fixtures exercise invite preservation, legacy row protection and
replay after removal.

**Unknown.** Live delivery, temporary group migration, existing-group
reconciliation, alternate addressing modes, reason-specific system notices
and native acknowledgement policy remain unverified.

## Group deletion notifications

**Confirmed in Android 2.26.43.72.** [0w9.A09](rea/2.26.43.72-notification-sync-obligations/handler-overrides.txt)
selects the first event and decodes delete reasons at 0520..0592. At
0686..0786 both the default case and `deactivate_general_chat` reach
[0wE.A0B](apk/2.26.43.72-group-delete-event/deactivate.txt), which passes
state 1 to [0bC.A0j](apk/2.26.43.72-group-delete-event/state.txt).
For `delete_parent`, types 3 and 6 also reach A0B. A parent instead calls
[0jY.A0Q](apk/2.26.43.72-group-delete-event/parent.txt), which removes
parent participants and invokes [A0R](apk/2.26.43.72-group-delete-event/unlink.txt).
The empty collection passed to [0jM.A04](apk/2.26.43.72-group-delete-event/parent-links.txt)
clears the parent associations. The integrity branch at 0650 and 2d66
has separate membership handling via [0wE.A0C](apk/2.26.43.72-group-delete-event/membership.txt).

**Inferred Rust mapping.** Require a matching classified local group and a
parseable timestamp when present. Keep a parent tombstone, exclude it from
the community index, clear parent members and detach matching child and
sibling links. Preserve child classification and message history. Deactivation
survives snapshot refresh and prevents new recipient planning. A generation,
group and notification ID marker commits with the changes.

**Offline tested.** Actor ACK ordering, restart, recipient refusal,
parent cleanup, unrelated sibling preservation and replay after relinking.

### Integrity deletion

**Confirmed in Android 2.26.43.72.** In the same handler, 0666..0686
dispatches a parent to 2d66. A direct default subgroup event exits at
4410. Other classes call A0C and then reach A0B because the reason was
reset to zero before 0776. A0C collects the phone and LID, calls
[0i9.A0V](apk/2.26.43.72-group-integrity/remove-self.txt) and, when the
participant cache is available, clears roles at 009c. It also notifies
[the location manager](apk/2.26.43.72-group-integrity/leave-location.txt).

The parent branch reads [the default record](apk/2.26.43.72-group-integrity/default.txt).
[2DA.A00](apk/2.26.43.72-group-delete-event/subgroup-set.txt) and
[2DA.A01](apk/2.26.43.72-group-delete-event/other-set.txt) partition children
by [0i9.A0l](apk/2.26.43.72-group-integrity/member.txt). The latter set
inverts the predicate. At 2db6 the handler removes type 3 from the
participating set. State 3 and A0C apply to the parent and, when resolved,
that participating default group. Both remaining sets go through
[0jY.A0T](apk/2.26.43.72-group-integrity/unlink.txt) and
[8bk.run](apk/2.26.43.72-community-links/unlink-task.txt) 085a..0870,
which clears links and writes group type zero.

**Inferred Rust mapping, offline tested.** Use the saved account phone and
own LID against participant rows, following the
[1fm.A0c](apk/2.26.43.72-group-integrity/member-list.txt) path. A match
preserves the default link and applies integrity state. A negative result
requires a nonempty list and local identity for every represented namespace.
Otherwise keep that row untouched. Remove matching sibling-only links and
reset other classified subgroups to ordinary. Tests exercise the two
membership outcomes, unresolved identity, fallback deactivation, role
cleanup and duplicate delivery after relinking.

**Unknown.** Multiple conflicting
default records, live behavior, location-sharing cleanup, reactivation
and system notices remain open.

## Cached group participation

**Confirmed in Android 2.26.43.72.** [0i5 class initialization](apk/2.26.43.72-group-participation/states.txt)
defines five states. [0iB.A05](apk/2.26.43.72-group-participation/participants.txt)
scans participants for the local identity at 0064..0078. A match passes
the rank to [A03](apk/2.26.43.72-group-participation/rank.txt), where
0, 1 and 2 select participant, admin and super admin. Unknown ranks skip
the write. A miss selects not participant. [A01](apk/2.26.43.72-group-participation/write.txt)
updates chat participation_status and the cached record.

[0i9.A0l](apk/2.26.43.72-group-participation/membership.txt) checks
[0iB.A06](apk/2.26.43.72-group-participation/cached.txt) first.
[0Fy.A0J](apk/2.26.43.72-group-participation/lookup.txt) returns unset
for a missing record. Only unset falls through to the participant map.
[A07](apk/2.26.43.72-group-participation/member.txt) accepts all three
positive ranks.

**Inferred Rust mapping.** Read `participation` with `group list --json`.
A complete save or roster change computes the local role from the saved
phone and LID. Use unset for legacy records, unsupported rank strings and
unresolved absence. This prevents an older positive rank surviving an
unrecognized replacement. Removing the last known self address from a
one-member list records not participant. Parent deletion and integrity
cleanup also record departure. Integrity reconciliation uses cached
participation first. This field grants no routing permissions.

**Offline tested.** Creation before ACK and after reopen, full refresh,
promotion, demotion, removal, rejoin, repeated notifications, legacy
decoding, unsupported rank and integrity cleanup.

**Unknown.** Live delivery, all native identity aliases and cache update
ordering relative to independent account changes remain unverified.

## Participant number changes

**Confirmed in Android 2.26.43.72.** [0v6.A01](apk/2.26.43.72-group-modify/envelope.txt)
014e..0156 copies [Eoh.A01](apk/2.26.43.72-group-modify/stanza.txt)
(the participant at 0060 and 00e8) into the handler.
[0w9.A09](rea/2.26.43.72-notification-sync-obligations/handler-overrides.txt)
0014..001c reads this old user. At 0844..08b4 it takes the first value
of [838.A01](apk/2.26.43.72-group-modify/map.txt). The
[8B4.A05 participant map](apk/2.26.43.72-group-create-event/create-map.txt)
skips missing user JIDs. [843.A00](apk/2.26.43.72-group-modify/participant.txt)
and [3GI construction](apk/2.26.43.72-group-modify/record.txt) place
the replacement user in A03.

Offsets 4694..46f2 [look up](apk/2.26.43.72-group-modify/lookup.txt)
and [remove](apk/2.26.43.72-group-modify/remove.txt) the old member.
The saved A00 rank passes through [1fm.A0S](apk/2.26.43.72-group-modify/add.txt)
to [1fm.A00](apk/2.26.43.72-group-modify/upsert.txt), which overwrites
an existing destination rank at 0026. A destination matching self is
removed first. The handler calls [0i9.A0f](apk/2.26.43.72-group-modify/save.txt).
Missing chat, missing old member or absent local participation reaches
[0yO.A05](apk/2.26.43.72-group-modify/recovery.txt) at 4706..47a8.

**Inferred Rust mapping.** Apply the first event only. Require distinct
user addresses, a valid group route and a valid timestamp when present.
Preserve the old role and recompute cached participation. Use the existing
interactive group-info action for recovery. Unset local participation
alone does not trigger recovery. Deactivated rows stay untouched. The
roster, any queued action and the replay marker commit together before
ACK. The marker uses account generation, group and notification ID.

**Offline tested.** Rank transfer before ACK, participant selection, existing
destination, local role change, missing roster recovery and redelivery after
restart and rejoin.

**Unknown.** Live behavior, exact recovery scheduling and wire context,
native alias resolution, device metadata, location sharing and system
notices remain open. Rust does not transfer identity keys or sessions.

## Community admin notices

**Confirmed in Android 2.26.43.72.** [0w9.A09](rea/2.26.43.72-notification-sync-obligations/handler-overrides.txt)
07ec..083c and 0c14..0c64 parse `linked_group_demote` and
`linked_group_promote` with [838.A01](apk/2.26.43.72-group-modify/map.txt).
Both require a nonempty participant map. Offsets 0dae..0dc0 and
0c70..0c7e check for type 3. The two branches copy the ordered key set to
[1fI.A01](apk/2.26.43.72-community-admin-notices/system-message.txt)
with status 0x51 for promotion or 0x52 for demotion.

Only demotion checks [0i9.A0m](apk/2.26.43.72-community-admin-notices/is-admin.txt)
or local inclusion in the affected users at 0d1c..0d44.
[0iB.A08](apk/2.26.43.72-community-admin-notices/admin-state.txt)
accepts admin and super admin. An unset rank falls through to
[1fm.A0d](apk/2.26.43.72-community-admin-notices/admin-fallback.txt).

**Inferred Rust mapping.** On a saved active default subgroup, journal the
actor, affected users, promotion flag, route, ID and timestamp. Deduplicate
users by first occurrence. The visibility decision and any event share a
transaction keyed by generation, group and notification ID. This prevents a
hidden demotion appearing on replay after a later promotion. The event
leaves both local and remote roster roles unchanged. Inspect the redacted
kind with `events --summary` or the full payload with `events`.

**Offline tested.** The actor regression checks ordering and visibility
before ACK, self demotion, later admin access, redacted debug output,
unchanged membership, restart and replay.

**Unknown.** Live delivery and alias equivalence remain unverified.
Self promotion also calls [0jY.A0U](apk/2.26.43.72-community-admin-notices/promote-self.txt)
on the parent. Self demotion schedules [8bR.run](apk/2.26.43.72-community-admin-notices/demote-self.txt)
case 18 for suggested groups. See [parent state](#community-admin-parent-state) for the supported effects.

## Community admin parent state

**Confirmed in Android 2.26.43.72.** On self promotion, 0w9.A09
0ca8..0cde resolves the [parent](apk/2.26.43.72-community-admin-effects/parent-lookup.txt)
and passes false to 0jY.A0U. [3eO.run](apk/2.26.43.72-community-admin-effects/dialog.txt)
case 28 persists the flag as has_new_community_admin_dialog_been_acknowledged.
On self demotion the [8bR constructor](apk/2.26.43.72-community-admin-effects/demote-args.txt)
assigns the parent to A01 and announcement group to A02. Case 18 exits
when parent 11T.A0u is true. The two non-admin subgroup creation events
at 2028..204c dispatch through [Fch.run](apk/2.26.43.72-community-admin-effects/creation-toggle.txt)
to [0wE.A0o](apk/2.26.43.72-community-admin-effects/creation-policy.txt),
which identifies that flag and writes it at 00d0.

[Manager.A05](apk/2.26.43.72-community-admin-effects/schedule.txt)
selects [3k9 case 48](apk/2.26.43.72-community-admin-effects/dispatch.txt).
[Manager.A00](apk/2.26.43.72-community-admin-effects/fetch.txt) passes the
parent and hint through [A01](apk/2.26.43.72-community-admin-effects/query.txt)
to [GetSuggestedGroupsGraphQlHandler.A00](apk/2.26.43.72-community-admin-effects/suggestions.txt).
Offsets 00a8..00f4 put both raw JIDs and INTERACTIVE into group_input.
The [persisted ID map](apk/2.26.43.72-usync-mex-query-id/persisted-ids.json)
assigns server document 26012055225051917 to QuerySuggestedGroups.

**Inferred Rust mapping.** Store the dialog reset or announcement hint with
the notice and replay decision. Inspect both via `group list --json`.
Promotion and enabling non-admin creation clear the hint. The library
`groups::suggested_groups_request` reads both active snapshots together
and requires a current default-subgroup link and known disabled setting.
It builds the [JSON MEX envelope](mex.md) offline. The hint is a saved
observation, never permission to transmit.

**Offline tested.** Self and peer changes, policy toggles, replay after
demotion, snapshot refresh, unlinked hint refusal, exact query variables
and an empty action queue.

**Unknown.** Live transport selection,
dialog acknowledgement by the UI and policy-change system messages remain
unverified.

## Suggested group results

**Confirmed in Android 2.26.43.72.** [GetSuggestedGroupsGraphQlHandler.A00](apk/2.26.43.72-community-admin-effects/suggestions.txt)
0132..0164 checks the Java UTF-16 hash of the group type against
`0xc3e26f86`. The spelling is unknown. The test uses a synthetic hash
preimage. [0iM.A05](apk/2.26.43.72-suggested-group-response/required.txt)
requires sub_group_suggestions and each node and creator object.
[A0A](apk/2.26.43.72-suggested-group-response/edges.txt) and
[A09](apk/2.26.43.72-suggested-group-response/array.txt) project missing
arrays as empty and skip nonobject edges. The handler builds
[3G4](apk/2.26.43.72-suggested-group-response/model.txt) rows in edge order,
using [2LC.A08](apk/2.26.43.72-suggested-group-response/time.txt) for
creation time and [0iM.A0G](apk/2.26.43.72-suggested-group-response/boolean.txt)
for existing and hidden flags. [Manager.A06](apk/2.26.43.72-community-admin-effects/apply.txt)
compares sets and updates parent-scoped storage.

**Inferred Rust mapping.** `MexJsonResponse::suggested_groups` projects the
ordered list. `groups::prepare_suggested_groups` creates a fresh offline IQ
and replaces the pending ID for the parent. It sends nothing. Supply an
authenticated result to `groups::apply_suggested_groups`. An unchanged
account fingerprint, ID and both snapshots are required. The encrypted
checkpoint preserves edge order and duplicates. Storage requires an
explicit array with no discarded edges and no server errors. Saving and
consuming the pending ID share one transaction.

`group suggestions <PARENT>` prints a count. With `--json`, the historical
result includes private addresses and labels. Null means no accepted result
for this account. An empty array means an accepted empty list. Reading does
not join groups, change the roster or dispatch any requests.

**Offline tested.** Restart, stale and superseded queries, duplicate replies,
invalid required fields, integer conversion, explicit empty replacement and
preservation of a previous result after a malformed reply.

## Suggestion cache order and change detection

**Confirmed in Android 2.26.43.72.** [MemberSuggestedGroupsManager.A06](apk/2.26.43.72-community-admin-effects/apply.txt)
at 0008–0054 compares the A03 cache and incoming rows as sets. It combines
both [differences](apk/2.26.43.72-suggestion-cache/difference.txt) by
[union](apk/2.26.43.72-suggestion-cache/union.txt).
[3G4.equals](apk/2.26.43.72-suggested-group-response/equality.txt) checks
all nine fields, so even an edited description can trigger a change.
On a nonempty difference [0bC.A0r](apk/2.26.43.72-suggestion-cache/indicator.txt)
receives [false](apk/2.26.43.72-suggestion-cache/false-value.txt) for 11T.A15.
[11Q.A01](apk/2.26.43.72-suggestion-cache/banner-read.txt) at 03f2–0416 and
[7PC.A0O](apk/2.26.43.72-suggestion-cache/banner-write.txt) at 0172 and 02ee
identify the field as `is_pending_suggestions_banner_acknowledged`.

A06 at 011a–0138 rebuilds the TreeSet with the comparator used by
[A03](apk/2.26.43.72-suggestion-cache/cache.txt).
[3eR.compare](apk/2.26.43.72-suggestion-cache/order.txt) orders by ascending
[signed creation time](apk/2.26.43.72-suggestion-cache/long.txt), then group
and creator [raw JID strings](apk/2.26.43.72-suggestion-cache/jid.txt) in Java UTF-16 order.

**Inferred Rust mapping.** `group suggestions <PARENT> --cache` uses a stable
sort and keeps the first row for each equal comparator key. The default
view preserves response order and duplicates. Compare the previous cache
(empty without a result for this account) against the full incoming set.
`changed` describes this comparison alone. A change clears
`banner_acknowledged`, otherwise it retains its value. Older records have
null flags until known. JSON exposes private rows.

**Offline tested.** Signed time extremes, lexical ties, conflicting metadata,
reordering, duplicate entries, reopening storage and malformed replies.

**Unknown.** Live refresh and UI acknowledgement remain open.

## Suggestion reload and counters

**Confirmed in Android 2.26.43.72.** [8Oz.ATc](apk/2.26.43.72-suggestion-counts/schema.txt)
00ce–00de keys rows by parent, group and creator. [3Zc.A02](apk/2.26.43.72-suggestion-cache/write.txt)
0104–0114 passes conflict mode 5 (replace) through
[0KU.A09](apk/2.26.43.72-suggestion-counts/insert.txt) to insertWithOnConflict.
Creation time is outside the key, so the last insertion wins even if older.
A02 omits nonpositive participant counts. ATc passes zero through
[6ok.A0R](apk/2.26.43.72-suggestion-counts/defaults.txt) for that column.
[3Zc.A00](apk/2.26.43.72-suggestion-counts/read.txt) reads times descending
and participant counts as longs. [Manager A03](apk/2.26.43.72-suggestion-cache/cache.txt)
then inserts the rows into the ascending TreeSet.

[8bX.run](apk/2.26.43.72-suggestion-counts/counts.txt) at 039a counts distinct
group JIDs for a parent. At 0402–044a it reads
`suggested_groups_view_time_seconds`, using zero if missing or null. At
0472–04d4 it counts all rows strictly newer than that time and passes the
two integers to 86g. Two recent creators suggesting one group contribute
one distinct group and two new suggestions.

**Inferred Rust mapping.** Project the saved response as successful inserts
into an empty parent table. `group suggestions <PARENT> --reloaded` returns
the resulting cold cache. `--counts [--view-time-seconds N]` returns only
`distinct_groups` and `new_suggestions`. Both preserve the original response,
view time and banner state. No accepted response yields JSON null.

**Offline tested.** Older replacement, duplicate rows, multiple creators,
nonpositive count normalization, strict signed cutoffs, missing results and
empty results after restart.

**Unknown.** Failed database writes and live refresh.

## Suggestion view time

**Confirmed in Android 2.26.43.72.** The management view model branch in
[3jj.invokeSuspend](apk/2.26.43.72-suggestion-view/view.txt) at 1140–11e8
takes the community JID from A06. It converts [08q.A00](apk/2.26.43.72-suggestion-view/now.txt)
milliseconds to seconds using TimeUnit, updates
`community_settings.suggested_groups_view_time_seconds` by community JID,
then inserts if the update matched no row. This store is independent of
suggestion rows. [8bX.run](apk/2.26.43.72-suggestion-counts/counts.txt)
uses that value at 0402–0472 for the strict creation-time cutoff.

**Inferred Rust mapping.** `group suggestions <PARENT> --mark-viewed` explicitly
records a management view. It upserts an encrypted, account-bound checkpoint
even before the first result. It leaves the pending banner acknowledgement
unchanged and sends no receipt. JSON returns `view_time_seconds`.
`--counts` reads rows and cutoff in the same transaction. Missing or stale
account markers use zero. `--view-time-seconds` changes one read only.

**Offline tested.** Pre-result write, restart, parent isolation, foreign
authority, read override, backward clock correction, signed truncation,
unchanged banner and incompatible CLI modes.

**Unknown and incomplete.** The native clock prefers an elapsed-time NTP
baseline. Rust uses the available [fallback](token-clock-producers.md) with a
confirmed elapsed baseline or wall time adjusted by the saved offset. Native
UI activation and downstream observer dispatch remain unported.

## Suggestion management sections

**Confirmed in Android 2.26.43.72.** [Management activity onCreate](apk/2.26.43.72-suggestion-management/activity.txt)
01ca–01d4 passes 21 to [3jj.A02](apk/2.26.43.72-suggestion-management/factory.txt).
[3jj.invokeSuspend](apk/2.26.43.72-suggestion-view/view.txt) case 21 at
104c–1088 chooses [ADMIN or MEMBER](apk/2.26.43.72-suggestion-management/role.txt).
[0i9.A0m](apk/2.26.43.72-suggestion-management/admin.txt) checks
[stored rank](apk/2.26.43.72-suggestion-management/rank.txt) when available
and otherwise consults the [local roster](apk/2.26.43.72-suggestion-management/roster.txt).
The coroutine invokes the management model at 10d0 before updating view time.

[MemberSuggestedGroupsManagementViewModel.A02](apk/2.26.43.72-suggestion-management/model.txt)
iterates the sorted cache. At 0054–007c MEMBER skips any creator failing
[09O.BVC](apk/2.26.43.72-suggestion-management/own.txt), which compares both
phone and LID. At 007e–00da it branches on [3G4.A07](apk/2.26.43.72-suggestion-management/record.txt).
Existing groups use a map keyed by group JID. Only the first visible
suggestion adds a [row](apk/2.26.43.72-suggestion-management/row.txt).
The other branch adds each proposal. At 00dc–017a the model emits nonempty
sections in existing then proposed order. The total excludes headers.

**Inferred Rust mapping.** `group suggestions <PARENT> --management` reads
the saved role, own identifiers and suggestions in one transaction. Missing
or deactivated parent snapshots use member visibility. Missing own identifiers
cannot match a creator. JSON returns null without a saved response, otherwise
`admin`, `existing` and `proposed`. Empty arrays represent omitted headers.
Inspection leaves the raw rows, counts and view time intact. Use
`--mark-viewed` separately for the local view-time write.

**Offline tested.** Unknown identity, own LID, earlier foreign creator for
the same group, repeated proposals, roster fallback, explicit rank changes,
preserved response and counters, and mutually exclusive CLI modes.

**Unknown.** Live refresh, contact presentation and UI callbacks remain open.

## Bulk suggestion selection

**Confirmed in Android 2.26.43.72.** [Management A06](apk/2.26.43.72-suggestion-bulk/state.txt)
0048–009e looks up per-group state and preserves unmatched values.
[3Fq](apk/2.26.43.72-suggestion-bulk/selection.txt) stores the state in A00.
[Management A0w](apk/2.26.43.72-suggestion-bulk/bulk.txt) 003a–00e6 skips
headers and nonzero states, preserving visible order. An empty list launches
no job. [3jP.invokeSuspend](apk/2.26.43.72-suggestion-bulk/job.txt) case 1
checks [07p.A0T](apk/2.26.43.72-suggestion-bulk/availability.txt) before the
member restriction at 019a–0200. Members can only cancel.

At 0218–029a approval computes excess as [first](apk/2.26.43.72-suggestion-bulk/first.txt)
plus selected count minus [second](apk/2.26.43.72-suggestion-bulk/second.txt).
With positive excess, first at or above second yields 2hP. Otherwise an
unconfirmed operation yields 2hO with selected count and count minus excess.
Confirmation proceeds with the whole list. At 029a–039e the
[action ordinal](apk/2.26.43.72-suggestion-bulk/actions.txt) selects
[group and creator pairs](apk/2.26.43.72-suggestion-bulk/target.txt) for
approve or reject, and group IDs for cancel.

**Inferred Rust mapping.** Treat the pair as current count and limit. Supply
the predicate and view inputs as JSON on stdin (maximum 64 KiB). For example,

```sh
printf '%s\n' '{"action":"approve","available":true,"capacity":[8,10],"confirmed":false,"row_states":{}}' |
  whatsapp-cli group suggestions 901@g.us --bulk-preview
```

`row_states` maps group JIDs to signed integer states, initially zero.
A missing saved result returns null in JSON. Only `selected` includes private
targets. Inspection does not queue a job, change view time or contact a server.

**Offline tested.** Empty selection, nonzero state exclusion, repeated group
IDs, member restriction, unavailable predicate, exact fit, partial capacity,
confirmation, full capacity and invalid capacity.

**Unknown.** Live capacity inputs, action transport and server results.

## Saved suggestion capacity

**Confirmed in Android 2.26.43.72.** The [management constructor](apk/2.26.43.72-suggestion-capacity/initial.txt)
sets the first count to zero. [A05](apk/2.26.43.72-suggestion-capacity/refresh.txt)
at 0014–0046 replaces the [pair](apk/2.26.43.72-suggestion-capacity/pair.txt).
[0jY.A02](apk/2.26.43.72-suggestion-capacity/count.txt) takes the size of
[0ja.A04](apk/2.26.43.72-suggestion-capacity/links.txt), a copy of the
parent's subgroup set. [0ja.A05](apk/2.26.43.72-suggestion-capacity/populate.txt)
joins subgroup information to relationships, groups by parent and adds
[decoded records](apk/2.26.43.72-suggestion-capacity/decode.txt) to sets.
The second count is integer property 0x4d6 (1238) plus one.
The [08Y constructor](apk/2.26.43.72-count-hold-config/default-map-constructor-excerpts.txt)
calls A0Q at 43be. [A0Q](suggestion-capacity-default.txt) boxes 100 into v3
at 0876–0882 and passes that unchanged register to the map for 0x4d6 at
09b8–09ca. The bundled limit is therefore 101.

**Inferred Rust mapping.** Omit `capacity` from the bulk preview JSON to
resolve management visibility, subgroup links and the last settled property
in a single read transaction. For example, use
`{"action":"approve","available":true}`. The response includes
`capacity` as [used, limit] and `capacity_source` as `saved_property`,
`apk_default` or `override`. Both are null when the check is skipped.
Explicit pairs affect only that preview. Negative and overflowing saved
limits are rejected. The community index counts a snapshot and an association
for the same child once. A missing classified parent cannot supply capacity.

**Offline tested.** Zero links, duplicate and unrelated associations, an
unanswered property request, a settled override across restart, the partial
capacity prompt and a temporary manual override.

**Unknown.** Local links can be incomplete. A settled property lookup does
not reproduce every MobileConfig source. Live server capacity remains unknown.

## Bulk suggestion results

**Confirmed in Android 2.26.43.72.** [Management A03](apk/2.26.43.72-suggestion-bulk/dispatch.txt)
0090–00da creates an initial map from bucket 0 to the selected group IDs.
[SubgroupSuggestionActionProtocolHelper.A00](apk/2.26.43.72-suggestion-result/action.txt)
03b0–03c2 combines three filtered ID lists into [2hK](apk/2.26.43.72-suggestion-result/response.txt).
BWK and BWM produce 2hL. [3jy.invokeSuspend](apk/2.26.43.72-suggestion-result/job.txt)
case 18 at 1af2–1be8 assigns all selections to bucket 1 on 2hL, or to
bucket 2 for an empty 2hK list. With a nonempty list it assigns those IDs to
bucket 1 and the [remaining selections](apk/2.26.43.72-suggestion-result/difference.txt)
to bucket 2. [07Z.A1M](apk/2.26.43.72-suggestion-result/subtract.txt) excludes
every occurrence of a listed ID.

The [collector](apk/2.26.43.72-suggestion-result/emit.txt) at 0068–018c
[inverts the map](apk/2.26.43.72-suggestion-result/invert.txt) and maps buckets
0, 1 and 2 to row states 1, 5 and the action argument, respectively.
[3jP](apk/2.26.43.72-suggestion-bulk/job.txt) 0332–039e supplies 2 for approval,
3 for rejection and 4 for cancellation. [A00](apk/2.26.43.72-suggestion-result/notify.txt)
counts the action states and [A06](apk/2.26.43.72-suggestion-bulk/state.txt)
applies changes by group, preserving rows without an update.

**Inferred Rust mapping.** State 1 is pending and 5 is failure. In the
`--bulk-preview` input, add `"simulated_result":{"kind":"failure"}` for a
whole-job failure or `"simulated_result":{"kind":"reply","failed_groups":[]}`
for success. List selected group IDs in `failed_groups` for partial failure.
The optional simulation is local. Unknown IDs in a selected reply cause a
redacted error. JSON `updates` contains `pending` and `settled` maps and
distinct group counts `completed` and `failed`. Without a selection or
simulation, `updates` is null. Merge settled entries into the next input's
`row_states` to simulate the next view. No saved state changes.

**Offline tested.** Mixed results, repeated group IDs, unrelated errors,
whole-job failure, all three action states, confirmation without dispatch,
subsequent selection and debug redaction.

**Unknown.** Live responses, notification presentation and durable changes
to the underlying community remain unverified.

## Binary suggestion action results

**Confirmed in Android 2.26.43.72.** [7Oq constructor](apk/2.26.43.72-suggestion-iq/root.txt)
0050–010e walks `sub_group_suggestions_action` and the approve, reject and
cancel branches. At 018e–03ca the parser supplies bounds 1 and 1000 and
[8RN.ABJ](apk/2.26.43.72-suggestion-iq/parse.txt) cases 27 (cancel),
28 (reject) and 30 (approve) for `sub_group_suggestion` items.
[8B8.A02](apk/2.26.43.72-suggestion-iq/field-A02.txt) reads group `jid`.
[A07](apk/2.26.43.72-suggestion-iq/field-A07.txt) requires user `creator`
and that group for approve and reject.

[6of.A1Z](apk/2.26.43.72-suggestion-iq/name.txt) names the `error` attribute.
[A08](apk/2.26.43.72-suggestion-iq/field-A08.txt) recognizes 404.
Approval additionally checks [409](apk/2.26.43.72-suggestion-iq/error-U.txt),
[419](apk/2.26.43.72-suggestion-iq/error-V.txt),
[433](apk/2.26.43.72-suggestion-iq/error-W.txt) and
[8SX](apk/2.26.43.72-suggestion-iq/error-X.txt) via
[8B6.A03](apk/2.26.43.72-suggestion-iq/internal.txt) for 500.
[The action helper](apk/2.26.43.72-suggestion-result/action.txt) extracts
the affected group IDs before the management view updates.

**Inferred Rust mapping.** In private `--bulk-preview` stdin JSON, set
`simulated_result.kind` to `iq`, `expected_id` to the original IQ ID and
`frame_hex` to the local hexadecimal binary-node payload including its
flags byte. The 64 KiB stdin limit includes the entire document.
The comparison dictionary decodes a single result. When selected, the
preview requires exactly one matching branch, leaf rows, matching creators
where applicable, and one result for every selected target including repeats.
These are local correlation checks. Row order can differ. Unknown errors
abort inspection. JSON `updates.errors` contains the recognized strings
by group, preserving repeated errors. Any error marks that group failed.
Synthetic inputs leave the error map empty.

**Offline tested.** Encoded fixtures cover all five approval errors, reordered
results, typed and text JIDs, cancellation multiplicity, wrong creator, ID,
action, unknown error, missing rows, malformed and trailing data.

**Unknown.** Native tolerance for partial or mixed branches,
live response shapes and sender authentication. This inspector
does not authenticate the input or write server outcomes.

## Optional suggestion reply identities

**Confirmed in Android 2.26.43.72.** [8RN.ABJ](apk/2.26.43.72-suggestion-iq/parse.txt)
11ea–11fc and 130e–1320 call [8B8.A07](apk/2.26.43.72-suggestion-iq/field-A07.txt)
and [A0B](apk/2.26.43.72-suggestion-iq/field-A0B.txt) on approval and
rejection. A07 requires the creator and group before it calls
[A00](apk/2.26.43.72-suggestion-identity/creator-phone.txt) for optional
`creator_pn`. A0B reads `creator_username`.

At 132a and 136c, rejection and cancellation also use
[A01](apk/2.26.43.72-suggestion-iq/field-A01.txt), which tries
[both](apk/2.26.43.72-suggestion-identity/both.txt),
[phone alone](apk/2.26.43.72-suggestion-identity/phone-only.txt) or
[username alone](apk/2.26.43.72-suggestion-identity/username-only.txt).
[A0N](apk/2.26.43.72-suggestion-identity/phone.txt) reads `phone_number`
as UserJid. [A0O](apk/2.26.43.72-suggestion-identity/username.txt) and A0B
pass bounds 3 and 35 to [8B6.A0J](apk/2.26.43.72-suggestion-identity/read.txt).
At 0124–0188 the reader uses Java String.length, counting UTF-16 code units.

**Inferred Rust mapping.** In `--bulk-preview` IQ mode, JSON
`updates.identities` maps zero-based indices in `targets` to private fields.
The decoder matches the required group and creator before reading optional
attributes. Identical keys consume target indices in order. Missing or
invalid optional fields are omitted independently. Rows without usable
fields have no entry. Synthetic results return an empty map. These values
never change contact records, recipient selection or the saved account.

**Offline tested.** Reordered creators, repeated cancellation targets,
phone-only and username-only records, missing required creator, wrong JID
kind, UTF-16 lengths 2, 3, 35 and 36, and debug redaction.

**Unknown.** Live presence and native logging of malformed optional fields.

## Suggestion action request fixtures

**Confirmed in Android 2.26.43.72.** [SubgroupSuggestionActionProtocolHelper.A00](apk/2.26.43.72-suggestion-result/action.txt) at 00c8–01fe builds Dyu children and calls the [Dzb constructor](apk/2.26.43.72-suggestion-request/action.txt) taking a 1bc, three Dyu arguments and a string. At 001a–0068 it creates an [iq](apk/2.26.43.72-suggestion-request/envelope.txt), sets [xmlns=w:g2 and type=set](apk/2.26.43.72-suggestion-request/set.txt), and adds the [typed parent to before id](apk/2.26.43.72-suggestion-request/identifier.txt). [DBf.A1C](apk/2.26.43.72-suggestion-request/append.txt) skips absent children, leaving one action under `sub_group_suggestions_action`.

The [Dyu list constructor](apk/2.26.43.72-suggestion-request/children.txt) passes 1 and 1000 to [0Tk.A07](apk/2.26.43.72-suggestion-request/list-check.txt) before iterating. Each `sub_group_suggestion` under `approve` or `reject` carries the user `creator` before the group `jid` (002e–003a and 006a–0076). Under `cancel` it carries only `jid` (001e–0030).

**Inferred Rust mapping.** Supply a nonempty `request_id` in bulk preview input to encode a selected action. A simulated IQ must use the same expected ID. Without an ID or selection, `request` is null. Normal output reports size only. JSON includes private unencrypted `frame_hex` with the flags byte. Encoding reserves no ID, changes no saved state and queues or sends nothing.

**Offline tested.** Round trips check address types, order and duplicates. Tests cover bounds, invalid shapes, blocked confirmation and deterministic repeats. **Unknown** native ID lifecycle, exact native byte equivalence and live acceptance.

## Suggestion row transitions

**Confirmed in Android 2.26.43.72.** [MemberSuggestedGroupsManagementViewModel.A06](apk/2.26.43.72-suggestion-bulk/state.txt)
at 0018–009c iterates the current list and looks up each suggestion by group
ID. A missing override takes the old 3Fq.A00 at 0098. Rebuilding each row
in order preserves multiple creators for a group. The [collector](apk/2.26.43.72-suggestion-result/emit.txt)
converts pending and result buckets to state overrides as described in
[bulk results](#bulk-suggestion-results).

**Inferred Rust mapping, offline tested.** With a selected simulated job,
`--bulk-preview` JSON includes `rows` in management order, existing then
proposed, omitting headers. Each entry shows `initial`, `pending` and
`settled` state. A skipped row keeps its state across both updates. Duplicate
group rows transition together. Unknown keys add no rows. Without a simulated
job the array is empty. **Unknown** whether a subsequent native refresh
changes the saved list. Preview does not modify storage.

## Individual suggestion actions

**Confirmed in Android 2.26.43.72.** [ManagementViewModel.A04](apk/2.26.43.72-suggestion-single/row.txt)
003a–0062 installs callback 3l5 case 2 on each 3Fq. [3l5.invoke](apk/2.26.43.72-suggestion-single/click.txt)
030c–0348 passes the action and [a singleton list](apk/2.26.43.72-suggestion-single/selection.txt)
to [3jP's management constructor](apk/2.26.43.72-suggestion-single/job.txt).
[1Xl.A1Y](apk/2.26.43.72-suggestion-single/case.txt) returns 1 and v12 is zero,
selecting [job case 1](apk/2.26.43.72-suggestion-bulk/job.txt) with A07 false.
[2V4.A0c](apk/2.26.43.72-suggestion-single/A0c.txt) branches on 3Fq.A00
at 002a. Only zero reaches [setupButtons](apk/2.26.43.72-suggestion-single/setupButtons.txt).
States 1 and 5 hide both buttons. States 2–4 use
[setCompletedUi](apk/2.26.43.72-suggestion-single/setCompletedUi.txt).

**Inferred Rust mapping.** Supply e.g. `{"action":"reject","available":true,"row_index":2}`
to `group suggestions <PARENT> --bulk-preview` on stdin. The third visible
suggestion in the current management snapshot is the only target. Count
existing rows first, then proposed rows, excluding headers. Positions can
change on refresh. An invalid position fails. A nonzero state returns an empty selection without shifting to a different row. Omission or null retains bulk
selection. The same job checks and group-keyed updates apply to both modes.

**Offline tested.** A selected creator consumes one place. A simulated success
updates both rows sharing its group while preserving unrelated states. Tests
also cover role, availability, full capacity, cancellation and invalid position.
All five nonzero states block selection. **Unknown** live outcomes and popup menu behavior. No saved data changes or network sends.

## Suggestion row buttons

**Confirmed in Android 2.26.43.72.** [2V4.setupButtons](apk/2.26.43.72-suggestion-single/setupButtons.txt)
branches on [7dT role](apk/2.26.43.72-suggestion-management/role.txt) ordinal
at 003c. ADMIN (0) binds listeners 46 and 47 at 00e0 and 00fc. MEMBER
(1) hides the first button and binds 48 at 0076. [3Np.A00](apk/2.26.43.72-suggestion-buttons/listener.txt)
passes the number to [the constructor](apk/2.26.43.72-suggestion-buttons/init.txt)
which stores it in `$t`. [3Np.onClick](apk/2.26.43.72-suggestion-buttons/click.txt)
dispatches cases 46, 47 and 48 at 0a16, 0a2c and 0a42, forwarding
[2wQ](apk/2.26.43.72-suggestion-bulk/actions.txt) A02 (approve), A04
(reject) and A03 (cancel) respectively.

**Inferred Rust mapping.** With `row_index`, preview JSON reports
`row_buttons` in binding order. Non-idle rows yield an empty array.
An unavailable action stops before the job with `admin_restricted` or
`member_restricted`. These are local decisions. Bulk selection has separate
job checks and returns null for this field.

**Offline tested.** Both roles across all three actions, unavailable jobs,
empty buttons, blocked results and unchanged bulk selection.
**Unknown** live acceptance and any further runtime visibility changes.

## Bulk suggestion entry points

**Confirmed in Android 2.26.43.72.** Running `xtask apk-callers` for
`Lcom/whatsapp/community/product/membersuggestedgroups/MemberSuggestedGroupsManagementViewModel;`
method A0w found three direct callers. [3Np.onClick](apk/2.26.43.72-suggestion-buttons/click.txt)
09fc–0a14 passes approve and false. [3Pb.Bnu](apk/2.26.43.72-suggestion-entry/reject.txt)
2558–2570 passes reject and false. [3PX.Bnu](apk/2.26.43.72-suggestion-entry/confirm.txt)
02f0–030c reads 2hO.A02 and passes true to [A0w](apk/2.26.43.72-suggestion-bulk/bulk.txt),
which selects idle rows again.

The only direct constructor caller for [2hO](apk/2.26.43.72-suggestion-entry/prompt.txt)
is [3jP.invokeSuspend](apk/2.26.43.72-suggestion-bulk/job.txt). At 0248–0298
only approval with partial capacity reaches it. A02 holds the action,
A01 the selected count and A00 the count minus excess. No row IDs are captured
by the prompt.

**Inferred Rust mapping.** With idle rows, bulk cancellation returns
`no_bulk_entry`. A member can still cancel with `row_index`. This local
decision reflects the observed callers. **Unknown** indirect callers and
server policy. For `confirm`, JSON `prompt` gives `action`, `selected` and
`remaining`. Preview again with `confirmed: true` and current row states.
The current view and capacity determine the result.

**Offline tested.** A busy row drops out on confirmation, both remaining
creators stay selected despite one available place, and full capacity
still blocks. Bulk cancellation produces no fixture or simulated result.
