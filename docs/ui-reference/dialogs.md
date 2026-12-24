# Presets, projects and save dialogs

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

### Presets of one's own in a dialog

A dialog whose settings have built-in presets may keep sets of them under
the user's own names (mitcad#4973: Design Policy's own presets):

- **Look:** one row under the built-in presets' buttons: a label and a
  list of the own presets (its first entry *Choose a preset*), then
  *Save as Preset…*, *Rename…* and *Delete*.
- **What it does:** choosing an entry sets the dialog's controls, as a
  built-in preset's button does; nothing changes until OK. Save as
  Preset… asks the name, and asks before it replaces the settings of a
  preset of that name. Rename… and Delete act on the chosen entry, only
  on the user's own (a project's stored preset can be applied, not
  changed); Delete asks first. A name the rules refuse (a built-in
  preset's) is said in a warning, and nothing is saved.
- **Where else:** wherever a preset is chosen (a preference's list, a
  question's buttons), the own presets follow the built-in ones by name.
- **A name a built-in preset takes later** (mitcad#5953): an own preset
  saved before a built-in preset took its name is never dropped and never
  hides the built-in one. It is read as `<name> (own)`, or
  `<name> (own 2)` when that is taken, with its settings, and the rest of
  the list stays. The new name is saved at once and a preference naming
  the preset follows. The message band says it once, as information. A
  project's stored preset is listed among the project's settings problems
  until its policy is saved again. A name typed from now on is refused as
  before.

### A project's shared section

A section of Project Settings that everyone in the project shares (the
web viewer, part numbering, the design policy) has *(saved as a version)*
in its title, writes each change at once (no OK) as a version, and puts a
refusal in the dialog's message line, the controls read back as the
project has them. A section whose every letter is taken by the dialog's
other controls has no mnemonics (13. Mnemonics), with a comment in the
code.

### A file's form in its save dialog

An export whose file can be written in more than one form of one format
(a DXF file's length unit, mitcad#1408; its DXF version, mitcad#5131)
offers the forms as the save dialog's file types, not as a dialog or a
panel of its own before or after it (`dialogSaveDxf`,
`dialogSaveDxfVersion`, `app/framework/Dialogs.cpp`):

- **Words:** each type names the format and the form, in the words the
  format's users know: *DXF drawing in millimeters (\*.dxf)*, *DXF R2018
  (\*.dxf)*. One form per type, one pattern (the format's extension).
- **Order and default:** the form the design or drawing already has
  first and chosen (the design's length unit; the drawing's own DXF
  version), then the rest in a fixed order (millimeters, centimeters,
  meters, inches, feet; the versions from the newest). Keeping the first writes the file as the
  export wrote it before the choice existed.
- **What the form leaves out:** a form that cannot hold all of what is
  written (an older DXF version without multileaders) writes the rest in
  a form it has or leaves it out, and the status line says how many were
  left out, in words; the list is in the log and the command's answer.
- **The log:** the choice is logged as *<dialog title> dialog: <what>
  <chosen> (<every one offered>)*, which the UI tests read.
