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
