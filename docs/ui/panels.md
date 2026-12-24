# Panels

## Build the task

Use the shared command definition and input rows. Put inputs in task order.
Use one header, flat folding sections and a single label column. Keep hints for actions that are hard to discover.
Keep settings
beside what they affect. Avoid nested frames and text repeating a control.
Use the shared parameter form for published parameters.

Keep Help last in the command header and link to the relevant guide section.
Give each visible command input a tooltip explaining what it takes, how it
acts or what an empty value means. Use the existing panel tooltip check's
documented exceptions. Show an optional pick's actual default when empty.
Show which selection input is taking picks, in words as well as color.

## Fit the available space

Let tall content scroll vertically. Keep values, labels and actions reachable.
Stack fields below their labels when needed. Replace tabs that no longer fit
with a chooser. Keep related numeric results aligned on their decimals when
units agree. Give an empty list or optional value a useful meaning.

## Commit or cancel

Give the finishing action primary emphasis. In command panels keep OK and
Cancel together at the bottom right in platform order through
`QDialogButtonBox`. Keep the shared safety gap between Finish Sketch and
Cancel Sketch. Use Close for a read-only panel.

Do not add Apply to a command panel. Use the supported Shift-click on OK to
repeat a command and explain it in the tooltip. A command that already places
one item per action names the action and offers Close. Keep uncommitted
preview changes reversible on cancellation.

## Focus

Keep a field's keyboard focus when an auxiliary button is clicked where
editing should continue. Define keyboard access independently. A card's one
settings button is in its title row and follows the fields in Tab order.
Activating it must not submit the form.
