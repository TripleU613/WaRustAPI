# Static location evidence

[Trace and limitations](../../location.md). APK 2.26.43.72, verified against
the retained manifest. The method extracts use xtask apk-smali with signatures
and the exact names in targets.json. locfields uses apk-proto-fields on
LX/DhQ; and locrefs uses apk-field-refs on DiW.locationMessage_ of type DhQ.

Validator extracts group all overloads by method name. Only the byte array and ByteBuffer path applies here.

Dh9.fields uses apk-proto-fields on LX/Dh9; and liverefs uses apk-field-refs on DiW.liveLocationMessage_ of type Dh9.

Request evidence uses apk-proto-fields for DY7, DdO and DiT. DY7.refs and
DdO.refs use apk-field-refs on DiW.requestLocationMessage_ and
DiW.requestLocationUpdateMessage_ respectively. Each request method
extract uses apk-smali with signatures and the filter in targets.json.
