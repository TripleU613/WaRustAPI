# Phone number requests

**Confirmed in Android 2.26.43.72.** [DiW field list](apk/2.26.43.72-contact-cards/fields.txt)
assigns requestPhoneNumberMessage to field 54. [FPH.AET](apk/2.26.43.72-phone-request/FPH-AET.txt)
writes DY8 for class 28q and sets bitField1_ mask 0x400.
[FPH.CR7](apk/2.26.43.72-phone-request/FPH-CR7.txt) checks that same mask,
creating 28q with type 0x48, the message key and timestamp. It never
reads a phone number. [DY8.dynamicMethod](apk/2.26.43.72-phone-request/DY8-fields.txt)
lists just contextInfo at field 1. An empty submessage therefore identifies
a request. The literal fixture is b2 03 00 (54 shifted left three bits,
wire type 2, zero bytes).

**Inferred implementation policy.** Rust uses the shared context resolver
for quotes and disappearing-message checks. Duplicate or competing content
roots and malformed requests stay unsupported. The encrypted own-device
fixture verifies outgoing attribution to the recipient chat. These events
do not modify contacts, grant consent, enqueue a reply or export a number.
A quoted reference can still contain private identifiers.

**Unknown.** Live eligibility by chat type, UI handling, consent flows and
sending. Structural group decoding does not establish group availability.
