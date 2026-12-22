# Automated checks and their limits

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

## 5. The checks

The ctest `repo.ui-strings` (`tools/ui-strings-check`) reads the
user-facing strings of `app/` (the literals of `tr()`, `QT_TR_NOOP`,
`translate` and `QT_TRANSLATE_NOOP`, and the AppKit `@"…"` strings other
than identifiers), the string literals of the Rust sources in `core/`
(tests, `src/bin` tools and each item a `#[cfg(test)]` guards left out:
a test module, a test helper, a field; the scan goes on after it) and the prose
of the user-facing documents (`docs/user-guide.md`, `README.md`), and
fails on:

- "..." where "…" belongs;
- *Mitcad* as the program's name (identifiers in backticks and the
  stored names above are not text);
- " > " as a menu path separator;
- the retired terms of this page (*Library Parts*, *Part Picker*,
  *Linear Part*, *Derived Part*, *Parts List*, *History marker*,
  *Fully defined*, *over-constrained*, *datum plane*, *Floating chrome*,
  *Search Commands*, *Change Parameters*, *Save As DXF*, *ribbon*) and
  British spellings (*colour*, *centre*, *metre*, *licence*, *cancelled*,
  *modelling*, *favourite*, *mitre*, *grey*, *behaviour*, …), as whole
  words in any case;
- a short word capitalised inside Title Case (*Save As Mesh*, rule 1);
- "deg" after a number (rule 7), and in the app's texts " x " between
  numbers or placeholders (`%1 x %2 mm`, rule 7);
- an AppKit `@"…"` literal that reads as text (words with a space, or a
  capitalised word) and is not a system menu item or a title the code
  compares with, nor an error the Quick Look extension gives Quick Look
  (shown as the file's icon, from a process without Qt) (`kObjcAllowed`,
  rule 10): AppKit texts go through
  `QObject::tr`;
- a value quoted as `'{x}'` in a Rust string (rule 6);
- `SelectionItem::logDescription()` (an item's internal name and its
  owner's id, for logs) inside the arguments of a `tr()` text and its
  `.arg()` chain or of a text setter (`setText`, `setToolTip`,
  `showStatus`, `showError`, …; mitcad#1741, "What a text says");
- in the app's texts, a count put in with `.arg()` before a bracketed
  plural, `%1 face(s)` or `%2 thin region(s)` (up to two words between,
  none of them a short word; rule 12, mitcad#1758): the count is `%n`.

The commands' developer document (`app/COMMANDS.md` and its
continuations `app/COMMANDS-2.md` and `app/COMMANDS-3.md`) is read for the British spellings only (`--spelling`, mitcad#1478): it names code, log
lines and keys that the other rules would read as UI texts. Its code
spans may go on over the lines of a paragraph, a list item or a table
row; a line that would start a list item (`+ 5 mm`) or a heading ends
the paragraph there, as Markdown reads it.

`repo.ui-strings-self-test` checks the scan on planted text. A string
that must keep a retired word (a quoted stored id, a file format's own
term, a string of Qt's own translation context) goes into the check's
allow-list (`kAllowed` in `check-ui-strings.cpp`) with its reason; a Rust
string whose quotes belong to a syntax goes into `kRustAllowed`. Texts
built at run time and `QStringLiteral` labels are not seen, nor is
sentence case against Title Case or which values a message quotes; a
reviewer checks those against this page.

The colors (mitcad#1041):

- The ctest `repo.ui-colors` (`tools/ui-colors-check`) reads the sources
  of `app/` (comments left out) and fails on a color literal outside the
  role table (`app/framework/Theme.cpp`): a hex color in a string
  (`"color: #1f7aff"`), a style sheet's `rgb()` / `rgba()` of literal
  channels or color name (`"color: white"`), a `QColor` of literal channels,
  `QColor::fromRgb` or `fromHsv` of literal channels, `qRgb`, an OCCT
  `Quantity_Color` of literal channels or an OCCT color name
  (`Quantity_NOC_WHITE`), or an AppKit color of a literal red or white
  (`colorWithWhite:`); in the icons' color table (`app/framework/Icons.cpp`) every
  six-digit hex integer too. The icons' error, success and warning
  source colors are drawn in their roles (`iconStatusRole`: the error's
  red, the success's green, the warning's yellow). A file may hold as many as its entry in the check's allow-list
  (`kAllowed` in `check-ui-colors.cpp`) says, with the reason: the
  rendered view's lights, the exported web page's style sheet, the view
  background presets, the annotation inks, the orientation cube's
  artwork, the sketch point markers' outlines, the favorite star, … A new
  color is a role, or a recorded exception with its reason.
  `repo.ui-colors-self-test` checks the scan on planted sources.
- The unit test `app.unit` (`app/tests/color_roles.cpp`) reads the role
  table: every text role at least 4.5:1 and every indicator 3:1 on the
  light and the dark chrome's window, panel and raised surfaces (the
  status texts also on the Floating card; a hidden Browser row's name,
  `TextHidden` #4c525c / #d0d4da, also on every Floating row card, the
  window's colour at 80% or 85% over any view background preset, and at
  least 1.2:1 dimmer than `Text`, mitcad#1101; in the Docked layout its
  `TextHiddenDocked` #636870 / #9398a0, at least 4.5:1 on the solid
  surfaces and on the Rows background's box under its hover tint, further
  from `Text` than `TextHidden` and at least 2:1 from it on the dark
  theme, mitcad#4676; a selected hidden Docked row's `TextHidden` at
  least 4.5:1 on the selection's band over the panel and over the Rows
  background's box, active and inactive, mitcad#4723), every fill under its text
  and every badge under its mark at least 4.5:1, in both appearances;
  the domain palettes (components, rule blocks, Print Analysis, the
  search match, the joints) at least 12° of hue from the error's red
  and the warning's yellow, unless gray.
