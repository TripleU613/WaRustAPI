# Text status link previews

**Confirmed, Android 2.26.43.72.** [DiW.dynamicMethod](apk/2.26.43.72-quoted-status/DiW-dynamicMethod-sq.txt)
assigns bit index 106 to field 130. [FWj.CR9](apk/2.26.43.72-status-previews/reader.txt)
reads extended text (6) and independently checks bitField3 mask 0x400
at 027c. DYC.dynamicMethod field 1 selects EBF values 0 Auto, 1 Compact,
2 Full, 3 Immersive. The reader uses Auto for unrecognized enum values
that reach its switch. A missing style skips 9Kb.A0a. On a new record
9Kb.A0a may omit an explicit zero. Rust preserves explicit wire presence.

**Confirmed.** Di6.dynamicMethod gives matched text 2, description 5,
title 6, preview type 10 and JPEG thumbnail 16. At 00b2..00ea, 1ae.A09
requires one exact match and 0Cf.A0z checks containment in the body.
1ae.A03 searches up to 4096 UTF-16 units with 27N.A01. The failure path
04cc..04d6 clears the strings and type before the layout read. StringUtils.A0F
limits both display strings to 65536 code points. EBp.forNumber recognizes
0, 1, 4, 5, 6 and 7. Rust exposes those wire categories before the FWj
inverse map. DBg.A1T checks inline bytes. [Methods and enums](apk/2.26.43.72-status-previews/).

**Inferred and tested offline.** Accept a single field 130 only alongside
extended text in the status broadcast. A missing or rejected link leaves
the body and any layout intact. Rust recognizes common dotted hosts and
HTTP(S) links with a local parser. It can differ from the Android pattern
and punctuation rules. No URL is fetched or vouched for. Inline images
use the existing bounded signature filter. The status_preview tests cover
literal wire tags, layout presence and fallback, invalid routes and mixed
roots, text mismatch, Unicode limits and private debug output.

**Unknown.** Exact matcher parity, remote thumbnail resolution, Android UI
rendering and live results. This change adds no status writer.
