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
unverified. Quoted status field 109 stays unsupported. In this build,
FPo.CR7 at 0030..0044 requires original ID and text presence. At 0078..00dc
one feature branch checks envelope state and ownership while the alternate
path at 0234 invokes Ezp.A02. A payload alone cannot establish which branch
applies. Thumbnail presence at 00f0 and the later DBg.A1T check are distinct.
