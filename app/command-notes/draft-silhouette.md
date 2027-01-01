# Silhouette Curve from Draft Analysis (mitcad#8108)

GitHub mitcad/Mitcad#2104: the parting silhouette of a part under **Draft
Analysis**, as a reference for the parting line and the parting surface. The
analysis' colors are triangles in a band of `angle` about no draft, so their
border is not the parting line; [Silhouette Curve](silhouette-curve.md) finds
it on the exact faces. The analysis therefore opens that command and makes no
curve of its own.

- **The option:** *Open Silhouette Curve after OK* (`open_silhouette`), a check
  input of Draft Analysis' shared rows, the last one, right above the
  results. It starts off in each new panel and in each edit and is no part of
  the analysis kept.
- **OK** keeps the analysis as ever and closes the panel. Then the bodies'
  component is activated if it is not (its own undo step, `Activated A for
  Silhouette Curve`, the notice of `activatedNotice`), and Silhouette Curve
  opens as a new feature with the solid bodies, *Direction* and *Flip*, *Draft
  Angle* 0, its own preview, OK and Cancel. Cancel leaves the analysis (and the
  activation).
- **What it opens with** is the model's `draft_silhouette` query
  ([reference](../../core/model-api/src/reference/construction-measure.md#silhouette-curve-from-a-draft-analysis)),
  asked with each result of the panel (`draftSilhouetteQuery`). The panel
  turns nothing itself: the query compares the two directions, as a planar
  face pulls outward in the analysis and points into its material in the
  curve.
- **The row's note** (`draftSilhouetteNote`) names the mesh bodies left out
  before OK is pressed. Where no curve can start the row is disabled and the
  note says why: no solid body, solid bodies of several components, or a pull
  that nothing in the bodies' component runs along (a component turned by
  some angle under a pull that is not its own; its own axis, edge or face as
  Pull Direction works).
- **The mechanism** is `CommandDef::opensNext`, for any inspection that keeps
  its analysis: asked in `CommandSession::finish` once the analysis was kept,
  opened by `MainWindow::openNextCommand` after the panel has closed and the
  model is idle. The panel starts through the next command's `load`
  (`CommandSession::setStartDefinition`), so a definition is all that is
  handed over. Nothing opens after Cancel, a refused OK or an OK that kept
  nothing, or when another command started meanwhile (`<command> not opened
  after OK`).
- **Decisions** (proposed in the ticket, for the approver): the option is off
  until it is checked; Draft Angle starts at 0 rather than at the analysis'
  angle; canceling the curve keeps the analysis.
- **Tests:** `draft_silhouette_8108_tests` (the model: the direction asked of
  the kernel for turned components, planar faces and Flip; bodies left out),
  ui-draft-silhouette (Linux, Floating and Docked: opened, canceled, made at 3
  degrees flipped, and an OK without the option).
