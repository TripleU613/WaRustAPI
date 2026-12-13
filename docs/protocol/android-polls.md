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

**Unknown.** Current feature settings,
late parents, live association counts, reduced-content polls and live behavior.
Sending remains unimplemented. See [text ballot support](#text-ballot-parents-across-versions) for incoming votes.

## Text ballot parents across versions

**Confirmed** in Android 2.26.43.72, [FOy.CR7 and FOy.A01](apk/2.26.43.72-android-polls/)
read the same creation fields after selecting the version. V4 alone traverses
field 93, DXv.message (1), then DiW.pollCreationMessage (49).
[0ft.A04](apk/2.26.43.72-poll-ballots/vote-order.txt) passes the saved options
to Exp.A00. [Dji.A01](apk/2.26.43.72-poll-deadline/vote-deadline.txt) permits
a vote exactly at the deadline.

**Inferred and implemented offline.** The shared received-parent reader for
direct, synchronized and group votes now accepts simple text across V1–V6
even without a deadline or an add-option flag. The extended reader requires
one outer message secret of 32 bytes. V4 requires a single wrapper message
and a single inner V1 creation. An inner context could introduce a second
secret source, so it remains unsupported. Ordinary V3 retains its existing
decoder. For quizzes see [text quiz ballots](#text-quiz-ballots). See [image ballot lookup](#image-ballot-lookup) for image choices. Anonymous ballots remain unsupported.

**Offline tested** with six plain fixtures and encrypted direct votes for
each version, including over-selection, missing time and deadline equality.
Malformed wrappers, nested contexts and wrapped quizzes fail the new reader.
**Unknown** live V4 secret placement and version-specific runtime gates.

## Text quiz ballots

**Confirmed in Android 2.26.43.72.** [FOy.A01](apk/2.26.43.72-poll-deadline/poll-deadline.txt)
reads the declared answer at 0172, matches the label exactly at 02a0..02c2
and rejects an unmatched answer at 031e. It writes the option list and
selection count to 18c.A0A and A01 at 0334 and 0370.
[EAO](apk/2.26.43.72-android-polls/EAO-values.txt) assigns TEXT 1.
[E9n](apk/2.26.43.72-poll-results/E9n-values.txt) assigns QUIZ 1.
[Dji.A01](apk/2.26.43.72-poll-deadline/vote-deadline.txt) checks the
decrypted selection against A01 at 0454..045e.
[0ft.A04](apk/2.26.43.72-poll-ballots/vote-order.txt) supplies A0A and
A01 to Exp.A00 at 010c..011a. Neither call takes the correct answer.

**Inferred and implemented offline.** For a received text quiz with visible
voters and fixed options, resolve votes against every label. Both correct
and incorrect selections count. A quiz needs one answer with a single name
matching a choice. The reader refuses conflicting type fields, anonymous
voters, duplicate hash fields and addable quizzes. Absent content
type is treated as text for simple labels. A vote event carries the selected
labels without copying the answer key or calculating a score.

**Offline tested.** Encrypted direct votes with matching and nonmatching
answers across six versions retain deadline and selection-limit checks.
Synchronized votes on received quizzes retain the original voter. A group
voter selecting A on their own quiz declaring B contributes one vote for A
after reopening storage.

**Unknown.** Live version gates, scoring and anonymous ballots.

## Image ballot lookup

**Confirmed, Android 2.26.43.72.** [FOy.A01](apk/2.26.43.72-poll-deadline/poll-deadline.txt)
023c..024c reads the name and optional optionHash separately. At 0296..02a0
it calls [F1C(String)](apk/2.26.43.72-poll-image-votes/choice.txt) with the
name alone. This constructor fills A02 using
[18c.A00](apk/2.26.43.72-poll-image-votes/digest.txt), which hashes
[UTF-8](apk/2.26.43.72-poll-image-votes/charset.txt) bytes with SHA-256
and encodes the digest using Android Base64 flag 2. FOy stores a nonempty
optionHash separately in A08 at 02d2. Its image branch at 040a..042e
follows option construction. [Exp.A00](apk/2.26.43.72-poll-choice-lookup/vote-resolve.txt)
0042..004c uses A02 for membership. Quiz answers match by name at FOy
02a8..02b8.

**Inferred and implemented offline.** The shared ballot reader uses exact
UTF-8 name digests for fixed image polls and image quizzes with visible
voters. A named choice or answer can carry one optional hash in either
field order. Missing or repeated names and repeated hash fields fail this
reader. Vote lookup needs no media download. A resolved name alone gives
no evidence that a particular attachment represents that option.

**Offline tests** swap the two Base64 digest metadata values and check
the exact selected name on encrypted direct votes across six versions,
including timed quizzes. Unicode, whitespace, missing metadata and
conflicting fields have separate fixtures.

**Unknown** live image voting, addable images and
anonymous vote handling.

## Matching attachments to options

**Confirmed in 2.26.43.72.** [18f.A14](apk/2.26.43.72-poll-image-map/map.txt)
0054..009c iterates labels and takes the first image whose
[7sY.A00](apk/2.26.43.72-poll-image-map/binding.txt) result equals F1C.A08.
It maps the label to null on a miss. For an option name N and the image's
declared plaintext file digest D, the comparison value is

    lowerhex(SHA256(UTF8(lowerhex(SHA256(UTF8(N))) + Base64(D))))

[HeE.A05](apk/2.26.43.72-poll-image-map/digest.txt) uses
[DBb.A0x](apk/2.26.43.72-poll-image-map/algorithm.txt) and
[2LD.A1X](apk/2.26.43.72-poll-image-map/bytes.txt) with
[08Q.A05](apk/2.26.43.72-poll-image-map/charset.txt).
[StringUtils.A0I](apk/2.26.43.72-poll-image-map/hex.txt) emits two lowercase
hex digits per byte. [3q6.A0i](apk/2.26.43.72-poll-image-map/join.txt) appends
without a separator. [1eQ.Asq](apk/2.26.43.72-poll-image-map/file-hash.txt)
reads A07, set by [Ch4](apk/2.26.43.72-media-download-model/message-set-plaintext-hash.txt)
from [DBc.A1K](apk/2.26.43.72-media-image-ingress/plaintext-byte-setter.txt)
using standard padded Base64 without line breaks.

**Inferred reverse lookup, offline.** A received image with a previously
verified parent link gets option_name only for one matching label. Ambiguous
matches, missing hashes or repeated file digests leave it absent. This uses
the declared digest before download. Media verification still runs separately.
Tests use independent Python vectors, surrounding whitespace and Unicode,
a collision between two valid associations, and a stored image reopened
and decrypted from cache. Older events deserialize without the field.

**Unknown** live behavior and late parents. See [duplicate image order](#duplicate-image-order).

## Image options from journal history

**Confirmed in Android 2.26.43.72.** [18f.A14](apk/2.26.43.72-poll-image-map/map.txt)
0034..009c scans the supplied image list from the beginning for each option.
It stores the first match by name, including null for a missing match.
Consequently the same attachment can match multiple options. The
[association check](apk/2.26.43.72-android-polls/FZn-ACi.txt) needs a
stored poll. The [binding calculation](#matching-attachments-to-options)
remains independent of sender-declared order.

**Inferred offline mapping.** AndroidPoll::images_from_journal returns one
slot per option in declaration order. Journal cursor order substitutes for
the supplied Android list. A missing parent can leave a scoped pending_parent_id
and declared file_sha256 in a new private image event. Only a later poll in
the same account generation, chat, direction and author scope can resolve
this claim. An already linked image uses its saved link. Older linked images
without a digest can use their recorded unique option_name. The view skips
expiring and view-once messages, nonzero poll deadlines, cleared history,
deletions, revocations and [superseded attachments](album-links.md#edited-attachment-snapshots). It leaves the original events and download access
unchanged. Read complete history to include all removals.

**Unknown** SQL tie order for duplicate attachments, live late delivery,
and reconstruction of old unlinked rows without the declaration.

## Personal quiz feedback

**Confirmed in Android 2.26.43.72.** [Dpl.A0J](apk/2.26.43.72-quiz-feedback/quiz.txt)
uses [2L9.A1Y](apk/2.26.43.72-quiz-feedback/same.txt) to compare the
creation kind with [E5l.A03](apk/2.26.43.72-poll-results/E5l-values.txt)
(QUIZ). [Dpl.A0H](apk/2.26.43.72-quiz-feedback/bind.txt) 0042..0052 calls
[F3D.A02](apk/2.26.43.72-quiz-feedback/own.txt) on the message add-ons.
It keeps the A06 row IDs from the own DwT with the greatest A00 strictly
above zero, taking the first on a tie. At 01e6..023c the binder checks
membership of F1C.A01 and [nonempty selection](apk/2.26.43.72-quiz-feedback/nonempty.txt).
A missing or empty selection gives DpZ. Otherwise 028c..02b2 combines
membership with the F1C.A03 answer flag. [Dpl.A08](apk/2.26.43.72-quiz-feedback/feedback.txt)
also branches on this flag for animation.

| Selected | Correct | APK state | Rust choice |
|---|---|---|---|
| Yes | Yes | DpW | SelectedCorrect |
| Yes | No | DpY | SelectedIncorrect |
| No | Yes | DpV | UnselectedCorrect |
| No | No | DpX | UnselectedIncorrect |
| No active selection | Either | DpZ | Hidden |

**Inferred Rust mapping.** QuizFeedback::read rechecks the creation and
later journal changes, then uses the current direct own ballot or the
stored account contacts on an incoming group poll. Exact unique labels
stand in for row IDs. Conflicting equal-time group identity rows have no
known list order and return None. The ballot store already collapses
same-voter updates. An unresolved vote leaves the previous complete
selection in place. The result contains only per-choice states.
Anonymous and addable quizzes and outgoing group parents are unsupported.

**Offline tests** cover text and image quiz metadata, another user's vote,
nonpositive times, stale updates, reopening, withdrawal and parent deletion.
**Unknown** live rendering, numeric scoring and group identity tie order.

## Relative vote bars

**Confirmed, Android 2.26.43.72.** [Dpl.A0H](apk/2.26.43.72-poll-progress/maximum.txt)
at 009e..00d2 walks 18c.A0A and takes the largest F1C.A00 count.
At 025e..0284 it passes that maximum as the second integer to
[DpU.A09](apk/2.26.43.72-poll-progress/progress.txt). In the count display
branch at 026c..0296 and 0552..055a, zero maximum gives zero progress.
Otherwise the signed integer calculation multiplies the row count by 100,
divides by the maximum and clamps to 0 through 100. Counts of 3, 2 and 1
therefore render as 100, 66 and 33.

**Inferred Rust mapping.** PollResults::read joins observed direct or
received group tallies by exact label to the [loaded rows](poll-add.md#poll-loader-order)
of a retained Android poll. It keeps zero-count choices, omits pending
proposals and returns local option IDs. Missing ballots, ambiguous labels,
unknown selections, stale creations and hidden-participant polls yield None.
A recorded withdrawal can yield a complete set of zero bars.

**Unknown.** Local votes may be incomplete. The separate [display projection](#quiz-count-visibility) applies the row visibility rules. Live display comparison,
anonymous tallies and outgoing group ballots remain unverified.

## Quiz count visibility

**Confirmed, Android 2.26.43.72.** [Dpl.A0H](apk/2.26.43.72-poll-progress/maximum.txt)
at 020a..0240 supplies DpZ for a quiz without a personal selection.
[DpU.A09](apk/2.26.43.72-poll-progress/progress.txt) checks E5l.A03
(QUIZ), resolves the message chat via 6oh.A0V and checks whether the result
is 7KM with A0t false. The [role and lookup methods](apk/2.26.43.72-poll-display/targets.json)
identify 7KM as NewsletterInfo. A0t requires an undeleted record and
either 7g4.A02 (ADMIN) or A04 (OWNER).

When all three conditions hold (quiz, newsletter with A0t false, DpZ),
DpU.A09 at 0192..01b4 sets count visibility to 8. At 0268 and 055a..0566
it resets progress to zero. Otherwise 072a..073e shows a nonnegative count.
Unanswered quizzes in ordinary chats still show counts.

**Inferred Rust mapping.** PollDisplayRow::read joins retained results
and personal feedback within one direct or incoming group snapshot.
PollDisplayRow::bind takes ordered counts, optional quiz feedback and
optional newsletter metadata. It represents a hidden label as absent
votes, distinct from a visible zero. Feedback must follow the same
option order. Supplying no feedback represents a regular poll.

**Unknown.** Live newsletter ingestion and
localized text formatting remain unverified. The caller supplies the
newsletter fields for the offline projection.

## Newsletter membership and deletion

**Confirmed, Android 2.26.43.72.** The [retained methods](apk/2.26.43.72-newsletter-membership/targets.json)
tie 7KM.A05 to membership and 7KM.A0Q to deleted through 0jA.A0O
at 036a..0384 and 0516..0524. 7jv.A00 writes booleans as 0 or 1.
[7g4 initialization](apk/2.26.43.72-poll-display/roles.txt) and its
constructor assign guest 0, subscribed 1, admin 2 and owner 3.

**Correction.** The previous projection inverted the deleted branch.
In [7KM.A0t](apk/2.26.43.72-newsletter-membership/active.txt) byte 0004
plus 14 two-byte code units reaches 0020, which returns false. Only
undeleted admins and owners pass. A deleted record with any role hides
unanswered quiz counts when the newsletter object is present.

**Confirmed.** For an existing row, 7wL.A00 at 00b0..00fc and 0192..01a2
tests 7KM.A0x and A0s. Active owners become guests, active admins become
subscribers and other roles stay unchanged. It sets deleted and writes both
columns. At 014a..0190 it skips a new action 133 when the latest system
message already carries that action. On refresh 8B5.A0E at 00ae calls
7KM.A01. If deleted was set, it clears the flag and invokes 821.A01,
which looks for the first action 133 row and requests cleanup for a
resolved system message.

**Inferred Rust mapping.** NewsletterViewer retains the public a0q field
for compatibility and exposes canonical column conversion. The two
transitions mutate only the supplied viewer. NewsletterMarker describes
requested work without claiming persistence. Clearing the flag alone
never restores a prior role.

**Unknown.** The caller supplies local rows and the latest action.
Channel sync, actual marker insertion and removal, and server state
remain outside this offline poll projection.

## Personal vote selection

**Confirmed, Android 2.26.43.72.** [Dpl.A0H](apk/2.26.43.72-poll-progress/maximum.txt)
at 0074..009e and 01c0..01e6 withholds FGJ when F3D.A04 says the deadline
has been reached or the parent 18U.A0M equals 20. This local deadline
includes equality. The incoming vote timestamp check is separate.

[FGJ.C6b](apk/2.26.43.72-poll-selection/tap.txt) at 0004..002c ignores
a quiz with a nonempty personal selection. Otherwise it clicks the
checkbox. With 18c.A01 equal to one it includes only the clicked ID
if now checked. For other limits [07Z.A14](apk/2.26.43.72-poll-selection/zip.txt)
pairs the loaded choices with their checkboxes. FGJ collects checked IDs
in list order and skips ID -1. It does not truncate to a numeric limit
in this callback.

An empty list invokes the callback immediately. A nonempty list passes
through 6pv.A02. [Fff.invoke case 8](apk/2.26.43.72-poll-selection/callback.txt)
forwards the list to [EaH.A00](apk/2.26.43.72-poll-selection/handler.txt),
which rechecks 18U.A0M before handing off to [F1F.A05](apk/2.26.43.72-poll-selection/apply.txt).

**Inferred Rust mapping.** PollSelection::read uses the retained poll,
ordered visible options and latest resolved personal ballot in one
transaction. Exact labels map to local IDs. Duplicate labels, unknown
selections, unresolved identity and stale parents return None. Pending
additions are absent. The read shares the personal ballot resolver with
quiz feedback. Each tap previews a single change from that snapshot.
Withdraw represents an empty list. Propose carries the ordered candidate
IDs before any downstream validation.

**Unknown.** Other interaction gates and live acceptance are unverified.
The caller supplies time and 18U.A0M. The preview does not persist a vote,
advance a cursor or send a message.

## Group notices before voting

**Confirmed, Android 2.26.43.72.** [FGJ.C6b](apk/2.26.43.72-poll-selection/tap.txt)
invokes the withdrawal callback directly and sends a nonempty choice list
through 6pv.A02 with 2xR.A0K. The [action and constructor](apk/2.26.43.72-poll-notice/targets.json)
identify POLL_VOTE and enable both notice checks without consuming the gesture.

[6pv.A02](apk/2.26.43.72-poll-notice/gate.txt) at 001e..00ce invokes the
callback for a non-group, missing activity, missing or empty cached bot
set, or true A0E. During asynchronous lookup the null branch at 02c0..02ee
can still reach group terms. Only an explicit false enables the introduction.
At 0128..019a the Meta AI member and DD7.A0F control AI_OPEN_GROUP_TOS.
The loop at 0232..0294 excludes that member and DC1.A00. If another
1bn.A00 agent is present, group terms also require 2TW.A06.
[DD7.A0F](apk/2.26.43.72-poll-notice/open.txt) requires a notice ID
and false A09. POLL_VOTE skips the separate A0B interaction.

[6pv.A01](apk/2.26.43.72-poll-notice/intro.txt) excludes bubble launches,
mat_entry_point 51 and 8ox.BVx. It checks 0jC.A01, 2TW.A06, DD7.A0H,
an agent whose 2Sq.A00 yields 02X.A00 and a non-null notice ID before
requesting AI_GROUP_AGENT_NON_INITIATOR_NUX. [8Gh.C6R](apk/2.26.43.72-poll-notice/next.txt)
schedules the [Ffr continuation](apk/2.26.43.72-poll-notice/resume.txt)
which can check A01 again before invoking the action.

**Inferred Rust mapping.** PollTap::notice projects the next UI step.
PollNotice::after_terms_callback applies only to a group terms continuation.
Use the original group membership snapshot and current notice predicates.
The model receives Android classifications and predicate results from the
caller. Callback means the action would be invoked, with no claim about
the resulting vote.

**Unknown.** Live cache contents, feature settings, notice availability,
dialog completion and server acceptance remain unverified. These functions
do not display dialogs, persist consent or transmit anything.

## Unsent vote drafts

**Confirmed, Android 2.26.43.72.** [F1F.A05](apk/2.26.43.72-poll-selection/apply.txt)
builds the association from the poll and its key. [F1A.A01](apk/2.26.43.72-poll-draft/target.txt)
also reads the parent sender. F1F takes two clock samples around the
parent timestamp argument and constructs [DwT](apk/2.26.43.72-poll-draft/vote.txt).
The overload with three trailing longs sets type 0x43 and copies selected
row IDs into A06. [EvB.A02](apk/2.26.43.72-poll-draft/schedule.txt)
schedules work after construction.

**Inferred Rust mapping.** PollSelection::draft rereads the exact saved
creation and personal ballot in one transaction. It preserves the full
parent key and translates the ordered row IDs into exact labels for the
existing MessageContent::PollVote type. An empty list withdraws a vote.
The draft and transport share the [Exp.A02 bounds](apk/2.26.43.72-poll-choice-lookup/vote-limit.txt)
on count, configured limit and distinct SHA-256 values. An over-limit
tap can therefore preview a candidate but yields no draft.

Plain MessageContent::Poll creations use the original one-based IDs.
Extended AndroidPoll creations also resolve accepted additions in loader
order. The two formats share ballot rows for selection, totals and display.
A draft does not update the saved vote or reserve an outgoing message.

**Unknown.** A draft does not prove eligibility to send, notice acceptance,
clock equivalence, transport support for that poll format or delivery.
Android clock sampling and scheduling are outside this read-only operation.

## Initial poll display

**Confirmed in Android 2.26.43.72.** In the recomputation branch of
[0ft.A03](apk/2.26.43.72-poll-tally/tally.txt) at 0136..0186, each F1C
gets its own zero accumulator. An empty DwT list skips the membership
loop and writes zero to F1C.A00. With a zero maximum,
[DpU.A09](apk/2.26.43.72-poll-progress/progress.txt) resets progress.

**Inferred Rust mapping.** PollDisplayRow::read treats a missing local
tally as an empty list only after resolving a retained direct or incoming
group creation with a supported key. Ambiguous labels, deleted parents
and unresolved quiz identities still prevent display. PollResults::read
requires a recorded tally, so clients can distinguish this initial display
from an observed withdrawal. Neither read records a ballot.

**Offline tested.** Direct and group fixtures cover initial row order,
zero votes, zero progress, hidden quiz answers, the first vote and deletion.
**Unknown.** Local zeros cannot establish whether any remote votes exist.

## Personal checks on display rows

**Confirmed in Android 2.26.43.72.** [Dpl.A0H](apk/2.26.43.72-quiz-feedback/bind.txt)
reads [F3D.A02](apk/2.26.43.72-quiz-feedback/own.txt) at 0042..0052.
Before testing the quiz kind, it checks F1C.A01 membership in the personal
ID list at 01e6..020a. That boolean in v26 reaches DpU.A09 at 027e.
At 0290 it also selects the quiz feedback branch. Counts alone cannot
determine whether this account selected an option.

**Inferred Rust mapping.** PollDisplayRow::read joins the personal ballot
and counts in the same snapshot using the same validated option order.
An empty personal ballot yields checked = Some(false) throughout.
For a regular group poll with unresolved account identity, counts remain
available and checked is None. A quiz requires resolved personal feedback.
PollDisplayRow::bind has no ballot input and can derive checked only from
supplied quiz states.

**Offline tested.** Direct and group reads cover initial choices, a vote,
identity loss, restored quiz feedback after reopening and withdrawal.
An accepted replacement option follows the reconciled personal selection.
**Unknown.** Handset rendering and the freshness of remote ballots remain
unverified.

## Poll checkbox state

**Confirmed static, Android 2.26.43.72.** [Dpl.A0H](apk/2.26.43.72-poll-progress/maximum.txt)
at 024e..025a passes 18c.A00 through [2LD.A1I](apk/2.26.43.72-poll-displaced/same-row.txt).
That helper returns true only for zero. Argument v27 of the range at
027e maps to v35 in [DpU.A09](apk/2.26.43.72-poll-progress/progress.txt).
At 002c and 01b4..01c2 it supplies the first CheckBox.setEnabled call.
Only a quiz reaches the second call at 01c6..01d8. It combines isEnabled
with v16, the resolved newsletter whose 7KM.A0t is false. Selection
independently reaches setChecked at 0322..032c.

**Inferred Rust mapping, offline.** PollDisplayRow::checkbox_enabled
takes the same viewer used for binding and the integer poll state.
At zero an ordinary poll enables the checkbox. A quiz enables it for
guest and subscribed newsletter viewers and for deleted newsletter
records, including a deleted manager. An ordinary chat or an active
manager gets a disabled quiz checkbox. Nonzero state disables both.
These are widget properties. Tap callbacks have their own guards.

Run `whatsapp-cli --json poll-display --counts 2,3 --quiz --newsletter guest`
to inspect an unanswered quiz. Omit `--newsletter guest` for a regular
chat. Options are numbered from one in input order. Supplied counts
represent synthetic rows. Neither preview opens an account store.

**Unknown.** The actual state of a live poll, handset interaction and
newsletter ingestion remain unverified.

## Answered quiz rows

**Confirmed static, Android 2.26.43.72.** The [quiz feedback](apk/2.26.43.72-quiz-feedback/bind.txt)
states feed [DpU.A09](apk/2.26.43.72-poll-progress/progress.txt).
At 01d8..01e4 the newsletter branch requires 7KM.A0t false and a non-null
EEC argument. DpZ picks its drawable immediately at 01e8. The other
states branch to 05d0..0610 and return to the B25.A00 lookup at 01ee.

| Feedback | Condition | Drawable ID |
|---|---|---|
| DpZ | No active selection | `0x7f080778` |
| DpY | Selected incorrect | `0x7f080545` |
| DpX | Unselected incorrect | `0x7f080776` |
| DpW | Selected correct | `0x7f080570` |
| DpV | Unselected correct, remaining case | `0x7f080775` |

**Inferred Rust mapping.** QuizChoice::from_membership distinguishes
a missing ballot from an unselected row on an active ballot. Both the
journal reader and the preview use this mapping. In the preview, positions
are one-based and refer to supplied option order. With no selection the
answer remains hidden. With an answer the newsletter counts are visible.
The JSON resource reference assumes EEC is present for this preview.
It is scoped to this APK build.

```sh
whatsapp-cli --json poll-display --counts 3,2,1 --quiz --selected 1 --correct 2 --newsletter guest
```

**Unknown.** The preview does not establish whether EEC exists on a
particular handset or how the theme renders the final tinted drawable.

## Regular poll preview

**Confirmed static, Android 2.26.43.72.** [Dpl.A0H](apk/2.26.43.72-quiz-feedback/bind.txt)
at 01e6..020a checks each option ID against the personal ballot.
[DpU.A09](apk/2.26.43.72-poll-progress/progress.txt) at 0322..032c
binds the resulting boolean independently of the option count.

**Inferred Rust mapping, offline.** The preview uses one-based positions
for the supplied rows. `poll-display --counts 2,3,1 --checked 3,1`
checks the first and last rows without changing their order or counts.
Omit both ballot flags for unknown membership, or use `--withdrawn`
to model a known empty ballot. Duplicate and out-of-range positions are
CLI errors. For synthetic negative counts, `--counts -2,3` and
`--counts=-2,3` both show a zero label on the first option.
No ballot is written. Remote vote state remains unknown.

## Image poll inspection

**Confirmed static, Android 2.26.43.72.** [18f.A14](apk/2.26.43.72-poll-image-map/map.txt)
at 0034..009c searches independently for each label. A match does
not consume the image. Two options can therefore share an attachment.

**Inferred Rust mapping, offline.** Run
`whatsapp-cli events --poll-images-at 42 --json` with the journal
cursor of a retained image poll. The result counts original options,
matched slots and distinct matched image messages. The reader considers
earlier pending images and later linked images in one store snapshot.
It checks the same bindings as [journal history](#image-options-from-journal-history).
No image is downloaded, no label or digest is printed and the command
leaves consumer positions unchanged. A missing, removed, protected or
ambiguous header yields null. Trimmed history gives a cursor error.

**Unknown.** Local association does not establish whether a file can
be retrieved or whether a handset displayed it.

## Duplicate image order

**Confirmed static, Android 2.26.43.72.** [Recipe](apk/recipes/2.26.43.72-poll-image-order.json)
and [retained methods](apk/2.26.43.72-poll-image-order/targets.json).
The APK hash is `887a6f94f6614791cfa845fe0b9990c064326d8b89cd71d81e817fc9fd530c2e`.
Two direct callers supply the list to [18f.A14](apk/2.26.43.72-poll-image-order/bind.txt).

* **Database load.** [8QM.BbA](apk/2.26.43.72-poll-image-order/load.txt)
  at 004c..005c passes parent row ID 18U.A0k and association 1wm.A0A to
  0y6.AW6. In classes.dex, the 0y7 class definition at 0x16ab1c names
  0y6 in its interface list at 0x183ba4. [0y7.AW6](apk/2.26.43.72-poll-image-order/query.txt)
  at 003e..004c joins available_message_view by child row ID and filters
  by parent and association type. Its sole ordering term is
  `ORDER BY sort_id ASC`. The loader appends 1g4 rows in cursor order at
  005c..009e and calls A14 at 00ac.
* **Already loaded.** [FZn.Cw8](apk/2.26.43.72-poll-image-order/append.txt)
  at 0038..005c checks the loaded flag, copies [18f.A13](apk/2.26.43.72-poll-image-order/values.txt)
  and appends the new 1g4 before calling A14. A13 takes the map values.
  [07Z.A1D](apk/2.26.43.72-poll-image-order/non-null.txt) removes nulls
  in iteration order and [07Z.A18](apk/2.26.43.72-poll-image-order/copy.txt)
  copies the collection. There is no second sort on this path.

**Inferred Rust mapping, offline.** AndroidPoll::images_from_android_rows
sorts current linked rows by signed Android sort ID and accepts additions
in callback order. Each addition rebinds the nonempty matches in option order
followed by the new image. For example, an earlier single-label image
can lose its slot when a shared winner from the first option moves ahead
of it during rebinding. Supply one account's current rows.
The journal reader continues to use its own unsigned cursors because
these cannot recover Android sort IDs. It handles pending declarations
and removals separately.

**Unknown.** Equal sort IDs have no SQL tie breaker. Rust preserves input
order for ties. Actual live database rows and callback timing remain unverified.

## Image cache refresh

**Confirmed, Android 2.26.43.72.** [FZn.A00](apk/2.26.43.72-poll-image-state/count.txt)
checks for a 1g4 child and skips a parent whose 18U.A0M is already zero.
Null passes. The signed cursor count defaults to zero if there is no first
row. It counts message_association rows by parent and association type.
A count at least as large as the option list triggers [DBc.A1J](apk/2.26.43.72-poll-image-state/reset.txt)
with zero. The query never checks which labels matched.

[FZn.CwC](apk/2.26.43.72-poll-image-state/commit.txt) runs the parent
update on this transition or a forced notification. [FZn.CwD](apk/2.26.43.72-poll-image-state/refresh.txt)
runs it on transition alone. Both call 0a2.A09(-1), 0UG.A0P(45) and, for
a present chat, A0L. CwD then independently checks loaded winners via
[2LE.A1J](apk/2.26.43.72-poll-image-state/key.txt). A missing child key
[clears the loaded flag and data](apk/2.26.43.72-poll-image-state/clear.txt)
and triggers a second possible notification, A0P(-1).

The [0y7 removal path](apk/2.26.43.72-poll-removal/change.txt) loads the
associated row at 0090..00a0 and passes it to [Cw7](apk/2.26.43.72-poll-image-state/remove.txt)
at 00d2. [B20.A1A](apk/2.26.43.72-poll-image-state/status.txt) sets status
100 on that row. Cw7 returns true without clearing winners.

**Offline Rust.** PollImageState::apply models these effects on supplied
parent state. Use full child keys with Android-equivalent equality. An empty
loaded cache differs from an unloaded cache. **Unknown** are the live callback
sequence and actual database counts. Journal image summaries cannot supply
those counts, so this helper leaves the journal unchanged.

## Image association replay

**Confirmed, Android 2.26.43.72.** [FZn.ACi](apk/2.26.43.72-poll-image-link/associate.txt)
0006..002e skips parent row -1. Otherwise it constructs
[FMx](apk/2.26.43.72-poll-image-link/link.txt) with 1wm.A0A and the signed
parent row, [sets the child association](apk/2.26.43.72-poll-image-link/set.txt),
[ORs](apk/2.26.43.72-poll-image-link/flag.txt) 0x4000000 into existing
child flags and [writes 100](apk/2.26.43.72-poll-image-state/status.txt)
to the child. This differs from Cw7, which writes the associated parent.

For an 18f parent, [FZn.Cw8](apk/2.26.43.72-poll-image-order/append.txt)
selects [7el](apk/2.26.43.72-poll-image-link/kind.txt) A02 (IMAGE) for
1g4 and A03 (TEXT) otherwise. Only the image branch rebinds loaded slots.
The boolean compares the new kind with 18f.A01 after that branch. A new
winner with unchanged kind therefore returns false. Switching to TEXT
leaves the existing loaded values in place.

**Offline Rust mapping.** PollImageLink::associate computes child writes.
PollImageCache accepts current, persistent image poll snapshots from one
account. Supply the starting kind and status, load by signed sort ID,
append a linked image or pass None for the text branch, then apply the
[refresh callback](#image-cache-refresh) with a separate association count.
Invalidation discards all borrowed winners until the next explicit load.
The test changes direction with the same message ID to check full Rust key
comparison. **Unknown** are exact Android key equivalence across devices
and live callback order. No journal rows are modified.
