# mitcad-geom2d

The plain 2D geometry of MitCad (mitcad#4730): curves in a plane and what
is computed from them alone. The sketch (`mitcad-sketch`) builds on it,
and so does the coming 2D drafting of the Drawing workspace; it moved out
of the sketch so that both share one copy.

| Module | What it holds |
|---|---|
| `geometry` | `P2` and its vector helpers (from `mitcad-vec3`'s `vec2`), `Curve2` (lines, arcs, circles, ellipses, elliptical arcs, NURBS) and `Nurbs`: evaluation with derivatives, closest points, bounds, sampling, pieces between parameters and knot insertion and removal; polygon area, centroid and containment |
| `intersect` | Where two curves cross or touch (`intersections`, `intersections_with_contact`): closed forms for lines and circles, sampling and Newton for the rest, a touching pair one point where their tangents are parallel (mitcad#3744) |
| `conic` | Conic curves (mitcad#2236): the rational quadratic of two ends, a shoulder point and Rho, its points, its pieces as conics of their own (`piece`) and its parameters (`parameter_of`) |
| `meet` | Where two lines or arcs extended or shortened meet (`meet_results`, mitcad#2178), the results ranked by how near they are to the picks |
| `offset` | The offset of a chain of curves (`compute`, `compute_sharp`, `compute_derived`): round, sharp or run-on outer corners, trimmed inner ones, what vanishes at the distance left out, folds cut away, splines and ellipses as C1 cubic splines within `TOLERANCE`; what of a chain of lines and arcs vanishes (`exact_vanishing`) |
| `fillet` | The circle of a radius that rounds the corner of two curves (`fillet_at`): lines, arcs, conics and elliptical arcs; between two curves of any kind, splines too, with the parameters it touches them at (`rounding_between`, mitcad#6926) |
| `bulge` | Polylines of lines and arcs by bulges with a width at each end of each segment (`BulgePath`, mitcad#4742): points, directions, widths and closest points by a parameter along the segments, hits with a curve, pieces (a closed one's across its start), the path the other way, the offset (`compute_sharp`, widths kept), a fillet or a chamfer at a vertex or at every one, an end moved along its line or circle |
| `triangulate` | Polygons cut into triangles by ear clipping (mitcad#6466): a ring in the plane (`clip_ears`, with what could not be cut), a planar polygon in space with holes (`triangulate`, `Plane`), and whether a ring is convex (`is_convex`). The IFC and `.dwg` readers' mesh faces, the `.rvt` import's faces and the drafting's clip boundaries use it |
| `bspline` | The cubic B-spline helpers of the least-squares fits (mitcad#2232): clamped knot vectors, the basis functions' values and the Greville abscissae; Insert Points' curve fit and the mesh tools' surface fit use them |
| `region_triangles` | A region with many holes cut into triangles (mitcad#6759): ear clipping with the corners an ear could hold looked up in a grid, for a perforated sheet's thousands of holes. The stages of a sheet part's folding use it |

## What does not belong here

Nothing that knows sketch ids (`EntityUid`, `c3`, `p7`), constraints,
dimensions or the solver: the functions take curves, points and numbers
and give curves, points, parameters and refusals in words back. Where a
refusal names a curve, the caller passes a closure that names it by its
index (`name: &dyn Fn(usize) -> String`). The records that keep an offset
in a sketch, the constraints that hold its results, the Extend to Meet
edit and the sketch fillet's entities stay in `mitcad-sketch`
(`offset.rs`, `modify/meet.rs`, `modify.rs`).

The crate depends only on `mitcad-vec3` and on `mitcad-model-base` for
the profile's segment geometry (`Curve2::piece`, `Curve2::whole`) and the
text of a refusal (`FeatureError`). It has no OCCT and no dependency on
the sketch, the solver or the model.

## Paths

The sketch re-exports the modules under the paths they have always had:
`mitcad_sketch::geometry`, `mitcad_sketch::intersect`,
`mitcad_sketch::bspline` and `mitcad_sketch::fillet` are these modules, `mitcad_sketch::conic` adds the Conic Curve tool to `conic`,
`mitcad_sketch::modify` re-exports `meet`'s results and
`mitcad_sketch::offset` the offset computations, so code above the
sketch (and `mitcad_model::sketch`) names them as before.

## Tests

The unit tests moved with their code (`cargo test -p mitcad-geom2d`, the
ctest `core.geom2d`). The sketch's tests of the same behaviour through
`SketchEdit` stay in `mitcad-sketch`.
