# mitcad-sketch

The general sketch of MitCad (mitcad#780): 2D geometry, entities,
constraints and dimensions, the solve (through `mitcad-solver`), profile
regions, projections, offsets, patterns, equal spacing, text (fonts,
shaping, QR codes), SVG and DXF drawings, and the edits the sketch
commands make (`SketchEdit`). It sits below the model's core, on
`mitcad-model-base`, `mitcad-expr`, `mitcad-solver`, `mitcad-dxf` and
`mitcad-vec3`, and on `mitcad-geom2d` (mitcad#4730,
[README](../geom2d/README.md)) for the plain 2D geometry: curves,
intersections, conics, Extend to Meet's meeting points, offsets and the
corner fillet's circle, re-exported here under their old paths.

| Module | What it holds |
|---|---|
| `lib.rs` | Entities, constraints, dimensions, projections, texts and their file forms |
| `def` | The sketch feature's definition (`SketchDef`, `SketchPlane`, `FrameDef`), its checks and solve, and its evaluated output (`SketchOutput`) |
| `geometry`, `intersect`, `regions` | 2D curves and their intersections (a touching pair one point where their tangents are parallel, mitcad#3744; both `mitcad-geom2d`'s, re-exported), the profile regions |
| `solve` | The solve and its status |
| `edit`, `modify`, `tools`, `points`, `cleanup`, `stale`, `convert`, `axes` | Sketch edits (`SketchEdit`) |
| `fillet` | The tangent circle of a sketch fillet at a corner of a circular arc with a line or an arc (mitcad#1192), of a conic (mitcad#2255) or of an elliptical arc (mitcad#3233): `mitcad-geom2d`'s `fillet`, used by `modify` |
| `conic` | Conic curves (mitcad#2236): the rational quadratic of two ends, a shoulder point and Rho and its pieces for Trim, Break and Extend (`mitcad-geom2d`'s `conic`, re-exported), the Conic Curve tool and a conic's Rho (`SketchEdit::set_conic_rho`) |
| `equation` | Equation curves (mitcad#2237): formulas of the design's parameters kept beside the fit point spline whose fixed points they place, placed again before every solve; Equation Curve and Edit Equation Curve |
| `project` | Model geometry and other sketches' curves and points (`ProjectionSource`, `SketchEntityRef`, mitcad#904) projected into the sketch; linked projections that follow their sources |
| `datum_project` | Construction planes, axes and points as sketch references (`ProjectionSource::Datum`, mitcad#3238): the guide lines and points Project and Intersect make of a datum on the sketch's plane |
| `offset`, `pattern`, `spacing` | Offsets (their records, constraints and ids; the chain's offset curves are computed by `mitcad-geom2d`'s `offset`), patterns, equal spacing |
| `text`, `fonts`, `code`, `svg`, `dxf` | Texts, font files, QR codes, SVG and DXF drawings |
| `text_overlap` | A glyph's overlapping strokes merged into the outline of the area the font fills, before the profile arrangement (mitcad#3465): every letter one region with its counters as holes |
| `point_file`, `point_fit`, `bspline` | Insert Points (mitcad#2232): x y coordinates of a point file and airfoils (Selig, Lednicer) into the sketch, the least-squares cubic spline fit, the cubic B-spline basis it shares with the mesh tools' surface fit |
| `legacy` | The shapes of early version 2 files |
| `offset_hold` | Points held on derived offsets (mitcad#2278): a `coincident` with what a derived offset computes, solved as the exact offset of its source curve (`PointOnOffset`, `PointOnOffsetCorner` of the solver); a `tangent` of a circle or an arc with one of its curves (mitcad#3847), its centre on the exact offset by the distance plus or minus its radius (`TangentToOffset`); on an offset of a derived offset (mitcad#6368) all of them on the first source curve by the distances together (`Holds::root`) |
| `size_switch` | A placed radius made a diameter and back (mitcad#3213, `SketchEdit::set_diameter`): the value scaled or wrapped in `2 * (…)` / `0.5 * (…)`, which switching back takes off, and what uses its parameter kept at its scale |
| `spline_tangents` | Tangent handles of fit point splines (mitcad#2627): a fit point's own tangent (`FitTangent`, `dC/ds` in the chord length), solved through `System::add_fitted_spline_with_tangents`; the handles the sketch query lists (`tangent_handles`) and their drags (`SketchEdit::set_spline_tangent`) |
| `spline_handles` | Constraints and dimensions on those handles (mitcad#3619): a handle named (`HandleRef`, `c4:p3:after`), its checks and measures; the tip as a point (`Ref::Tip`, mitcad#6707) in the point slots of Coincident, Horizontal, Vertical, Symmetry and the distances, a handle Collinear and Equal with a line and Tangent to a circle or an arc, and the handle turned to the geometry a new relation names (`SketchEdit::place_handle`) |
| `mirror_holds` | Mirror's constraints for copied lines, circles and arcs, each point held once (mitcad#3491, `hold`: each candidate kept only when the sketch's solve loses as much freedom as it has equations, nothing more redundant); the warning of a sketch whose older Mirror held points twice (`repeats_warning`) and Auto Fix's rewrite of it (`hold_once`) |
| `offset_labels` | One sketch dimension label per offset distance (mitcad#3468): the dimensions an exact offset holds its distance with, grouped by the offset whose distance they show (a Symmetric pair one, Two Sides two) and ranked for the label (`offset_labels`, the `sketch` query's `offset_label`); the labels of derived offsets, which have no dimension, from their records with where each stands (`derived_labels`, mitcad#7206, the query's `derived_offset_labels`); `SketchEdit::set_dimension` of either edits the offset |
| `printable_circle` | Printable Circle (mitcad#3791): a major arc around a centre and two flanks tangent to it meeting at a tip along +Y, a vertical construction axis to the tip, the arc's Diameter and the Cap Angle between the flanks as driving dimensions (`SketchEdit::printable_circle`); a Rotation (mitcad#5821) turns all three points about the centre, the axis then held by Vertical, Horizontal or a driving angle dimension from the sketch's y axis (`axis_hold`); a diameter or cap angle that makes no shape is refused before anything is added |
| `offset_joins` | Offset's joins through the sketch's own Coincident constraints (mitcad#3832): an active point-to-point `coincident` between ends of two curves that keep a point each (a drawn line held at a linked projection's end) joins them in the `OffsetPointAliases` the evaluation gives Offset, with the linked projections' joins (`with_coincident_joins`) |
| `offset_construction` | Offset's Maintain Source Construction Mode (mitcad#3835, `SketchOffset::keep_construction`): each result made takes its source curves' construction flag (with those `merged` into it; a corner arc both joined results' sources'), a result kept when the offset is made again keeps its flag (`MadeFlags`, taken at `tear_down`); an all-construction copy of an automatic outline loop leaves its profiles as they were (`SketchEdit::offset_cornered_keeping`, `offset_both_sides_keeping`) |
| `to_curve` | Convert to Curve (mitcad#3633, mitcad#4133): a path of joined lines, arcs, elliptical arcs, open splines and conics replaced by a cubic spline fitted with `point_fit` (`fit_with`, its `EndTangents` for Tangent ends and kept corners); `ConvertOptions`: Keep Originals, Maximum Control Points, Keep Sharp Corners (`corner_stretches`) and end conditions |
| `round_coincident` | A `coincident` of a point with a circle, an arc, an ellipse or an elliptical arc (mitcad#4497, `SketchEdit::place_on_round`, called by `sketch.add_constraint`): the sketch first solved with the curve held still (a fix the definition does not keep) and the point dragged toward where it stood, that solution the start of the edit's solve; the point at the nearest place on the curve its other constraints allow, the curve and its offsets as they were; a curve a derived offset computes is `offset_hold`'s |
| `kernel_splines` | Stored splines in the form the geometry kernel builds (mitcad#4817): `settle` makes a spline whose knots the kernel does not take (Insert DXF before mitcad#4682) what Insert DXF makes now (`dxf_spline`'s `kernel_pieces`: joined where its pieces meet, split where they do not, extra end knots dropped), keeping the sketch's own points, when a design loads; `kernel_form_problem` says in words why the kernel refuses a spline's knots, for the recompute's warning |
| `spatial_move` | Move/Copy in a 3D sketch (mitcad#6144, reference/sketch-3d.md "Moving and copying 3D sketch geometry"): points and curves taken once by a rigid `SpatialMap`, with the relations wholly on them turned (`SpatialEdit::move_entities`), copies with the relations among them (`copy_moved`), a line of the sketch as the axis (`turn_axis`), and what held a move short of its images (`SpatialMoved::held`) |
| `spatial_pattern` | Mirror and patterns in a 3D sketch (mitcad#4707, reference/sketch-3d.md "Mirror and patterns in a 3D sketch"): `SpatialPattern` records in `SpatialSketchDef::patterns` (a mirror plane, up to three directions or two axes, each `{"frame"}` or `{"reference"}`, the originals and each instance's copies); the instances' rigid maps (`SpatialMap`), the copies made and kept by `SpatialEdit::add_pattern` / `edit_pattern`, and the bindings `SpatialModel::build_with` adds (the solver's `Image`, `ImageNormal`, `ImageTangent`) with each copy started at its original's image |
| `curve_fits` | Linked Convert to Curve (mitcad#4153): the sketch's `curve_fits` records (`SketchCurveFit`: the path, the settings with Auto kept, the splines with their pieces, current or out of date); `regenerate` fits the splines again after every solve, their inner control points left out of the solve as a derived offset's curves; `settle_curve_fits` stores them at an edit's end; the spline refuses constraints, dimensions and edits of its own points, its drag moves its pieces, Trim, Split, Fillet, Chamfer and Delete unlink; `SketchEdit::edit_convert_to_curve` |
| `known_solve` | A solve kept with the definition and the parameter values it was made for (mitcad#6627, `KnownSolve`): `SketchEdit::solved` answers from the last one while both are the same, and `SketchEdit::finish_with_solve` gives the recompute the one whose solution it stored, so that adding a constraint or a dimension solves the sketch twice |

The model re-exports the crate as `mitcad_model::sketch` and the
definition as `mitcad_model::features::sketch`, so code above the model
names it as before. What needs the document stays in the model
(`core/model/src/features/sketch.rs`): the sketch feature's references
and checks against the timeline (`FeatureInfo`), its evaluation
(`Evaluate`: the plane's frame, the sources of linked projections, which
`project::follow_links` takes as a closure), and the features it names
through links.

An edit in the model's core does not recompile this crate; an edit here
recompiles the model and what is above it.

The crate's own tests (`cargo test -p mitcad-sketch`) run as the ctest
`core.sketch`; tests through the JSON api are in
`core/model-tests/sketch` and the other `core/model-tests/sketch-*` crates.

## A text's joined edges as profile curves (mitcad#5497)

A text laid out from a file's own letters has each of the file's edges
as one curve of its Bézier pieces (`text::join_runs`). Its profile curve
(`TextOutline::region_curves`) takes such an edge as those pieces again,
each a line or Bézier curve on [0, 1] as the composite curve needs, and
keeps it one edge (`RegionCurve::edges`). Whole, the edge is one curve
of its pieces; cut by another curve, the part within the cut is one piece
of that curve (`RegionCurve::geometry`). A text contour's piece shorter
than the resolution at a cut goes into the piece beside it.

## A text's width scale, frame margin and fit to its frame (mitcad#5708)

`text::layout` lays a text out at its em (`Em`: `h` up the glyphs, `hx`
along the baseline, the em times `width_scale`), so the advances, the
wrap, the alignment and a path's Fit on Path take the scaled widths. A
text in a frame wraps and aligns inside the frame less `frame_margin`
(`Inner`). With `fit_frame`, `fit_factor` finds by bisection the largest
part of the height (and of `line_spacing`) at which the block is no
taller than the inside and no line wider (as the wrap measures it); the
text is then laid out at that height, which `TextOutline::fitted` gives
the `sketch` query as `height_used`. `SketchEdit::free_text_frame_turn`
lets an angle dimension turn a text's frame: the frame's Horizontal and
Vertical become three Perpendicular constraints. Tests:
`text_layout_5708_tests`.
