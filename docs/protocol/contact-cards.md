# Incoming contact cards

**Confirmed static** on Android APK 2.26.43.72, SHA-256
`887a6f94f6614791cfa845fe0b9990c064326d8b89cd71d81e817fc9fd530c2e`.
[Retained APK evidence](apk/2.26.43.72-contact-cards/README.md). All offsets are method-relative bytes in classes8.dex.

| Android evidence | Rust receive mapping |
| --- | --- |
| DiW.dynamicMethod names at 0076 and 00e2, paired with the decoded descriptor | Message tags 4 (contactMessage) and 13 (contactsArrayMessage) |
| FPh.CR7 0018..0024, DeT.dynamicMethod 005e with DBg.A1Z | Single DeT with optional displayName 1, vcard 16, contextInfo 17 and isSelfContact 18 |
| FPW.CR7 0010..001c, Dd9.dynamicMethod 0036..0060 | Bundle Dd9 with displayName 1, repeated DeT 2 (class at 0048) and contextInfo 17 |
| DiB.dynamicMethod decoded fields | stanzaId 1, participant 2, quotedMessage 3 and expiration 25 |

FPh.CR7 0034..006e tests the vCard, label and self-contact presence bits
independently. It still returns a message without the vCard field. The
setter 1gD.A0w stores the unparsed string at 0006. The self flag is a
sender declaration. It cannot establish identity.

FPW.CR7 002e..0042 copies the bundle label. At 004a..0096 the loop skips
entries without bit 0x2, then compares the **accepted** list size with
0x101 before adding the vCard string. This admits 257, including empty
strings when present. It ignores individual labels and self flags. At
0096..00ba an empty result raises Dxp code 11. Otherwise 1gE.A0w copies
the list in order. No deduplication or vCard parsing occurs in this loop.

Recheck using `xtask apk-proto-fields` on LX/DiW;, LX/DeT; and LX/DiB;,
then `xtask apk-smali --signatures` on LX/Dd9; dynamicMethod and LX/FPh;
and LX/FPW; CR7. The two CR7 reads establish the actual message types.

**Implemented offline.** Direct and group inbox projection maps either
form to MessageContent::Contacts. Only one contact root plus optional
messageContextInfo is admitted within the existing 64 KiB inspection limit.
Malformed input and an empty accepted list become UnsupportedMessage.
The shared quote resolver and expiry checks apply to the outer card or
bundle. Applying them here follows existing Rust event semantics. Full
Android wrapper dispatch and individual array element contexts are unknown.

Full `events` output includes private strings. Use `events --summary` for
event kinds only. Debug formatting redacts SharedContacts. Receipt never
imports a contact, trusts a phone number or opens a link. Outbox validation
refuses these receive-only forms. The regression suite checks literal wire
fields, presence, quote attribution, expiry, the array limit, malformed
input, encrypted journal replay after reopen and outbox refusal.

**Unknown live.** No incoming handset card, rendering or contact import
was tested. Contact sending and own-device synchronization remain open.
