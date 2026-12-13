# Android status notifications

**Confirmed in Android 2.26.43.72.** [Retained methods](apk/2.26.43.72-status-notifications/targets.json)
and [DiW field 98](apk/2.26.43.72-contact-cards/fields.txt).
DiE.dynamicMethod 0046 lists response key first, original key second and
type third. FOp.CR7 0024..0040 tests all three presence bits. A present
zero is distinct from absence. EBf.forNumber and its initializer map 0 to
unknown, 1 to Add Yours, 2 to reshare, 3 to question answer reshare and
4 to group status reply. DiE.A00 falls back to unknown for unmapped integers.

FOp.CR7 0056..00aa builds two keys through DBb.A0g with the status singleton
and the outer direction. 2p4.getType returns 5, the value tested by 0Dn.A0h.
DxC.A00 resolves each embedded DiT relative to that status context.
FOp.CR7 00d4..0152 attempts to enrich the original from local storage.
The missing-status log at 0120 falls through to construction of the event.

**Inferred local policy.** The message retains its authenticated delivery
chat. Both references belong to the status feed. Rust requires usable IDs
and treats the participant as an unverified claim. A synchronized outgoing
copy keeps the supplied fromMe value. On incoming messages a sender-owned
key refers to another account. For the other author, compare the bare
participant against known account identities in the same namespace. Leave
authorship null when that comparison is unavailable. No status lookup,
receipt or membership change is triggered.

**Unknown.** Live delivery routes, unknown enum handling before the getter,
identity aliases and native local timestamp enrichment. The offline tests
cover both keys, all enum values, incomplete messages, mixed roots and
synchronized copies. Sending remains unimplemented.
