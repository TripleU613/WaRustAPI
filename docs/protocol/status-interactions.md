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

**Unknown.** Effective ELa selection and live behavior. The alternate
0234 path uses Ezp.A02 and DxC.A00. That branch, local status enrichment
via 0kh.A08, other quote carriers and sending remain unimplemented.

## Media status quotes

**Confirmed in Android 2.26.43.72.** [F2g.A05](apk/2.26.43.72-call-context/parse.txt)
at 2330–2378 builds the target and enclosing author separately. The
[FPo.CR7 ownership checks](#quoted-status-answers) apply to the nested
DiW.109. The media context layout is documented separately with the
[2.26.37.71 descriptors](quoted-media.md#evidence-reused).

**Inferred Rust mapping.** For admitted text and media replies, read one
embedded body from the outer context only when its unique stanza ID
matches the resolved reply target. Incoming ownership follows the sender
of the enclosing message. Own-device projection rechecks the same body
with the outgoing rule before publishing. The temporary destination cannot
become the status owner. A missing original fromMe on an outgoing copy,
ambiguous body or concealed attachment yields no separate `quoted_status`.
The reply reference remains independent. Inspect private metadata with
`events --json`. Inspection does not open the original status.

**Offline fixtures.** Group video replies with distinct target, embedded
participant and sender, wrapped question replies, concealed video and
own copies with both values of fromMe and duplicate bodies.
**Unknown.** Live presentation, effective feature selection and enrichment
from a saved status record.
