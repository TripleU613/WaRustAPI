# Local KEM prekey inventory and hybrid inbox receive

2026-10-13. The normal direct and group inboxes now route a version-4 `pkmsg`
carrying paired KEM fields through the staged
[hybrid prekey receive](hybrid-incoming.md) instead of refusing it outright.
A matching held session needs no local key; a fresh bootstrap reads an
account-local ML-KEM-1024 row and deletes it in the same commit unless it is a
last-resort key. Replies on held version-4 sessions (`0x44` `msg`) decrypt
through the existing inbox `msg` branch. **Implemented/offline.** No live
hybrid message has been received by this client.

## Evidence reused (no new APK trace)

This session had **no APK on disk** (the documented
`~/Downloads/WhatsApp.apk` path does not exist in the cloud
container), so nothing below is a new static trace. Every native claim is the
previously retained evidence for pinned 2.26.37.71, SHA-256
`1755111afa2a1f24020411c1fd72ac13db1489b623a9ff7a30be3d98b7bc7d5c`:

- **Confirmed (REA, [hybrid-incoming.md](hybrid-incoming.md)):** `0kh.BTS`
  selects `record` from `kyber_prekeys` by `prekey_id` and throws when absent;
  `0kh.BWa` deletes only rows matching `prekey_id` **and** `last_resort_key = 0`.
  Successful last-resort use therefore keeps the key.
- **Confirmed (`Cnp.A04`, [peer-identity.md](peer-identity.md)):** a session
  matching version and Alice base key is promoted before any local key lookup;
  otherwise the signed, optional ordinary and KEM keys are loaded and a new
  session is derived. Prekey deletion follows nested decryption.
- **Confirmed ([prekeys.rs](../../crates/whatsapp-api/src/transport/prekeys.rs)
  module trace):** the upload IQ `LX/0y0.A00` case 85 names optional
  `pq_list`/`pq_last_resort_key` children; `LX/13c.A03` logs "skipping kyber
  prekeys upload" without Kyber material; a `pq_count`-only encrypt
  notification takes no action (`LX/14z.A02` `01a0`).

## Inventory rows

`transport::kem_prekeys` keeps rows in the encrypted `prekeys` table under
`comparison-kem-prekey:<id>`, a prefix disjoint from ordinary
`comparison-prekey:` rows so the existing upload/count prefix scans never see
them. A row holds the native uint32 ID, the 1568-byte encapsulation key, the
3168-byte expanded decapsulation key (the form the APK stores; see
[rust-kem.md](rust-kem.md)) and `last_resort`. The secret is zeroized on drop
and Debug is redacted.

Loading validates the row ID against its key, both lengths, and that the
public key equals the copy embedded in the expanded secret (`dk_pke ‖ ek ‖
H(ek) ‖ z`, offset 1536). These are **local integrity checks**, not claims of
an additional native check. An invalid row preserves the message.

`last_resort` is read from the trusted local row, never from sender metadata.
Consumption re-reads the row inside the inbox write transaction and refuses
(rolling back the whole message commit) when it changed, when it is a
last-resort row, or when its ID differs; this mirrors the existing ordinary
one-time prekey guard.

**There is no producer.** Rows exist only in tests. Generation count, ID
allocation (no `next_kyber_prekey_id` equivalent is traced), any signature
over the KEM public key, last-resort creation/rotation and the server's
acceptance are all **unknown**. The inner element shape is now read from
retained evidence (next section); what goes into each element is not.

## Upload element shape (2026-10-13, retained evidence)

**Confirmed static**, from the retained upload writer `LX/0y0.A00` case 85
([writer-dispatch](apk/2.26.37.71-identity-ack-writer/writer-dispatch.txt)).
The IQ (`id` from `v2` at `1622..1630`, `xmlns=encrypt` at `1634..1648`,
`type=set` at `164c..165e`, and `to`) collects its children in
this order: an optional `op` (coexistence `mode`/`reason`/`coex_token`,
`13ea..1474`), `identity` (`1474..148e`), `registration` (`148e..14a6`),
`type` (`14ae..14c8`), `list` of ordinary keys (`14c8..14e0`), `skey`
(`14e2..153c`), then:

```text
pq_list                                  only if the KEM key array is non-empty (153c..1546)
  key            × n                     tag from v20 = "key" (1356, used at 159a)
    id         <CIv.A01 bytes>
    value      <CIv.A00 bytes>           v10 = "value" (135a)
    signature  <CIv.A02 bytes>           v12 = "signature" (150e)
pq_last_resort_key                       only if a last-resort key exists (15ca)
  id         <CIv.A01 bytes>
  value      <CIv.A00 bytes>
  signature  <CIv.A02 bytes>             (no inner key wrapper; 15ce..161c)
```

The `id` tag is **confirmed static** (upgraded the same day by an independent
verification pass): `const-string v2, "id"` at `00ec..00f0` directly precedes
the `sparse-switch` at `00f0` whose case 85 enters `12d0`; nothing else
branches into `12d0` or `00d0..00f6`, `v2` is not written inside
`12d0..1634`, and the same `v2` names the IQ's own `id` attribute. It also
matches the ordinary `<key><id/><value/>` shape acknowledged live on
2026-09-19. Each KEM entry is shaped
like `skey` (id, value, signature), unlike an ordinary one-time key (id,
value only).

**Element contents, derived from the receive side.** Peers parse and verify
our `pqkey` with the rules this client already implements for theirs
([pq-signature](pq-signature.md), [hybrid-bundle](hybrid-bundle.md)), so those
rules fix what an upload element must hold. **Confirmed static:**
`KEMPublicKey` wraps the `value` bytes unchanged (no type prefix) and `CQc.A00`
(`0068..00b4`) verifies the `signature` over exactly those bytes with the
peer's identity key, through the same adapter as the classic signed key; the
key must be a valid 1568-byte ML-KEM-1024 encapsulation key and the signature
64 bytes. **Inferred:** the server relays the uploaded `id`/`value`/`signature`
unchanged into peers' `pqkey` (it does so for ordinary keys, uploaded without
their type byte), and the `id` *value* is three bytes big-endian (the ordinary and
signed keys' `1Lz.A04` width, and this client's parser rule; the APK's `pqkey`
ID decoding is not traced).

`transport::prekeys::kem_upload_children` encodes local KEM rows that way:
`pq_list` of `key{id, value, signature}` and `pq_last_resort_key{id, value,
signature}`, the signature computed with the account's identity key. A test
(`kem_upload_entries_pass_the_receive_side_bundle_parser`) presents its
entries to `hybrid::bundle_for` as a peer would receive them, and they pass the
full receive-side check. It is **not** wired into `begin_upload`.

**Still unknown:** KEM key generation and counts, ID allocation (no
`next_kyber_prekey_id` equivalent), last-resort creation and rotation, when the
native client uploads (`13c.A03` is not retained), whether `Can.A04` must allow
it first, and the server's acceptance. So nothing post-quantum is uploaded. Because no KEM key is ever uploaded, a correctly behaving server
has no KEM key for this account to hand peers; in normal operation a fresh
hybrid bootstrap should not arrive. The inbox path exists so that, once an
evidence-backed producer and upload are implemented, receive is already
transactional.

## PQ-disabled deletion (implemented 2026-11-22)

**Confirmed static, 43.72:**

- `LX/FKS.onRandomizedDailyCronNoMessageStore` (`PQCheckDailyCron`) checks
  `C33998Ex8.A04()` = property **21198**. When it is **off** and any local
  Kyber row exists (`A0g(A02).A0y()`), it logs "PQ disabled but kyber prekeys
  exist, scheduling deletion" and schedules `DeleteKyberPreKeysJob`.
- The same cron returns before generating anything when an upload started
  within 3 minutes (`C241313z.A0Y`, `180000` ms) or when
  `C33998Ex8.A03()` (21198 **and** a local last-resort row exists). So it
  creates the last-resort key only when none is stored; it is not a daily
  rotation.
- `DeleteKyberPreKeysJob` calls `C34869FUb.A01(false, true, true)`
  (`deleteLegacy=false`, `deletePq=true`):

  ```text
  <iq id=… xmlns="encrypt" type="set" to=<server>>
    <op mode="delete"/>
    <pq_list/>
  </iq>
  ```

  Child order is `op`, then `list` (legacy, omitted), then `pq_list`
  (`A01` 0026..004c). 5xx errors retry with backoff; 406 and other 4xx are
  terminal.
- `C32659EaO.A00` runs after the IQ completes: it deletes every
  `kyber_prekeys` row, removes `prekey_uploads` rows of key type 1, deletes all
  PQ sessions, and clears `pq_session_upgrade_device_state`. The wipe is
  guarded by the `deletedPq` flag, not by IQ success — a terminal 4xx also
  wipes locally.

Rust (`transport::pq_delete`):

- `prekeys::delete_pq_request` builds the exact stanza.
- The automatic trigger runs at connection startup: a **settled** A/B reply
  must leave 21198 off, local KEM rows must exist, and no prekey upload may be
  unresolved. An absent A/B reply is unknown and never inferred off.
- A definite `result` wipes all local KEM rows; consumption markers and the
  next-ID cursor are kept so a late upload reply still validates and IDs are
  never reused. A terminal 4xx also wipes them, matching the native completion
  guard. Both the removal count and refusal are saved: inspection reports
  `status=refused`, `rows=0`, `deleted=Some(n)`, never server success. Other
  errors keep the rows and record the refusal; because deletion is idempotent
  such a refused request may be queued again, while a queued or uncertain one
  blocks a duplicate and an empty inventory never queues another delete.
- **Local differences, deliberate:** no PQ-session deletion and no
  `pq_session_upgrade_device_state` cleanup (not modelled here). Native 5xx
  backoff is not reproduced as an automatic retry.
- CLI: `pq-delete --show` inspects the lifecycle and whether the automatic
  trigger is ready; `pq-delete --queue --confirm --allow-live-request` queues
  it manually.

Tests: `delete_request_is_the_native_pq_delete_shape`,
`queue_requires_inventory_and_wipes_after_a_result`,
`refusal_keeps_rows_and_allows_a_new_request` (500 keeps the rows),
`terminal_4xx_wipes_rows_but_preserves_refusal_and_never_requeues_empty_inventory`
(406 wipes, remains refused and survives reopen),
`automatic_trigger_needs_a_settled_disabled_property_and_rows`, the fake-link
`pq_disabled_inventory_is_deleted_once_by_the_native_request`, and the CLI
guard `pq_delete_needs_show_or_a_confirmed_queue`.

**Still unknown:** the randomized daily timing (we check at each connection
startup, so a connection left open for days can defer it), server acceptance of
the delete IQ, and the native reply type (assumed the generic
`<iq type="result"/>` pipeline). Local stores and injected links only.

## Inbox routing and classification

| Input | Result | State |
|---|---|---|
| Own-device (`category=peer`) `pkmsg`, hybrid or not | Unsupported | refused by the existing own-device route before KEM parsing |
| Direct companion hybrid `pkmsg` | Unsupported | unchanged; checked before companion admission |
| Group companion participant hybrid `pkmsg` | pairwise child skipped; a held sender key still decrypts the stanza's `skmsg` | no companion session, KEM row kept |
| Primary PN/LID, envelope base key matches held/archived session, pin unchanged | Decrypted | session advanced; no key consumed |
| Primary PN/LID, fresh bootstrap, local row present | Decrypted | session, pin, plaintext, ordinary key and non-last-resort KEM row committed atomically |
| Missing/mismatched/unusable signed, ordinary or KEM key (including a row that does not parse), or a wrong-length KEM ciphertext | Undecryptable (bounded retry, like classic `InvalidPreKeyId`) | unchanged |
| Version mismatch, matching session with a changed pin, held account/pin mismatch | Unsupported | unchanged; reason logged (`hybrid prekey preserved`) |
| Pinned policy and changed identity | Undecryptable | identity conflict observation only; session, pin and KEM row unchanged |
| Nested MAC/padding/counter failure | Undecryptable | unchanged |

The pinned changed-identity case is reported as the classic backend's
untrusted-identity failure (`direct_message`), so the existing once-only
retry receipt applies to both paths alike. **Corrected 2026-10-13 after an
independent review:** missing or unusable local keys were first classified
Unsupported (never acknowledged, no retry, redelivered at every login) while
the classic path makes the same conditions Undecryptable. They now use the
classic classification, which lets the sender re-fetch our (classic) bundle
and resend. A row that does not parse no longer surfaces as a store failure
that would end the session. Unsupported remains only for local coverage gaps.
How the native outer caller handles a thrown `0kh.BTS` lookup (retry receipt,
error stanza or silent drop) is still **unknown**; this mirrors the classic
backend, not a traced native rule.

A group stanza whose pairwise hybrid child is Unsupported leaves the whole
stanza unprocessed, as the earlier refusal did. After a pairwise hybrid child
decrypts, the existing classic code installs a contained sender-key
distribution or publishes an addressed payload in the same commit as the
session and key consumption; the test below exercises the addressed-payload
case only.

## Inspection

`lab-inbox --inspect` reports `prekey_kem` for the first preserved `pkmsg`:
`absent`, `invalid_input`, or `present` with `envelope_version` and
`local_kem_row` (`missing`, `held`, `last_resort`, `invalid`). It prints no KEM
ID or key bytes and changes nothing. The library classification is
`transport::prekeys::kem_row_state`. A matching held session needs no row, so
`missing` alone does not predict an Unsupported outcome; the inbox warning
names the actual reason when processing defers.

## Validation

`hybrid_prekeys_use_local_kem_inventory_and_continue_through_normal_inbox`
uses an encrypted store with the registered signed key and real ML-KEM-1024
encapsulations to a locally generated key:

- no row: Unsupported under both policies, every table and the journal head
  unchanged;
- with a row: Decrypted; ordinary key 11 and KEM row 9 deleted; held record is
  version 4; authenticated identity pinned; one event; replay is Duplicate;
- a second pending `pkmsg` with the same base key decrypts through the matching
  session after the KEM row is gone;
- our `0x44` reply (`prepare_payload` on the held record) decrypts on the
  peer, whose next `0x44` `msg` decrypts through the normal inbox `msg` branch;
- a last-resort row survives successful bootstrap; `prekeys::summary` reports
  `kem_local`/`kem_last_resort`;
- a changed identity is Undecryptable under the pinned policy with session, pin
  and KEM row unchanged, then Decrypted with archive/replacement under the
  explicit APK-authenticated policy, consuming that row;
- a group pairwise hybrid child from a primary participant decrypts and
  consumes its ordinary and KEM rows; replay is Duplicate;
- direct and group companion hybrid `pkmsg` are Unsupported with every table
  unchanged. **Limit (review, 2026-10-13):** these fixtures' companions have no
  saved device identity, so companion admission already refuses them and the
  tests would pass without the routing guards. The property that matters, that
  an *admitted* companion never reaches hybrid derivation, is now enforced
  inside `receive_hybrid_prekey` itself (`device != 0` returns the preserved
  `None`) and tested directly there: a companion address with a valid envelope
  and KEM row is refused, the same call for the primary opens, and neither
  commits. `admitted_companion_hybrid_prekeys_never_derive_or_consume_keys`
  (companion admission tests) now uses a companion whose classic prekey is
  admitted and decrypts; its hybrid 0x44 prekey with a valid local KEM row is
  not Decrypted, directly (PN and LID) or in a group, with every crypto table,
  the KEM row and the device list unchanged. With all three guards disabled the
  same message decrypts, so the test discriminates;
- after reopening, the three direct messages stay Duplicate with no table change.

`kem_prekeys` unit tests cover row validation, counts, refusal to consume a
changed/last-resort/mismatched row, and isolation from an ordinary prekey with
the same numeric ID. The existing `primary_lid_prekey_without_alias...` test
still shows a malformed version-3 envelope with KEM fields preserved unchanged.

## Remaining

KEM generation, signing, ID allocation, upload and server acceptance;
own-device and companion KEM admission; native outer-caller error handling and
retry behavior for hybrid failures; same-key classic-to-hybrid migration;
live Android/server interoperability.

## When the APK uploads Kyber prekeys and sends `pqsupport` (2026-11-01, APK on disk)

**Confirmed static, 2.26.37.71** (`~/Downloads/WhatsApp.apk`, `1755111a…`):

- `Can.A02()` returns `00D.A10(0x52ce)`, Boolean A/B property **21198**.
  `D1G.Bat` (`PQKeysUploadABPropsObserver`) names it `PQ_KEYS_UPLOAD_CODE`
  (`0004..000e`) and, when it turns from true to false, schedules
  `DeleteKyberPreKeysJob` (`001c..0046`).
- `Can.A01()` = `A02()` **and** `0jc.A11()` (a local key-store check);
  `Can.A00()` = `A01()` **and** property 24160 (`0x5e60`);
  `Can.A04(jid)` = (`0DE.A0l(jid)` or `0DE.A0T(jid)`) **and** `A00()`. `A04`
  is the predicate whose retained call sites add `pqsupport="true"` and drive
  PQ key work ([pq-bundle-boundary](pq-bundle-boundary.md)). `Can.A03()`
  (session upgrade) also requires `A02()`.
- **Default false:** `07t.A0L` sets `v1 = Boolean.valueOf(false)` at
  `0000..0016`, never rewrites `v1`, and registers `0x52ce` with it at
  `0d0e..0d20`.
- The upload paths name the same dependency: `13c.A03` logs "failed to get last
  resort kyber prekey; skipping kyber prekeys upload", `13c.A0B` "aborting PQ
  prekeys upload", and `D4s.onRandomizedDailyCronNoMessageStore` generates and
  sends PQ prekeys when no last-resort Kyber prekey exists.

**Observed (account `q`, 2026-11-01):** the initial A/B-property read returned
7,235 configuration rows and **no row for 21198**. So the static default
(false) applies unless MobileConfig supersedes it, which is still unported
([mobileconfig-boolean](mobileconfig-boolean.md)). With 21198 false the
official client neither generates nor uploads Kyber prekeys nor sends
`pqsupport`, which is exactly what this client does. Generating and uploading
them anyway would be a deviation, not parity, so nothing was added. If a later
read returns 21198 = 1 (`abprops-query --show` prints `pq_keys_upload_value`),
the next work is the producer: `next_kyber_prekey_id` allocation, the count, the
last-resort key, and `kem_upload_children` wired into `begin_upload`.

That read first failed locally: the reply has more than 4,096 `<prop>`
children, and our decoder's child bound (`Limits::max_children`, a local DoS
guard, not a WhatsApp rule) was 4,096. The bound is now 16,384, the same bound
the A/B-property parser already applied. The captured reply was settled to its
waiting action offline with `whatsapp-cli undecodable --settle-replies`.

**Producer, partly traced (2026-11-01):** `13c.A03` (`MyPreKeysManager.sendSetPreKey`)
checks `Can.A02()` at `00b6..00c2`. Only when it is true does it load the unsent
last-resort Kyber key (`0jc.A0c`: `0kh.A00(…, false)`, logging "no unsent last
resort kyber pre key found for sending" when absent) and abort the Kyber part
without one. The batch comes from `0jc.A1C`: up to `max(1, int property 21201
(0x52d1))` unsent rows (`0014..0032`, `00D.A0b`). Not yet traced: key generation
(native, per "Failure loading libwhatsapp explicitly; skipping PQ rotate last
resort kyber prekey"), `next_kyber_prekey_id` allocation (`0jc.A0f`) and the
default of 21201. With 21198 off for `q`, none of this runs, so no producer was
added.

## Producer and upload, gated (implemented 2026-11-01)

The producer now exists and runs exactly where the APK's does. `prekeys::begin_upload`
adds Kyber keys to the ordinary upload IQ only when
`abprops::pq_keys_upload_enabled` (the last A/B reply set 21198 to a nonzero
value). `kem_prekeys::upload_rows_in` then:

- generates a last-resort key when none exists (`D4s`);
- uploads nothing once the last-resort key has been sent (`0jc.A0c` finds no
  unsent one, so `13c.A03` skips Kyber);
- otherwise tops up and sends up to 10 unsent one-time keys (`0jc.A1C`,
  property 21201 default 10, `07t.A0R 0196..01a2`) plus the unsent last-resort
  key, as `pq_list` and `pq_last_resort_key`.

An acknowledged batch sets `sent` (`sent_to_server`). Key generation uses the
ML-KEM-1024 primitive the receive path already verifies (native generation is
untraced). IDs start at 1 under `kem-next-prekey-id` (**inferred**;
`next_kyber_prekey_id`'s initial value is untraced).
Test: `kyber_keys_upload_only_behind_the_server_property`. For `q` the gate is
off, so nothing post-quantum is uploaded; not live-verified.

**`pqsupport`, fully resolved:** `Can.A04(jid)` = JID type (`0DE.A0l`/`A0T`)
**and** 21198 **and** `0jc.A11` ("SELECT EXISTS … last_resort_key = 1 AND
sent_to_server = 1") **and** property 24160 (`0x5e60`, registered false in
`07t.A0L 0cc4..0cd6`). Its only traced wire use is `key_fetch
pqsupport="true"` in the sync-and-resend job's IQ, which this client does not
send ([sync-resend](sync-resend.md)); its other call sites pass it to
fetch schedulers whose wire effect is untraced. With 21198 and 24160 at their
false defaults for `q`, the APK would not send `pqsupport`, and there is no
request of ours for it to ride on.


### Returned inventory and batch values applied (2026-11-22)

**Confirmed static (43.72, retained evidence):** the `08Y.A0Q` registry
declares the PQ generation target as property **21200** (default 200) and the
upload batch as property **21201** (default 10); `0WJ` captures the former for
`0Yj`, and `0jc.A1C` uses `max(1, 21201)` unsent rows.

Rust now reads both from the latest settled A/B reply instead of hardcoding the
defaults. `transport::abprops::property_value` applies the same collection rules
as `inspect`: duplicate rows take the last value, an invalid last value hides
earlier ones, a delta reply contributes only the codes it names while an older
settled reply supplies the rest, and a newer full reply defines the whole set.
Only a settled, correlated successful reply counts; queued, reserved-unanswered
and refused reads apply nothing. `begin_upload` uses
`max(1, min(21200, 200))` as the inventory target and `max(1, min(21201, 200))`
as the batch; the clamp is a local resource bound, not a traced server rule.
MobileConfig precedence remains unported.

Tests: `property_lookup_applies_last_value_and_delta_precedence` and
`property_lookup_hides_invalid_last_values_and_ignores_unsettled_replies` cover
the accessor; `kyber_inventory_and_batch_follow_returned_properties` shows a
SET batch of 3, an ADD inventory of 5 with a batch of 3, and a later full reply
without the codes restoring the defaults. No live account ran.

### `pqsupport` on the key query (implemented 2026-11-22)

**Confirmed static, 43.72.** The only wire use of the flag is the key-query
writer `X.0v0.A00` (the `pqsupport` literal at dex offset 0x739878): when the
job's `fetchPqPrekey` boolean is true it adds `pqsupport="true"` to the `<key>`
element before its `<user>` children, inside the `iq xmlns=encrypt type=get`
query. The same writer checks property **25904** (`0x6530`) and the peer's
address class (`X.0Dn.A0l`, `A0Q`, `A0h`) to add a **`context_jid`** attribute;
that attribute's effect is not traced and it is not implemented.

`Can.A04(jid)` resolves to `(0DE.A0l(jid) || 0DE.A0T(jid)) && 21198 && 0jc.A11()
&& property 24160`, where `0jc.A11` is "a last-resort KEM row exists and was
uploaded" and 24160 (`0x5e60`) is registered false. In 43.72 the equivalent
names are `C33998Ex8.A04()` = 21198, `A03()` = `A04` + a sent last-resort row
(`C0WJ.A0z`), `A02()` = `A03` + 24160, and `A06(jid)` = user-like address +
`A02`; our `pq_support_for` matches `A06`. For the observed account
both 21198 and 24160 were false, so the official client does not send the flag
there either.

Rust: `abprops::pq_support_for` (and its write-transaction form) evaluates the
same predicate against the settled A/B reply, the KEM inventory and the peer's
address class; `messaging::key_request_with_pq` / `key_request_many_with_pq`
add the attribute. It is used for the ordinary direct key query, the peer
directory inspection and the retry refetch. Device-key batches keep their
unchanged query because their boolean provenance is not retained. No PQ
material is claimed: the flag requests it. This predicate is **not** the PQ
session-upgrade producer; that is the candidate drain described in
[key-query-context](key-query-context.md#producer-is-candidate-driven-not-a-property-predicate-2026-11-22).

`prekeys --json` reports the settled gate inputs directly: `pq_keys_upload`
(21198), `pq_second_gate` (24160) and `pq_support_ready` (`Can.A02`: upload on,
a sent last-resort row, second gate on). An unsettled or absent value is null,
never the default.

Tests: `pq_support_flag_rides_on_the_key_element_only_when_requested` (wire
shape), `pq_support_needs_both_properties_and_a_sent_last_resort_row`
(gate truth table, including a group JID) and
`pq_support_gate_is_reported_from_settled_values` (summary truth table).

### KEM batch scans refuse corrupt owned inventory (2026-11-05)

**Confirmed local defect, fixed offline:** kem_prekeys.all_rows skipped JSON
parse failures and accepted parsed records without binding their IDs to their
owned storage names. Migration could inspect sent/last_resort from rows whose
material or key binding had not been validated; replenishment could count a
partial inventory and generate around malformed records. This was distinct
from the existing strict point lookup.

The write-side batch scan now parses every owned row or refuses, requires the
exact canonical record_key(row.id), and applies existing row.validate before
returning any inventory. This covers migration detection, SET selection and
ADD replenishment. Corrupt sent or otherwise unselected rows also refuse the
whole write-side inventory. Diagnostic counts retain their documented ability
to count malformed rows; they are not upload or migration authority.

**Refuted suspected gap:** point lookup already checks row ID, lengths, signature
length and the public key embedded in expanded secret. Those checks were not
missing and were not reimplemented. This change applies them to batch admission;
it does not prove additional algebraic secret/public consistency or native
corrupt-store recovery. Existing signature/public-key upload validation remains.

Regression injects malformed JSON, mismatched row ID, leading-zero alias,
invalid-UTF8 suffix and a sent last-resort row with mismatched embedded public
material. Migration, SET selection and ADD replenishment all refuse without
changing exact prekey/checkpoint bytes; reopen still refuses. Old code failed
the malformed-JSON migration case by returning a partial result. No identity
rotation, replacement keys, new retry, live account or network operation.

Validation: red malformed-row regression reproduced partial migration result;
all 1,398 workspace/all-feature tests, strict Clippy, CLI reference and
OpenAPI library checks passed. Local stores/injected links only.

### Restored KEM rows cannot override consumption markers (2026-11-05)

**Confirmed local defect, fixed offline:** consume_in atomically deletes an
ordinary KEM row and records authenticated consumption. Generation already
refuses IDs with a marker, and a missing consumed row may settle a late upload
ACK. But a stale row restored beside its consumption marker could still load,
enter batch inventory, be consumed again or be marked sent. Row presence was
incorrectly sufficient to bypass the durable marker's one-time meaning.

A live-row/marker conflict now refuses point lookup, batch inventory, repeated
consumption and present-row upload settlement. Any marker bytes beside a live
row hold that ID; malformed marker contents do not grant authority. Missing-row
late-ACK validation remains unchanged and still checks the saved marker. No
marker is erased, no key is repaired and last-resort retention policy remains.
This protects against conflicting local restore/corruption, not wholesale
rollback of both row and marker or proof of native recovery parity.

Regression installs and consumes a real KEM row, verifies missing-row late ACK
succeeds without restoring it, then restores the original row under its correct
key. Lookup, repeated consumption, migration, SET/ADD selection and present-row
settlement all refuse. Exact row/checkpoint bytes survive the refusals and
reopen. Old code failed by returning the restored row. Existing consume-before-
ACK and last-resort controls remain. No live operation or new retry authority.

Validation: red restoration regression reproduced row lookup after consumption;
all 1,399 workspace/all-feature tests, strict Clippy, CLI reference and
OpenAPI library checks passed. Offline local stores/injected links only.

### KEM upload settlement is bound to reserved public material (2026-11-05)

**Confirmed local defect, fixed offline:** PendingUpload.settle bound durable
KEM ID lists to the callback, but mark_sent_in loaded whichever valid rows
occupied those IDs. An accepted reply could mark a substituted public key as
uploaded. A missing-row consumption marker was checked by ID alone even though
it already retained a public fingerprint. IDs are not exact publication evidence.

New Batch.kem_public_sha256 stores SHA256 of every selected KEM public key,
in kem_ids wire order, in the same reservation transaction as frozen request
bytes. PendingUpload retains the identical list. All settlement first requires
list equality and matching cardinality; an accepted result then checks each
current row's validated public fingerprint or the consumed marker's ID/hash
before writing batch/key status. Existing live-row/marker conflict guards
remain. Any mismatch aborts the full transaction and preserves uncertainty.
Refusals still do not adopt current KEM public material or retry uploads.

The additive field defaults empty when reading historical Batch records.
Historical batches remain inspection/hold evidence; no callback reconstruction,
missing-hash inference, automatic migration or replay is added. Binding is
public-key identity, not a new signature/private-key equality claim or APK
wire-field requirement. Whole-store rollback remains outside this local guard.

Expanded existing uncertainty regression replaces a live KEM row with a different
well-formed pair under the same ID: old code accepted the reply. New code refuses
with exact row/checkpoint preservation. It also rejects durable fingerprint-list
tampering for result/error and a wrong consumed-public hash. Existing missing-row
refusal, consumed-before-ACK success, reopen and uncertain-no-replay controls
remain. Synthetic fixture restoration only continues independent controls;
production does not repair reservations to make replies pass. No live operation.

Validation: the replacement-public regression failed against the previous
implementation. All 1,399 workspace/all-feature tests, strict Clippy, CLI
reference and OpenAPI library checks passed. Offline synthetic stores only.

### PQ digest uses validated KEM inventory (2026-11-05)

**Confirmed local fix:** gated LR digest selection now shares all_rows validation
with publication. Corrupt unselected ordinary/unsent records can no longer hide
behind LR/status filtering and produce Matches. Four injected corruption cases
preserve exact rows on refusal; existing published-signature controls remain.
[Scope, reproducer and limits](prekey-count-notifications.md#pq-digest-rejects-corrupt-unselected-kem-rows-2026-11-05).
No live request, resynchronization or replay authority.

## Retry prekeys: direct-distribution ownership (2026-11-07)

**Confirmed selected static:** native optional Kyber retry preparation selects an
unsent ordinary non-directly-distributed key, marks direct_distribution and its
local publication timestamp, and requires exactly one updated row before return.
Ordinary prekey preparation has the corresponding ownership transition. Constructor
mapping binds signed/ordinary/Kyber envelopes to keys/skey,key,pq respectively.
Rust has KEM inventory/upload support but no carried-key retry/direct-distribution
state; do not add bytes without durable selection, upload exclusion and no-replay
ownership. [Evidence](apk/2.26.43.72-retry-prekey-distribution/README.md). This is
research only; no key mutation, runtime request or server-acceptance claim.
