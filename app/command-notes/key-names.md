<!-- SPDX-License-Identifier: MIT -->
# Keys named in texts (mitcad#7257)

No key is written into a tooltip, a hint or a label as a word of its own:

- **A fixed key** ("To the start (Home)"): `%1` with `nativeKeyText`
  (`framework/KeyNames.hpp`), which is `QKeySequence::NativeText`.
- **A command's own key**, which the user can change in Keyboard Shortcuts:
  `CommandRegistry::shortcutHint` ("Extrude (E)") or `shortcutAside`
  (" (X)", with its space). Both leave the parentheses out when the command
  has no key. The hints after Finish Sketch and after a drawing came in as a
  sketch, the Sketch Palette's **Construction (X)**, Construction's hints and
  Keep Selection's tooltip are functions of `framework/CommandKeyTexts.hpp`.
  A text that stays shown follows a change of the key with
  `followCommandKeys`.
- **Enter**: the app's word for the main key and the keypad's is "Enter",
  as in the Keyboard and Mouse Overview. Qt's own name for the main key is
  "Return" on Windows and Linux; `enterKeyTranslator` (`framework/Language.hpp`),
  installed at the start over the translations, gives "Enter" for it, so the
  menus, the tooltips and Keyboard Shortcuts say it too ("Ctrl+Enter" at
  Finish Sketch). Saved keys are not changed by it (they are kept as
  `PortableText`). macOS shows the key's sign, ↩. A list of the keys of one
  command is written with `nativeKeyTexts`, which has each name once: OK's
  two keys are "Enter", not "Enter, Enter". A test that reads a shown key
  expects "Enter"; the logs of Keyboard Shortcuts have the saved names
  ("Return, Enter").
- **A modifier with a click** ("Shift+click places"): `%1+click` with
  `nativeModifierText(Qt::ShiftModifier)`; on macOS "⇧+click", and Qt's Ctrl
  is ⌘ there.

`repo.tooltips` finds a key written into a tooltip in parentheses: "(Home)",
"(Enter)", "(Ctrl+F)", "(Shift+click places)". A letter alone, "(X)", it
cannot tell from a unit, "(N)".

A comment for the translator (`//:`) names the key alone, "a key's name, such
as Esc", and does not quote the whole text with its key: when that was the
text before, `repo.translation-lookups` takes the quote for a text the app
still looks up and misses its translations. The same goes for a literal in a
unit test.

Unit test: `command_key_texts`.
