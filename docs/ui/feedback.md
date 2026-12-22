# Feedback

## Decide by outcome

| What happened | Show | Example |
|---|---|---|
| The tool needs the next input | Hint | Select an edge. |
| The operation is running | Progress | Computing preview… |
| The result could not be produced or the edit was refused | Error | Could not create the fillet. Reduce the radius. |
| A result exists with a problem or omission | Warning | The design opened with two missing references. |
| A neutral fact needs no action | Information | The value was adjusted to the nearest allowed size. |
| A check the user requested passed | Success | Connected |

The model sends error, warning or information. The UI supplies the other
three. Suppressed, hidden and rolled back are object states. A required pick
still missing is a hint with OK disabled. An invalid value or an incompatible
set of picks is an error.

## Explain and locate

Say what failed, why and what the user can do when known. Reserve “Cannot”
for an inherent impossibility. Show the problem once, near the task. Bring a
new blocking message into view without scrolling a field being edited out of
sight or moving a control during a click. Group repeats.

Keep topology names, region keys, internal IDs and diagnostic coordinates
in structured detail for logs and agents. Show only the user message.
Coordinates entered or explicitly measured by the user are task data.
Attach affected geometry as places. Hover highlights those places without
moving the camera or changing selection. Make the cause understandable even
without hover.

## Waiting and confirmation

Reserve space for preview activity beside the actions. Delay the spinner
for short work, keep it through successive updates and disable OK until the
current result is ready. Keep the last useful message visible.

Use a warning before irreversible loss or breaking a group that a tool edits
as a whole. State what will be lost and what Undo can recover. Name the
action and offer a safe way out. Use a question for an ordinary choice
and a critical dialog for a blocking file failure.
