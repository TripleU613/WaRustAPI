# Android status interactions

**Confirmed, 2.26.43.72.** DiW field 110 carries DdS. Its dynamicMethod
descriptor assigns the DiT key, sticker key string and type to 1, 2 and 3.
EJm.A00 requires the key to pass EG0.A00 and the sticker key to have
positive length. FP0.A01 at 001a..00b2 constructs DwY, resolves the key
through DxC.A00 and copies the sticker key. E9r.forNumber maps 1 to
REACTION. Unrecognized values fall back to UNKNOWN before EI1.A00.
See the [field and enum methods](apk/2.26.43.72-status-interactions/)
and [reader](apk/2.26.43.72-rsvp/reader.txt).

**Inferred and tested offline.** The same DxC projection as keyed question
answers keeps the delivery chat unless the reference names the status
feed. The participant remains a claim. The event never mutates a referenced
record. The status_interaction test exercises direct and group fixtures,
unknown values, invalid and duplicate roots, and debug redaction. The
primary_lid_prekey_without_alias fixture checks the opposite perspective
on a synchronized copy.

**Unknown.** Live delivery and application of sticker interactions remain
unverified.

## Quoted status answers

**Confirmed, Android 2.26.43.72.** In the [dispatch excerpt](apk/2.26.43.72-quoted-status/dispatch.txt),
F2g.A05 reads DiB.quotedMessage and builds a key from its stanza ID. It
separately builds an F1A from the enclosing message key and sender. Edb.A00
moves the quote flag A0P to v48 and this F1A (A08) to v24. The F2D
constructor receives them at v34 and v10, storing A0X and A0D.
See the [retained methods](apk/2.26.43.72-quoted-status/).

DiW.109 contains Dee fields 1 type, 2 text, 3 thumbnail and 4 original
status key. FPo.CR7 at 0030..0044 checks presence of text and original,
allowing present empty text. E9N.forNumber recognizes 1 QUESTION_ANSWER,
also the reader fallback. The ELa-enabled path requires quote context,
a status remote and nonempty original ID. For an enclosing outgoing message
the original must have fromMe set. For incoming messages 0214..022e
uses the enclosing sender rather than the embedded participant. DBg.A1T
delegates nonempty preview validation to E2EThumbnailValidator.

**Inferred, offline.** Rust applies that ownership rule to nested text
quotes. The existing reply target stays intact. An invalid preview drops
only the image. An invalid nested reference drops the optional metadata.
The original ID remains a claim. No local status is opened or modified.
The status_quote tests cover distinct participants, branch checks, legacy
records, redaction and thumbnail handling.

**Unknown.** Live selection. See the
[alternate branch](#quoted-status-ownership-setting) for offline behavior.

### Quoted status writer

**Confirmed, Android 2.26.43.72.** [FPo.AET](apk/2.26.43.72-status-quote-writer/writer.txt)
0014..0024 tests the text and original reference for null. Present empty
text survives. At 0078..0086 the original key goes to
[EfE.A01](apk/2.26.43.72-status-quote-writer/key.txt) with no supplied
participant and two false flags ([1Xl.A1X](apk/2.26.43.72-status-quote-writer/flag.txt)
returns zero). EfE writes the remote, ID and direction at 0068..0094.
FPo writes text and the resulting original key unconditionally. It writes
thumbnail bytes only when available and type only when E9N resolves.
The [Dee descriptor](apk/2.26.43.72-status-quote-writer/fields.txt)
maps these to fields 2, 4, 3 and 1 inside DiW.109.

**Confirmed for fresh status keys.** [2p4.getType](apk/2.26.43.72-broadcast-ack-text/status-class.txt)
returns 5. [0Dn.A0m](apk/2.26.43.72-status-quote-address/category.txt)
covers [types 1 and 2](apk/2.26.43.72-status-quote-address/ordinary.txt)
and [type 28](apk/2.26.43.72-status-quote-address/special.txt).
Thus EfE.A01 reaches 0036 with the lookup condition false for either
direction. Both paths of setting 0x2ffb leave v4 null. Even though
[A0P](apk/2.26.43.72-status-quote-address/broadcast.txt) accepts type 5,
00b8 skips the participant setter. A literal incoming fixture checks that
the false direction is present and participant is absent.

**Inferred, offline.** `reactions::quoted_status_payload` constructs the
nested message for a fresh quote. Callers indicate whether QUESTION_ANSWER is explicit. Rust requires a status
original, a validated optional thumbnail and a 64 KiB total limit. Tests
wrap each combination of absent/present type and thumbnail in direct and
group replies and check the separate reply target and original status ID.

### Updating a quoted status answer

**Confirmed, Android 2.26.43.72.** [FPo.AET](apk/2.26.43.72-status-quote-writer/writer.txt)
0024..0044 calls toBuilder on the previous Dee or its default instance.
0044..006c retrieves the previous DiT or its default and calls
[DBc.A0y](apk/2.26.43.72-status-quote-builder/copy.txt), which also
calls toBuilder. The key setters described above therefore replace remote,
direction and ID while leaving an existing participant in place.
[DBe.A0v](apk/2.26.43.72-status-quote-builder/build.txt) builds that DiT.
At 00bc..0162 FPo always sets text and original key. The null branches for
thumbnail and type skip their setters without clearing either field.

**Inferred, offline.** `reactions::update_quoted_status_payload` takes the
previous inner message from the same builder. It preserves untouched
extension bytes and message context 35. A retained participant is a claim
and does not change the receiver's ownership checks. Rust rejects mixed
roots, duplicate known singular fields and inputs or results above 64 KiB.
The `status_builder` tests cover an empty builder, repeated updates,
extension retention, explicit false direction, thumbnail replacement,
ambiguous inputs and growth beyond the bound.

**Unknown.** Live acceptance, exact Android serialization order for
extensions and runtime builder reuse. No status lookup or transmission occurs here.

## Media status quotes

**Confirmed in Android 2.26.43.72.** [F2g.A05](apk/2.26.43.72-call-context/parse.txt)
at 2330–2378 builds the target and enclosing author separately. The
[FPo.CR7 ownership checks](#quoted-status-answers) apply to the nested
DiW.109. The media context layout is documented separately with the
[2.26.37.71 descriptors](quoted-media.md#evidence-reused).

**Inferred Rust mapping.** For admitted text and media replies, read one
embedded body from the outer context only when its unique stanza ID
matches the resolved reply target. Under the default rule incoming ownership follows the sender
of the enclosing message. Own-device projection rechecks the same body
with the outgoing rule before publishing. The temporary destination cannot
become the status owner. Under that rule a missing original fromMe on an outgoing copy,
ambiguous body or concealed attachment yields no separate `quoted_status`.
The reply reference remains independent. Inspect private metadata with
`events --json`. Inspection does not open the original status.

**Offline fixtures.** Group video replies with distinct target, embedded
participant and sender, wrapped question replies, concealed video and
own copies with both values of fromMe and duplicate bodies.
**Unknown.** Live presentation and effective feature selection. See [saved status lookup](#saved-status-lookup).

## Quoted status ownership setting

**Confirmed in Android 2.26.43.72.** [FPo.CR7](apk/2.26.43.72-quoted-status/FPo-CR7-status.txt)
0078–0088 branches to 0234 on false. [ELa initialization](apk/2.26.43.72-status-quote-policy/flag.txt)
passes 0x8d81 (36225) and true through [2L6.A0s](apk/2.26.43.72-status-quote-policy/setting.txt)
to [00f](apk/2.26.43.72-status-quote-policy/default.txt). [00E.A17](apk/2.26.43.72-status-quote-policy/resolve.txt)
uses that code and Boolean. [A0D](apk/2.26.43.72-status-quote-policy/bool.txt)
supplies [1XK case 2](apk/2.26.43.72-status-quote-policy/fallback.txt)
to [A06](apk/2.26.43.72-status-quote-policy/lookup.txt). [A0C](apk/2.26.43.72-status-quote-policy/pref.txt)
checks cached values and passes the default to getBoolean at 00ba–00c8.

At 0244–0260 FPo passes the quoted context's A06 and A0A to
[Ezp.A02](apk/2.26.43.72-quoted-status/Ezp-A02.txt). For a status remote,
[DxC.A00](apk/2.26.43.72-status-quote-policy/alternate.txt) 0032 jumps to
00ac for an outgoing quote target and copies the original fromMe. For an
incoming target, original fromMe clears the new flag. Otherwise 0092–009e
sets it only for an own embedded participant. [DBf.A0P](apk/2.26.43.72-status-quote-policy/key.txt)
builds the key. FPo keeps the key but [pairs it](apk/2.26.43.72-status-quote-policy/binding.txt)
with the quote context's participant. For ordinary user and group routes
[F2g.A05](apk/2.26.43.72-call-context/parse.txt) 22bc–22ee and 23ba
supply that participant through Edb.A02.

**Inferred Rust mapping.** Only settled A/B property 36225 equal to zero
selects this branch. All other values keep the default. Rust reads the
setting in the write transaction for a supported status quote. It uses the
resolved reply target direction and account PN/LID identities. The resulting
metadata grants no access and does not rewrite prior journal entries.

**Offline tested.** Unsettled query, settled zero after reopening storage,
both target directions with both original flags, incoming group projection,
and a subsequent settled one. **Unknown** live value, complete preference
precedence, special chat types and full status enrichment.

## Saved status lookup

**Confirmed, Android 2.26.43.72.** [FPo.CR7](apk/2.26.43.72-quoted-status/FPo-CR7-status.txt)
at 0108..0142 asks [0kh.A08](apk/2.26.43.72-status-quote-lookup/resolve.txt)
for local status data. It builds a key with
[A8u.A06](apk/2.26.43.72-status-quote-lookup/key.txt) and queries
[1tj.A0O](apk/2.26.43.72-status-quote-lookup/read.txt). The SQL at 0064
checks both UUID and sender user JID. At 0078 the key builder calls
[F2a.A01](apk/2.26.43.72-status-quote-lookup/id.txt), which takes the prefix
before the first `__part__` only when its index is positive.

**Inferred mapping, tested offline.** For incoming originals Rust checks the
base ID against a saved new-message marker and a decrypted checkpoint.
The inbox key lacks the author, so Rust also checks the original message
route for the status chat, ID and same user after removing device IDs.
`events --json` retains the full quoted ID and includes the local
`quoted_status.original_event_id` only on a match at projection time.
This link does not open the status or send receipts. It does not guarantee
later availability. Existing events are unchanged.

### Status sender aliases

**Confirmed, Android 2.26.43.72.** [A8u.A01](apk/2.26.43.72-status-quote-lookup/sender.txt)
calls [0Ws.A0H](apk/2.26.43.72-status-sender/user.txt) at 0042. That method
returns an existing LID directly and routes phone JIDs through
[0Ws.A0G](apk/2.26.43.72-status-sender/phone.txt). The latter checks the
[0Ws.A0E repository result](apk/2.26.43.72-status-sender/lookup.txt) for
a LID before returning it. This branch can therefore resolve two different
address forms to the same status author.

**Inferred Rust mapping, offline.** When the saved author and quote use
different namespaces, the lookup checks the exact LID against the phone
association saved by the authenticated direct inbox. This uses one keyed
read. Contact hints and matching numeric parts alone cannot establish a link.
The journal retains the original sender representation. Regression coverage
includes both directions, device removal, an unrelated phone, a contact-only
alias and reopening the journal.

**Unknown.** Live behavior, native cache invalidation after number changes,
fallback settings and full local presentation. The saved association is
historical evidence. See [own status lookup](status-notifications.md#own-status-lookup) for posts from this account.

## Sticker interaction writer

**Confirmed, Android 2.26.43.72 static.** Two field writes to
DiW.statusStickerInteractionMessage_ appear in classes8.dex.
[FWs.AEW](apk/2.26.43.72-status-interaction-writer/writer.txt)
000c–0020 checks for null or zero Java string length, branching to
the error path at 0128. At 0078–00be it attaches the key and sticker
identifier. At 00be–00fa it uses E9r.forNumber, falls back to A02
and sets the type presence bit. At 0114 it attaches DdS to DiW.
[Djf.AET](apk/2.26.43.72-status-interaction-writer/legacy.txt)
has a separate missing-string branch controlled by F1S.A05 at 0026.
The [field descriptors and enum](apk/2.26.43.72-status-interactions/)
identify root 110 and types UNKNOWN (0) and REACTION (1).

[Ele.A02](apk/2.26.43.72-status-interaction-writer/resolve.txt)
and Djf.AET both reach [EfE.A01](apk/2.26.43.72-status-interaction-writer/key.txt).
At 0068–0094 this writes the remote, ID and fromMe bit through DWO.
[EfE.A00](apk/2.26.43.72-status-interaction-key/address.txt) can substitute
an address and falls back to the original. The [remote setter](apk/2.26.43.72-status-interaction-key/remote.txt)
and [participant setter](apk/2.26.43.72-status-interaction-key/author.txt)
write distinct strings. [A04](apk/2.26.43.72-status-interaction-writer/id.txt)
sets the ID and [A07](apk/2.26.43.72-status-interaction-writer/direction.txt)
writes even a false direction. Participant inclusion at 0094–00c6
depends on the available identity, flags and JID category. See the
[DiT descriptor](apk/2.26.43.72-album-links/DiT-dynamicMethod.txt).

**Inferred Rust mapping.** The offline library takes the resolved target
and optional participant separately. It never promotes a device sender
or a received participant claim automatically. Outgoing target means
fromMe true. The existing reaction key type preserves field presence.
The 65536-byte envelope bound and user-level participant requirement
are local constraints.

**Verified offline.** A literal byte fixture checks present false, explicit
unknown, absent participant and a whitespace sticker key. Incoming direct
projection reverses direction. The own-copy reader preserves both directions
on a status target with a separate participant. Invalid participant,
empty identifier and oversized envelope fail locally.

**Unknown.** Effective writer selection, automatic identity resolution,
delivery and application to a saved status remain unverified.
