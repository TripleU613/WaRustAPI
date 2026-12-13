# Selection replies

[Trace and limits](../../selection-replies.md). APK 2.26.43.72. Method extracts
use xtask apk-smali with signatures and the filters in targets.json.
Field lists use apk-proto-fields for BOV, BOU and BNw. The refs files use
apk-field-refs for DiW.templateButtonReplyMessage_, listResponseMessage_
and buttonsResponseMessage_ with BOV, BOU and Df1 respectively.
Df1 uses a oneof. Read the descriptor alongside FPS.CR7.

Native flow adds BOI and BO6 field lists and the DiW.interactiveResponseMessage_
references for BOa. BOa oneof case 2 is established by its A00 accessor.
The two large 08Y method extracts retain only the indicated instruction
ranges for property 0x7e6f, its builder call and map storage.

flow-overrides uses apk-virtual-overrides on LX/09F; BU7 ()Z with --include-interfaces.
