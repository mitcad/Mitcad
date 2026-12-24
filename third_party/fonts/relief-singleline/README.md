# Relief SingleLine

The single-line font MitCad bundles for engraving: each stroke of a letter
is one line, which a Trace cuts once (docs/cam.md, "Trace").

- File: `ReliefSingleLineCAD-Regular.ttf`, Relief SingleLine CAD, the
  build of the project for CAD programs: a TrueType font whose strokes are
  left open. Latin letters, figures and signs. Taken unmodified from
  https://github.com/isdat-type/Relief-SingleLine (`fonts/open_ttf/`).
  SHA-256: 8b30ea7ea8a2b17fb9d5c70b5c7c37e6a9285b4f8aced4fbd646bc591dba59b3
- Licence: SIL Open Font License, Version 1.1 (`OFL.txt`), as the font's
  own name table states. "Copyright 2021 The Relief SingleLine Project
  Authors (https://github.com/isdat-type/Relief-SingleLine)". The licence
  reserves no font name; MitCad does not rename or modify the font.
- The model embeds the file (`core/sketch/src/fonts.rs`, `include_bytes!`)
  and reads it itself: a text of this font is the same on every computer,
  also where another version of it is installed.
