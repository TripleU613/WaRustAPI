# Received Android polls and quizzes

**Confirmed in Android 2.26.43.72.** [Reader traces](apk/2.26.43.72-android-polls/).
FOy.CR7 reads creation versions 1–6 at DiW fields 49, 60, 64, 93, 111
and 119. Version 4 traverses DXv.message and the inner DiW field 49.
Some versions depend on Android settings or the reader subclass.
DhK.dynamicMethod at 00ba assigns title 2, options 3, selection limit 4,
context 5, content and poll types 6 and 7, answer 8, end time 9,
participant visibility 10 and option additions 11. Db9.dynamicMethod
assigns name 1 and optional hash 2.

The ordinary FOy.A01 branch measures Java string lengths. Titles allow
1–5000 UTF-16 units and labels 1–2500. It normally requires two options,
caps setting 0x580 at 12, and checks the selection count against the
number of options. Setting 0x9415 permits a separate reduced-content
branch. Exact duplicates fail. Setting 0x649e also checks trimmed labels.
E9n value 1 denotes a quiz. FOy.A01 at 0162..019a requires an answer name,
02a0..02c2 compares it by exact equality and 0316..032c rejects a missing
match. EAO value 2 denotes image content.

**Offline Rust behavior.** The receive model uses the full-content branch,
the 12-option ceiling and the stricter trimmed duplicate rule. It preserves
sender settings independently of runtime feature gates. Plain V3 polls
retain the existing Poll representation. Extended V3 messages cannot enter
the ordinary vote decoder. Correctness is a private sender declaration.
No encryption keys are copied to the event. A positive end time does not
schedule a timer. Hidden names and option additions are metadata only.

**Inferred association policy.** 18l maps MEDIA_POLL to 7 and Ey1 maps
it to 1wm.A0A. FZn.ACi requires a stored parent row. FZn.A00 checks an
image against an image poll and counts associations. Rust links a wrapped
option image only to an authenticated earlier image poll by the same author
and in the same chat, using the [album lookup rules](album-links.md).
Disappearing parents and nonzero end times remain unlinked. Missing or
mismatched parents leave the image independently accessible.

**Unknown.** Current feature settings, exact option identifiers for images,
late parents, completion counters, reduced-content polls and live behavior.
Sending and voting on these extended forms remain unimplemented.
