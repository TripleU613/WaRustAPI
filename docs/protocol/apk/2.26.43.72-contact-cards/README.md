# Contact card receive evidence

APK 2.26.43.72, SHA-256
`887a6f94f6614791cfa845fe0b9990c064326d8b89cd71d81e817fc9fd530c2e`.
[Mapping and limitations](../../contact-cards.md).

Selected static xtask exports, with blank lines removed. FPh and FPW are
the CR7 receive methods. DeT and Dd9 are dynamicMethod descriptors. 1gD
and 1gE are the A0w setters. Use apk-smali with --signatures and exact
class descriptors for these methods. fields.txt and ctx.txt are decoded
apk-proto-fields output for DiW and DiB respectively.

The own-device extension retains DdA.dynamicMethod, its decoded sent-fields,
Exh.A01 and the DBd.A12, DBg.A1L and DWP.A0s helpers. These show how
outer context replaces inner message context after one level of unwrapping.
