# Poll and quiz result snapshots

**Confirmed in Android 2.26.43.72.** [Retained readers](apk/2.26.43.72-poll-results/).
DiW fields 88 and 115 carry DeZ. FPt.CR7 calls FPt.A00 for both.
DwQ's constructor defaults to E5l.POLL. Only field 115 maps type 1
to QUIZ using E9n.forNumber. Unknown types default to POLL.
DeZ.dynamicMethod at 0058 assigns name 1, results 2, context 3 and type 4.
DbB.dynamicMethod at 0048 assigns option name 1 and signed count 2.

The ordinary FPt.A00 branch requires a title of 1–5000 Java string units,
at least two rows and labels of 1–2500 units. It compares the row count
against setting 0x580 capped at 12. Missing counts become zero at 011a.
Eie stores the signed long unchanged. The F2D.A0X branch can return with
only a name. Its runtime conditions remain unknown.

FOs.CR7 at 004c..0090 reads DiW.pollCreationOptionImageMessage (90)
through Exd.A00, then DXv.message (1) and DiW.imageMessage (3).
FOs.A00 calls EwA.A03, the image reader.

**Implemented offline.** Rust uses the ordinary branch and the maximum
of 12 pending an observed setting. It preserves raw type numbers, row
order and signed totals in the private journal. These are sender claims
and never modify the ballot store. The decoder rejects mixed roots and
uses the shared context rules for quotes and disappearing messages.

See [option attachment matching](android-polls.md#matching-attachments-to-options). The option image reader accepts one wrapper with an ordinary image.
Its sealed selector uses the original saved message. The same shape and
expiry checks run on later access. Tests reopen the store, replay the
message, decrypt a cached fixture and then reject changed source rows
containing expired, view-once or recursively wrapped content.

**Unknown.** Live behavior, current option limit, late parent association,
specialized wrapper combinations and outbound snapshot or image support.

## Journal poll lifetime

**Confirmed static, Android 2.26.43.72.** Dpl.A0H reads the personal
ballot at 0042..0052 before binding choices at 01e6..020a. This is evidence
for the display order. Native visibility checks before binding remain unknown.

**Local policy, offline.** Rust checks the exact retained parent before
reading ballots for results, quiz feedback, personal selection and controls.
It also checks before preparing an edit, vote draft or local option.
View-once parents stay hidden. A timed parent requires a positive server
timestamp no later than the local clock and follows the [host deadline
rule](call-log.md#timed-call-reports-and-quotes). The voting end time
remains separate so a closed poll can still show results.

An existing child acknowledgement still checks the exact journal row,
generation, reservation and supersession. Expiration changes visibility
without deleting ballots or cancelling pending settlement. Raw tally
lookups and the historical event journal remain independent.

The direct and group cases in `quiz_feedback_requires_own_current_ballot`
exercise timed, expired, undated and view-once parents across the three
personal display readers.
