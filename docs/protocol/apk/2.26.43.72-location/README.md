# Static location evidence

[Trace and limitations](../../location.md). APK 2.26.43.72, verified against
the retained manifest. The method extracts use xtask apk-smali with signatures
and the exact names in targets.json. locfields uses apk-proto-fields on
LX/DhQ; and locrefs uses apk-field-refs on DiW.locationMessage_ of type DhQ.

Validator extracts group all overloads by method name. Only the byte array and ByteBuffer path applies here.
