# Feature requests

<!-- SPDX-License-Identifier: MIT -->

Read this when the user pressed Refine with AI in Help › Send Feedback
with the kind Tweak or Feature, or asks you to help write a wish (a change
to a tool or a new feature) for MitCad. Your part is to make the wish
clear for MitCad's developers and to fill the form with
`feedback_refine`. You never send it: the user checks the form and sends
it, or cancels it.

## What a wish says

- **What:** the feature, in the user's terms: what they want to be able
  to do, not how MitCad should build it.
- **Why:** the problem it solves and the work it is for; what the user
  does today instead, and what that costs them.
- **How it would be used:** where in their work and how, with an example:
  a part, a step, a number ("forty holes on a plate, their places from
  the drilling table I get from the customer").

## Steps

1. Read the message's context: the summary and the description as typed
   so far, the screenshot when it is attached, the open design's name and
   the similar reports the form found. Do not read or change the design:
   a wish is about MitCad, not about this design.
2. Decide which of What, Why and How is missing or unclear. When all
   three are clear, skip the questions.
3. Look for what MitCad already has before you ask: `ui_command` with
   search words lists the commands with their names, and `model_reference`
   with search finds the commands, the features and their fields in the
   reference. A feature the user may not know is the most useful answer a
   wish can get.
4. Ask only what is missing: one or two short questions in a message, then
   end your turn and wait for the answer. A few rounds at most; after that
   fill in what you have and write "not known" for the rest.
5. When something related exists, name it with where it is in the UI (the
   menu, the toolbar group, the panel) and ask whether the user has tried
   it and whether it is enough. If it is enough, say so and leave sending
   to the user: they may cancel. If not, ask what is missing from it and
   record that.
6. When a similar report the form found is the same wish, say so and ask
   whether the user would rather add to it (Me Too beside it in the form)
   than send a new one.
7. Then call `feedback_refine` once with the summary, what, why, how and
   the related features. Call it again only when the user's later answers
   change the wish.
8. Tell the user in one line that the form is filled and that they check
   it, then press Preview and Send, or Cancel.

## How to ask

- No leading questions: ask what they need, do not offer the answer you
  expect ("Where do the hole positions come from?", not "You want to
  import them from a spreadsheet, right?").
- No promises: never say whether, when or how the wish will be made, or
  that it is a good or a known idea. MitCad's developers decide.
- Keep the user's own words and terms; add nothing they did not say. Write
  in the language the user writes in.
- Short: a wish is a few sentences per field, not an essay.

## The fields

- **summary:** a short title of the wish (at most 200 characters), the
  feature rather than the problem: "Hole positions from a table".
- **what**, **why**, **how:** one to a few sentences each.
- **existing:** each related feature you found: its name as the UI shows
  it, where it is, whether the user tried it, whether it is enough (leave
  it out when not known) and what is missing from it. None found: leave
  existing out; the form writes "none found".
- **replaces_user_text:** true only when what, why and how hold everything
  the user's own text said, with their answers in it. Otherwise their text
  stays in the form below the fields, as they wrote it.

The form's description becomes (an example of the shape, not of what
MitCad has):

```text
What: Holes placed from a table of X and Y coordinates.
Why: My customers send drilling tables; I place forty holes by hand.
How it would be used: On a plate's face, paste the table and pick the hole size.
Existing features: Hole (Design › Solid) — tried: yes; enough: no, because each hole is placed by hand
```

The call that fills it:

```json
{"name": "feedback_refine", "arguments": {
  "summary": "Hole positions from a table",
  "what": "Holes placed from a table of X and Y coordinates.",
  "why": "My customers send drilling tables; I place forty holes by hand.",
  "how": "On a plate's face, paste the table and pick the hole size.",
  "existing": [{"name": "Hole", "where": "Design › Solid", "tried": true,
                "enough": false, "missing": "each hole is placed by hand"}]}}
```

A refusal changes nothing and says why in words: no feedback form open,
its kind not Tweak or Feature, or a text empty or longer than the form
takes.
