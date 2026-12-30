# The body edges in the sketch plane, read with the window running (mitcad#7744)

MitCad Cloud report #2679.

- **What:** the first look of a sketch tool that picks or snaps to body
  edges (Sketch Dimension, the constraint tools, the drawing tools) reads
  the edges and vertices in the sketch plane, and waits for them, so that a
  click right after the tool started picks what it lies on. That read ran on
  the window's thread, again for each tool started. It now runs on the
  model's worker (`SketchHost::queryKeepingWindow`,
  `DocumentSession::runReadJob`): the window draws and answers the system
  meanwhile, and after 400 ms the progress dialog says **Reading the body
  edges in the sketch plane**.
- **Once:** the items are kept while the model's `plane_geometry_key` stays,
  so another tool, a dimension placed and one edited read nothing again. A
  sketch opened again reads them again.
- **Cancel** in the dialog: the tool goes on with the sketch's own geometry,
  the axes and the origin, and offers no edge in the plane that was read
  before; the next tool reads them again.
- **The model's read** (`Document::sketch_body_geometry`) no longer measures
  the tight box of every body the plane may cross, which takes the kernel
  long for a body of thousands of spline faces (a modeled thread, a knurl).
  The cheap box bounds the body's tolerance; the tight one is asked for only
  by an edge or vertex whose distance from the plane lies between 1e-6 mm and
  that bound. The answer is the same. The edges out of the plane are not
  tried as lines or circles in this read.
- **Placing the value:** once the edges out of the plane were read, Sketch
  Dimension went through all of them at each move of the pointer, each
  frame and the placing click, for a second pick under the value's box
  (mitcad#4689), and measured the exact distance to every spline, hundreds
  of evaluations each. Over one knurled and one threaded rod (3444 items) a
  frame took 840 to 1090 ms, and a move reached the screen after 1.6 to
  1.8 s; more such bodies take longer in proportion. Only a line, a circle,
  an arc or a point makes a dimension with another pick
  (`DimensionTool::decide`), so splines and ellipses are no longer measured
  there (`DimensionTool::valuePlace`), the origin and the axes are looked
  for only among what lies near, and an axis by the curves' index
  (`SketchModel::axisOf`).
- **The preview's halo** was cut away along those body edges too, each
  sampled for it (140 ms a frame while the value is typed). Body edges
  keep the halo over them, as under a placed dimension (mitcad#4948): only
  the sketch's own curves are kept free (`SketchOverlay::curveStrokes`).
- **A cancel** now stops inside a body's edge listing and inside its tight
  box (`Kernel::interruptible`), so the read of the edges out of the plane
  and the section's give way sooner.
- **Unchanged:** which edges are picked, the linked projections, the first
  dimension's scaling, driven dimensions, conflicts and the undo steps.
- **Logs:** `Timing sketch plane geometry: N ms` for each read made (with
  `MITCAD_LOG_TIMING`), `Computing sketch plane geometry started` and
  `… done in` for one that takes long, `Sketch plane geometry not read:
  canceled`.
- **Tests:** `core/model-tests/analysis/src/plane_geometry_tests.rs`
  (`the_tight_box_is_asked_only_where_it_decides`,
  `a_cancel_inside_a_body_stops_its_read`), `geometry/tests/test_cancel.cpp`
  (`test_box_stops`) and `tools/ui-sketch-read-gives-way-test.sh` (its run
  `length`: a rectangle's side dimensioned and changed over a knurled and a
  threaded body, the sketch canceled and opened again between, the first read
  held by the driver's `hold-model-read` while the script looks at the window
  (mitcad#7849); it fails when three paints of the overlay take 200 ms or
  more).
  `tools/ui-sketch-dimension-value-clear-test.sh` holds the value's place
  beside a second pick, as before.
