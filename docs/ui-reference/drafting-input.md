# Drafting command line and input history

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

> Proposed or unsettled choices here are local observations pending review.

**The drafting command line** (mitcad#4735). The 2D drafting commands of
a drawing's model space and its sheets' paper space run through one
command line, which a click in the view, MCP and the CLI drive the same
way. It is one line under the sheet, across the Drawing workspace, with
the drafting status buttons under it (below), and the user's alias file
is `drafting-aliases.txt` in the application's settings folder (both the
owner's decisions of 14.12.2026). It shows the running command's prompt, its default in `<…>` after
the prompt (`Next point <10,5>`, also gray in the empty field), and the
prompt's options as links (a click takes the option, as typing it does);
without a command it completes the drafting commands' names and aliases
as they are typed. The keys follow the classic command lines, since the
people who type commands know them:

- **Enter** takes what is typed (the default, or the command's end
  where it ends, when nothing is). **Space** is Enter too, except where
  the step asks for a text, where it is a space. Enter or Space with
  nothing typed and no command running starts the last command again.
- **Esc** ends the running command and keeps what it has done (the
  segments drawn stay); it is not Cancel of a dialog. A command started
  while another runs ends that one the same way. Each command, however
  it ends, is one step of Undo.
- **`U`** typed where no text is asked, or **Backspace** in an empty
  field, takes back the last value given (one polyline segment); in a
  field with text Backspace edits the text. The window's Undo and Redo
  keys run the window's Undo and Redo while the field is empty, and edit
  the text when it has some. While a command runs they end it first, as
  Esc does, so that Undo takes the whole command back.
- **Aliases**: the classic one- and two-letter ones (`L` Line, `PL`
  Polyline, `C` Circle, `A` Arc, `M` Move, `CO` Copy, `RO` Rotate, `TR`
  Trim, `EX` Extend, `O` Offset, `F` Fillet, …); the user changes and
  adds to them in an alias file, a line `alias, command` each.
- **Transparent commands** (zoom, pan, settings) run during another,
  typed by name or with `'` before it (`'zoom`); the other goes on after
  them, its prompt back.
- **Object snap overrides** typed at a point step (`END`, `MID`, `INT`,
  `CEN`, `QUA`, `TAN`, `PER`, `NEA`, `NON`, …) hold for the next point
  only; `FROM` asks for a base point and an offset from it, `M2P` for two
  points whose middle it takes. Their prompts are shown like a command's.
- **Typed values** follow the drawing's units and formats (an inch
  drawing takes `12'6"`), angles counter-clockwise from the x axis
  unless the drawing says otherwise: `x,y`, `@dx,dy` from the last point,
  `@distance<angle`, `distance<angle`, and a length alone at a point step
  goes that far from the step's base point towards the pointer. `#`
  before coordinates marks them absolute, `*` the world's rather than the
  user coordinate system's.
- An option is typed by its name or a beginning of it only that option
  has, in any case; an option of the step comes before a snap or `U` of
  the same letters.
- A refusal is shown in words under the prompt and the step stays: what
  is wrong and what to type ("“x” is no point: type x,y, @dx,dy or
  @distance<angle."), naming no ids or coordinates but what was typed,
  as "What a text says" below has it.
- **Draw commands' prompts and options** (mitcad#4740) are the classic
  command lines' too, for the same reason: their names (Construction
  Line, Revision Cloud, Donut), their prompts (`Center point`, `Other
  corner point`, `Distance to other axis`), their options in title case
  (`3P`, `Ttr`, `Chamfer`, `Inscribed in circle`) and their defaults
  (Polygon's 4 sides, Donut's 0.5 and 1, Revision Cloud's arc length 15,
  0.5 in an imperial drawing's model space). Where the classic form
  leaves a choice open, the plainer one: an elliptical arc's angles are
  directions from its center, counter-clockwise as an arc's; a negative
  included angle runs clockwise, a negative chord length or radius takes
  the larger arc; a spline is drawn from its second point and changes
  with each point after.
- **A style's variables** (mitcad#5031; the owner's decision of
  15.12.2026): a command that makes a style current (Dimension Style, and
  each such command after it) sets a variable of the current style
  through one option, **Variable**: the same word for every kind of
  style, in the singular, after the command's other options (`Save`,
  `Variable`). Its step asks `<Kind> variable to set` (`Dimension
  variable to set`) and takes the variable by its DXF name in any case
  (`DIMTXT`), as the command that overrides it on single entities asks
  for it (`Dimension variable to override`); then `Its value`, the
  style's own value as the default. A name that is no such variable is
  refused in words and the step stays. The change is one undo step, and
  what the style draws is drawn again, except where an entity has its own
  value of that variable. At the style's step the option is typed whole
  (any case), since a beginning of it may be a style's name; a
  variable's name typed there that is no style's goes on to its value as
  Variable does. The option has no alias: aliases are the commands'.
- **Input history, U, Undo, Redo and variables typed** (mitcad#5228, as
  the ticket asked them in the established form). **Up** and **Down** in
  the field step through what was typed in the session, newest first,
  the field holding the text to run or edit; the completer's open list
  takes them first. With no command running **`U`** undoes the last
  command and **Undo** (*Number of commands to undo* <1>, *Mark*, *Back*)
  and **Redo** do what the window's Undo and Redo do, step by step through
  its own undo stack (inside a command `U` stays Back). **Variable**
  (`SET`) or a variable's name typed alone asks *New value for NAME* with
  the value as its default, in the DXF variable's name in capitals
  without `$`; a variable kept from a file and not used is shown, not
  set, and *?* lists them by wildcards. Line Type's options are *?*,
  *Load* and *Set*, Match Properties' *Settings* lists each property by
  its UI name (*Line Type Scale*, *Multileader*), and Units asks its
  formats one step each with the drawing's own as the default, the
  classic command lines' steps. The session's command history (prompts
  and answers) is not shown until it is asked for (mitcad#5239, the
  owner's decision of 22.12.2026): **F2** or the small button at the end
  of the command line's field opens it as a read-only text panel over the
  lower left of the drawing area, in both layouts, without moving the
  drawing. Its text can be selected and copied. It stays open while
  commands run, and F2, Esc, the button or its close button closes it. It
  is kept per design window, as the input history of Up and Down is.
