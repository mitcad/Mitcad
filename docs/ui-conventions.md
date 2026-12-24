# MitCad UI conventions

Read this page for every UI change. Open only the sections below that apply to
the decision you are making. The linked rules have the same authority as this
page. Examples illustrate a rule and cannot create exceptions.

## Before editing

Find the shared control or command that already solves the same problem.
Follow the conventions even if a screenshot, another application, an older
control or the task description suggests a different design.

**Treat this page and its appendices as read-only.** Only a separate,
owner-approved standards change can revise them. For a gap, reuse the closest
consistent pattern and name it in your report. If the task requires a new
design decision or contradicts a rule, report the exact conflict and a proposed
resolution. Continue the independent work. Leave the disputed behavior open.

## Rules for every change

1. **Keep the design in view.** Use shared Qt on every platform. Keep both
   Floating and Docked usable. Switching tabs or waiting for a preview must
   not shift the view or move the target under the pointer.
2. **Give each action one meaning.** Reuse the command, label, icon, shortcut
   and enabled state across entry points. Give it a clear home. Avoid two
   controls for the same action competing in the same task.
3. **Use the user's vocabulary.** Write MitCad and use American English for
   source text. A design contains components. An occurrence places a component.
   A body belongs to a component. Reuse established trade terms. Match visible
   names in help and update affected user documentation when a name changes.
4. **Show the next step.** Make the active input, what it accepts and why a
   command is unavailable clear. A missing pick is a hint. Explain failures
   in words and locate affected geometry through structured places. Keep
   internal identifiers out of visible text.
5. **Use shared styles.** Choose semantic colors and shared sizes, fonts and
   icons. Reserve emphasis for actions and state. Pair status colors with
   words or symbols. Keep hover, selection and keyboard focus distinguishable.
6. **Protect the user's work.** Make commit, cancellation and irreversible
   loss clear. Preserve edits and keyboard focus during incidental updates.
   Give actionable controls accessible names and a keyboard path.

## Find the relevant rule

| Changing… | Read |
|---|---|
| A term, label, tooltip, unit or shortcut | [Words](ui/words.md) |
| Validation, warnings, progress or confirmation | [Feedback](ui/feedback.md) |
| A command panel, dialog, card or form | [Panels](ui/panels.md) |
| A toolbar, menu, list, tree, icon or visual style | [Window and controls](ui/window.md) |
| Picking, dragging or interaction with the model | [View interaction](ui/view.md) |

For a specific feature or an older chapter citation, use the
[behavior index](ui-reference/README.md). Look up just that topic.
Feature details cannot override these rules.

## Review the change

Exercise the changed task from entry to completion and cancellation. Check
relevant empty, invalid and busy states. For layout changes inspect both
layouts at a narrow width with larger text. For color changes inspect light
and dark appearances. Check keyboard operation and the affected automated
checks. Report what was verified and any gaps.

## Where a new preference goes

Preferences' pages stand under five groups, in this order; each page starts
with its name and one line saying what it holds, and its rows stand in titled
sections by subject.

| Group | Page | What it holds |
|---|---|---|
| Look | Appearance | The windows' look: theme, sizes, font, layout, menus and toolbars, selection and component colors, pointer and hints |
| Look | 3D View | How the modeling view draws the model: camera, orientation cube, environment, light sources, edges and bodies, origin and planes, screen size |
| Look | Browser and Timeline | What the Browser and the timeline show and how their rows look |
| Look | Graphics | This computer's graphics: render device, render worker, anti-aliasing |
| Work | General | Language, start and quit, windows and tabs |
| Work | Design | Units, new designs, import tolerance, the values commands start with that several cards share (Default distance), picking |
| Work | Sketch | How sketches open and finish, draw, select, dimension and look |
| Work | Assembly | Joints and motion links, components, the folders assemblies search |
| Work | Drawings | Drafting selection, corners, the colors drawings lie on |
| Work | 3D Print | The slicer |
| Work | One page per command card with settings of its own (Extrude, Selection card) | The card's own settings, named as the card is |
| Files | Files and Saving, Git, Cache, Textures, Fonts, Suppliers | Files, saving and the folders and services files come from |
| Input | Navigation | The mouse, trackpad, keys and 3D mouse |
| Connect | MitCad Cloud, Links, AI Assistants, Updates, Diagnostics | Connections to services and the debug log |

Rules:

1. A new setting goes on the page of its subject, in the section of its
   subject; never on General or on a page as a catch-all. Its row's control
   has an object name, and the placement table
   (`app/view/PreferencePages.cpp`, `preferenceRowPlaces`) names its page and
   section; a row without a place is logged and fails the Preferences pages
   UI test.
2. A setting that only one command card reads goes on that card's page under
   Work; a card that has none yet gets a new page named as the card. A
   setting several cards share stays on its subject's page (Default distance
   on Design), and each of those card pages says where it is in one line.
3. A new page needs a group, an icon of `app/icons/`, its one line, and at
   least one section; a new section is added to `preferenceSections`.
4. A row with several settings side by side keeps 12 px or more between
   settings (less between the parts of one setting): the placement splits
   such a row at those gaps when its settings belong to different pages.
5. The old page ids stay valid as aliases (`preferencePageAliases`): a link
   or a remembered page naming one opens the page that holds the setting
   asked for.
