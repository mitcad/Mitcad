# Preview activity and scrolling

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

> Proposed or unsettled choices here are local observations pending review.

## 3. Messages and severity

Every notice has one of these levels, with one word, icon and color per
level on every surface and in both frontends. No level is signaled by
color alone. The model carries the level as data (mitcad#1040): a
`Notice { level, message, target, places }` of `core/model-base`
(`notice.rs`), with the levels `error`, `warning` and `info`; success,
hint and progress are the frontends' own.

**In sight when it comes** (mitcad#1884): a new error or warning in a
command panel higher than its page (a long panel in a low window) scrolls
the page just far enough to show its box, and the button under it, whole,
in the Docked and the Floating layout alike. The field that has the
keyboard stays in view when it is one the user types in (a value, a
name, an editable list of text), so the text being typed never leaves the
user's sight; what that leaves of the box out of view follows once the
keyboard leaves the field. A choice, a button or a list with the keyboard
holds nothing (mitcad#2118: the Operation choice at the top kept an error
below the page's view), and neither does a text field the latest change
was not typed in (one that got the keyboard when the panel opened, while
a choice, a check or a pick brought the error). A hint, progress, or the same message again does
not move the page, unless the same error comes again, OK off for it,
after rows shown above it moved its box (mitcad#2118, GitHub
mitcad/Mitcad#492: Operation Cut showed the Affected components list
over it): it is brought into view again. A page the user scrolled away
from a box that has not moved stays where it is. Nor does the page move while a mouse button is down: a
click on another field of the panel moves the keyboard there on the press,
and the page scrolls only after the release, so the click still lands on
that field.

**Busy without moving** (mitcad#1907, GitHub mitcad/Mitcad#361): a
command panel's preview being computed is a small busy mark, a spinner the
height of a line of text, just before OK and Cancel, never a message line:
a line that comes and goes with each preview makes the panel grow and
shrink while a handle is dragged, which draws the eye away from the
model. The mark keeps its room whether it shows or not, so nothing moves;
it shows only once the preview has taken about 300 ms, so quick previews
do not flicker it, and when previews follow one another (a drag) it stays
until the last has ended. Its tooltip and accessible name say what is
being computed ("Computing preview…"). OK stays disabled meanwhile. The
message shown before (a problem, a hint) stays until the result replaces
it. The same in the Docked and the Floating layout, and on every
platform. A preview, or a value typed for it, that waits for the model to
finish another job first (a refinement of the meshes, a change of
visibility) shows the same mark, its text "Waiting for the design to
finish computing…", until the preview takes over (mitcad#2118): the panel
never waits without a sign. Opening a design (mitcad#5211, proposed for
the maintainers to confirm) shows the wait cursor from the file chosen
(Open…, the Projects panel, a file given to MitCad) until the design is
shown in the view and the Browser, also after its computation has ended
while the window draws it; the progress dialog that comes after 400 ms
has the normal arrow over it, as it takes clicks, and the wait cursor is
back once it closes. The cursor goes once the open ends, also when it
fails or is cancelled, before the failure is said. The same in the Docked
and the Floating layout, and on every platform. A line that says something is being updated
(the Affected components list's "Updating affected components…") shows
only while it is; a preview that failed says why there instead. A
dialog whose chooser lists what the model reads off the UI thread (Choose
Parts' Preset or Configuration row chooser, mitcad#4336) shows the same
mark right of that chooser, its room kept, while the read runs ("Reading
the presets…"); the rest of the dialog stays usable, the chooser and its
note keep what they showed until the answer replaces it, OK waits for
the answer to what the dialog shows now, and Cancel stops the read.
The selection card outside a command (mitcad#4944, proposed for the
maintainers to confirm) reads its measurements off the UI thread too: the
card shows at once with its heading, owner lines, Create suggestions and
command hint; each measurement line still to come keeps its room (empty
lines), the same mark sits at the card's top right corner over its text
(no room of its own), its text "Measuring…", and once it shows, the first
waiting line of each block says *Measuring…*. The values replace them as
they come; a new selection drops the old reads. The same in the Docked and
the Floating layout.
