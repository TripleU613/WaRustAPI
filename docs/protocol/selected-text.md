# Selected text

Android 2.26.43.72. Reproduce field numbers with xtask apk-proto-fields
on DiB and DXq and the excerpts with xtask apk-smali using --signatures.

**Confirmed.** [DiB.dynamicMethod](apk/2.26.43.72-spoilers/status-context.txt)
assigns partiallySelectedContent to 75. [DXq.dynamicMethod](apk/2.26.43.72-selected-text/selection.txt)
assigns its text to 1. [F2g.A05](apk/2.26.43.72-selected-text/reader.txt)
at 29a4..29ee checks both presence bits. A nonempty string becomes Eg9
and Epw.A01 attaches it to the enclosing message. TextUtils.isEmpty
accepts whitespace. [F2d.A05](apk/2.26.43.72-selected-text/writer.txt)
at 126e..12ec reads Eg9 through Epw.A00 and writes the same nested
field and presence bits after the nonempty check.

**Offline implementation.** The private events projection preserves the
exact string separately from the reply body and quoted key. It reads the
outer context once for both selections and forwarding. It skips ambiguous,
malformed and empty selections, ignores selections inside quoted messages
and suppresses the field on concealed events. Historical event JSON
without selected_text remains readable. Tests cover direct and group
replies, redacted debug formatting and a wrapped image after store reopen.

**Unknown.** These methods do not establish that a selected fragment
matches its parent. Native display, outgoing Rust selections and live
round trips remain unverified.
