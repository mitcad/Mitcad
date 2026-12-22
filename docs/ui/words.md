# Words

## Terms

Use the visible name from the command or control across layouts and in
accessible names. Preserve user-entered names and acronyms. Keep stored keys, aliases and search synonyms out of
display labels. Name file formats by format. Never style labels in all caps.

| Use | Meaning |
|---|---|
| Project | A folder grouping designs and versions. A design can also stand alone. |
| Design | The work in one design file. Use “design file” when the file matters. |
| Component | A definition owning bodies, sketches and features. “Part Number” remains a field name. |
| Occurrence | A placement of a component, such as Component1:2. Multiple occurrences share the definition. |
| Body | A solid, surface or mesh in a component. |
| Drawing, sheet, view | The drawing belongs to the design. Its sheets hold views. Qualify “3D view” where ambiguous. |

Use **New** for an empty object, **Create** for a derived one, **Add** for a
collection, **Insert** for outside content and **Place** for positioning.
**Delete** a design object, **Remove** a list entry, **Clear** a selection.
Use “parts of a design” only for a mixed set of occurrences and root bodies chosen for linking.
Where established trade vocabulary conflicts with a shared term, flag the
ambiguity before assigning it a second meaning.

## Labels

- Title Case for commands, buttons, titles, tabs, groups, column headers
  and command or palette inputs. Keep short connecting words lowercase
  inside labels (*Save as Mesh…*, *Save As…*).
- Sentence case for section headings, ordinary form labels, dialog and
  preference checkboxes, status names, hints, tooltips and messages.
  A state keeps its spelling when offered as a menu choice.
- End actions requiring further input with the single ellipsis character
  (…). Use one translatable label per action. A compact caption may shorten
  the label to one or two of its words. Keep it distinct on the tab.
  Keep the full label for search and menus.
- Write a short tooltip describing the effect or expected input without a
  trailing period. Give the reason when a command is disabled by a condition
  of its own. Use a full sentence for a failure.

## Values and keys

Keep sizes together with nonbreaking spaces. Write *12 mm*, *45°*, *Ø8*
and *200 × 300 mm*. Preserve designations and expression syntax. Use Qt
plural forms with %n for counts in translated text. Use complete singular
and plural messages in model code.

Write menu paths as *Tools › Preferences*. Format shortcuts through
`QKeySequence::NativeText`. Keep mnemonics unique among visible peers.
