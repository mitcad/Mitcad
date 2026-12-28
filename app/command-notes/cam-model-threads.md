<!-- SPDX-License-Identifier: MIT -->
# CNC panels: the thread the model has (mitcad#7221)

CAM reads the threads of a setup's bodies as the design has them
([the API reference](../../core/model-api/src/reference/manufacturing.md#the-threads-cam-reads-from-the-design)).
What the panels and the Browser do with them:

- **Threading's Face** (`fillThreadFromFace`,
  `app/cam/MainWindowCamTurning.cpp`): with a thread on the picked face
  (`cam_turn_face`'s `thread`) it fills Standard, Size, Pitch, Side with its
  tool, Spindle (clockwise for a right-hand thread, as the tool runs towards
  the chuck), X1 and Z Start and Z End, the thread's own length. A size of
  its own (custom) leaves Standard at None and fills the pitch and the
  diameter. A thread of several starts fills X1 and the Z only. A face
  selected before the panel opened is filled in as a picked one.
- **What was typed or chosen stays.** The panel keeps the texts it filled
  (`thread_by_panel`) and the ids the user typed or chose (`thread_typed`): a
  field left with another text than the panel's counts as typed, an emptied
  one no more. A size is not filled over another typed pitch. An edited
  operation's size, pitch, side and spindle count as chosen; its Z and X1
  follow another face, as they did. Side changed measures X1 again.
- **The warning** (`thread_differs`, a note row with its button, in Threading
  and Thread Milling; `cam::threadDiffersNote`,
  `app/cam/CamThreadMillPanel.cpp`): `cam_operation_auto`'s `thread_notice`
  for the panel's fields as they are, asked once for each state of them and
  only while the model is idle. **Use the Model's Thread** puts the model's
  in the fields: in Threading from the notice's `changes`, in Thread Milling
  The Hole's Own with Hand on Auto.
- **A note that reads the model** (`InputDef::autoFromModel` on a note with
  `onNoteEdit`): the session asks it again with the Auto values and draws the
  panel anew when what it says changed, also while a field is typed in. It is
  logged as a row note is.
- **Same Thread's change** (`holes_told`): a warning under Selection Mode of
  an operation saved before, from its `holes_notice`.
- **The Browser's operation row** is in the warning color with either notice
  and says it in its tooltip.
- **Logs:** `CAM thread from the model M40x2 LH: Z 0 mm to -30 mm, X1 40 mm,
  X2 auto, pitch 2 mm`, `CAM thread from the model's button: …`, `CAM Thread
  Milling takes the model's thread`, `Panel Threading thread_differs note:
  <the message>; Use the Model's Thread`, `CAM thread not compared with the
  model's: <why>`, and in the Browser's line `Threading 1 not_generated
  warned: <the message>`.
- **Tests:** `tools/ui-scripts/cam-model-thread.mitcad-ui`, run by
  `tools/ui-cam-model-thread-test.sh`, `app.ui-windows-cam-model-thread` and
  `app.ui-macos-cam-model-thread`.
