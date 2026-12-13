# ADR 0004: Noise backend candidate `snow` (Rust resolver, `std` off)

Status: accepted as experimental · 2026-09-17

## Findings

- `snow` 0.10.0 feature `std` expands to `ring/std`, which activates the
  optional `ring` dependency. With `default-features = false` and
  `default-resolver-crypto` only, the graph contains no `ring` (verified by
  `cargo tree -i ring`: no match) and `Noise_XX_25519_AESGCM_SHA256` builds
  and completes a handshake against a snow responder (unit test).
- `snow` rejects records above 65,535 bytes. The web references use a 3-byte
  frame length (max 16 MiB). The adapter returns `RecordTooLarge` instead of
  fragmenting; whether WhatsApp ever emits Noise records above 64 KiB is
  `Unknown` and must be observed before this backend is accepted.
- Pattern, prologue (`WA\x06<dict>`), trust root and certificate structure
  are `ReferenceOnly` (web multi-device). The references also use an IK
  resume pattern with a cached server static key; not implemented.
- Certificate signatures in the references are XEdDSA (Signal-style), so
  chain verification depends on the Signal backend decision (ADR 0005). The
  transport module takes a `SignatureVerifier` and ships no accept-all path.

## Addendum 2026-09-17 (APK static observation)

The pinned Android client contains twelve Noise pattern names: the classic
`Noise_XX_25519_AESGCM_SHA256`, `Noise_IK_25519_AESGCM_SHA256`,
`Noise_XXfallback_25519_AESGCM_SHA256`, and nine hybrid variants combining
X25519 with **ML-KEM512** (`Noise_XXkem_…`, `Noise_XXkem-FS_…`,
`Noise_XXkemEph_…`, their `fallback` forms, and `Noise_IKkem…` forms). New
protobuf fields `HN_EPOCH1_EPH_PUB` and `EPOCH1_TRANSCRIPT_HASH` accompany
them. `snow` 0.10 offers no ML-KEM512 hybrid pattern (its `hfs` feature is
Kyber1024 with a different naming scheme). If a live capture shows the server
requiring a hybrid pattern, this ADR is superseded and a reviewed pure-Rust
ML-KEM implementation plus a custom Noise state machine become necessary.

## Decision

Additional comparison evidence (2026-09-17): in APK 2.26.37.70
(`b2090b…ee732`), `LX/1NX;->write(VLII)` rejects body lengths greater than
or equal to `0x1000000`, then writes a three-byte big-endian length from
`LX/1Lz;->A04(LI)` followed by the body. The static frame-writer bound thus
does not constrain records to `snow`'s 65,535-byte limit. Server record sizes
and equivalence with the pinned profile remain unresolved; this does not
clear the backend gate.

Compile the adapter only behind `experimental-noise`. Every connection epoch
performs a fresh handshake; transport state is never persisted; any failure
closes the transport permanently.

## Addendum 2026-09-18: comparison transcript compatibility

The standard `snow::HandshakeState` XX initiator failed to decrypt a live server
hello. APK `LX/1NZ.A06` hashes the initial ephemeral without a trailing empty
payload operation, whereas snow hashes that empty payload. The comparison-only
`transport/classic.rs` now implements this sequencing over snow's existing
X25519/AES-GCM resolver primitives and the existing SHA-256/HKDF dependencies.
It is not a new cryptographic primitive or an accept-all verification path.

Live certificate verification, primary login and a message acknowledgement then
succeeded. The generic snow adapter remains separately tested; hybrid selection,
IK resume and larger record interoperability remain unresolved. See
[messaging transport](../protocol/messaging-transport.md).

## Dependency refresh 2026-12-13

The workspace now requires snow 0.10.3 or a compatible patch.
Its std feature uses `ring?/std`, so the 0.10.0 activation observation
above is historical. Keep the existing default-resolver-crypto selection.
The [dependency report](../protocol/dependency-report.md) records the
selected features. The isolated experimental-noise graph and the Signal
graph now resolve curve25519-dalek 5.1.0. The workspace lockfile removed
both 4.1.3 and 5.0.0.

Recheck with `cargo tree --locked -p whatsapp-api --no-default-features --features experimental-noise`
and `cargo audit --file Cargo.lock`. The audit covers the workspace
lockfile. Downstream library consumers resolve their own transitive versions.
