# Incoming work and sign-in

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

### Work that arrives while a command is open

Work the user started elsewhere and that arrives while a command's panel,
a sketch or Create Sketch's plane pick is open (a Component from Web
download, files dropped on the window; mitcad#2281; a design dragged from
the Projects panel onto the 3D view, mitcad#2428) is neither refused nor
ignored, and no dialog asks to close the command:

- **Beside an inspection: at once.** A command that changes nothing in the
  design (`CommandDef::changesNoDesign`: Measure, Interference, Section
  Analysis, Print Analysis) stays open; what arrives comes in as from
  Idle, one undo step each, and the inspection checks its picks again and
  shows its result for the new bodies. What would start a command of its
  own afterwards (Move on a download) starts when the inspection closes.
  `CommandDef::inspect` (a panel's result) and `closeOnly` are not this
  marker: design-changing commands set them too.
- **Beside a command that changes the design: it waits, said in words.**
  A feature command, a sketch or the plane pick keeps its inputs; what
  arrives waits and the place that took it says so as a hint (the
  browser's note under its page, the message band for a drop): *`<file>`
  comes in when `<command>` is finished or canceled.* (`the sketch` for a
  sketch). When it closes, OK or Cancel, the waiting work comes in, in the
  order it arrived, and anything it starts (one Move on the last download)
  starts once.
- **Nothing is lost while it waits.** A download that waits is kept (a
  copy of its own) until it comes in; only a design closed or replaced
  before drops what waited for it, and that is said (*`<file>` did not
  come in: the design it waited for was closed.*). A drop on the 3D view
  keeps the place worked out at the drop: it goes in where it was
  dropped, however the camera turned while it waited (mitcad#2527).
- **Empty means empty.** A note calls a file empty only when it has no
  bytes; a file that cannot be read says that.

### A form open across a sign-in

A form that is not modal and that a sign-in or a sign-out changes (Send
Feedback…, whose route follows the MitCad Cloud account; mitcad#3295) is
never closed or opened anew for it, and never tells the user to open it
again:

- **It follows in place.** Once the sign-in is over, finished or not,
  whether it started from the form (its Sign In…) or elsewhere, the form
  shows where it sends now, the account it names, and what depends on
  the account (its title, the texts of who sees what, the choices the
  account's limits or policy open or close). A sign-in that does not
  finish gives back the form as it was, with its Sign In… again.
- **The draft stays.** What the user typed and chose (texts, choices,
  toggles, a screenshot and its crop, files added) is kept as it was. A
  choice the new account does not allow moves off, as it would for a form
  opened for that account; data that the new route does not take stays in
  the form, unsent, for a later route that takes it.
- **Nothing goes before the review.** The review the form leads to reads
  the route when it opens and names the recipient there; only the user's
  confirmation in it sends. Only Cancel, or closing the form, discards a
  draft.
