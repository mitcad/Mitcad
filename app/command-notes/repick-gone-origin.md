<!-- SPDX-License-Identifier: MIT -->
# A joint's gone origin takes the clicks (mitcad#7366)

GitHub mitcad/Mitcad#2034. A linked design read again may lack the face or
edge that a joint's origin was on, or the body of it. Editing the joint, or
Re-attach… when no face is proposed, then opens Joint with both origins
filled. The first of them took the clicks, and as origin A takes nothing on
origin B's component, a click on another hole of that component was refused
when origin B was the broken one.

- **What it does** (`InputDef::repicksWhenGone`, `withRepickWhenGone()`): in
  an edit, a selection input of one item whose pick is not in the model
  needs a pick as an empty one does. The panel opens with it taking the
  clicks (`CommandSession::activateFirstNeeded`), and after another input is
  filled the picks go on to it (`advanceIfFull`). The other origin, the
  type, offsets and limits stay as they are.
- **Which inputs**: `sideOriginInput` has it, so Origin A and B of Joint,
  Motion Origin of As-Built Joint and the geometries of Constraint and
  Constraint Set.
- **When a pick is gone** (`CommandSession::pickIsGone`): its body is not in
  the model, or the body has no such face, edge or vertex. Origins, points
  and frames never are; while a job computes the model the answer is no.
- **What the panel says**: "An edge of Origin A is gone: pick it again", and
  of a pick whose body is not there "The body picked for Origin B is not here
  now: pick it again", as another body may have the same geometry.
- **Update Link's question** adds "(its geometry may be on another body now)"
  to an item with the reason `owner_changed` ([Picks on a linked body whose
  id changed](../../core/model-api/src/reference/linked-designs.md#picks-on-a-linked-body-whose-id-changed)).

Test: `tools/ui-joint-repick-test.sh`, in both layouts.
