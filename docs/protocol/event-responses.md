# Receiving encrypted event responses

**Confirmed static, APK 2.26.43.72**, build 264307238
([manifest](apk/2.26.43.72-rsvp/manifest.json)).
[DiW](apk/2.26.43.72-contact-cards/fields.txt) selects response 76,
distinct from [event 75 and invitation 122](calendar.md).
[DdC](apk/2.26.43.72-rsvp/update.txt) carries the creation
[key](apk/2.26.43.72-location/DiT.fields.txt) at 1, ciphertext at 2
and IV at 3. [FP0.A01](apk/2.26.43.72-rsvp/reader.txt) enters the
Djh branch at 06d4. At 0706..0796 it requires a parent key, a 12-byte
IV and a payload. At 07ae..0826 it resolves and checks the parent.
At 0888..08a8 it supplies the Event Response label to
[Ezp.A04](apk/2.26.43.72-rsvp/Ezp-A04.txt), which validates the
32-byte parent secret. [DiV](apk/2.26.43.72-rsvp/DiV.fields.txt)
places messageSecret in field 3 of messageContextInfo 35.

## Authentication

[FiQ.invoke](apk/2.26.43.72-rsvp/FiQ-invoke.txt) tries identity routes
through [Ezp.A01](apk/2.26.43.72-rsvp/Ezp-A01.txt).
[Ezp.A00](apk/2.26.43.72-rsvp/Ezp-A00.txt) selects
[FOe.AUK](apk/2.26.43.72-rsvp/FOe-AUK.txt) for the response label.
The additional data concatenates parent ID, a zero byte and responder JID.
[EIa.A00](apk/2.26.43.72-rsvp/EIa-A00.txt) calls
[F0W.A02](apk/2.26.43.72-rsvp/F0W-A02.txt). The ordinary branch
at 005e..0096 [appends](apk/2.26.43.72-rsvp/DBg-A1A.txt) ID,
creator JID, responder JID and label in order.
[1oO.A00](apk/2.26.43.72-rsvp/1oO-A00.txt) uses a 32-byte zero salt,
[HMAC-SHA256 extract](apk/2.26.43.72-rsvp/1oP-A00.txt) and
[expand](apk/2.26.43.72-rsvp/1oO-A01.txt) for a 32-byte key.

**Inferred.** EIa crosses JNI for the final operation. Rust uses AES-256-GCM
as in poll votes. Independent synthetic fixtures use Python cryptography.
These reproduce the proposed construction and do not prove live compatibility.

```python
from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.kdf.hkdf import HKDF
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
def reply(creator,actor,plain):
    creator=(creator+"@s.whatsapp.net").encode()
    actor=(actor+"@s.whatsapp.net").encode()
    key=HKDF(algorithm=hashes.SHA256(),length=32,salt=None,info=b"EVENT"+creator+actor+b"Event Response").derive(bytes(range(32)))
    return AESGCM(key).encrypt(bytes(range(12)),bytes.fromhex(plain),b"EVENT\0"+actor).hex()
print(reply("15555550100","15555550100","0801107b1802"))
print(reply("15555550101","15555550100","0803107b18ffffffffffffffffff01"))
print(reply("15555550100","15555550101","0802107b"))
```

## Interpretation and scope

**Confirmed static.** FP0 at 08d4..092c parses
[DdE](apk/2.26.43.72-rsvp/DdE-dynamicMethod.txt). The
[enum numbers](apk/2.26.43.72-rsvp/EBC-forNumber.txt) resolve to
[unknown, going, not going and maybe](apk/2.26.43.72-rsvp/EBC-values.txt)
through [EpN.A00](apk/2.26.43.72-rsvp/EpN-A00.txt). Field 2 is signed
milliseconds. At 06e0 v2 is zero, so 0912..0918 retains positive guest
counts and otherwise uses zero.

**Implemented offline.** Resolve only a decrypted event in the envelope
chat, scoped by participant for group messages. Sender-relative fromMe
and the authenticated account identities distinguish synchronized copies.
Keep an individual private observation after authentication. No guest
list mutation or outbound action occurs. Tests cover direct and group
reopen, duplicate delivery, own copies, consumed records, wrong chat,
different parent, actor or secret, short IV and modified ciphertext.

**Unknown** are live compatibility, full phone/LID fallback and subsequent
attendance reconciliation. Expiring and consumed parent records remain opaque. A separate revocation update is not reconciled here.
