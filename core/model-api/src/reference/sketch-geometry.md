# Sketch geometry

The model API reference of sketches and their commands, curves, texts, blocks and edits of sketch geometry. [README.md](README.md) lists every topic file.

## Feature definitions

### sketch

```json
{"type": "sketch", "plane": "xy",
 "entities": [
   {"id": "c1", "type": "line", "start": "p2", "end": "p3"},
   {"id": "p2", "type": "point", "at": [0, 0], "fixed": true},
   {"id": "p3", "type": "point", "at": [60, 0]},
   {"id": "c4", "type": "circle", "center": "p5", "radius": 5},
   {"id": "p5", "type": "point", "at": [45, 20]}],
 "constraints": [{"id": "k1", "type": "horizontal", "line": "c1"}],
 "dimensions": [{"id": "k2", "type": "length", "line": "c1", "value": 60},
                {"id": "k3", "type": "diameter", "curve": "c4", "driven": true}]}
```

Code in `core/sketch/` (the definition: `SketchDef`, `def.rs`).
Coordinates are sketch plane millimetres, angles radians. Build sketches
with the [sketch commands](#sketch-commands), which pick the ids. Every
list below is left out of a definition when it is empty. What holds for
the sketch as a whole (evaluation and profile regions, its axes and
origin as entities, item order, work steps, loops, decimal places, IGES
output) is in [Sketch-wide behaviour](#sketch-wide-behaviour).

| Field | What it holds |
|---|---|
| `plane`, `plane_link`, `origin`, `frame`, `placement` | The plane, its link when it is another component's, the origin chosen on it, the sketch's own frame in the plane and where the sketch lies on the plane |
| `entities` | Points `p<n>` and curves `c<n>` |
| `constraints`, `dimensions` | Geometric constraints and dimensions (`k<n>`) |
| `projections`, `unlinked_projections`, `assembly_projections` | Linked projections, those with Projection Link off, and those of the assembly around the design |
| `texts`, `text_values`, `text_numbers` | Texts, and the texts and numbers of them that follow parameters |
| `patterns` | Copy groups |
| `offsets` | Offset curves of other curves |
| `steps`, `blocks`, `conic_rhos`, `conic_links`, `equations`, `curve_fits` | Work steps, sketch block instances, conics whose Rho is a parameter, mirrored conics with their originals' Rho, equation curves' formulas, linked Convert to Curve records |

#### Plane, origin and frame of a sketch

- `plane`: `"xy"` (default), `"xz"`, `"yz"` (the origin datums' frames), a
  construction plane feature before the sketch (`"F5"`), or a planar face
  `{"face": "<face name>", "body": "F2.b0"}` (`body` optional) of the
  bodies before the sketch (frame as in [References to
  geometry](core.md#references-to-geometry)). The edit that places the
  sketch on the face adds `"placed": {"origin": …, "x_axis": …, "y_axis":
  …}`, the frame it had then, carried with the face when an earlier edit
  tilts it ([A face sketch on a tilted
  face](core.md#a-face-sketch-on-a-tilted-face)). A
  cylindrical or conical face with `"developed": {"angle": …}`: the sketch
  lies in the face's developed coordinates ([Sketches on round
  faces](#sketches-on-round-faces)).
- `plane_link` (optional): `{"source": "O1", "target": "O2"}` when the
  plane is another component's ([Geometry of other
  components](sketch-projections.md#geometry-of-other-components));
  `projections` may have a `link` of the same form.
- `origin` (optional): the origin chosen on the plane (a face's centre, a
  vertex, an edge's centre or a construction point, `origin.rs`); the
  plane's frame is moved there before the own frame and the placement.
  Without it the plane's own origin is the sketch's ([A sketch's origin
  on its plane](#a-sketchs-origin-on-its-plane)).
- `frame` (optional): the sketch's own frame in the plane's frame,
  `{"origin": [x, y, z], "x_axis": [..], "y_axis": [..]}` in the plane
  frame's (x, y, normal) coordinates. Imports keep a file's exact sketch
  transform this way, and Create Sketch stores an upright frame this way
  (`sketch.create` with `upright`).
- `placement` (optional): where the sketch lies on its plane after the own
  frame, `{"offset": .., "x": .., "y": .., "angle": .., "flip": true}`,
  each value optional (`placement.rs`; see [Redefine Sketch
  Plane](#redefine-sketch-plane)).

#### Points and curves of a sketch

- `entities`: points `p<n>` and curves `c<n>` in one id space. Curves
  refer to points, and curves that share a point are joined there:
  - `line` (`start`, `end`, `centerline`);
  - `circle` (`center`, `radius`, and `start_angle`: where the circle
    starts, in radians, the seam of a cylinder made from it; default 0,
    the sketch x axis; an import sets it);
  - `arc` (`center`, `start`, `end`, counter-clockwise);
  - `ellipse` (`center`, `major`: the end point of the major axis,
    `minor_radius`), `elliptical_arc` (also `start`, `end`);
  - `spline` (`degree`, `control` points, optional `weights` and `knots`;
    default knots clamped uniform on [0, 1]);
  - `fitted_spline` (`points`: a cubic through them; `closed`: it runs on
    from the last point back to the first, listed once, and is smooth (C2)
    through it, one closed curve without ends, at least three points;
    `tangents`: the fit points with a tangent of their own, see [Tangent
    handles of fit point splines](#tangent-handles-of-fit-point-splines));
  - `conic` (`start`, `end`, `apex`: the shoulder where its end tangents
    meet, `rho` between 0 and 1; see [Conic curves in a
    sketch](#conic-curves-in-a-sketch)).

  Flags: `construction` (not in profiles), `fixed`, `reference`
  (projected), `axis` (`"x"` or `"y"`: the line that stands for a sketch
  axis and its far end, see [Sketch axes and origin as
  entities](#sketch-axes-and-origin-as-entities)). Positions and
  radii are the last solved ones and the start of the next solve; a new
  definition may give any reasonable positions.

#### Constraints of a sketch

- `constraints` (`k<n>`, one numbering with dimensions, patterns and
  offsets):
  - `coincident` (`point`, `entity`: a point or a curve).
    `sketch.add_constraint` merges two curve ends instead (see [Points
    that become one](#points-that-become-one)). With a curve or a point a
    derived offset computes, it holds the point on the exact offset of the
    source (see "Points held on a derived offset" in [Offsets of a
    sketch](#offsets-of-a-sketch)).
  - `horizontal`, `vertical` (`line`); `horizontal_points`,
    `vertical_points` (`a`, `b` points).
  - `parallel`, `collinear` (`a` a line, `b`).
  - `perpendicular` (`a`, `b`): two lines, a line and a circle or arc in
    either order, or two circles or arcs. With a line, the centre of the
    circle or arc lies on the infinite line: the line need not reach the
    arc, only its extension passes through the centre, as with two
    perpendicular lines. Two circles or arcs: the circles they lie on cross
    at right angles, `|c1 c2|^2 = r1^2 + r2^2` (one degree of freedom, as
    for two lines); for arcs the crossing may lie on an arc's extension.
    Circles with a common centre (coincident centres or a `concentric`)
    conflict with it. A spline or fitted spline goes with a line, in either
    order (see [Perpendicular to a
    spline](#perpendicular-to-a-spline)), and with nothing else
    ("Perpendicular takes a spline only with a line"); ellipses, conics and
    points are refused ("… is not a line, a circle, an arc or a spline").
  - `tangent`, `smooth` (G2), with an optional `at` (a point): the end of
    each curve at that point (joined to it, else the nearer end), so that a
    curve can be tangent at both ends, to different curves or to the same
    one. Without `at`, at the point the curves share or their nearest
    ends. With `a` and `b` the same open spline whose two ends are both
    `at`, the spline is smooth where it closes; a curve is tangent to
    itself nowhere else. Two lines are not tangent (`collinear` puts them
    on one line). With ellipses (`core/solver/src/system.rs`,
    `setup_tangent`):
    - an ellipse or an elliptical arc and a circle or arc, in either order:
      at the point both curves hold (an end of the arc held on the ellipse
      by a `coincident`, a shared end, `at`), else where they come nearest
      to touching, the contact then moving along both curves;
    - a line and a full ellipse, in either order (see [Tangent of a line
      and an
      ellipse](sketch-constraints.md#tangent-of-a-line-and-an-ellipse));
    - an elliptical arc and a line or a spline that ends at one of its ends
      (a spline's knots clamped);
    - nothing else: a full ellipse takes no other `tangent` ("an ellipse is
      tangent only to a line, a circle or an arc"), an elliptical arc none
      ("an elliptical arc is tangent only to a circle, an arc, or a line or
      spline that ends at one of its ends").

    `smooth` joins a spline (clamped knots) with a line, an arc, an
    elliptical arc or another spline at an end they share; other pairs are
    refused ("curvature continuity joins a spline (clamped knots) with a
    line, arc, elliptical arc or spline").
  - `equal` (two lines; circles and arcs; ellipses by their minor radius).
  - `concentric` (`a`, `b` curves with a centre).
  - `midpoint` (`point`, `curve`).
  - `symmetric` (`a`, `b`: two points or two curves; `axis`: a line to
    mirror about, or a point as the centre they are a half turn apart
    about, see [Symmetry about a center
    point](sketch-constraints.md#symmetry-about-a-center-point)).
    `radii` (two circles or arcs only, default true): their radii are made
    equal too (see [Symmetry of circles with fixed
    radii](sketch-constraints.md#symmetry-of-circles-with-fixed-radii)).
    `centres` (two arcs about a line only, default true): false leaves the
    centres to other constraints (see [Mirror holds each point
    once](#mirror-holds-each-point-once)).
  - `equal_spacing` (`anchors`, `mode`, `direction`; see [Equal spacing in
    sketches](sketch-constraints.md#equal-spacing-in-sketches)).

#### Dimensions of a sketch

- `dimensions`:
  - `distance`, `horizontal_distance`, `vertical_distance` (`a`, `b`
    points, two different ones; the two axis distances with their stored
    direction, `signed` and `reversed`; see [Signed point
    dimensions](sketch-constraints.md#signed-point-dimensions));
  - `point_line_distance` (`point`, `line`);
  - `line_distance` (`a`, `b` parallel lines);
  - `tangent_distance` (`circle` or arc, `line`): the gap between them,
    the centre's distance from the line minus the radius; with `"side":
    "far"` plus the radius (see [Tangent dimensions to the far
    side](sketch-constraints.md#tangent-dimensions-to-the-far-side));
    with `"side": "inside"`, for a line that cuts the circle, the depth of
    the circle across the line (see [Tangent distance from a cutting
    line](sketch-constraints.md#tangent-distance-from-a-cutting-line));
  - `tangent_circle_distance` (`a`, `b` circles or arcs) and
    `tangent_point_distance` (`circle` or arc, `point`): gaps from a
    circle's tangent side, with an optional `side` (see [Tangent dimensions
    between
    circles](sketch-constraints.md#tangent-dimensions-between-circles));
  - `concentric_distance` (`a`, `b` circles or arcs about one centre: the
    gap between them, the difference of their radii);
  - `length` (`line`);
  - `angle` (`a`, `b` lines, and optional `reverse_a`, `reverse_b`; see
    [Angle dimensions](sketch-constraints.md#angle-dimensions));
  - `radius`, `diameter` (`curve`);
  - `arc_length` (`arc`); `arc_angle` (`arc`: its sweep, see [Arc sweep
    dimensions](sketch-constraints.md#arc-sweep-dimensions));
  - `major_radius`, `minor_radius` (`ellipse`);
  - `linear_diameter` (`axis`, `entity`);
  - `spacing` (`constraint`: an equal spacing's common spacing).

  A driving dimension has a `value` (slot `dimensions[k3].<type>`, so
  `angle` and `arc_angle` are angles and the others lengths); a driven
  one has `"driven": true` and only measures, with its reference
  parameter's name in `reference` (see [Values](core.md#values)); a file
  without that name gets one when it is read. `text`: where the value is
  shown. A driving `radius` or `diameter` with `"switched": true` has the
  factor a radius and diameter switch put in front of its expression,
  which switching back takes off (see [Radius and diameter switched in
  place](sketch-constraints.md#radius-and-diameter-switched-in-place)).

  `tolerance`: [its own](sketch-constraints.md#tolerances-of-dimensions).
- Constraints and dimensions alike may be inactive: `"active": false`,
  with an optional `inactive_reason` text; the solve leaves them out (see
  [Inactive constraints and
  dimensions](sketch-constraints.md#inactive-constraints-and-dimensions)).
  `active` is written only when false.

#### Projections stored in a sketch

- `projections`: linked projections, `{"source": "<edge, face or
  vertex>", "body": "F2.b0", "entities": ["p7", "p8", "c9", …]}`; the
  entities follow the source when the model changes (`sketch.project`).
  - The stored positions are those of the last edit of the sketch; the
    evaluation moves them (a large move in steps of a tenth of the
    sketch's size; in steps of less than half its shortest aligned
    distance between two points only when those turn that distance
    round). The `sketch` query shows them moved and the next edit stores
    them.
  - Geometry constrained to them keeps the side it has in the stored
    sketch, whatever the size of the move: the solve takes every
    orientation choice where the stored positions have the geometry (the
    side of a `point_line_distance`, `line_distance` or
    `tangent_distance`, of an offset's distances and of a tangency, an
    angle's quadrant) and starts from the moved projection, so that a
    point 0.5 mm from a projected edge that moved 0.5 mm toward it follows
    the edge instead of ending up on its other side.
  - The entities are listed as `sketch.project` makes them, each curve
    after its points (a line's start and end in the source's direction, an
    arc's centre, start and end); a circle keeps its `start_angle` (an
    import's seam) when it follows. Each entity follows the source's
    current curve of its kind most like it (its points and sizes; in the
    order the kernel lists them when that is as good), so a projection may
    hold only some of its source's curves. An entity that finds none keeps
    its last geometry and the sketch has a warning, as does a projection
    whose source is gone. An entity the same as another of its projection
    follows the same curve.
  - `"section": true` marks section curves: where the sketch's plane cuts
    the source face, or the points where it crosses the source edge or
    another sketch's curve ([Section curves in
    sketches](sketch-projections.md#section-curves-in-sketches)).
  - `"outline": true` marks a face's outline: its entities follow the face
    as the sketch's normal sees it, its silhouettes included ([Projecting a
    curved face](sketch-projections.md#projecting-a-curved-face)).
  - `"source": {"whole_body": true}` is the whole `body`: its entities
    follow the outline of all it covers ([Projecting a whole
    body](sketch-projections.md#projecting-a-whole-body)).
  - `"chain": ["E{…}", …]` (an import's): the edges the source edge
    continues into, in order; the entities are one curve, the projection
    of the edges joined end to end into one B-spline (exactly; a line is
    raised to the splines' degree), for a curve the model splits into
    pieces, such as a thread's helix of an edge per turn. A piece gone, or
    pieces that do not meet within 1e-4 mm, lose the source.
  - `"part": [a, b]` (an import's): the part of the source's curve (or of
    the chain's joined curve) the entities follow ([Projections of a part
    of an
    edge](sketch-projections.md#projections-of-a-part-of-an-edge)).
  - `"after": "F7"` (an import's; with `body` and a face, edge or vertex
    as `source`): the source as the earlier feature F7 left the body (the
    shape the last feature up to and including F7 set), not as the
    features after it changed it before the sketch, as an imported
    document's external geometry names an element of a feature's own
    shape. A body no feature up to F7 set loses the source, and F7 must
    come before the sketch.
  - `"automatic": true` marks the face's outline the sketch got when it
    was made; its `"boundaries": ["c12", …]` are the outline's curves
    chosen to bound profiles as own curves ([Profile
    Boundary](sketch-projections.md#profile-boundary)).
- `unlinked_projections`: projections with Projection Link off whose
  source is remembered (`projection_link.rs`): their entities are fixed
  reference geometry that keeps its place, as an unlinked projection's,
  and Projection Link on moves the record back to `projections`, so that
  they follow the same source again ([Projection Link of projected
  geometry](sketch-projections.md#projection-link-and-reused-geometry)).
- `assembly_projections`: projections of the assembly around the design,
  linked to the assembly's file (`assembly_projection.rs`): their entities
  keep their last geometry until an explicit update ([Assembly projections
  and Freeze
  Projection](sketch-projections.md#assembly-projections-and-freeze-projection)).

#### Texts of a sketch

- `texts`: `{"id": "t9", "text": "…", "at": [x, y], "height": h,
  "angle": a, "font": "…", "bold": false, "italic": false}`, and optional:
  - `align` (`left`, `center`, `right`), `valign` (`baseline`, `bottom`,
    `middle`, `top`), `spacing` (extra character spacing, % of the
    height). Multi-line text breaks at `\n`.
  - `frame` (three point ids: a corner and its neighbours along the
    text's x and y, the corners of a construction rectangle the text
    fills; `at` and `angle` follow it).
  - `path` (`{"curve": "c4", "above": true, "fit": false}`): the text runs
    along the curve, fitted to its length when `fit`. `above` puts its
    baseline on the curve, on the curve's left; `false` hangs it on the
    right from its top (the capitals' top with `cap_height`, else the
    ascender). `valign` in the path (`baseline`, `top`, `middle`,
    `bottom`) says instead which height of the text is on the curve,
    `middle` centring it there (see [Text on a path across the
    curve](#text-on-a-path-across-the-curve)). `align` places it
    from the curve's start, a circle's `start_angle`.
  - `flip_x`, `flip_y`. On a path the flips act in the curve's own frame:
    `flip_y` mirrors the text across the curve, so its baseline, or a
    hanging text's top, stays on the curve and the text moves to the
    curve's other side; `flip_x` mirrors it along the curve about the
    middle of the text block; both turn it half round about that middle
    point, reading from the curve's other end, with `fit`, `align` and
    closed curves alike.
  - `no_kerning`: the characters advance by their own widths, without the
    font's kerning of pairs (the `.f3d` import sets it for a text on a
    path).
  - `cap_height`: `height` is the capital letters' height, measured at the
    top of an A; a frame aligns the first line's capitals to its top and
    the last baseline to its bottom, a line aligns by its outlines, and
    lines are one ascender plus descender apart; several lines in a frame
    align with each other by their advances, and the block by the outlines
    of those of its lines that fit the frame's width.
  - `wrap`: a text in a frame breaks its lines at spaces to the frame's
    width; with `cap_height` and without `pen_align` a line is measured by
    its outlines and kept whole while they overrun the frame by at most a
    twentieth of the em. The `.f3d` import sets `cap_height` and `wrap`.
  - `line_spacing` (mm from one baseline to the next; 0, the default, for
    the font's), `pen_align` (lines align by their pens, from the first pen
    to the end of the last advance, also with `cap_height`) and `ink_top`
    (the top of the lines, a frame's top or `valign` top or middle, is the
    first line's highest outline point instead of the capitals' top or the
    ascender); the `.ipt` import sets all three, Edit Text's Line Spacing
    sets `line_spacing`.
  - `width_scale` (percent of the font's width, default 100 and left out
    of the file at 100): each glyph and its advance scaled along the
    baseline; the wrap, the alignment, `fit` on a path and `spacing` take
    the scaled widths.
  - `frame_margin` (mm, default 0): a text in a frame wraps and aligns in
    the frame less this on each of its four sides; a margin that leaves no
    room is refused in words.
  - `fit_frame`: a text in a frame that is taller than the frame less its
    margin, or has a line wider than it (as the wrap measures lines), is
    laid out smaller until it fits: its `height` and `line_spacing` by the
    same factor, the largest that fits, never more than its own; the
    `sketch` query's text then has `height_used` (mm), the height it is
    laid out at.
  - A driving angle dimension (`sketch.add_dimension`, type `angle`) on a
    side of a text's frame turns the frame and the text: where the frame's
    sides are held Horizontal and Vertical (a frame drawn with
    `{"corner", "diagonal"}` at angle 0), those four constraints become
    three Perpendicular ones first, so the frame stays square and the
    dimension takes its turn.

  **Glyph contours.** Each glyph contour (`t9.g<k>.c<j>`, from the font's
  outlines through the kernel's `font_glyphs`; the bundled Droid Sans when
  the font is missing) bounds profile regions like a closed curve: a
  letter is a region with its counters as holes, a counter a region of its
  own. A contour whose pieces do not join end to end bounds no profile;
  the sketch warns "an outline of the letter … of a text is not closed, so
  it bounds no profile", with a box about the letter as its place.

  **Single-line fonts.** `Relief SingleLine CAD` is bundled beside Droid
  Sans and read by the model itself. A stroke that it, or a font file of
  the same kind, leaves open goes back along itself, so its contour
  encloses nothing: a `trace` operation cuts it once. A font is of this
  kind when one of the characters `T I L l 1 -` has a contour that is one
  straight line.

  **Stored outlines** (`glyphs`): the outlines a file stores for the
  text's characters, `{"text": "…", "font": "…", "bold": false, "italic":
  false, "glyphs": [{"advance": a, "contours": [[piece, …], …]}, …]}`, one
  per character of `text` (newlines included), each piece the control
  points of a line or a quadratic or cubic Bézier curve (`[[x, y], …]`,
  two to four), each piece starting where the one before it ends; lengths
  in units of the text's `height`, from the character's pen on the
  baseline, y up; `advance` to the next character's pen.
  - While the text's font is not installed and its `text`, `font`, `bold`
    and `italic` are still those of its `glyphs`, these outlines and
    advances take the place of the substitute font's: the text is laid
    out from them with all its options (height, frame, alignment, spacing,
    flips, path), so moving or resizing its frame, a new height or
    alignment keep the file's shapes, and the sketch has no font warning.
    The vertical metrics a file does not store (the ascender and
    descender, the font's line spacing) stay the substitute font's,
    relative to its capitals with `cap_height`; `glyphs` may hold them in
    the same units (`ascender`, `descender`, `line_spacing`), which are
    then used instead. On a computer with the font the font is used.
  - A new string, font or style (`sketch.edit_text`) drops `glyphs`: the
    text is laid out in its font, or in Droid Sans with the warning.
  - The `.ipt` import sets `glyphs` from the glyph contours the file
    keeps; `.f3d` files keep none in the text (see `own`).
  - `own: true`: the design's own outlines, the letters the design file
    was made with where the installed version of the font draws them
    otherwise. They are used whether the font is installed or not, while
    the text's `text`, `font`, `bold` and `italic` are still theirs (then
    the `sketch` query's `stored_outlines` is true); a new string, font or
    style drops them as above. The `.f3d` import sets them, with the
    installed font's advances and vertical metrics, for a text whose
    letters in the file (the edges of the file's bodies after the text's
    first extrusion that lie in a plane parallel to the sketch's where the
    extrusion starts or ends) lie beyond the import's geometric tolerance
    from the installed font's.
  - A stored glyph's `runs`: per contour, how many of its pieces in a row
    make one curve (the import's: one of the file's edges, a B-spline of
    several spans); the pieces of a run are laid out as one cubic
    B-spline, so an extrusion of the text has one face per run. Without
    `runs` each piece is a curve.
  - `"as_drawn": true`: the outlines are those the file drew the text
    with, its own widths and spacing, and stand for the font also on a
    computer that has it, while they fit the text (the `.sldprt` import
    sets it: its file lays a text out otherwise than the font would).
  - A stored glyph's `edges`: per contour a list of counts adding up to
    its pieces (`[[2, 1, 3]]`), taking that many pieces at a time as one
    edge of the letter's profile (one curve of them, smooth where they meet
    tangentially, one side face of a solid made from it), where an edge is
    otherwise a piece (the `.sldprt` import sets it to the file's curves,
    which it cuts into pieces). Edges that do not take a contour's pieces
    are refused.

  **Font files** (`font_file`, `sketch/fonts.rs`): `{"path": "…/Font.ttf",
  "index": 0, "licence": "…"}`, the font file the text's font comes from
  instead of an installed font (`.ttf`, `.otf`, a collection `.ttc` with
  the face `index`, `.woff` or `.woff2`), and what the file's name table
  says of its copyright and licence. `font` is then the file's family, and
  the text's `glyphs` (with the metrics) are the file's outlines of the
  text, stored when the file is chosen and whenever the string or the
  style changes: while they fit the text, the text is laid out from them
  and the file is not read, so the design is the same on every computer
  (`stored_outlines` is true).
  - Outlines that do not fit are read from the file again only when the
    file was chosen in this session (`font_file` of `sketch.add_text` or
    `sketch.edit_text`); a file that is not there then fails the sketch
    with "choose the font file again".
  - A path that came with a design file (opened, or a definition given as
    JSON) is never read: without fitting outlines the sketch fails with
    "the text has no outlines stored for its font file …; choose the font
    file again", and a new string or style of `sketch.edit_text` without
    `font_file` is refused the same way, so a design cannot make the
    application read a file it names.
  - The model reads the file itself (`skrifa`; `wuff` decodes WOFF and
    WOFF2), not through the kernel. A font file is one face: `bold` does
    not change it, `italic` slants an upright face by 0.2 of the height.

  **Shaping and both directions.** A text in a font file, and a text in an
  installed font with characters of right-to-left or joining scripts,
  combining marks or bidirectional controls (Hebrew, Arabic, Syriac, the
  Indic scripts, Thai, …; `sketch::fonts::needs_shaping`), is shaped by
  the model (`harfrust`: joined forms, ligatures, marks, kerning) from the
  font's file (an installed font's through the kernel's `font_source`), in
  runs of one direction by the Unicode bidirectional algorithm
  (`unicode-bidi`), each line on its own. Characters that shape together
  (a ligature, a letter and its marks) are one glyph `g<k>`, `k` the first
  character's index, with all their contours; the others of the cluster
  have none. Every line's characters are laid out in their visual order
  (`text::visual_lines`): a right-to-left run reads from right to left,
  numbers in it from left to right, and alignment, frames, paths and flips
  work on the visual line. Other installed-font text keeps the kernel's
  glyphs. Glyphs of joined letters overlap a little, as fonts draw them,
  so a letter's contour can cut its neighbour's region in two: extrude the
  whole word.

  **QR codes** (`code`, `sketch/code.rs`): `{"kind": "qr", "ecc": "M"}`,
  the text is a QR code of its `text` (the `qrcode` crate; error
  correction `L`, `M` the default, `Q` or `H`) instead of characters:
  `height` is a module's size (mm), `at` the lower left corner of the
  modules, turned by `angle`; fonts, alignment, frames and paths do not
  apply (a frame or a path is refused). The dark modules that share sides
  are one area, bounded by one contour along their outside and one round
  each light island in it, glyph contours `t9.g0.c<j>` numbered from the
  lowest leftmost one up; modules that touch only at a corner are apart
  there (their contours meet at that point). A region bounded by several
  such contours (a light island that meets another at a corner) still has
  the region's `text`, and `letter` true when a point inside it lies
  within an odd number of the text's contours (the material).
- `text_values`: `[{"text": "t9", "value": "Label"}]`, texts whose text
  is a [text parameter](parameters.md#text-parameters)'s value (slot
  `texts[t9].text`): a parameter's name, or in a command a text
  expression, which becomes the sketch's own text parameter of the text.
  The text is laid out with the parameter's text and follows it; its
  `text` keeps the string it had when it was last set.
- `text_numbers`: `[{"text": "t9", "of": "height", "value": "TextH"}]`, a
  text's `height`, `x` and `y` (of `at`), `angle` or `spacing` that
  follows a parameter ([Sketch text numbers as
  parameters](#text-numbers-as-parameters)).

#### Patterns of a sketch

- `patterns`: copy groups (`pattern.rs`), `{"id": "k5", "type":
  "circular", "center": "p3", "count": 6, "angle": "d4", "entities":
  ["c2", "p7"], "copies": [{"index": [1, 0], "entities": {"c2": "c9",
  "p7": "p10"}}, …]}` or `{"type": "rectangular", "direction": [1, 0],
  "count": [3, 2], "symmetric": [true, false], "spacing": ["d5", "d6"],
  …}`, with `"direction2": [0.5, 0.866]` when its second direction is not
  a quarter turn counter-clockwise from the first (left out otherwise).
  Slots `patterns[k5].angle`, `.spacing1`, `.spacing2`.
  - Each solve binds every copy to its original with the pattern's
    transform (solver constraints `Translated`, `Rotated`,
    `TurnedDirection`, `EqualSize`; not stored as constraints), so the
    copies follow the originals and add no degrees of freedom. Each copy
    is bound through its neighbour instance one step toward the originals,
    so the solve's cost grows about linearly with the copies.
  - A new count makes the copies again, keeping those that stay. A
    `symmetric` direction (an odd count) has the originals at its middle
    instance: the copies' indices count from the end against the
    direction, and the originals are the instance `[count / 2, 0]`.
    Copies cannot be patterned again or moved on their own.
  - A rectangular record may also have a guide curve (`guide`), a size
    increment (`size_increment`), a `distance_type` per direction and a
    `gap` ([Guided copies and size increments of sketch rectangular
    patterns](#guided-copies-and-size-increments-of-sketch-rectangular-patterns),
    [Sketch Rectangular Pattern's Distance
    Type](#sketch-rectangular-patterns-distance-type)).
  - **Circular patterns: Symmetric and radial rows.** A circular record
    may have `"symmetric": true` (an odd `count`: the originals are the
    instance `[count / 2, 0]`, the others turned to both sides, the first
    and last `angle / 2` from the originals for a partial angle; a full
    turn stays an evenly spaced ring) and `"radial_count": 3,
    "radial_spacing": "d7"` (rows outward: the instance `[k, j]` is the
    k-th turn moved `j` radial spacings outward along the line from
    `center` through the middle of the originals' points, turned with it;
    slot `patterns[k5].radial_spacing`, positive). Each key is left out at
    its default (false, 1, none). The angle is signed (negative:
    clockwise), so a flipped direction is a negative angle and an
    expression-driven angle keeps working. An outer row's copy is bound by
    solver constraints `MovedOut` (its first point that no curve keeps at
    a distance: turned and moved outward along the line through the middle
    of the source's points, which follows the originals and the centre)
    and `TurnedVector` (its other points next to that one as the source's
    are), with `TurnedDirection` and `EqualSize` as above, so the copies
    keep the originals' shape and size at every radius and add no degrees
    of freedom. Radial rows need the originals' middle away from the
    centre (refused otherwise: `radial rows need the patterned objects
    away from the center`).
  - **Copies deleted, patterns freed.** `sketch.remove` of a copy (a curve
    or a point of one instance, while its original stays) leaves that
    instance out: its index goes into the record's `skipped` (`"skipped":
    [[2, 0]]`, sorted; left out when none), the pattern makes it no more,
    and the copies of that instance not deleted stay where they are as
    plain sketch geometry. The pattern stays editable:
    `sketch.edit_pattern` keeps each skip while its index is still an
    instance (a smaller count drops the skips past it; a larger one makes
    that instance anew).
  - Deleting the last copy, every instance left out while an original
    stays (one `sketch.remove` or several), removes the pattern as Free
    Pattern does, in the same command and undo step: the originals stay as
    plain sketch geometry, the edit releases the pattern's spacing or
    angle parameters that nothing else uses, and the `notes` say `the
    pattern was removed with its last copy` (the agents' text: `pattern k5
    was removed with its last copy`). Every sketch edit does this
    (`SketchEdit::sync_patterns`), so a design saved with a record whose
    every instance is left out loses it, with the same note, on the next
    edit of that sketch; opening it changes nothing. Deleting an original
    takes all its copies.
  - `sketch.trim`, `sketch.extend`, `sketch.fillet` and `sketch.chamfer`
    on a pattern's curve (an original or a copy) first free that pattern,
    as `sketch.remove` of the pattern (`k5`) does, in the same undo step
    (`SketchEdit::free_patterns_of`): the record goes, and as the solve
    bound the copies to their originals without stored constraints, every
    curve keeps its id, shape, shared points and the user's constraints;
    nothing makes the copies again afterwards. The command's `notes` say
    `the pattern's copies are now plain sketch geometry` (one for each
    pattern freed; the agents' text names it, `pattern k5's copies are now
    plain sketch geometry`).

  Tests:
  `core/model-tests/sketch-patterns/src/sketch_pattern_free_2007_tests.rs`,
  `core/model-tests/sketch-patterns/src/sketch_pattern_last_copy_2058_tests.rs`,
  `tools/ui-sketch-pattern-free-test.sh`,
  `app.ui-windows-sketch-pattern-free` and
  `app.ui-macos-sketch-pattern-free`.

#### Offsets of a sketch

- `offsets`: `{"id": "k8", "curves": ["c1", "c4"], "distance": "d6",
  "left": false, "results": ["c10", "c11"], "corners": [{"join": 0,
  "arc": "c12"}], "derived": true}` (`offset.rs`): the source chain in
  order, the distance (slot `offsets[k8].distance`, not negative: "the
  offset distance is not negative; flip the side instead"), `left` the
  side (right by default) and the curves made. Further keys, each left
  out at its default: `helpers`, `round`, `sharp`, `shifts`, `dropped`,
  `merged`, `outlines`, `ends` (below); `pair` and `symmetric` (the
  offset on the other side made with it, [Sketch offsets to both
  sides](#sketch-offsets-to-both-sides));
  `keep_construction` ([Offset's Maintain Source Construction
  Mode](#offsets-maintain-source-construction-mode)).

  **Offsets made by constraints.**
  - A chain of lines and arcs, or a circle, is offset exactly by
    constraints: the results are ordinary curves, and dragging one drags
    the source along (the distance dimension drives). The construction
    lines across the gap of its arcs and circles are listed as `helpers`
    and go with the results when `sketch.edit_offset` flips the side and
    makes them again.
  - Each solve starts its results where the offset of the source is, so
    that a source moved before the solve (a linked projection that
    followed its face farther than the distance) keeps them on their side,
    and the sketch's own geometry that hangs on a moved point of the
    results (through the curves' shared ends, nothing of it fixed or a
    reference, every such point it reaches moved alike) starts moved with
    it, so that it keeps its side too (a rectangle standing on the
    offset's corner, its height a point distance). A shared corner starts
    where the two offset curves cross, an arc's free ends at the source's
    angles, and each helper across an arc's gap where the solve holds it
    (across the arc's middle, a circle's level with its centre). A helper
    whose end on the source is an end of the source arc itself (`sketch.trim`
    or `sketch.break` cut the source circle where the helper meets it, and
    the shared end replaced the helper's point-on-curve) is not moved to the
    middle: that end stays where the arc ends, the helper's other end goes
    out along the radius through it, and the solve holds it only by the
    arc's end. The trimmed arc keeps what the trim kept, the offset stays
    live.
  - **Free ends stay where they are dragged.** A free end of a result is
    one no corner of the offset (two results' shared point, a round
    corner's arc), no active constraint or driving dimension
    (`offset::held_points`) and no fixing holds: an open chain's first and
    last result ends. The solve counts them free (an arc offset alone has
    2 degrees of freedom). A drag of such an end (`sketch.drag`, or a move
    of the result) stores how far it lies from where the offset of its
    source's end is, in the record's `shifts`: `[{"point": "p10", "by":
    0.1745}]`, an arc's end by an angle in radians (counter-clockwise)
    from its source end's angle, a line's end by millimetres along the
    source line's direction (`offset::OffsetShift`,
    `offset::record_shifts`, called by `SketchEdit::drag_goals`). The seed
    places the result with its source and then applies the shift, so an
    end nobody dragged (none listed) follows its source's end exactly,
    also when the source's span changes with a parameter or a projection
    moves it farther than the distance, and a dragged end keeps its shift.
    The seed sees the source as stored before the solve; when the solve
    itself moves the source (a parameter changed its span), nothing in
    the solve ties a free end to it, so after a solve (not a drag) each
    free end that no curve of the user's joins is placed again from the
    solved source, by its shift, and the sketch is solved once more from
    there when one lay off by more than 1e-7 mm
    (`offset::place_free_ends`, `SketchDef::solve_from`). A drag back onto
    the source's end removes the shift; an offset made again
    (`SketchEdit::settle_offsets`, `sketch.edit_offset`) keeps the shifts
    of its ends. An end a constraint or dimension names is left to them
    and its shift is not used. A new offset has none. Tests:
    `core/sketch/src/offset_free_ends_2277_tests.rs`,
    `core/model-tests/files-designs/src/sketch_offset_free_ends_reported_2277_tests.rs`
    (the reporters' designs, from `MITCAD_MITCAD_REPORTED`).
  - **Tangent corners held.** Where the source curves touch at a corner by
    their definition (fixed curves, a linked projection's, that touch at
    their shared point; curves tangent by a constraint; results of an
    offset whose corner is held so), the solve also holds the results'
    shared corner exactly where the result line touches the result arc,
    or where the two result arcs touch (`offset::tangent_corners`), so the
    profile does not turn there. The sketch's `dof` and
    `fully_constrained` count such a corner as fixed. Free curves that
    only happen to touch are not held. A sketch that cannot be solved says
    what contradicts as it would without the corners held: the held
    tangencies restate what the offsets' own constraints imply, and are
    not counted in the failed solve's explanation.
  - **An independent set** (`offset::independent`): the solve leaves out
    what the held corners imply: the distance dimension of a result line
    that touches a result arc at a held corner (that arc's circle places
    it), also its parallel when it touches one at both ends, and the
    helper length of a result arc that touches the previous result arc at
    a held corner (along the chain from an arc whose own length holds its
    radius; a closed chain of arcs alone keeps its first arc's length
    only, and its arcs and held corners, which close the loop by
    themselves, are the offset's own and not listed). Each helper's end on
    an arc source is held at the arc's middle, on a circle level with the
    centre (a helper something else constrains too is left as it is). An
    exact offset of a tangent chain, and an offset of that offset, then
    has nothing in `redundant` and adds no degrees of freedom. Nothing is
    stored: the definition keeps all of the offset's constraints and
    dimensions (the dimensions show the distance), a design solves this
    way when it is opened, and where a source corner does not touch by its
    definition the line keeps its own constraints. Tests:
    `core/sketch/src/offset_tests.rs`,
    `core/model-tests/sketch-offset/src/sketch_offset_tangent_corners_890_tests.rs`,
    `redundant_constraints_are_grouped_by_their_origin`
    (`core/model-api/src/sketch.rs`).
  - `round` (`"round": true`; left out: false) is Corners: Round of an
    offset made by constraints: at each corner where two of its curves
    meet at an angle (two lines, a line and an arc or two arcs) and the
    chain turns away from the offset, an arc in `corners` about the
    source's corner point (that point is its centre) joins the two
    results, tangent to both; its radius is the distance, so it has no
    dimension of its own and follows Edit Offset. Corners the chain turns
    toward the offset at stay trimmed; tangent joins stay shared. False
    is Sharp: the results meet where they cross. See [Rounded corners of
    offsets](#rounded-corners-of-offsets).

  **Derived offsets.**
  - A chain with an ellipse, an elliptical arc or a spline is `derived`:
    its curves are computed from the solved source after every solve
    (lines and arcs exactly, an ellipse or spline as a C1 cubic B-spline
    within 1e-4 mm of the exact offset), with round arcs at outer corners
    (whatever `round` says) and trimmed inner corners. `sketch.drag` or
    `sketch.move` of them moves the whole source chain by the same motion
    (of an offset of a derived offset, the first source chain).
    Their curves cannot be patterned (`… follows an offset and cannot be
    patterned`).
  - An offset of curves a derived offset computes, alone or in a chain
    with others, is `derived` too, whatever their kinds (see "Offsets of
    derived offsets" below).
  - With `"sharp": true` (the `.f3d` import's offsets of chains with a
    spline or an elliptical arc) its outer corners are sharp: the offsets
    on either side run on to where they cross, a line's along itself, an
    arc's round its circle and a spline's or an ellipse's straight along
    its end tangent (the result spline takes that straight run as a piece
    of its own), and `corners` is empty, but for an outer corner whose
    offsets do not cross however far they run on (a line's offset passing
    a small arc's offset circle): that one keeps its round arc in
    `corners` (the `.f3d` import's offsets of lines and arcs with both
    kinds of outer corner).
  - **Points held on a derived offset.** Of the constraints and dimensions, only a `coincident` of a
    point of the sketch (not one the offset computes) with what a derived
    offset computes refers to it, and it holds the point on the exact
    offset of the source curve, `S(t) + d n(t)` (`n` the source's unit
    normal on the offset's side, `d` the distance, read for every solve as
    a known value), solved with the source in the same solve, never on the
    fitted spline:
    - on a result curve, `t` free within what is kept of that source curve
      (the part the point is on: what is cut where the offset meets a
      neighbour's, and stretches that fold over or vanish, are left out;
      `t` stays in that part as the source moves);
    - at a result's end where nothing follows it (the outer end of an open
      chain or of an open outline, after what is cut and dropped), at a
      round corner arc's end, or where two results join smoothly: `t` at
      that end of the source curve (the result's own point moves there
      after the solve, so a line ending there closes a profile with the
      offset);
    - on a round corner arc: at the distance from the source's corner
      point, between the two curves' offset directions there (within the
      arc);
    - at a result arc's or a corner arc's centre: at the source arc's
      centre or the source's corner point;
    - at a trimmed inner corner (where two results cross and are cut,
      which moves along both as the source changes): on the exact offsets
      of both source curves there, each with a `t` of its own (a line's
      along its whole line, an arc's round its circle, a spline's or an
      ellipse's within its source, and at a sharp corner past a spline's
      end along the straight run on of its end tangent there), so the
      point stays where the two offsets cross and has no freedom of its
      own.

    This applies to the line and arc pieces of a mixed chain too. A
    `coincident` at a sharp corner where an offset runs on straight past
    an elliptical arc's end to cross ("… is a sharp corner of offset …
    where its curves run on straight past the end of an elliptical arc to
    cross …") is refused in words, as are an inner control
    point of a result spline, a computed
    point on a curve of the sketch, and every other constraint and
    dimension on them but a `tangent` of a circle or an arc of the sketch
    to a result curve, not to a round corner (see [Circles tangent to
    derived offsets](#circles-tangent-to-derived-offsets)), and
    a `perpendicular` of a line of the sketch with one of their curves
    ([Perpendicular to a spline](#perpendicular-to-a-spline)):
    "… is computed from an offset of a spline or an ellipse: it takes only
    a Coincident of a point of the sketch (on its curve or at its end), a
    Tangent of a circle or an arc to its curve and a Perpendicular of a
    line of the sketch; constrain its source for the rest". A drawing tool
    given one of their points (`sketch.add_line`'s `start`, a rectangle's
    corner, and every other point input) makes a new point there held to
    it by such a `coincident`, instead of sharing the computed point.
    Every solve starts a held point where its hold puts it with the
    sources as they are (unless it is fixed or a fixed curve's), so that a
    new `coincident` moves the point onto the offset and leaves the source
    where it is (a source pulled toward a point far from its offset could
    change the offset's shape until it did not fit, such as an
    ellipse stretched until its offset folded over). A drag of the held
    point moves it along the offset; a drag of the offset's own curves
    moves the source. Tests:
    `core/model-tests/sketch-offset/src/sketch_offset_points_2278_tests.rs`,
    `core/sketch/src/offset_hold_2278_tests.rs`,
    `core/solver/tests/planar/offset_points.rs`.

  **Both kinds.**
  - A chain is closed by a shared point only, not by ends that lie at the
    same place, when it is made and at every later solve. A curve of it is
    not removed alone: removing the offset leaves its curves as plain
    geometry (below).
  - The distance changes only in `sketch.edit_offset`. The source's
    constraints apply (a fixed source holds its offset). A copy
    (`sketch.move` with `copy`) is an ordinary curve that does not follow
    the source. Each corner's kind is fixed when the offset is made: an
    edit that would change it is refused (as `.f3d` offsets fail
    likewise), but for the curves that vanish (below).
  - **Freed from the source.** `sketch.trim`, `sketch.extend`,
    `sketch.fillet` and `sketch.chamfer` on a curve an offset made (a
    result or a corner arc, of either kind), `sketch.convert_projected`
    with one of them, and `sketch.remove` of the offset (`k8`) first turn
    all of that offset's curves into plain sketch geometry, in the same
    undo step (`SketchEdit::free_offset`): the record goes, with what tied
    the curves to the source (each line's `parallel` and `line_distance`,
    the helper lines with their points, constraints and length
    dimensions); a result arc or circle about its source's centre gets a
    centre point of its own at the same place (an offset of these curves
    goes round the new one too); the curves keep their ids, shapes, shared
    points and the user's constraints, and a tangent corner the solve held
    becomes a `tangent` constraint between them. The source is not
    changed. Trim cuts an exact offset's arc only at the curves it meets,
    not at its helper line. Nothing makes the curves again afterwards: a
    trimmed curve stays cut when the source changes, the distance's
    parameter is set elsewhere or the design is recomputed. The command's
    `notes` say `the offset is no longer linked to its source` (one for
    each offset freed; the agents' text names it, `offset k8 is no longer
    linked to its source`). Tests:
    `core/model-tests/sketch-offset/src/sketch_offset_free_1755_tests.rs`.
  - **What vanishes is left out** (`offset::trim`): an arc whose offset
    radius is not above zero (1e-7 of the chain's size), a curve of
    another kind whose offset folds over (the distance passes its radius
    of curvature), and then, again until none is left, a curve whose
    offset turns inside out because its neighbours' offsets cross beyond
    it (a loop on the source's side). The offsets of the curves on either
    side are cut or run on (lines along themselves, arcs round their
    circles) to where they cross, so the overlap on the source's side is
    trimmed away and the outer outline is kept: a hexagon with 2 mm corner
    arcs offset 2 mm or more inward is a sharp hexagon. The record lists
    those source curves in `dropped` (`"dropped": ["c4", "c7"]`); `results`
    are those of the others in chain order, and the corners of a derived
    offset count their `join` between the results. An offset made by
    constraints joins the two results across a curve that vanished at a
    shared point (a coincidence) where their offset curves cross, which
    the results' own constraints place, so it stays fully constrained when
    its source is. An open chain keeps its free ends. It fails, naming the
    curve, where the curves on either side do not meet (`c2 vanishes at
    this distance, and the offsets of c1 and c3 on either side do not
    meet`: a slot offset inward past its arcs' radius, whose sides are
    parallel), where every curve (of a closed chain, all but one)
    vanishes, and where the point they meet at lies nearer than the
    distance to a curve that folds over (only part of it would vanish:
    `the offset is larger than c2's radius of curvature on that side`).
  - **Nothing left** (closed chains): where no area inside the chain is at
    least the distance from all of its lines and arcs (a triangle past its
    inscribed circle, a rectangle or a slot past half its width), the
    offset is refused with `nothing is left of the outline at this
    distance`; the agents' text adds the reason as above (`…: c2 vanishes
    at this distance, and …`), and the source outline is the error's
    `places` (`{"kind": "segment"}`). It is refused wherever it would
    arise: `sketch.offset` (of a pair, with the side: `the second side
    cannot be offset: …`), `sketch.edit_offset` and any edit that changes
    the source; a parameter set elsewhere, or a design saved with such an
    offset, fails the sketch with that error (`offset k8: nothing is left
    …`) until the distance or the source fits again. A chain that cannot
    be trimmed for another reason is refused with that reason the same way
    where its untrimmed offset would have a curve turned over or would
    cross itself (`offset::exact_vanishing`). Tests:
    `core/model-tests/sketch-offset/src/sketch_offset_nothing_left_8031_tests.rs`.
  - **Notes**: the command's result has `notes` (not `warnings`):
    `corner arcs c4 and c7 vanish at this distance`, which the panel's
    preview shows as information.
  - **Curves that fold over in places** (derived offsets,
    `offset::split_folds`): a spline, ellipse or elliptical arc whose
    radius of curvature on the offset's side is smaller than the distance
    only in places (a tight bend of a short imported piece, an ellipse's
    ends) is cut there: the stretches whose offset folds over vanish, and
    the parts on either side meet where their offsets cross, or vanish in
    turn when their offsets lie in the overlap, as whole curves do. What
    is left of the curve is still its one result, a spline with a corner
    (a triple knot) where its parts meet; a single closed curve so cut is
    trimmed as a closed chain of its parts (an ellipse offset inward past
    the radius at its ends is a lens). The offset fails only when nothing
    is left, where the parts of one curve fall into different outlines
    (`the offset of a curve whose radius of curvature is smaller than the
    distance falls apart where it folds over`), or where a fold ends an
    open chain, where nothing trims it.
  - **What vanishes changes**: when an edit leaves other curves vanishing
    at the distance (`sketch.edit_offset` with a distance, or any edit
    that moves or resizes the source), the offset is made again with the
    curves it needs (`SketchEdit::settle_offsets`; an offset made by
    constraints at once from the source's stored places on a distance
    edit, so that it never solves in a shape that does not fit). The
    result of a source curve that has one before and after keeps its id,
    so constraints, dimensions and profile regions that name it keep
    working; a curve that comes back gets a new id. The user's constraints
    and dimensions on the results move onto the points made again in the
    same place of their curves; one on a result that vanishes is removed
    (`removed`) with a warning, `k12 is removed: it was on c30, which
    vanishes at this distance`.
  - **Outside the sketch**: when a parameter set elsewhere (the parameters
    table, an expression) or a linked projection that follows its source
    at a recompute changes what vanishes, the sketch's evaluation makes
    the offsets again the same way (`offset::retrim_for_evaluation`, from
    the evaluation's solve, or a solve of the sources without the offsets'
    curves when the stale offsets do not solve): kept results keep their
    ids, so the profile regions and the features made from them follow.
    The evaluation's output carries that definition with the stored one it
    was made from (`SketchOutput::retrimmed`); the `sketch` query shows it
    and the next edit of the sketch starts from it and stores it. The
    notes become the feature's information (`infos`) and the warnings its
    warnings. While the stored definition is the one it was made from, an
    evaluation makes it again the same way, with the same ids.
  - **Loops away from the joins**: where two neighbours' offsets do not
    meet, and after the joins are trimmed, a curve whose offset lies
    wholly nearer the source than the distance (sampled inside its range:
    the overlap on the source's side) is left out too, and the curves on
    either side meet instead; for example the walls of a neck narrower
    than twice the distance, whose offsets pass each other, so that the
    sides on either side of the neck meet at a sharp corner. When nothing
    would be left (a slot's two sides) the offset fails as above. Tests:
    `core/model-tests/sketch-offset/src/sketch_offset_vanishing_1234_tests.rs`.
  - **Lines on one line**: two lines whose offsets lie on one line,
    running the same way, across what vanished (a narrow notch in a
    straight side that the offset closes) are one result, that of the
    first along the chain: the later line is listed in `dropped` and in
    `merged` with the line it runs on along (`"merged": [{"curve": "c13",
    "into": "c1"}]`), and the result runs on to where the curve after the
    later line meets it (at an open chain's end, to the later line's end).
    The result is held by the first line's constraints, so the sketch
    stays fully constrained. The note says `c13's offset runs on along
    c1's at this distance`.
  - **Several outlines** (closed chains): across a waist narrower than
    twice the distance between two wider parts, the offsets of the curves
    on either side of the waist do not meet; where each meets the offset
    of a curve on the other side of the waist instead (on one line, or
    crossing no nearer any curve than the distance), the outline falls
    into two there, and so on for each such waist. The one record keeps
    all of them: `results` stay in the source's chain order (with the ids
    of their source curves as above), and `outlines` lists the results of
    each closed outline in order (`"outlines": [["c20", "c21", "c24",
    "c25"], ["c22", "c23", "c26", "c27"]]`, left out for one outline or an
    open chain, whose results follow each other in `results`' order). Each
    outline is joined at shared points like a single one, so each is
    fully constrained when its source is; a derived offset's corner arcs
    count their `join` by the result before them in `results`. The note
    says `the offset falls into 2 outlines at this distance`. A dog-bone
    offset inward past its waist is two outlines, each wall on either side
    of the waist running on along the one across it. Where no such
    pairing is found the offset fails. A design with
    `merged` and `outlines` is saved and read back the same
    (`a_dog_bone_offset_inward_past_its_waist_falls_into_two_outlines`).
  - **Offsets of offsets**: when an offset made by constraints is made
    again (its distance edited, its source changed, or at an evaluation),
    the offsets of its results, and theirs, are made again after it from
    its new results, with their ids, distances and sides and the user's
    constraints as above: an offset of all of its results takes all of the
    new ones (those that come back too), an offset of some keeps those
    that are kept (a result whose source runs on along another's becomes
    that one's) and notes the others (`offset k9 is made again without
    c31, which vanishes at this distance`); one whose curves all vanish is
    removed with a warning. The definition check accepts an offset of an
    offset whose middle arc vanishes. Tests:
    `core/model-tests/sketch-offset/src/sketch_offset_outlines_1244_tests.rs`.
  - **Offsets of derived offsets** (an ellipse's, a spline's or a mixed
    chain's offset offset again): the new offset's `curves` are the first
    offset's results and round corners, and it is `derived` itself, also
    when they are only lines or arcs (the solver knows none of them, so it
    makes no constraints on them; its outer corners are round). It is
    computed after the first one in every solve, so it follows that
    offset's distance, side and source, and is made again after it when
    what vanishes changes, as above; `sketch.remove` of the first offset
    (`k6`) leaves it an offset of the curves that stay. What is held on it
    (a point, a tangent circle, a perpendicular line, as on any derived
    offset) is solved on the exact offset of the first source curve by the
    distances together. Refused in words: a point at a place that follows
    a corner where the first offset is trimmed, such as the second
    offset's round corner about it (`a point cannot be held at this place
    of an offset of another offset: …`), and an offset toward the outside
    of a corner inside one result (an ellipse offset inward past the
    radius at its ends is a lens of one spline): `the curve has a corner
    that this offset would have to go round; offset the curve it was made
    from instead`; toward the inside that corner is trimmed. Tests:
    `core/model-tests/sketch-offset/src/sketch_offset_of_derived_6368_tests.rs`,
    `core/geom2d/src/offset_of_offset_6368_tests.rs`.
  - **Open parts, arcs on one circle, crossing walls, parts too small**
    (`offset::trim`):
    - An open chain falls into parts as a closed one does (a waist whose
      sides meet across it), and where the offsets on either side of what
      vanished do not meet at all and no such pairing is found, it ends on
      both sides, each part keeping its own end there, when those ends lie
      no nearer any curve than the distance (else it fails). The record
      lists every part in `outlines` and the last result of each open one
      in `ends` (`"ends": ["c24", "c29"]`); an outline whose last result is
      not in `ends` closes on its first. An open dog-bone (a dog-bone
      outline without one wall of its waist) offset inward past its waist
      is two open parts. As for any open chain, each part's two free ends
      slide along their curves (two degrees of freedom per part); the rest
      is held as above.
    - Two arcs whose offsets lie on one circle, running the same way,
      across what vanished (a notch in a circle that the offset closes)
      are one result, as two lines on one line are (`merged`): the result
      runs on round the circle to where the curve after the later arc
      meets it. An arc left alone in its outline whose offset circle lies
      no nearer any curve than the distance runs round its whole circle:
      its result is a circle about the arc's centre, held by the helper
      across the arc's middle, so a circle drawn as two arcs with a narrow
      notch, offset outward past it, is one circle, fully constrained.
    - Where the offsets of two curves that do not follow each other cross
      at a point no nearer any curve than the distance, and what runs on
      past the crossing lies nearer the source than the distance (the
      walls of a tapered waist, whose offsets cross on the source's side;
      an outline that merely crosses itself is left as it is), the outline
      is split there as across a waist: the first runs into the crossing
      and on along the second, and the curve before the second goes on to
      the one after the first; the loop between is then trimmed as above.
      A dog-bone whose waist is a trapezoid, offset inward past its narrow
      end, is two outlines with no crossing curves.
    - An outline left with one curve that cannot close, or what is left of
      a part between two neighbours whose offsets do not meet, which
      cannot close on its own while the curves on either side of it meet
      (a lobe narrower than twice the distance beyond a waist that
      vanished), is left out when anything else is left; it is listed in
      `dropped`, and the note says `the offset leaves out c5, a part too
      small for this distance`.

    Tests:
    `core/model-tests/sketch-offset/src/sketch_offset_open_parts_1246_tests.rs`.

#### Other stored lists of a sketch

- `steps`: the work steps that made its items, `[{"id": 2, "kind":
  "rectangle", "entities": ["c1", "p5"], "constraints": ["k1"]}]`,
  recorded by the `sketch.*` commands, with `texts` and a trim's or an
  extension's `changed` curves where there are any; left out when there
  are none. They are not geometry: definitions that differ only in
  `steps` are equal ([The work steps of a
  sketch](#the-work-steps-of-a-sketch)).
- `blocks`: instances of the design's sketch blocks (`block.rs`; see
  [Sketch blocks](#sketch-blocks)).
- `conic_rhos`: conics whose Rho is a parameter, and `conic_links`:
  mirrored conics that have their originals' (see [Conic curves in a
  sketch](#conic-curves-in-a-sketch)).
- `equations`: the formulas of its equation curves, each beside its fit
  point spline (`equation.rs`; see [Equation curves in a
  sketch](#equation-curves-in-a-sketch)).
- `curve_fits`: linked Convert to Curve records (`curve_fits.rs`): the
  splines fitted again from their original pieces after every solve (see
  [Linked and edited Convert to
  Curve](#linked-and-edited-convert-to-curve)).

### blend_curve
`blend_curve` makes a 3D curve that joins an end of one curve to an end
of another, Tangent (G1) or Curvature (G2) continuous at each end, each
end with its own choice. Each end is an end of a sketch curve (of a
planar or a 3D sketch), of a model edge, of an open edge of a surface
body or of a curve feature's curve, in any mix; the two may be in
different sketches or bodies and skew in space, and one curve's two
ends may be joined too.

```json
{"type": "blend_curve",
 "first": {"curve": {"sketch": "F1", "curve": "c3"}, "end": "end", "continuity": "curvature"},
 "second": {"curve": {"sketch": "F2", "curve": "c3"}, "end": "start", "continuity": "tangent"}}
```

- `first`, `second`: the blend's two ends, each `curve`, `end` (`start`
  or `end`, the default, in the direction of the curve) and `continuity`
  (`tangent`, the default, or `curvature`). `curve` is one of:
  - `{"sketch", "curve"}`: one curve of a planar sketch or a 3D sketch,
    any open curve (a line, an arc, an elliptical arc, a spline;
    construction curves too);
  - `{"body", "edge"}`: one edge of a body, by its topological name
    ([Blend Curve from the ends of model
    edges](#blend-curve-from-the-ends-of-model-edges));
  - `{"body", "free_edges"}`: an open edge of a surface body ([Blend
    Curve from open edges of surface
    bodies](#blend-curve-from-open-edges-of-surface-bodies));
  - `{"feature"}`: the whole curve of a curve feature ([Blend Curve from
    the ends of curve features](#blend-curve-from-the-ends-of-curve-features)).
- `links` (optional): for an edge of another component's body, see
  [Blend Curve from the ends of model
  edges](#blend-curve-from-the-ends-of-model-edges).
- Refused when checked: another reference, or a feature that makes no
  curve (`a blend curve joins ends of sketch curves, model edges or
  curve features: pick one curve of a sketch or a 3D sketch, one edge of
  a body or a curve feature`, the one message for every such
  reference); one end of one curve twice (`both picks are at the same
  end of the curve: pick near the two ends to join`).
- **The curve.** It leaves the first end along its curve's direction
  outward and arrives at the second running on into its curve. It is one
  Bézier span (`Curve3::BSpline`, clamped knots, no weights), the
  construction of the Sketch tab's Blend Curve ([Blend Curve in a
  sketch](#blend-curve-in-a-sketch), `sketch::blend`) in space
  (`blend_control_space`): of degree 3 when both ends are Tangent, its
  inner control points on the end tangents a third of the distance
  between the ends along them; else of degree 5, its legs a fifth of the
  distance, and at a Curvature end its third control point `1.25 s² K`
  off the tangent (`K` the curve's curvature vector at the end, `s` the
  leg), which gives the blend that curvature vector there (on a line:
  none); at a Tangent end of a degree-5 blend it lies on the tangent.
- **The ends.** An end of a planar sketch's curve is found as the
  sketch's blend finds it (`blend::curve_end`) and taken into space by
  the sketch's frame; an end of a 3D sketch's curve from the curve's
  first two derivatives at its end (lines, conics, helices and rational
  B-splines exactly); an edge's, an open edge's and a curve feature's
  from its curve, as their subsections say.
- **Recompute.** The curve is made again from its sources on each
  recompute: it follows a source curve that moves, and an edited choice
  or end. Failures, in words without names or ids (the agents' detail
  names them): a curve deleted from its sketch (the sketch's edit is not
  refused for it: `the curve of the blend's first end is no longer in
  its sketch: pick the end again`, or `… second end …`), a sketch
  without a result (`the sketch of the blend's first end has no result:
  it was suppressed, removed or failed`), a closed curve (`a closed
  curve has no end to blend from: pick an open curve`), an end without a
  direction (`the curve has no direction at its end to blend from`) and
  ends that meet within 1e-6 mm (`the ends already meet: Blend Curve
  joins ends with a gap between them`).
- **What it makes.** The curve is the feature's curve (`F5:curve1`), as
  a Helix Curve's is: the `feature_curves` query lists it, the view draws
  it in the Construction folder with a light bulb, it is a
  [path](core.md#paths) as `{"feature": "F5"}` (Sweep, Pipe, a loft rail,
  Pattern on Path, a construction plane or point along a path), and
  Project and Intersect take it in a later sketch. The design file keeps
  the definition as written.
- **Where the ends are.** The `sketch_curve_ends` query answers where a
  curve of any of these forms starts and ends, as the blend takes them
  (the query's row: [Sketch queries](#sketch-queries)):

  ```json
  {"query": "sketch_curve_ends", "curve": {"sketch": "F1", "curve": "c3"}}
  ```

- **The panel.** The Solid tab's Blend Curve (`solid.blend_curve`,
  app/COMMANDS.md) picks the end nearer the click and marks it; it takes
  a sketch curve, an edge, an open edge picked in the view or selected
  before the command (`InputDef::withFreeEdges`) and a curve feature
  picked in the view, the Browser or the timeline into *Curve 1* and
  *Curve 2*.

Code: `core/model/src/features/blend_curve.rs` (`BlendCurveDef`,
`EndCurve`, `Document::sketch_curve_ends`), `core/sketch/src/blend.rs`
(`SpaceEnd`, `blend_control_space`),
`core/model-api/src/sketch_curve_ends.rs`.

Tests: `blend_curve.rs` (the end derivatives of a line, an arc and a rational
B-spline arc, the refusals), `blend.rs`
(`the_blend_in_space_is_the_sketch_blend_in_a_plane`),
`core/model-tests/features-curves/src/blend_curve_tests.rs` (mock kernel: two
skew lines of two 3D sketches joined, the curve meeting both ends in their
directions with no curvature at a Curvature end; the four continuity pairs; a
Curvature end on an arc of a planar sketch on XZ taking its curvature; a moved
line, edited choices and ends, the design file; ends that meet and a deleted
curve in plain words).

#### Blend Curve from the ends of model edges

An end may be an end of a model edge: a straight or curved edge of a
solid or a surface body, by its topological name, in a placed component
too (a curve between the ends of two edges of two solids, tangent to
them, as a loft's rail between the solids).

```json
{"type": "blend_curve",
 "first": {"curve": {"body": "F1.b0", "edge": "E{F1:bottom|F1:side0}"}, "end": "end", "continuity": "curvature"},
 "second": {"curve": {"body": "F7.b0", "edge": "E{F7:bottom|F7:side0}"}, "end": "start"},
 "links": {"F7.b0": {"source": "O1"}}}
```

- `curve` `{"body", "edge"}`: one edge; `end` its start or end in the
  direction of its curve (the `sketch_curve_ends` query tells which is
  which). The edge's feature must come before the blend.
- The end's point, its direction outward (the edge's tangent) and its
  curvature vector come from the edge's curve at that end
  (`Kernel::curves_of`: lines, circles and ellipses exactly, other curves
  as the kernel's B-spline of the edge), as for a 3D sketch's curve. The
  edge is found again on every recompute by its name, a renamed one
  followed as other edge references are, so the blend moves with the
  edge's end and stays tangent to it when a dimension of the body
  changes.
- `links` (optional, as an Isoparametric Curve's): for an edge of
  another component's body, `{body: {"source", "target"}}`, the
  occurrence it was picked at and where the blend's component is seen;
  the body is read in its component and moved into the blend's
  coordinates by the placements at the blend's point of the timeline. A
  link to a body that is no edge end's is refused. Moving, copying,
  reparenting and saving features as a component carry the links as they
  carry an Isoparametric Curve's.
- Failures, in words without names or ids: an edge gone from the body
  (`the edge of the blend's first end is no longer on its body: pick
  the end again`, or `… second end …`), a name that finds several edges
  (`the edge of the blend's first end is now several edges: pick the end
  again`), a body without a result (`the body of the blend's first end
  has no result: it was suppressed, removed or failed`) and a closed
  edge, a whole circle or a closed spline (`a closed curve has no end to
  blend from: pick an open curve`).
- `sketch_curve_ends` of an edge answers where its curve starts and ends
  in its body's component's coordinates.

Code: `core/model/src/features/blend_curve.rs` (`edge_end`,
`BlendCurveDef::links`).

Tests: `core.model`
(`core/model-tests/features-curves/src/blend_curve_edges_3118_tests.rs`,
mock kernel: the ends of two edges of two boxes joined, tangent and with
a Curvature end a line's curvature (none); a Curvature end on an arc
edge taking its curvature; the blend following a box made longer and
moved; the design file; an edge a fillet took away failing it in plain
words; a closed edge; an edge end joined to a sketch curve end; stray
links and a face refused; the query of an edge) and
`cli.blend_curve_edges` (`tools/cli/tests/blend_curve_edges.json`, OCCT:
two boxes joined by a Tangent and by a Curvature blend between their
edges' ends, a loft along each as a rail between the boxes' facing
faces, the blend and the loft following the first box made longer, and
the blend to an edge of a box in a placed component).

#### Blend Curve from open edges of surface bodies

An end may be an end of an open edge of a surface body: an edge of one
face only, which has no name of its own, picked as a Composite Curve's
free edge is, by its opening and a point on it.

```json
{"type": "blend_curve",
 "first": {"curve": {"body": "F2.b0", "free_edges": {"opening": {"faces": ["F2:side(c1)"]}, "at": [[10, 0, 10]]}},
           "end": "end", "continuity": "curvature"},
 "second": {"curve": {"body": "F4.b0", "free_edges": {"opening": {"faces": ["F4:side(c1)"]}, "at": [[50, 0, 10]]}},
            "end": "start"}}
```

- `curve` `{"body", "free_edges"}`: `free_edges` an `openings` entry of
  the surface features (`opening`, optional `faces`, `at`); its point (in
  the coordinates of the body's component, as the view names a free edge
  by its middle; one point written bare, `[x, y, z]`, is read too) picks
  the opening's edge nearest it, which must be one edge (an entry
  without a point: the opening's only edge). `end` is the edge's start
  or end in the direction of its curve, as for a named edge.
- The edge is found again on every recompute (`Kernel::opening_curves`),
  so the blend follows the surface when it changes; its end's point,
  direction outward and curvature vector come from its curve as a named
  edge's do. Reorient Design turns the point.
- `links`: a free edge of another component's body is linked as a named
  edge is; its point stays in that component's coordinates and is moved
  with the body.
- Failures, in words: an edge gone from the surface where the end
  was picked (`the open edge of the blend's first end is no longer on its
  surface: pick the end again`, or `… second end …`), an entry that picks
  several edges (`the open edges of the blend's first end are several
  edges: pick one edge near the end to join`), a closed one (`a closed
  curve has no end to blend from: pick an open curve`).
- `sketch_curve_ends` takes such a `curve` too and answers where the
  edge starts and ends.
- Blend Surface between two surfaces' open edges picks single free edges
  the same way (its sides' `openings` entries with a point each); its
  panel starts with Whole Opening off, so that a click on an open edge
  takes that edge (app/COMMANDS.md).

Code: `core/model/src/features/blend_curve.rs` (`EndCurve`,
`free_edge_end`, `BlendEndRef::placed`), `core/model/src/features/patch.rs`
(`opening_index`), `core/model/src/reorient.rs`.

Tests: `core.model`
(`core/model-tests/features-curves/src/blend_curve_free_edges_4096_tests.rs`,
mock kernel: open edges of two one-face surfaces joined Tangent and
Curvature, the blend following a surface made higher, the design file
reopened with the same curve, an edge gone and a closed one failing in
plain words, the query of a free edge) and `cli.blend_open_edges_4096`
(`tools/cli/tests/blend_open_edges_4096.json`, OCCT: two Extrudes of
open lines apart, a Tangent and a Curvature blend between their top open
edges with a pipe along each, both following the surfaces made higher,
and Blend Surface between their facing open side edges in both orders).

#### Blend Curve from the ends of curve features

An end may be an end of a curve feature's curve (a spring's pigtail
joined to its main coils): a Helix Curve, an Intersection Curve, an
Isoparametric Curve, a 3D Equation Curve, a Composite Curve, a Curve
Through Points, another Blend Curve, a Move of curves, any feature that
makes a curve (`FeatureDef::makes_curve`), named as a
[path](core.md#paths) names it.

```json
{"type": "blend_curve",
 "first": {"curve": {"sketch": "F1", "curve": "c1"}, "end": "end", "continuity": "curvature"},
 "second": {"curve": {"feature": "F2"}, "end": "start", "continuity": "curvature"}}
```

- `curve` `{"feature": "F5"}`: the whole curve of a feature before the
  blend in its component. `start` is the free end of the curve's first
  piece, `end` the free end of its last (a Helix Curve with Growth, an
  Intersection Curve or a Composite Curve has several pieces; a piece
  running against the curve is taken by its other end); its point,
  direction outward and curvature vector come from that piece's curve,
  as a model edge's do.
- `run` (optional): of a curve in several runs apart (an Intersection
  Curve of a plane lengthwise through a tube) the run that `end` is an end
  of, so that each of the free ends of its open runs can be joined ([One
  run of a curve in several, as an
  end](sketch-3d.md#one-run-of-a-curve-in-several-as-an-end)). Without it
  `start` is the first run's start and `end` the last run's end.
- The blend refers to the feature: it follows the curve when the
  feature's values change (a Helix Curve's pitch or radius) and when the
  curve moves; a Move of curves is picked as its own feature (the moved
  curve), the moved feature itself still where it was. The design file
  keeps the end as written; Reorient Design and Replace Component take it
  as any other `{"feature"}` reference.
- Refused when checked: a feature that makes no curve (the message every
  other reference gets, above). Failures, in words: a closed curve (one
  closed piece, or pieces whose start and end meet: `a closed curve has
  no end to blend from: pick an open curve`), a feature without a curve
  at the blend's point of the timeline (suppressed, removed or failed:
  `the curve feature of the blend's first end has no curve: it was
  suppressed, removed or failed`, or `… second end …`).
- `sketch_curve_ends` takes `{"feature"}` too and answers where the whole
  curve starts and ends; with `at`, a place on the curve, the ends of the
  run there and its `run`.

Code: `core/model/src/features/blend_curve.rs` (`EndCurve::Feature`,
`feature_end`, `free_end_of`).

Tests: `core.model`
(`core/model-tests/features-curves/src/blend_curve_feature_ends_4332_tests.rs`,
mock kernel: an arc's end joined to a Helix Curve's start, Tangent and
Curvature, meeting its direction and curvature and following its pitch
and radius, kept by the design file; a Helix Curve
with Growth from its first piece's start and to its last piece's end) and `cli.blend_curve_helix_reported`
(`tools/cli/blend-curve-helix-reported-test.py`, OCCT, the reported
design: the arc joined to the helix's start, the Composite Curve of the
three from the arc's free start to the helix's end and a valid Pipe along
it, as drawn and with the helix lifted by Move/Copy).

## Sketch-wide behaviour

What holds for a sketch as a whole, beyond the lists its
[definition](#sketch) stores: its evaluation and profile regions, the
entities that stand for its axes and origin, the order of its items and
its work steps, its closed loops,
its length decimal places, when it stays shown, what an edit holds, and
its curves written to a file.

### Evaluation and profile regions

Evaluation solves the sketch: an over- or inconsistently constrained
sketch fails with the conflicting constraint ids; a solve that does not
converge is tried again at a tolerance of 1e-7 of the sketch's size, so
that fixed geometry that misses itself by rounding still solves. It then
cuts the non-construction curves into profile regions: the faces of the
planar arrangement, with islands as holes. Overlapping shapes split into
separate regions, and curves on each other (a circle drawn twice) bound
them once, the one with the lower id; a spline that follows a curve
within a micron, a projected edge, replaces it: they are one edge.

A region reference whose key the changed sketch does not have means the regions inside
the outline its key traces on the changed curves (all pieces of a region
the change split), else the region with the most curves in common, with
a warning (see [Profile references after a sketch
change](sketch-projections.md#profile-references-after-a-sketch-change)).
A region whose hole is a circle that touches its outer boundary at a
point (tangent circles) is one face (the hole shares the boundary's
vertex there); regions beside such a region are united as faces before a
feature extrudes, revolves or sweeps them.

A file's `shapes` (rectangles and circles, an early form of the
definition) are read as entities, constraints and dimensions with the
same curve ids and parameters.

### Sketch axes and origin as entities

Constraints and dimensions refer to the sketch's own x and y axes and its
origin through entities that stand for them, made on demand the first
time something refers to them (`sketch.axis`):

```json
{"cmd": "sketch.axis", "sketch": "F1", "axis": "x"}
→ {"entity": "c4", "new": true, "entities": ["p5", "c4"], ...}
{"cmd": "sketch.axis", "sketch": "F1", "axis": "x"}
→ {"entity": "c4", "new": false, ...}
```

- `axis`: `"x"`, `"y"` or `"origin"` (anything else is refused:
  `unknown axis “z” (x, y or origin)`).
- **The origin** is the sketch's fixed point stored at [0, 0] (the one
  drawing makes when it snaps to the origin): the first such point that
  is not projected. Without one, `sketch.axis` makes it.
- **An axis** is a fixed construction line from the origin point (made
  first when there is none) to a fixed point 100 mm along the axis
  (`AXIS_LENGTH`). The line and that far end carry `"axis": "x"` (or
  `"y"`) in the sketch definition and the `sketch` query; the origin
  point does not. Only the line's direction counts: constraints and
  dimensions take it as the infinite axis (`coincident` puts a point on
  it, `point_line_distance` is a point's distance from it, `angle` a
  line's angle to it, `symmetric` mirrors about it), and as construction
  geometry it bounds no profile. The app draws the axis across the view
  instead of the line and does not show its far end (`app/COMMANDS.md`,
  Sketch Dimension and the constraint tools).
- **One of each.** An entity that is there is returned with `"new":
  false`, and nothing changes: no undo step. A new one is one undo step
  `Axis in Sketch1`, and the result has the editing commands' fields
  (`entities`, `status`, …) besides `entity` and `"new": true`. The app
  runs it inside the action that needs it and merges the steps
  (`merge_undo`), so undo takes the axis back with the constraint or
  dimension.
- A sketch without `axis` flags reads and saves as it is. Copies (move,
  mirror, patterns) do not copy the flag. The DXF export
  (`export_sketch`) leaves the axes' lines out, also with
  `construction`.
- **Mirror about an axis:** `sketch.mirror` takes `"axis": "x"` or `"y"`
  as well as a line; the axis is made (as `sketch.axis` makes it) in the
  mirror's own undo step `Mirror in Sketch1`, and the copies are
  symmetric about it. Its made line's `c` id works as any line.
- **Not redundant:** a fixed line whose both end points are fixed (an
  axis line, a projected line) is held in the solve by its points' fixes
  alone, so the sketch's `redundant` does not list it; the line stays
  `"fixed": true` in the definition and the `sketch` query. So is every
  fixed curve made only of fixed points: an arc with its centre and ends,
  a spline with its control or fit points (as a projection makes them).
  A circle or an ellipse keeps its own fix (its radius), and a set of
  fixes that only repeat each other (a projected arc's three points,
  which its own equation ties; a projected circle's centre) is not listed
  either.

Code: `core/sketch/src/axes.rs`. Tests:
`core/model-tests/sketch/src/sketch_axes_tests.rs`, Mirror about an axis
`core/model-tests/sketch-edit/src/sketch_mirror_876_tests.rs`.

### The order of a sketch's items

The `sketch` query's `order` lists the ids of the sketch's points,
curves, constraints and dimensions (`p1`, `c3`, `k1`, …) in the order
they were made; sketch mode's list of the sketch's work steps in the
timeline's place follows it ([The work steps of a
sketch](#the-work-steps-of-a-sketch);
[app/COMMANDS.md](../../../../app/COMMANDS.md), "The sketch's work steps in
the timeline's place"). Texts, patterns, offsets and projections are not
listed.

A sketch stores no order across its two numberings, but each numbering
gives out its numbers in the order things are made (one more than the
largest in use, see [Sketch commands](#sketch-commands)), so the points
and curves are in creation order by their numbers and the constraints
and dimensions by theirs. The two are merged by what a constraint or
dimension names: it comes right after the newest point or curve it
refers to (and after the constraints and dimensions numbered before it),
ahead of the points and curves made later. A curve comes with its
points: those numbered after it (the rectangle numbers its lines first,
then its corners) follow it at once, so a rectangle lists each line with
its new corner and its horizontal or vertical constraint. A constraint
that an edit moved onto a newer curve (a trim, a merge of points) is
listed after that curve. Code: `core/sketch/src/order.rs`
(`SketchDef::creation_order`); tests:
`core/model-tests/sketch-points/src/sketch_order_1492_tests.rs`.

### The work steps of a sketch

A sketch records which use of a tool made which of its points, curves,
constraints, dimensions and texts: sketch mode lists these work steps in
the timeline's place, one cell per step
([app/COMMANDS.md](../../../../app/COMMANDS.md), "The sketch's work steps in
the timeline's place").

- **Recording.** Every `sketch.*` command whose edit makes items records
  them as one step: its `id` (`s<n>`, one more than the largest in the
  sketch), its `kind` (the command's name without `sketch.`:
  `rectangle`, `add_line`, `project`, `fillet`, `add_constraint`,
  `add_dimension`, `add_text`, `paste`, `import_svg`, `explode_text`, …;
  `intersect` for a `sketch.project` with `section`, `split` for a
  `sketch.break` with `mode` `point`) and the ids of the items, texts
  (`t<n>`) among them. The command's answer names it: `"step": "s3"`. A
  command that makes nothing (a drag, a new value) records none.
- **Changed items.** Items a later command changes stay with the step
  that made them. A `sketch.trim` or `sketch.extend` is a step of its own
  all the same, also when it only shortens or lengthens its `curve`: the
  step names that curve as `changed` (and holds what it made, a piece or
  a constraint, as its own); `sketch.extend_to_meet` names both its
  curves, `sketch.edit_equation_curve` its curve. A changed curve deleted
  later leaves the step that changed it too.
- **One go.** `merge_undo` makes the steps recorded after its `depth` one
  step per sketch, as it makes their undo steps one: what sketch mode's
  tools and command panels run as several commands (a projected edge
  chain, a line and the constraints its snaps add, an axis or a body edge
  made for a pick, a trim dragged across several curves) is one step. It
  keeps the first one's id; its kind is the first that is not `project`,
  `axis` or `add_point` (what a tool makes for its inputs), else the
  first one's. That is for one tool's commands: a whole sketch edit of
  several tools, which Finish Sketch and Cancel Sketch make one undo
  step, is merged with `sketch_steps: false` and keeps each tool's step
  as recorded (a Rectangle, an Offset and a Rectangular Pattern stay
  three steps when the sketch is edited again). Steps merged in a saved
  design stay merged.
- **Deletes, undo and redo.** Deleted items leave their step, and a step
  left with none goes. The steps are part of the sketch's definition, so
  undo and redo bring them back with the items.
- **Not geometry.** Two definitions that differ only in their steps are
  equal, and the steps are no part of the definition's fingerprint: a
  merge of steps evaluates nothing again.
- **Without steps.** A design saved without recorded steps, an import
  (`.f3d`, FreeCAD, `.ipt`, …), and a sketch added whole with
  `add_feature`, have none; an `.svg` or `.dxf` inserted with
  `sketch.import_svg` or `sketch.import_dxf` is one step. The `sketch`
  query lists each point, curve, constraint and dimension no step holds
  as a step of its own, without `id` and `kind` (a text no step holds is
  not listed). Nothing is migrated: such a sketch's later edits record
  their own steps beside its items.
- **Stored.** The sketch's definition has them as `steps`: `[{"id": 2,
  "kind": "rectangle", "entities": ["c1", "p5", …], "constraints": ["k1",
  …]}]` (`constraints` holds its constraints and dimensions; `texts` its
  texts; `changed` the points and curves it changed that are another
  step's); left out when there are none.

The `sketch` query's `steps` lists them in the order they were made: each
recorded step where its first item comes in [the
order](#the-order-of-a-sketchs-items), after every recorded step made
before it (a step that made no point, curve, constraint or dimension, a
text's or a trim that only shortened a curve, comes before the next
recorded step, or last), each item no step holds where it comes. Each has
its `items` (made or changed) in that order, then its texts; a step that
changed curves also `changed`:

```json
"steps": [
  {"id": "s1", "kind": "project", "items": ["p1", "p2", "c3", "p4", "c5"]},
  {"id": "s2", "kind": "rectangle", "items": ["c6", "p10", "p11", "k1", "…"]},
  {"id": "s3", "kind": "trim", "items": ["c3"], "changed": ["c3"]},
  {"id": "s4", "kind": "add_text", "items": ["t20"]},
  {"items": ["p21"]}
]
```

Code: `core/sketch/src/steps.rs` (`record`, `merge_new`, `in_order`),
`Document::edit_sketch` and `Document::merge_undo`
(`core/model/src/document.rs`), the kind and the changed curves from the
command in `core/model-api/src/sketch.rs` (`step_kind`, `step_changes`).
Tests: `core/sketch/src/steps.rs` and
`core/model-tests/sketch-points/src/sketch_steps_1750_tests.rs`, and the UI
test `tools/ui-sketch-item-list-test.sh`.

### The closed loop of a sketch curve

`{"query": "sketch_loop", "sketch": "F1", "curve": "c3"}`
(`core/model-api/src/sketch_loop.rs`, `mitcad_model::sketch::loops`)
answers `{"curves": ["c3", "c6", "c8", "c10"]}`: the curves of the
smallest closed loop the curve bounds, each once, in the loop's order;
what a double-click on the curve selects in the app (app/COMMANDS.md,
"Chain selection by a double-click"). The curves of the picked one's
kind (construction or not; never both, the sketch's axes and texts left
out) are arranged as profile regions are (`core/sketch/src/regions.rs`):
cut at their crossings, dangling and bridging pieces dropped. Of the
regions whose outer loop runs along the curve, the one whose outer loop
encloses the least area (its holes counted in) gives the loop, so it
passes points where more than two curves meet: on a rectangle with a
line leaving one corner, a side gives the four sides. `curves` is empty
when the curve bounds no loop (that line, an open polyline), and for a
point or an id the sketch's curves lack. The geometry is the `sketch`
query's: the last evaluation's solve, else solved by the query, linked
projections where their sources are; a sketch that does not solve is an
error.

Tests: `core/sketch/src/loops.rs` (a rectangle with a line leaving a
corner, an open polyline, a side two rectangles share, a loop with a
large hole beside a smaller one, a lone circle) and
`core/model-tests/sketch-points/src/sketch_loop_1541_tests.rs` (the query,
with a construction line that closes a triangle with normal sides).

### Loops and chains far from the origin

Sketch curves join by `curves::join_tolerance`, as [path
features](sketch-3d.md#path-features-far-from-the-origin) do
(by the curves' size, not by their distance from the origin: a 10 mm
square 200 km away keeps its four corners apart):

- A profile of curves or a Boundary Surface loop (`curve_loop.rs`): ends
  join and joins inside curves are found by it; the in-plane check allows
  ten times it.
- A path pattern's sketch chain (`PathChain::closed`): a U with ends
  10 mm apart 200 km away stays open.
- The Intersection Curve: ends that miss by up to that tolerance (as
  imported edges may, near the origin up to 1e-6 of the largest
  coordinate) make one curve.

Tests: `core/model-tests/features-surface/src/far_curve_loops_3581_tests.rs`
(at the origin and 200 km away: a Boundary Surface loop cut at its join);
`curve_loop::tests::curves_far_from_the_origin_are_cut_by_their_size`,
`geom_ref::tests::chains_far_from_the_origin_close_by_their_size`,
`intersection_curve::tests::pieces_join_as_a_path_features_do`.

### A loop through several sketches

See [A loop through several sketches](sweeps-surfaces.md#a-loop-through-several-sketches)
(`boundary_surface`).

### Sketch length decimal places

A design keeps how many decimal places the application's sketch readouts
show lengths with, one choice for each length unit (`mm`, `cm`, `m`,
`in`, `ft`, and the other units `set_units` reads): switching the
design's unit brings back the places chosen for that unit. A unit
without a choice of its own shows 4. Beside them it keeps whether
decimal sketch lengths drop their trailing zeros (one choice for every
length unit), the decimal places of sketch angles in degrees (0 to 12,
default 4) and whether angles drop theirs (default: fixed places). With
trailing zeros dropped, a value is rounded to the places and then loses
its trailing zeros: `25` for a whole value, `12.5` and `12.25` at two
places, never `-0`. Only the application's sketch readouts follow them:
values, expressions, the solver, its tolerances, Measure and drawing
dimensions stay as they are.

Saved with the design, each left out at its default:
`sketch_length_decimals` (an object of units by their symbols and their
places, `{"mm": 5, "in": 6}`, left out when no unit has a choice),
`sketch_length_trim` (left out when false), `sketch_angle_decimals` (left
out when 4) and `sketch_angle_trim` (left out when false). Places beyond
12, a key that is no length unit, a value that is no whole number, or a
trim that is not true or false makes the file damaged, said in words.

They are set with `set_units` (its entry: [Timeline and
parameters](core.md#timeline-and-parameters)), in these fields beside
`length`:

| Field | Meaning |
|---|---|
| `sketch_length_decimals` | an object of length units and their places, 0 to 12 each; more than 12 is refused (`sketch lengths are shown with 0 to 12 decimal places, not 13`), a key that is no length unit too (`“deg” is not a length unit`) |
| `sketch_length_trim` | bool |
| `sketch_angle_decimals` | 0 to 12; beyond 12 refused (`sketch angles are shown with 0 to 12 decimal places, not 13`) |
| `sketch_angle_trim` | bool |

A refusal changes nothing, not the unit either. The answer is `changed`;
one undo step for all of it: `Change Units to in` when the unit changes,
else `Sketch Length Decimal Places` when only lengths' places change,
`Sketch Angle Decimal Places` when only the angles' settings change,
`Sketch Decimal Places` otherwise; none when nothing differs (the unit is
the design's and every value is already set).

The `document` query's `units` answers `sketch_length_decimals` (the
places of the design's unit), `sketch_length_decimals_by_unit` (the
places of every length unit by its symbol, 4 for those without a
choice), `sketch_length_trim`, `sketch_angle_decimals` and
`sketch_angle_trim`. `export_script` writes the values that are not at
their defaults into the script's `set_units`.

A new design starts with the application's preferences for new designs
(Preferences: **Default sketch length decimal places** for each unit,
**Trim trailing zeros from sketch lengths**, **Sketch angle decimal
places**, **Trim trailing zeros from sketch angles**; `app/COMMANDS.md`)
as its initial state, not a change: no undo step, not modified. The
bridge's `new_design_document_with(unit, preset, sketch_display)` makes it
(`Document::new_design_with`), and the projects' `new_design` takes the
same object as `sketch_display` (`file::empty_design_with`): an object of
the file's fields above, each optional, a unit's places equal to 4 left
out of the design; a field the version does not know, a key that is no
length unit or places beyond 12 are refused in words.

Code: `core/model/src/document/sketch_length_decimals.rs`
(`SketchDisplay`, `SketchDisplayChange`). Tests:
`core/model-tests/api/src/sketch_length_decimals_3401_tests.rs` (the
default, each unit's places through unit changes, one undo step, the file
and a file without the field, the refusals and damaged files, the
exported script), `core/model-tests/api/src/sketch_display_3618_tests.rs`
(the defaults, each setting through `set_units` with its undo step and
label, the file and a file without the fields, damaged files, the
exported script, a new design with a display and the projects'
`new_design`), `core/vcs/src/tests/folders.rs` (`sketch_display` on
`new_design`), the app's `sketch_number_style` unit test,
`tools/ui-sketch-length-decimals-test.sh` (the Units dialog and the
sketch's readouts).

### Sketches shown for construction

The preference *Hide a sketch when a feature uses it* (Preferences ›
Sketch) is a choice of three: `UsedSketchHiding` (`core/model`, ids
`none`, `all`, `non_construction`), set with
`Document::set_used_sketch_hiding` (runtime only, as in [A sketch that
stays shown when a feature uses
it](app-and-agents.md#sketches-hidden-while-features-use-them));
the bridge's `set_used_sketch_hiding(id)` takes another id as `all`, and
`used_sketch_hiding()` gives the one set (`all` at start).

- `All` (the default, and what a file's import, the CLI and scripts use):
  a planar sketch hides when its first consumer comes.
- `None`: a shown sketch that gets its first consumer keeps its light bulb
  on, set in the command's undo step.
- `NonConstruction`: the same while every feature that uses the sketch is
  construction geometry as the Browser's Construction folder has it:
  construction planes, axes and points (`construction_*`), coordinate
  systems and every curve feature (Intersection Curve, Helix Curve,
  Isoparametric Curve, Blend Curve, Reference Edges, 3D Equation Curve,
  Curve on Face, Offset Curve, Composite Curve, Curve Through Points,
  Silhouette Curve; `FeatureDef::construction_feature`).
  The command that gives the sketch its first other consumer (an
  Extrude, a Revolve, ...) forgets its light bulb, so it hides in that
  command's undo step, even when construction features used it before.

With every choice, a sketch already hidden, by hand or as used, stays
hidden; losing the last consumer of any kind shows it by default. The
choice does not change which features use a sketch, the dependency
checks or the Browser's grouping, and a preference change rewrites no
light bulb.

Code: `UsedSketchHiding`, `DocState::follow_sketch_use` and
`DocState::sketch_uses` (`document/browser.rs`). Tests:
`core/model-tests/api/src/used_sketch_shown_2393_tests.rs`
(`each_choice_on_helix_curve_plane_along_path_and_extrude`,
`construction_keeps_a_sketch_shown_until_another_feature_uses_it`).

### Rolled-back results held

Edit Sketch (2D and 3D sketches, also a sketch of a component's
occurrence) rolls the timeline back with `set_marker` and `hold_results`
true: the results of the features before the move stay held while the
marker is before where it was, and are released once a recompute brings
the marker back there or past it (a `set_marker`, or the undo of the
marker's move), or to the timeline's end when a feature went during the
edit, with the memory cache trimmed to its budget at once.
Held results are not dropped for the budget (nor by `clear_cache`), so
the move back takes every feature nothing changed for from them: nothing
is evaluated after an unchanged edit, whatever the budget, and the bodies
keep their display meshes. A move forward or to where the marker is
holds nothing; a failed or cancelled move keeps what was held before;
Recompute All releases them. `hold_results` defaults to false: a marker
moved by hand holds nothing, and the cache budget applies as usual. The
answer is that of any `set_marker` (`recomputed`: the number of features
evaluated, 0 for the move back after an unchanged edit; `error`); the
undo step is the same "Move Timeline Marker".

```json
{"cmd": "set_marker", "position": 1, "hold_results": true}
→ {"recomputed": 0, "error": null, …}
{"cmd": "set_marker", "position": 4}
→ {"recomputed": 0, "error": null, …}
```

Code: `Document::set_marker_holding` in
`core/model/src/document/held_results.rs`, released in
`Document::set_result`. Test:
`core/model-tests/api/src/held_sketch_results_4952_tests.rs`.

### A sketch's curves in an IGES file

A wire path through a whole body, for wire EDM, laser engraving or a
cutting table, is a sketch on the cutting plane with a whole-body section
in it, written to a DXF or an IGES file:

1. A sketch on the plane that cuts the body (`sketch.create`; an offset
   or tilted construction plane where no origin plane cuts it).
2. The section of the whole body: `sketch.project` with `body` and
   `section` (no `source`; linked by default in the application), the
   application's Create › Project / Intersect › Intersect with the body
   picked in the Browser. Every curve where the plane cuts the body's
   faces goes into the sketch, outlines and the contours of holes alike,
   without picking edge by edge.
3. `export_sketch` to a `.dxf` file, or to an `.igs` or `.iges` file:

```json
{"cmd": "export_sketch", "sketch": "Sketch2", "path": "slice.igs", "units": "mm"}
```

An IGES file of a sketch holds:

- the curves the DXF export writes ([`export_sketch`](import-export.md#construction-geometry-in-a-sketchs-dxf)):
  every curve of the sketch once, in its solved geometry, the lines of
  the sketch's axes left out, construction curves and center lines only
  with `construction`, texts and QR codes as their outlines. The
  selection is one function for both files
  (`exchange::sketch_iges::export_curves`), so the two files of one
  sketch have the same curves;
- each curve as one free curve (an edge without faces) of one body named
  after the sketch: wire geometry, as a Reference Geometry of curves is
  written. Nothing of the body the section came from is written, neither
  its faces nor its solid;
- in sketch coordinates: the sketch plane's x and y with z = 0, the
  sketch's origin at the file's origin, as the DXF has them;
- in `units`: `mm`, `cm`, `m`, `in` or `ft` (another unit is refused in
  words: `IGES files are written in mm, cm, m, in or ft`); left out, the
  design's unit when it is one of those, else millimetres;
- no points: `points` is ignored and the result says `"points": false`.

The result is `{"path", "format": "iges", "curves": <count>, "units",
"construction", "points": false}`. Another file type is refused with
`<path>: sketches are exported to .iges or .dxf files`. A sketch without
curves is refused with `<sketch> has no curves to export`. The export
changes nothing (no undo step); the source body and the sketch stay as
they are, and a linked section follows edits made before the export.

The IGES writer (`geometry/io/src/iges.cpp`, `write_iges`) names inches
`INCH` to OCCT's `write.iges.unit`, so every IGES file asked in inches
(bodies too) is written in inches; a unit the setting refuses is an
error, never millimetres without a word.

The kernel builds the body with `Kernel::free_curves` (one edge per
curve, `geometry::free_curves` from the sweep family's
`detail::model_edge`) and writes it with `write_file` as an IGES body
without placements. File › Export offers it with IGES and a design that
has sketches: Source Bodies (the default) or Sketch, the sketch, and the
file's Unit ([app/COMMANDS.md](../../../../app/COMMANDS-3.md#a-sketchs-curves-in-an-iges-file-mitcad3540)).
`mitcad-cli export-sketch <design> <sketch> <out.igs>` and the MCP
server's export with `format` `iges` and `sketch` write it too.

Code: `Document::export_sketch_iges`, `export_curves`
(`core/model/src/exchange/sketch_iges.rs`), `iges_unit` and
`export_sketch_iges_command` (`core/model-api/src/exchange.rs`),
`Kernel::free_curves` (`core/model-base/src/kernel.rs`,
`core/ffi-kernel/src/kernel/free_curves.rs`, `geometry/src/free_curves.cpp`).
Tests: `core.model-tests`
(`core/model-tests/files-exchange/src/sketch_iges_3540_tests.rs`: the
curves handed to the kernel in sketch coordinates, the unit, construction
curves, the refusals; a whole-body section to DXF and IGES alike, the
body unchanged, an edit followed), `core.sketch_iges.section` and
`core.sketch_iges.oblique` (`core/tests/test_sketch_iges.cpp`: a block
with a hole cut parallel to its base and at 30 degrees with the real
kernel, the IGES file read back as planar free curves with the section's
lengths, box and unit).

### Reported sketch, sheet and pattern edits

Four reported designs are tested as they are, each in its folder under
`MITCAD_MITCAD_REPORTED` (never committed; a test is skipped without
it). A test finds its design by its content id (the first 8 hex digits
of its SHA-256, or of the report's archive), pinned in the test
(`find_design` searches for the one design with the reported features
for a test whose id is not known); `tools/cli/reported_designs.py` holds
the shared finding and running.

- `cli.sheet_flange_beside_contour_reported` (`cloud-1363/`): a Flange
  (90 degrees, Length 10, Inside) on each free stretch beside a contour
  flange (offsets 35 and 25 mm), named by a point of the sheet face's
  chart (`at`), builds in preview and on OK; the Flat Pattern is valid
  with both bends, neither longer than its stretch; save and reopen keep
  them.
- `cli.sketch_trim_points_reported` (`cloud-1325/`): `sketch.trim` at two
  clicks over the top of a circle that has two lone points on it leaves
  the circle as the bottom arc between the two points; `sketch.break`
  splits it into the two arcs between them.
- `cli.circular_pattern_emboss_seam_reported` (`github-1264/`): a 4 x 360
  degree Circular Pattern of an Emboss and a Fillet about a vase's axis
  builds with Adjust, Identical and Optimized, in preview and on OK and
  after reopening: one solid whose volume is the design's plus three ribs
  (each the saved rib's, within a relative 1e-5) and the copies' top
  faces.

## Sketch commands

Every `sketch.*` command but `sketch.create` names its sketch with
`"sketch": "F1"` and is one undo step (`Add Line to Sketch1`). An edit
works on a copy of the definition: the sketch is solved from the edited
positions with the current parameter values and the solution is stored.
An edit after which the sketch does not solve is rejected, naming the
constraints in conflict, as is a constraint or driving dimension the
others already imply (add the dimension driven instead).

A point input is `[x, y]` (a new point) or `"p3"` (an existing point,
which joins the new curve to it). The drawing tools' point inputs take
either; a field that takes only a position (`[x, y]`: a
direction, a pick place, a point the tool only measures) says so in its
row. A new point `[x, y]` is always a point of its own, also where a curve
ends: it is not joined to that end by its position (give the end's id, or
join the two ends afterwards with a `coincident`, which makes them one
point, [Points that become one](#points-that-become-one)). A coordinate
of a drawing tool's new point may be a text, an expression of parameters
(`["w", 5]`, `["w/2", "h + 3"]`), kept as a dimension from the sketch's
origin so that the point follows the parameters, see [Point coordinates
as expressions](core.md#point-coordinates-as-expressions).

Ids are given out by two counters per sketch: points,
curves and texts share one numbering (`p3`, `c4` and `t5` are three
different entities, and `"p4"` names nothing when 4 is the curve `c4`),
constraints, dimensions, patterns and offsets another (`k6`). Take the ids
from a command's result (`entities`, `made`, `constraints`, `dimensions`,
in the order they were made) or from the `sketch` query; never predict
the ids a command will make. In one `model_command` array, a later entry
takes an earlier entry's ids from its result by name, `{"ref":
"l1.end"}` ([References within a command
array](core.md#references-within-a-command-array)). A
point id that names a curve is refused saying so. A sketch
definition (`add_feature`, `edit_feature`, a file) in which two of them
have the same number is refused naming both, `entity c1 has the id number
of p1: curves, points and texts share one numbering`; the first one keeps
the number.

Values follow [Values](core.md#values); a new
dimension gets a model parameter owned by the sketch (`Sketch1 fillet
radius`). Tool sizes (`radius`, `width`, `count` …) are plain numbers: a
tool only draws, and dimensions are added separately.

Results of editing commands: `entities` (new points and curves),
`constraints`, `dimensions` (new ids), `parameters` (created), `texts`,
`removed` (when anything was removed), `made` (the main curves the tool
made, in order) and `status` (as the `sketch` query: `dof`,
`fully_constrained`, `redundant`, `conflicts`). A drawing command's
result also has `inputs`: each point input field with the
point at it as written (`{"start": "p3", "through": null, "end": "p4"}`;
`null` where the command makes no point of its own; a spline's `points`
as a list, and an open spline's `start` and `end` the points at its own
two ends; a centre-mode arc's `end`, a direction, is the end point the
arc made on its side), and with expression coordinates `coordinates`, see [Point
coordinates as expressions](core.md#point-coordinates-as-expressions).

### An upright sketch frame

`sketch.create` with `"upright": true` (and no `frame`) gives the new
sketch the own frame (`frame`) that shows the design upright when the
sketch opens: the application looks along the frame's normal with the
sketch's y axis up, so the frame decides what is up on the screen. Create
Sketch in the application asks for it; scripts and other callers get the
plane's frame unless they ask.

- y, the screen's up: the design's +Z projected onto the plane, when the
  plane's normal is not along Z (the XZ and YZ planes, vertical and
  slanted faces); the design's +Y when it is (the XY plane, top and
  bottom faces).
- The normal stays the plane's, the side the sketch is drawn on, so the
  sketch is not mirrored; x = y × normal. The screen's horizontal stays
  the sketch's x, so Horizontal and Vertical constraints, the grid and
  the dimensions stay horizontal and vertical on the screen.
- The XZ origin plane has no outside, and its own normal (+Y) would show
  it from the view cube's BACK with the design's +X to the left. A new
  upright sketch on it is seen from FRONT instead: its normal is -Y, and
  x = y × normal is +X, still not mirrored. An extrude of such a sketch
  takes -Y (towards the front) as its positive direction; a sketch on XZ
  without `upright` (the plane's own frame) keeps +Y. XY (normal +Z, seen
  from TOP) and YZ (normal +X, seen from RIGHT) need no turn; a face is
  always seen from outside it.
- Results: XY keeps its frame (x = +X, y = +Y). XZ gets x = +X, y = +Z,
  normal -Y (the plane's own frame has y = -Z, normal +Y). YZ gets
  x = +Y, y = +Z (the plane's own x = -Z). A face facing ±X or ±Y gets
  y = +Z whichever way it faces; a top face y = +Y, x = +X, a bottom face
  y = +Y, x = -X.
- The design's axes are taken where the sketch is shown: in the
  coordinates of its component through the occurrence `context` or
  `occurrence` names (else the component's first occurrence).
- The frame is stored only when it differs from the plane's: a sketch on
  XY or a top face has none. The sketch keeps it as any own frame, also
  when its plane moves later. A stored own frame is never replaced by
  this rule: an existing or imported sketch keeps its own (an XZ sketch
  whose stored frame is x = -X, y = +Z, normal +Y opens from BACK, and
  its extrudes keep +Y). The command stays one undo step (`Add Sketch2`).
  `sketch.redefine_plane` with `upright` gives a sketch moved to a new
  plane the same frame, XZ's seen from FRONT too.
- Planes that keep their own frame: a coordinate system and
  a joint origin say their in-plane X and Y themselves, so `upright` is
  not applied on them, by `sketch.create` or `sketch.redefine_plane`: the
  sketch's x, y and normal are the frame's X, Y and Z, and no own frame is
  stored. The upright turn is applied on the origin planes, construction
  planes and faces as above; a developed face's sketch is upright already.
- The application's Look At shows a planar face, an origin plane and a
  construction plane by the same rule (`upright_view`,
  `core/sketch/src/def.rs`), in the design's coordinates.
- A coordinate system's YZ and XZ planes are own frames on it (`frame` in
  the coordinate system's plane coordinates; with `frame`, `upright` does
  nothing): `{"x_axis": [0, 1, 0], "y_axis": [0, 0, 1]}` lies on its YZ
  plane (x along its Y, y along its Z, normal its X), `{"x_axis": [1, 0,
  0], "y_axis": [0, 0, 1]}` on its XZ plane (x along its X, y along its Z,
  normal its -Y, seen from its -Y as the origin's XZ is). Create Sketch
  sends them for a pick of the triad's X or Y line. The sketch follows the
  coordinate system when its references change.

```json
{"cmd": "sketch.create", "plane": "F5", "upright": true,
 "frame": {"origin": [0, 0, 0], "x_axis": [0, 1, 0], "y_axis": [0, 0, 1]}}
```

Tests: `upright_frames_put_the_design_z_up` and
`a_plane_seen_from_a_side_turns_its_normal_there` (`core/sketch/src/def.rs`);
`sketch_coordinate_system_5469_tests.rs` (`core/model-tests/sketch`: a
coordinate system's and a joint origin's frame kept, its YZ and XZ planes
following it), `cli.coordinate_system_sketch_reported` (a reported design)
and `tools/ui-coordinate-system-sketch-test.sh` (the triad's lines).

### A sketch's origin on its plane

A sketch keeps an `origin` chosen on its plane
(`mitcad_sketch::origin::SketchOrigin`, the sketch's definition), so that
mirrors and circular patterns about a face's middle need no construction
point or plane first; left out, the plane's own origin (the design
origin's projection onto a face):

```json
{"cmd": "sketch.create", "plane": {"face": "F2:end(r{c1})", "body": "F2.b0"},
 "origin": "face_center", "upright": true}
```

- `origin`: `"face_center"`, the centre of the planar face the sketch
  lies on (the middle of its outline, `Kernel::face_boundary`, along the
  plane's axes; another component's face is linked as its plane is);
  `{"vertex": "V{…}", "body": "F2.b0"}`, a vertex; `{"edge": "E{…}",
  "body": "F2.b0"}`, a circular edge's centre or a straight edge's middle;
  `{"point": "F7"}`, a construction point. The point is found at every
  evaluation where it is then (a renamed vertex or edge as for other
  references), projected onto the plane along its normal, and becomes the
  origin of the plane's frame; the plane's axes stay. The own frame
  (`frame`, an upright sketch's) and the placement (`placement`: Offset,
  Move X, Move Y, Angle, Flip) then act on that frame, so the sketch's
  axes, which Mirror and Circular Pattern use, run through the chosen
  origin. The sketch's `plane` frame (`SketchOutput::plane`, what a face
  sketch keeps as `placed`) stays the plane's own; `base` and `frame`
  carry the origin.
- Refused, with the reason: `"face_center"` on a plane that is no planar
  face ("only a planar face has a center for the sketch's origin; …"), an
  origin on a cylindrical or conical face (its development sets it), a
  vertex, edge or point with another component's plane (the points are
  found in the sketch's own component; the face's centre can be the
  origin there), a construction feature that is no point, and a feature
  at or after the sketch in the timeline.
- A point that is not found any more fails the sketch: "the vertex chosen
  as the sketch's origin is not found: …" (the face's centre, the edge,
  the construction point likewise), the place painted, the agent's text
  `the sketch's origin: …`.
- `sketch.redefine_plane` takes `origin` too ([Redefine Sketch
  Plane](#redefine-sketch-plane)): an origin as above, or `"plane"` for
  the plane's own. Left out, the sketch keeps its origin on the same
  plane; on another plane the old one is dropped with the old own frame
  and the new plane's origin is chosen anew (give `origin` with `plane`).
  The sketch's own 2D coordinates stay; the features built on it and its
  linked projections follow at the recompute, as for any Redefine Sketch
  Plane. An origin made after the sketch is refused (`Sketch2 cannot take
  its origin from Point1: Point1 comes after Sketch2 in the timeline, …`),
  and one the sketch does not find (`Sketch2 cannot use this plane and
  origin: …`); the document is then unchanged. The result has `origin`
  (null without one). One undo step.
- The design file keeps `origin` in the sketch; a sketch without it reads
  and saves without it.

Code: `core/sketch/src/origin.rs`, `core/model/src/features/sketch.rs`
(`chosen_origin`), `core/model/src/document/sketch_plane.rs`.
Tests: `core/sketch` (`origin::tests`: the forms written and read, the
projection, a face's centre), `core/model-tests/sketch`
(`sketch_origin_3204_tests.rs`, mock kernel: an off-origin face's centre,
a vertex, a circular edge and a construction point at creation,
refusals, the origin changed on the same plane with the extrude following
and the placement after it, chosen anew on another plane, undo and redo,
the design file, an origin not found).

### Redefine Sketch Plane

`sketch.redefine_plane` moves a sketch to another plane or planar face
and places it there: an offset along the plane's normal, a move in the
plane, a rotation about the normal and a flip. The sketch's geometry
keeps its own 2D coordinates; only its frame moves, and the features
built on it (extrudes, revolves, holes, sweeps, …) follow at the
recompute. One undo step, `Redefine Plane of Sketch1`.

```json
{"cmd": "sketch.redefine_plane", "sketch": "F1",
 "plane": {"face": "F2:end(r{c1})", "body": "F2.b0"}, "occurrence": "",
 "offset": "5 mm", "x": 10, "y": "Gap * 2", "angle": "30 deg", "flip": false,
 "upright": true}
```

- `plane`: as `sketch.create` takes it (an origin plane, a construction
  plane `"F5"`, a planar face, a cylindrical or conical face with
  `developed`); left out, the sketch keeps its plane and only its
  placement changes. `occurrence` and `context` are as in `sketch.create`:
  a plane of another component is linked (`plane_link`), from the
  sketch's component. Moved onto another face, the sketch stores the
  face's frame as `placed` ([A face sketch on a tilted
  face](core.md#a-face-sketch-on-a-tilted-face)).
- A plane made by a feature at or after the sketch in the timeline (a
  construction plane, a face of a later feature, of a feature built on the
  sketch itself) is refused with the reason: `Sketch1 cannot lie on a
  plane or face of Plane1: Plane1 comes after Sketch1 in the timeline, and
  a sketch's plane must be made before it`. A plane the sketch does not
  find where it is evaluated (a face that is not planar or is gone) is
  refused too (`Sketch1 cannot use this plane or face: …`, the
  evaluation's reason), unless the sketch failed before (it does not
  solve); so is a plane whose link or feature is not found (`Sketch1
  cannot use this plane: …`). The document is then unchanged.
- On another plane the own frame (`frame`) of the old plane is dropped.
  With `upright` the sketch gets the own frame that shows the design
  upright on the new plane, as Create Sketch's (see [An upright sketch
  frame](#an-upright-sketch-frame)), in the same undo step. The same plane
  again keeps the own frame.
- `offset`, `x`, `y` and `angle` are values (numbers or expressions with
  units, parameters by name): the sketch keeps them as its own parameters
  in `placement` (slots `placement.offset`, `placement.x`, `placement.y`,
  `placement.angle`), so a parameter moves the sketch and a later
  `sketch.redefine_plane` or the parameters table changes them. A value
  left out stays; a plain zero (`0`, `"0 mm"`, an expression without
  parameters that is zero) takes it away with its parameter. `flip` (left
  out: kept) turns the sketch over.
- The placement acts on the base frame (the plane's frame, from the
  chosen `origin`, with the own frame): the origin moves by `x` and `y`
  along the base's x and y axes and by `offset` along its normal; the
  axes then turn by `angle` counter-clockwise about the normal; a flip
  then reverses the y axis, and with it the normal, keeping the x axis. A
  sketch without placement keeps none in the file.
- `origin`: the origin chosen on the plane, or `"plane"`; see [A sketch's
  origin on its plane](#a-sketchs-origin-on-its-plane).
- Linked projections and section curves (Project, Intersect) follow their
  sources from the new plane at the recompute; those that cannot say so
  in the sketch's `warnings` (and in the result's). Projections that are
  not linked keep their geometry in the sketch's coordinates.
- The result: `uid`, `name`, `plane`, `plane_link`, `placement` (the
  parameters by name, null without one), `plane_changed`, `label`,
  `parameters` (those made), `warnings` (the sketch's), `frame` (the
  sketch's frame after the move, when it evaluated) and `origin` (null without one);
  `failed_features` names the later features the move breaks.
- The `sketch` query's `frame` is the placed frame. Reorient Design turns
  the base frame and keeps the placement.

Code: `core/model` (`sketch::placement`, `document::sketch_plane`).
Tests: `core/model-tests/sketch` (`sketch_plane_tests`: a plane change
with the extrude following and one undo step, the offset, move and
rotation as expressions and parameters changed again and taken away, a
flip, a face and a construction plane, a later plane and a face that
cannot take it refused, upright, the design file), `core/model`
(`sketch::placement`, `document::sketch_plane`),
`tools/ui-sketch-redefine-plane-test.sh`.

### Sketches on round faces

A sketch can lie on the side of a cylinder or a cone instead of a plane
(code: `core/model-base/src/developed.rs`, the map;
`core/model/src/features/developed.rs`, its evaluation and features;
`Kernel::wrapped_curves`). It is a normal 2D sketch for the solver, its
tools, constraints and dimensions; its coordinates are the face's
*developed* coordinates:

- **A cylinder:** x is the length around the face at its radius (the arc
  length), y the distance along its axis. A line along y is a line along
  the face, a line along x a circle (an arc) around it, a slanted line a
  helix; lengths and angles on the face are the sketch's.
- **A cone:** its development, the cone unrolled flat about its apex
  (lengths and angles on the face are the sketch's): y runs along the
  generator under the sketch's origin, the apex lies on the sketch's y
  axis, a line through the apex is a generator and an arc about it a
  circle around the cone.

`plane` in `sketch.create` (and `sketch.redefine_plane`) takes
`{"face": "F2:side(c1)", "body": "F2.b0", "developed": {"angle": 0.5}}`
(`body` optional, `angle` radians, default 0) for a cylindrical or conical
face of the bodies before the sketch (faces that are general cones and
cylinders: [Surface Loft to a point from curves or edges; sketches on
general cones and
cylinders](sweeps-surfaces.md#sketches-on-general-cones-and-cylinders)):

- **Where the sketch lies** is found again from the face at every
  evaluation, so it follows the face's radius, length, place and angle as
  a sketch on a planar face follows its face. The sketch's y axis runs
  along the face's axis, counted towards the design's +Z (else +Y, else
  +X, as Emboss's Along Axis counts); its origin is at the face's low end
  along that direction (a cone's at its other end when the low end is
  the apex), at `angle` about the axis from the reference direction
  across it (the design's X axis across the axis, else its Y axis),
  turned right-handed about the sketch's y axis. Its x axis runs to the
  right as the face is seen from outside the material (from the axis for
  a bore's wall), so a text reads the right way on the face.
- `upright` is ignored (the sketch is upright on the face); a `frame`, a
  `placement` (`offset`, `x`, `y`, `angle`, `flip`), an `origin` and a
  plane of another component (`occurrence`) are refused; a developed
  plane takes no `placed` frame. A face that is neither cylindrical nor conical fails the
  sketch, its place the face.
- The `sketch` query has `surface` (null on a plane): `kind`
  (`cylinder`, `cone`), `axis` (`origin`, `direction`: a cylinder's at
  the sketch's y = 0 and along its y axis, a cone's at its apex where its
  radius grows), `radius` (a cone's at the sketch's origin), `half_angle`
  and `apex` (a cone), `internal` (the material outside: a bore's wall)
  and `frame`, the *carrier plane*: the sketch's frame (the query's
  `frame` too) is a plane parallel to the axis through the sketch's
  origin, the face's outward normal its normal; a sketch point is wrapped
  from it onto the face as Emboss wraps a sketch
  ([emboss](sweeps-surfaces.md#emboss)). The `profiles` query's regions
  and the sketch's own geometry are in these flat coordinates. The
  `sketch_surface` query maps sketch points onto the face and back
  ([Sketch queries](#sketch-queries)).
- **Projections** (`sketch.project`, linked or not) of edges and faces
  are their developments in the sketch: each point of the curve goes to
  the sketch point of the face's point nearest to it (the angle followed
  along the curve). A circle around a cylinder's axis, a helix on it and
  a line along it are lines; other curves are B-splines through their
  points (within 1e-7 of the radius); a point a point.
- **Body geometry** (`plane_geometry`): the face is the sketch's plane.
  The edges and vertices on it (within 1e-5 of the body's size: its end
  circles, straight edges along it) are listed as in the plane, as the
  developments `sketch.project` makes of them; with `out_of_plane` the
  others are listed developed too, with their heights above the face
  ([Out of the plane](sketch-projections.md#out-of-the-plane)). An edge
  or vertex with a point on a cylinder's axis has no development and is
  left out. `sketch.project` adds the developments themselves
  (`Document::push_projections`), which the evaluation then follows.

**Features of the sketch:**

- **Extrude** raises a developed sketch's profiles out of the material by
  its distance along the face's normals, or sinks them into it with
  `flip` or a negative distance, as Emboss wraps them
  (`Kernel::wrapped_emboss`; faces named as an emboss's: `side(<segment>)`,
  `start(<region>)` on the face, `end(<region>)`): a distance extent
  from the face (its `taper` tilting the walls from the normals as an
  emboss's `taper_angle` does), with its operation (`join`, `cut`,
  `new_body`, ...). Join and Cut work on their bodies as a planar
  sketch's do: `participants` (the bodies of its own component; all of
  them when empty), and a Cut's `cut_scope` (the targets it cuts, in
  other components too, [Assembly scope for Extrude
  Cut](solid-features.md#assembly-scope-for-extrude-cut)) when it has
  one; a Join's or a New Body's dormant `cut_scope` does nothing. Thin
  walls (`an extrusion of a sketch on a curved face has no thin walls`),
  `wrap`, `direction` and another start are refused, each in its own
  words.
- **Emboss** without a `face` raises or sinks them on the sketch's face
  ([Emboss on a sketch on a curved face](sweeps-surfaces.md#emboss-on-a-sketch-on-a-curved-face)).
- **Split Face** with the sketch's curves (`"tool": {"sketch": "F3",
  "curves": ["c5"]}`; every curve but construction curves when the
  list is empty) splits the face along them: each curve is laid onto the
  face and ruled a little along its normals both ways
  (`Kernel::wrapped_curves`, a surface body of bands
  `<feature>:band(<curve>)`), which cuts the face. A line once around a
  cylinder is a closed ring; open curves must cross the face. A
  `direction` is refused. A closed region across the face's seam (where
  its surface closes) is one face: the split's pieces on either side of
  the seam are joined again (`geometry::split_faces`, for every tool),
  unless a cut runs along the seam.
- **Paths** (Sweep, Pipe, a sweep's guide rail, Helix, ...) and curves of
  the sketch taken into other sketches (`sketch.project` of a sketch's
  curve or point) are the curves on the face: lines along a cylinder's
  axis or a cone's generator, circles and arcs around the axis, helices,
  and B-splines through the points of other curves (within 1e-7 of the
  radius).
- Other features that take a sketch's profiles (Revolve, Sweep's
  profile, Loft, Patch, Hole, ...) and those that grow from its curves in
  their plane (ribs, webs, thin walls, surface extrusions) refuse a
  developed sketch: its profiles and curves lie in no plane.

### Where a repeated sketch was made

A component placed several times has one set of sketches, which the
application draws at one of its occurrences: where the sketch was made
(app/COMMANDS.md "A finished sketch stays where it was made"). A sketch
whose plane or projections use another component's geometry finds that
occurrence through its links (the timeline's `geometry_links`). For a
sketch without links (on an origin plane, on its own component's face)
the model keeps it, as display state saved with the design:

```json
{"cmd": "set_sketch_place", "sketch": "F4", "occurrence": "O2"}
```

- `sketch`: a sketch of either kind (`sketch`, `spatial_sketch`).
- `occurrence`: the occurrence path from the root (`O2`, `O1/O4`, as
  `set_isolation` names occurrences) that leads to the sketch's
  component, each occurrence placed in the one before it; empty or left
  out: none kept. A root's sketch takes only an empty one.
- An undo step `Place Sketch4` that recomputes nothing, unless nothing
  changes. The application sends it at Finish Sketch before the edit's
  steps are merged (`merge_undo`), so it is part of the edit's one step.
- Refused: a sketch that is not there, a feature that is no sketch, a
  path that is not one (`Bolt:2`) or does not lead to the sketch's
  component. Answer `{}`.
- The `timeline` gives the place kept as the sketch's `place` (`"O2"`)
  while the path is still in the design and leads to the sketch's
  component (an occurrence deleted: none, again after Undo). The file has
  it under `display` as `sketch_places` (`{"F4": "O2"}`); a design without
  it keeps none.
- The place follows the sketch's component through Make Unique, Reparent
  Occurrence and Move Features into a Component ([Component links in
  copies and moves](assemblies.md#component-links-in-copies-and-moves)).

Code: `core/model/src/document/sketch_places.rs`,
`core/model-api/src/sketch_places.rs`.
Tests: `core/model-tests/api/src/sketch_place_4478_tests.rs`,
`core/model-tests/assembly/src/sketch_places_follow_6523_tests.rs`.

### Sketch texts and QR codes

A sketch text (`sketch.add_text`, `sketch.edit_text`) and a QR code (a
text with `code`, `sketch.add_code`, `sketch.edit_code`) are kept in the
sketch's `texts` (see the sketch definition) and laid out at every solve;
their glyph contours bound profiles, but they are no sketch geometry:
Trim, Offset and the other sketch tools do not take them until
`sketch.explode_text` turns them into curves ([Explode
Text](#explode-text)). A text's place moves with `sketch.move`'s `texts`
([Moving and copying texts](#moving-and-copying-texts)).

#### Text numbers as parameters

A sketch text's height, the x and y of its anchor (`at`), its angle and
its character spacing take a parameter's name or an expression of
parameters, and the text follows it: `sketch.add_text`'s `height`,
`angle`, `spacing` and each of `at`'s two coordinates, and the same in
`sketch.edit_text`, are a number (mm, radians, percent) or a text
(`"height": "TextH"`, `"at": [0, "Width / 2 + 3 mm"]`, `"angle": "30 deg"`).
`sketch.add_code` and `sketch.edit_code` take `module` (the module size,
the code's `height`) and `at` (the corner of its modules) so too ([QR
codes](#qr-codes)). So do `line_spacing` (mm), `width_scale`
(a plain number, percent) and `frame_margin` (mm) do too (slots
`texts[t9].line_spacing`, `texts[t9].width_scale`,
`texts[t9].frame_margin`); a negative line spacing or frame margin and a
width scale of 0 % or less are refused in words.

- A parameter's name makes the number follow that parameter; an
  expression of parameters becomes the sketch's own parameter of the
  number (slot `texts[t9].height`, `texts[t9].x`, `texts[t9].y`,
  `texts[t9].angle`, `texts[t9].spacing`; comment `Sketch1 t9 height`), or
  changes the expression of the own one the number has. The spacing's
  parameter is a plain number (percent), the angle's an angle, the others
  lengths. The sketch definition keeps them as `text_numbers`
  (`[{"text": "t9", "of": "height", "value": "TextH"}]`, the value a
  parameter's name in the file); a sketch without `text_numbers` keeps
  its texts' plain numbers.
- A plain number, as a number or typed as text (`5`, `"5 mm"`, `"7,5"`,
  `"30 deg"`), is the text's own: no parameter, and one given for a
  number that follows a parameter replaces the formula.
- The text's own `height`, `at`, `angle` and `spacing` keep the last
  values; the sketch is laid out with the parameters' values at every
  evaluation, so a changed parameter lays the text out again at its new
  size and place, and what uses its profiles (an extrude, an emboss)
  follows. A value a text cannot have is refused in words, at the command
  or when a changed parameter gives it: a height not greater than zero, a
  spacing of -100 % or less, a number that is not finite.
- The place (x, y and angle) is that of a text without a frame or a path:
  a text in a frame or along a path follows its frame or path, and a path
  given in `sketch.edit_text` drops the place's parameters.
- The `angle` of `sketch.edit_text` turns the frame of a text in a frame:
  its rectangle turns about its corner (`frame`'s first point), as `sketch.move`'s `rotate` about that corner does, so that the
  text runs at the angle; the frame's size and its other constraints stay.
  Where a driving angle dimension between a side of the frame and a line
  that is no side of it holds the direction, that dimension's value
  changes, to an expression where the angle is one (`Slope`, or
  `90 deg - (Slope)` where the dimension measures from another direction),
  and the frame follows it. Without such a dimension an expression is read once
  and not kept. A frame that other constraints or dimensions hold is
  refused, `the text's frame cannot turn to this angle: other constraints
  or dimensions of the sketch hold it`, and nothing changes.
- A move of the text (`sketch.move`'s `texts`, which a drag of the text
  sends) leaves the coordinates and the angle that follow parameters
  where the parameters put them and moves the others. A copy (Move/Copy's
  Create Copy, the clipboard) has the numbers the text has at the copy.
- The `sketch` query's `texts` give the values the parameters give and
  `numbers`: per number that follows a parameter, its `parameter` name,
  `expression`, and `own` (the sketch's own parameter), as `value` tells
  of a text parameter (`{"height": {"parameter": "TextH", "expression":
  "4 mm", "own": false}}`).

The application's Edit Text sends Height, Angle, Position X and Y and
Character Spacing (%) as their expressions and shows a number that follows
a parameter by its formula; Edit QR Code does so for Module Size and
Position; the Text tool's panel (`sketch.place_text` in the application)
sends the same in one `sketch.add_text`. Edit Text shows the Angle of a
text in a frame as the frame's direction and sends it only when it was
changed. A drag of a text
whose Position X or Y is a formula leaves it there, and the hint names the
formula.

Code: `core/sketch/src/text_numbers.rs` (`TextNumber`, `TextNumberKind`,
`SketchDef::apply_text_numbers`, `SketchDef::refresh_text_numbers`,
`SketchEdit::set_text_number`), `core/sketch/src/text_move.rs`
(`move_texts`, `turn_text_frame`), `core/model/src/features/sketch.rs` (the evaluation),
`core/model-api/src/sketch.rs` (`AddText`, `EditText`, `EditCode`, the
`sketch` query's texts), `app/commands/SketchCommands.cpp` (Edit Text,
Edit QR Code, `insertChangedPosition`, `setPosition`),
`app/sketch/SketchPlaces.cpp` (`positionAsExpressions`),
`app/sketch/DrawTools.cpp` (`TextTool::confirm`).
Tests: `core/sketch/src/text_numbers_4328_tests.rs`,
`core/model-tests/sketch-text/src/sketch_text_frame_angle_6990_tests.rs`
(the angle of a text in a frame),
`core/model-tests/files-designs/src/sketch_text_numbers_reported_4328_tests.rs`
(a text whose height and anchor follow parameters, then the parameters
change; Edit Text's angle and spacing; a move; the design file; and a
reported design with a parameter in Height and Position Y and its text
parameter), `tools/ui-sketch-text-formula-test.sh`.

#### QR codes

`sketch.add_code` takes its `module` (the module size) and each of `at`'s
two coordinates (the lower left corner of its modules) as a number (mm) or
as a parameter's name or an expression of parameters, as
`sketch.edit_code` does ([Text numbers as
parameters](#text-numbers-as-parameters)):

```json
{"cmd": "sketch.add_code", "sketch": "F1", "text": "MC",
 "module": "QrM", "at": ["QrX", "QrX + 3 mm"]}
```

- A parameter's name makes the code follow that parameter; an expression
  becomes the sketch's own parameter of the number (slot
  `texts[t9].height` for the module size, `texts[t9].x`, `texts[t9].y`),
  kept in the sketch's `text_numbers`. A changed parameter changes the
  code's size and place at the next evaluation; the `sketch` query's
  `numbers` tell them, so Edit QR Code shows the formula again.
- The code is checked with the values the expressions give at the
  command: a content the code cannot hold or a module size not greater
  than zero is refused in words.
- A plain number, as a number or typed as text (`0.5`, `"0.5 mm"`), is the
  code's own; `module` left out is 1 mm and `at` left out [0, 0]. `angle`
  is a plain number (radians).

The application's QR Code tool sends Module Size, Corner X and Corner Y as
their expressions (`addQrCode` in `app/commands/SketchCommands.cpp`); an
empty or invalid corner is 0.

A 3D sketch's text (`sketch3d.add_text`) takes plain numbers: the 3D
Sketch Palette's Text Height is a plain field without the fx button that
evaluates what is typed once, its place is a click, and a 3D sketch has
no command that edits a text, so there is no panel where a kept formula
would show again.

Code: `core/model-api/src/sketch.rs` (`AddCode`).
Tests: `core/model-tests/sketch-text/src/sketch_code_numbers_4390_tests.rs`
(a QR code whose module size and corner follow user parameters, then the
parameters change; plain numbers; the design file),
`tools/ui-sketch-text-formula-test.sh` (the QR Code tool with `QrM` in
Module Size and `QrX` and `QrX + 3 mm` in Corner X and Y; Edit QR Code
shows them).

#### Text on a path across the curve

A text on a path (`path` of a sketch definition's `texts`,
`sketch.add_text` and `sketch.edit_text`) can be placed across its curve
at four heights, so that the curve runs through the middle of the text,
as a part number centered on a part's centerline:

```json
{"cmd": "sketch.edit_text", "sketch": "F1", "id": "t1",
 "path": {"curve": "c3", "valign": "middle"}}
```

`path` is `{"curve", "valign", "above", "fit"}` (`curve` required; `fit`,
default false, spreads the text over the whole length of the curve).
`path.valign` says which height of the text's one row is on the curve:

- `baseline`: its baseline, the text on the curve's left side (in the
  curve's direction), as `above: true`;
- `top`: hanging from its top on the curve's right side, the capitals'
  top with `cap_height`, else the font's ascender, as `above: false`
  (never the outlines' highest point of `ink_top`, so imported texts keep
  their place);
- `middle`: the middle between that top and its bottom on the curve, so
  the text is centered on it;
- `bottom`: its bottom on the curve, the baseline with `cap_height`, else
  the font's descender.

The heights are measured for the single row a text on a path lays out (its
lines one after the other). They work with `fit`, `align` (placed from the
curve's start, a circle's `start_angle`), closed curves and the flips:
`flip_y` mirrors the text across the curve, so a middle text stays centered
on it, and a top or bottom text keeps that height on the curve on its
other side.

Without `path.valign`, `above` decides (`true`, the default, the
baseline; `false` the top; `TextPath::on_curve`). With it, `path.valign`
wins and `above` is not written. The text's own `valign` applies to a text
without a path and is ignored on one (a framed text moved onto a path
keeps its `valign: top`, and the path places it). The `.f3d` import writes
`above: false` only. In the Edit Text panel Vertical Alignment is shown
also while a path is picked, and then edits `path.valign` (the choice
filled from it, else from `above`). `sketch3d.add_text` has no path.

A text on a path with `path.valign: middle` extrudes as it is drawn: on a
construction line and on a construction arc, with and without
`cap_height`, its extruded letters are valid solids of the volume of the
same text without a path (`align: center`, `valign: middle`). With
`cap_height` the row on the curve is the capitals' top (the top of an A,
as the sketch measures the font's capital height) down to the baseline,
so an A is centered on the curve exactly, and across an arc reaches as
far inside it as outside. Capitals that end lower than the A (H and I of
the bundled font, 1462 of its 2048 units against 1468) start at the row's
bottom as the A does and end that much lower: 10 mm high, from -5 to
4.9591 mm across the curve.

A script's body box corners `"min"` and `"max"` (the `expect` of a body,
the body branch of `check` in `core/model-api/src/script.rs`) take `null`
for a coordinate that is not checked; the others are checked with the
relative `"tolerance"`, and a failure writes the unchecked ones as `any`.
A text's extent across a line along x, whatever its extent along it:

```json
{"expect": {"body": "F10.b0", "min": [null, -5, null], "max": [null, 5, null], "tolerance": 1e-5}}
```

Code: `TextPath::on_curve` (`core/sketch/src/lib.rs`), the path branch of
`placements` (`core/sketch/src/text.rs`), the MCP schema's `text_path`
(`core/mcp/src/schemas/sketch.rs`), `addEditText`
(`app/commands/SketchCommands.cpp`).
Tests: `text_path_valign_5231_tests`
(`core/sketch`), `cli.sketch_text_path_middle_extrude_5260`
(`tools/cli/tests/sketch_text_path_middle_extrude_5260.json`, the real
kernel) and `script_box_axes_5260_tests` (`core/model-tests/api`).

#### Explode Text

The outline pieces of a text or QR code are straight lines and quadratic
or cubic Bézier curves; each is exactly a sketch `line` or a `spline` of
degree 2 or 3 by its control points with the default clamped knots on
[0, 1], so the DXF export ([Texts in exported
files](#texts-in-exported-files)) and Explode Text lose nothing. The
mapping is one (`core/sketch/src/text_explode.rs`, `piece`).
`sketch.explode_text` replaces a text by plain sketch curves where it is
laid out at the command:

- One `line` per straight piece and one `spline` per Bézier piece (its
  control points as points). The pieces of a contour share their end
  points, so each contour stays a closed chain and the same profile
  regions come out (the same areas). The curves are unconstrained and
  not construction. A text's frame rectangle or path curve stays as it
  is. A contour whose pieces do not join (the sketch's "not closed"
  warning) is left out, with a warning.
- A text that follows a text parameter is exploded with its current
  string; the parameter stays in the design (only the text's link to it
  goes).
- One undo step `Explode Text in Sketch1` and a work step `explode_text`
  ([work steps](#the-work-steps-of-a-sketch)). The app logs `Exploded
  text t2 in Sketch1: 46 curves`.
- **Later features keep working.** The names later features use for the
  text's pieces are rewritten to the new curves' ids, as the 3D sketch
  conversion rewrites later features' paths: a profile region whose key
  names the text's contours (`r{t5.g2.c0}`, in a feature's profile of
  this sketch) takes the key of the region with the same area and centre
  after the explode; the faces, edges and vertices of the features that
  sweep the sketch's profiles take the new segments (`F3:side(t5.g2.c0)`
  becomes `F3:side(c12[c11,c13])`, `F3:end(r{t5.g2.c0})` the new region's
  cap; names in keys, a fillet's edge, the same way). A side face
  numbered `#k` among the pieces of one contour (the pieces of a split
  face are numbered in geometric order) takes the piece whose middle it
  passes nearest to, on the bodies before the explode. A face without
  `#k` means every piece: in a list (a fillet's `edges`) it becomes every
  piece's, and an edge numbered `#k` between such faces is the k-th
  piece's, in the order the old loop ran. The source of a later sketch's
  projection follows the same way. The result's `rewritten` lists
  the features changed; the rewrite is part of the one undo step.
- A name that cannot be mapped stays as it was and is a warning, as for
  the other sketch edits that change the name of a region a later feature
  uses: `Fillet2 uses the edge E{…}, whose name changes: check it`;
  nothing is refused for it.
- Refused in words for a text that does not exist or has no outlines (a
  text of spaces).

A stencil font needs no bridges; with another font, lines drawn across an
exploded text and trimmed (or a text left whole with bridges drawn over
it) split its letters into separate profiles.

Code: `core/sketch/src/text_explode.rs` (`SketchEdit::explode_text`,
`outline_pieces`), `core/model-commands/src/document/sketch_explode_text.rs`
(`Document::explode_sketch_text`, the rewrite).
Tests: `core.model.sketch-text`
(`core/model-tests/sketch-text/src/sketch_explode_text_2163_tests.rs`), the
rewrite's own in `core.model`.

### Texts in exported files

**A sketch's DXF.** `export_sketch` writes each text's and QR code's
outlines with the sketch's curves: every piece a LINE or a SPLINE (degree
2 or 3) on the layer `0`, so a cutting file has the letters and Insert
DXF (`sketch.import_dxf`) reads them back as curves. `entities` counts
them; a sketch that holds only a text is a drawing of its outlines
(`core/model/src/exchange.rs`, `export_sketch_dxf`).

**Full-width text in a sheet's PDF.** `export_drawing`, `export_cut_sheet`
and every other writer of a sheet's PDF (`mitcad_model_drawing::pdf::write`)
write a full-width character (`sheet::is_wide`: Hangul syllables and
leading jamo, the compatibility jamo, kana, CJK ideographs, CJK symbols
and punctuation, the full-width forms; all in the Basic Multilingual
Plane) in a Type 0 font of one of Adobe's character collections, through
its predefined Unicode CMap, not embedded: `/F2` HYGoThic-Medium,
`UniKS-UCS2-H`, Adobe-Korea1 when the text has Hangul; else `/F3`
HeiseiKakuGo-W5, `UniJIS-UCS2-H`, Adobe-Japan1 when it has kana; else
`/F4` STSong-Light, `UniGB-UCS2-H`, Adobe-GB1. Every glyph is one em wide
(`/DW 1000`). The text's other characters are in Helvetica (`/F1`,
WinAnsi, `?` for what it lacks), the text switching fonts between its
runs within one `BT … ET`; a text without full-width characters is
written in Helvetica alone, and a PDF without them has no other font.
The fonts' objects (a Type 0 font, its CIDFont and its descriptor, three
each) follow the shadings', each page naming those the document uses.
The document's `/Title` beyond Latin-1 is UTF-16BE with its byte order
mark. `sheet::text_width` counts a full-width character as one em, so a
title block field, a table cell or a note's frame fits a Korean text as
it is written. The SVG keeps every text and names `sans-serif` last
among its fonts.

**Text fonts in DXF and DWG files.** `export_drawing` to `.dxf` and
`.dwg`, and every other writer of a `mitcad_dxf::Drawing`
(`mitcad_dxf::write_string`, `mitcad_dwg::write::drawing`: sketch and
Flat Pattern DXF too) write characters beyond Latin-1 as `\U+XXXX` and
name a font by the text's script (`mitcad_dxf::TextStyle::of`: Korean
when a text has Hangul, else Japanese when it has kana, else Chinese when
it has other full-width characters), so that a receiving program draws
them (the style `Standard`'s shape font `txt` has no Hangul):

| Text with | Style | Font file |
|-----------|-------|-----------|
| Hangul | `Korean` | `malgun.ttf` (Malgun Gothic) |
| kana, no Hangul | `Japanese` | `msgothic.ttc` (MS Gothic) |
| other full-width characters only (ideographs, CJK punctuation, full-width forms) | `Chinese` | `simsun.ttc` (SimSun) |
| none of these | `Standard` | `txt` |

The STYLE table lists `Standard` and then only the styles the drawing's
texts use (`TextStyle::of_drawing`); a TEXT in another style than
`Standard` carries its name in group 7, and a drawing of Latin texts names
`Standard` alone. The DWG writer lists the same styles (handles after the
layers', before the entities') and points each TEXT to its style; a text
of several lines keeps its style on every line. R12 DXF names the same
fonts. `mitcad_dxf::check_r2000` refuses a TEXT whose group 7 names a
style the STYLE table does not have; the `.dwg` reader reads text styles
(`objects::Kind::Style`) and a TEXT's style handle
(`EntityData::Text::style`). The user guide's "Text fonts in DXF and DWG
files" and "KS drawings and Korean text" (in `user-guide.ko.md` too) name
the fonts.

Tests: `core/model-drawing/src/pdf.rs`
(`latin_texts_are_written_as_before_in_helvetica_alone`,
`hangul_is_written_in_the_korean_font_and_latin_in_helvetica`,
`a_title_beyond_latin_1_is_utf_16`) and `hangul_ks_tests.rs` (the widths,
a Korean title fitted to its cell and a long one cut by whole
syllables); `core/dxf` (`fonts.rs`: the script of a text and the styles a
drawing lists; `tests/files/r2000_check.rs`
`a_hangul_text_names_a_font_with_hangul_and_latin_texts_keep_txt`: the
R2000 check, group 7, the Latin drawing, R12), `core/dwg` (`write.rs`
`a_hangul_text_names_a_font_with_hangul_and_latin_texts_keep_txt`) and
`core/model-drawing` `hangul_export_tests.rs`
(`a_korean_note_names_a_font_with_hangul_in_the_dxf_and_dwg`: a sheet
with a Korean note and Latin notes through both files;
`every_full_width_character_takes_an_east_asian_font`: each character
`sheet::is_wide` writes full width names an East Asian font).

| Command | Fields | Notes |
|---|---|---|
| `sketch.create` | `plane` (default `xy`; `xz`, `yz`, a construction plane `"F5"`, a planar face `{"face": …, "body": …}` (`body` optional; `placed`, a frame carried with the face, may be given, see [A face sketch on a tilted face](core.md#a-face-sketch-on-a-tilted-face)) or a cylindrical or conical face `{"face": …, "body": …, "developed": {"angle": …}}`, see [Sketches on round faces](#sketches-on-round-faces)), `frame` (its own frame on the plane), `name` (optional; default the next `Sketch<n>`), `occurrence` and `context` (optional: a plane of another component, linked as `plane_link`, see [Geometry of other components](sketch-projections.md#geometry-of-other-components)), `upright` (default false; without `frame`: the frame that shows the design upright, see [An upright sketch frame](#an-upright-sketch-frame)), `origin` (optional: `"face_center"`, a vertex, an edge's centre or middle, or a construction point, see [A sketch's origin on its plane](#a-sketchs-origin-on-its-plane)), `project_face` (default false: on a planar face, its outline projected into the sketch, linked, in the same undo step; see [The face's outline in a sketch on a face](sketch-projections.md#the-faces-outline-in-a-sketch-on-a-face)), `project_face_construction` (default false: with `project_face`, the outline's curves are construction geometry, bounding no profile; see [The face's outline as construction geometry](sketch-projections.md#the-faces-outline-as-construction-geometry)) | adds a planar sketch at the timeline marker; one undo step `Add Sketch2`; result `uid`, `name`; with `project_face`, `projected` (the outline's entities) or `warnings` (why it was not projected); refusals of a plane or an origin as in [A sketch's origin on its plane](#a-sketchs-origin-on-its-plane) and [Sketches on round faces](#sketches-on-round-faces) |
| `sketch.redefine_plane` | `plane` (optional, as `sketch.create`; left out: the sketch keeps its plane), `occurrence`, `context` (as `sketch.create`), `offset`, `x`, `y`, `angle` (values: numbers or expressions, kept as the sketch's own parameters; left out: kept, a plain zero: none), `flip` (left out: kept), `upright` (on a new plane: the upright frame), `origin` (as `sketch.create`, or `"plane"` for the plane's own; left out: kept on the same plane, dropped on another) | the sketch moved to another plane or face and placed there, its 2D coordinates kept; a plane or origin made at or after the sketch, or one the sketch does not find, is refused and the document is unchanged; result `uid`, `name`, `plane`, `plane_link`, `placement`, `plane_changed`, `label`, `parameters`, `warnings`, `frame`, `origin`, and `failed_features`; one undo step `Redefine Plane of Sketch1` (see [Redefine Sketch Plane](#redefine-sketch-plane)) |
| `set_sketch_place` | `sketch` (a sketch of either kind, `sketch` or `spatial_sketch`), `occurrence` (the occurrence path from the root to the sketch's component, `O2`, `O1/O4`; empty or left out: none kept) | keeps the occurrence a sketch of a component placed several times was made at, display state saved with the design; an undo step `Place Sketch4` that recomputes nothing (none when nothing changes); refused for a sketch that is not there, a feature that is no sketch, or a path that is not one or does not lead to the sketch's component; answer `{}` (see [Where a repeated sketch was made](#where-a-repeated-sketch-was-made)) |
| `sketch.add_text` | `text` (may be left out with `value`), `height` (required), `at` (or `frame`; `at` is a position [x, y] only: a text has no point there), `angle`, `spacing` (percent) — `height`, `angle`, `spacing` and each coordinate of `at` a number or a parameter's name or an expression the text follows (see [Text numbers as parameters](#text-numbers-as-parameters)) — `font`, `bold`, `italic`, `align` (`left`, `center`, `right`), `valign` (`baseline`, `bottom`, `middle`, `top`), `frame` (three point ids, or `{"corner": [x, y], "diagonal": [x, y]}`: a new construction rectangle, turned by `angle`), `path` (`{"curve", "valign", "above", "fit"}`, see [Text on a path across the curve](#text-on-a-path-across-the-curve)), `flip_x`, `flip_y`, `cap_height`, `wrap`, `line_spacing` (mm), `width_scale` (percent, default 100) and `frame_margin` (mm) — each a number or a parameter or expression the text follows —, `fit_frame`, `pen_align`, `ink_top`, `no_kerning`, `glyphs` (stored outlines, see the sketch definition's `texts`), `font_file` (a font file's path instead of `font`: the file's family becomes `font`, its outlines of the text are stored; a file that cannot be read or is not a font is refused), `value` (a text parameter's name or a text expression the text follows, [Text parameters](parameters.md#text-parameters)) | a text whose glyphs bound profiles; result `texts` [its id]; undo step `Add Text to Sketch1`; see [Sketch texts and QR codes](#sketch-texts-and-qr-codes) |
| `sketch.edit_text` | `id`, and any of `text`, `at`, `height`, `angle`, `spacing` (each a number, or a parameter or expression the text follows; a number replaces one; the `angle` of a text in a frame turns the frame, [Text numbers as parameters](#text-numbers-as-parameters)), `font`, `bold`, `italic`, `align`, `valign`, `path` (the whole path, with its `valign`; a path given drops the place's parameters), `flip_x`, `flip_y`, `cap_height`, `wrap`, `line_spacing`, `width_scale`, `frame_margin` (each a number or a parameter or expression the text follows), `fit_frame`, `pen_align`, `ink_top`, `no_kerning`, `font_file` (a font file's path; `""` leaves the file for `font`), `value` (a text parameter's name or a text expression the text follows; `""` stops it following one and keeps its string, [Text parameters](parameters.md#text-parameters)) | the fields left out stay; a new `text`, `font`, `bold` or `italic` drops the text's stored `glyphs`; for a text in a font file it stores the file's outlines again (refused when the file is not there, or when its path came with the design and no `font_file` is given), and another `font` leaves the file; see [Sketch texts and QR codes](#sketch-texts-and-qr-codes) |
| `sketch.add_code` | `text` (the content), `at` (the lower left corner of its modules, default [0, 0]), `module` (the module size, mm, default 1) — `module` and each coordinate of `at` a number or a parameter's name or an expression the code follows — `angle` (radians, a number), `kind` (`qr`), `ecc` (`L`, `M` default, `Q`, `H`) | a text with `code` (see the sketch definition's `texts`), `texts` [its id]; undo step `Add QR Code to Sketch1`; a content no QR code holds (too long for the level) or a module size not greater than zero (with the values the expressions give) is refused in words; see [QR codes](#qr-codes) |
| `sketch.edit_code` | `id` (`t5`), and any of `text`, `at`, `module` (`at` and `module` as in `sketch.add_code`; a number replaces a parameter), `angle`, `ecc` | undo step `Edit QR Code in Sketch1`; refused as `sketch.add_code` |
| `sketch.explode_text` | `text` (`t5`: a text or a QR code) | the text becomes plain, unconstrained, not construction lines and splines (degree 2 or 3, by their control points) where it is laid out at the command, the pieces of each contour sharing their end points; its frame or path curve stays; later features' names of its pieces rewritten to the new curves (a name that cannot be mapped is a warning); result: the editing commands' fields (`entities`, `removed`: the text), `made` (the new curves in order: contour by contour, piece by piece), `rewritten` (`{"uid", "name"}` of each feature changed), `warnings`; undo step `Explode Text in Sketch1`; refused in words for a text that does not exist or has no outlines; see [Explode Text](#explode-text) |
| `sketch.add_rectangle` | `corner` [x, y] (a position only: the corner is a new fixed point; `sketch.rectangle` takes point ids), `width`, `height` (values) | a dimensioned rectangle: fixed first corner, horizontal and vertical constraints, `width` and `height` dimensions; result also `curves`, `region` |
| `sketch.add_circle` | `center` [x, y] (a position only: the centre is a new fixed point; `sketch.circle` takes a point id), `diameter` (value) | fixed centre and a diameter dimension; result also `curves`, `region` |
| `sketch.add_point` | `at` [x, y] (a position: the new point; its coordinates may be expressions, see [Point coordinates as expressions](core.md#point-coordinates-as-expressions)), `fixed` (default false) | |
| `sketch.add_line` | `start`, `end` (point inputs), `construction`, `centerline`; `mode` (optional): `two_point` (the default: `start`, `end`) or `midpoint` (`center`, `end`: the line runs through `center` to `end` and as far on the other side) | `midpoint` makes a point at `center` (or takes the existing point given) and holds it at the line's middle with a `midpoint` constraint, see [Midpoint lines and normal arcs](#midpoint-lines-and-normal-arcs); `made`: the line |
| `sketch.rectangle` | `mode`: `two_point` (`a`, `b` corners), `three_point` (side `a`–`b`, `c` on the opposite side: a position [x, y] only), `center` (`center`, `corner`); `a`, `b`, `center` and `corner` are point inputs (an existing point is that corner, or the centre point held at the diagonal's middle); `construction`; `radius` (value, optional: rounded corners, [Rounded rectangles and fillets of several corners](#rounded-rectangles-and-fillets-of-several-corners)) | four joined lines (counter-clockwise), horizontal and vertical (perpendicular for `three_point`), a construction diagonal with the centre at its midpoint for `center`; with `radius` also four arcs (`made`: the lines, then the arcs) |
| `sketch.circle` | `mode`: `center` (`center` point input, `radius`), `two_point` (`a`, `b`: a diameter), `three_point` (`a`, `b`, `c`), `two_tangent` (`lines` [2], `radius`, `near`: a position [x, y] only), `three_tangent` (`lines` [3]); `construction`; `a`, `b` and `c` are point inputs: an existing point is held on the circle with a `coincident` | tangent constraints for the tangent modes |
| `sketch.arc` | `mode`: `three_point` (`start`, `through`, `end`), `center` (`center`, `start`, `end`: the direction of the end, a position [x, y] only, `clockwise`; the result's `inputs.end` is the arc's end point on that side, the end as written also for a clockwise arc), `tangent` (`from`: an end point of a curve, or with `curve` a point or a position [x, y] partway along that line, arc, circle or ellipse, see [Tangent arcs from inside a curve](#tangent-arcs-from-inside-a-curve); `end`), `normal` (`from`: an end point of a line or a circular arc, `end`; `toward` (optional, a position [x, y]): the side the arc leaves toward, else the side `end` is on; see [Midpoint lines and normal arcs](#midpoint-lines-and-normal-arcs)); `curve` (optional, `tangent` and `normal`): the curve ending at `from` that the arc continues, by default the one leaving `from` nearest the way to `end` (see [Tangent arcs from a shared point](#tangent-arcs-from-a-shared-point)); `construction`; the other points are point inputs: `start` and `end` are the arc's ends, `center` its centre point, and an existing point as `through` is held on the arc with a `coincident` | `tangent` adds a tangent constraint; `normal` leaves `from` square to its curve: it holds the arc's centre on the line with a `coincident`, or adds a construction line from the circular arc's centre to `from` that the new arc is tangent to; refused from a spline or an ellipse and for an `end` straight across from `from` |
| `sketch.polygon` | `center`, `vertex` (point inputs: an existing point as `center` is the polygon's centre point, no new one is made; as the `vertex` of an inscribed polygon it is the first corner; a circumscribed polygon's `vertex` is a position [x, y] only), `sides` (3–256), `inscribed` (default true; false: `vertex` is a side's middle), `construction` | joined lines that stay a regular polygon (four degrees of freedom: placement, orientation, size): inscribed, equal sides with the corners on a construction circle; circumscribed, the sides tangent to a construction circle and the corners on a second construction circle around the same centre point (the first circle is the one through `vertex`). A polygon in a stored design keeps the constraints it was stored with; `sides` outside 3–256 is refused |
| `sketch.slot` | `mode`: `center_to_center` (`a`, `b`), `center_point` (`center`, `end`: an end's centre), `arc` (`center`, `start`, `end`: the direction of the far end, a position [x, y] only); `width` (a number); the other points are point inputs: an existing point is that end arc's centre, the slot's middle (held at its centre line's middle) or the arc slot's centre; `construction` (default false: true makes the outline construction geometry too) | two end arcs, two tangent sides, a construction centre line or arc with the arc centres at its ends; a straight slot's end arcs held Equal, an arc slot's equal by its tangents alone (no Equal, which would repeat them) |
| `sketch.ellipse` | `center` (point input), `major` (end of the major axis; a point input), `minor_radius` (a number), `start` and `end` (point inputs; an elliptical arc), `construction` | |
| `sketch.spline` | `points` (point inputs), `degree` (optional), `closed` (optional), `tangents` (optional), `construction` | without `degree` a cubic through the points (a `fitted_spline`); with it, a B-spline with these control points; `closed` (fit points only, at least three): the cubic runs on from the last point back to the first and is smooth (C2) through it; `tangents` (fit points only): each point's own tangent `[dx, dy]` or `null` ([Tangent handles of fit point splines](#tangent-handles-of-fit-point-splines)); the result's `inputs` has `points` and, for an open spline, `start` and `end`: the points at the curve's own two ends (its first and last fit or control point), for a closed spline neither |
| `sketch.conic` | `start`, `end`, `apex` (point inputs: the ends and the shoulder), `rho` (optional, 0.5: a number between 0 and 1, a parameter's name or an expression), `construction` | a conic whose end tangents meet at `apex`; `made` is the conic; one undo step `Add Conic to <sketch>`; refused in words for `rho` outside (0, 1), two of the points at one place (or one point given twice) and `apex` on the line through the ends; see [Conic curves in a sketch](#conic-curves-in-a-sketch) |
| `sketch.set_rho` | `curve` (a conic), `rho` (a number, a parameter's name or an expression; `""` stops it following a parameter) | one undo step `Change Rho in <sketch>`; refused for a curve that is no conic and a value outside (0, 1); see [Conic curves in a sketch](#conic-curves-in-a-sketch) |
| `sketch.equation_curve` | `sketch`; `mode` (`explicit`, the default, `parametric` or `polar`); the mode's formulas as texts: `y` (explicit, of `x`), `x` and `y` (parametric, of `t`), `r` (polar, of the angle `t`); `start`, `end` (the range: an expression, or a number as commands give values: an explicit curve's `x` in mm, a polar curve's angle in radians, a parametric curve's `t` plain); `tolerance` (mm, 0.01 when left out, from 0.000001 to 10); `construction` (false); `variable_unit` (`none`, the default, `length` or `angle`: [a variable with a unit](#equation-curve-variables-with-a-unit)) | a fit point spline through points the formulas place, following the parameters; one undo step `Add Equation Curve to <sketch>`; result: the editing commands' fields, `made` (the curve), `curve`, `points` (its points in order), `point_count`, `closed`, `deviation` (the largest distance of the spline from the formulas found, mm), `capped` (the points reached the most a curve takes with the deviation still above the tolerance); see [Equation curves in a sketch](#equation-curves-in-a-sketch) |
| `sketch.edit_equation_curve` | `sketch`, `curve`; any of `mode`, `x`, `y`, `r`, `start`, `end`, `tolerance`, `construction`, `variable_unit` (each left out stays as it is; the formulas a new mode does not use are dropped) | one undo step `Edit Equation Curve in <sketch>`; result as `sketch.equation_curve`'s, without `made`; the start point keeps its id (an open curve's end point too); see [Equation curves in a sketch](#equation-curves-in-a-sketch) |
| `sketch.insert_spline_point` | `curve` (a `spline` or a `fitted_spline`), `at` [x, y] (a place on or near the curve) | a point on the spline where it is nearest `at`: a fit point between its neighbours, or a control point by knot insertion that keeps the shape exactly; one undo step `Insert Spline Point in <sketch>`; result `made`: the new point; see [Insert Point on a spline](#insert-point-on-a-spline) |
| `sketch.remove_spline_point` | `curve` (a `spline` or a `fitted_spline`), `point` (one of its fit or control points) | the point leaves the spline, which stays and keeps its id: a fitted spline is fitted again through the rest, a spline by control points loses the point and one interior knot; constraints and dimensions on the point, and on a tangent handle the spline then no longer has, go with it (unlike `sketch.remove`, which deletes the spline with its point); one undo step `Remove Spline Point in <sketch>`, result `removed`; refused in words where too few points would remain, for a point another curve uses, a projected or derived offset's curve, and the point where a spline by control points closes; see [Remove Point on a spline](#remove-point-on-a-spline) |
| `sketch.set_spline_tangent` | `curve` (a `fitted_spline`), `point` (one of its fit points), and one of `tangent` [dx, dy] (its own tangent), `to` [x, y] with `side` (`after`, the default, or `before`: that handle's tip dragged to the place) or `automatic`: true (automatic again) | one undo step `Change Spline Tangent in <sketch>`; the point stays; refused for an equation curve, a projected or derived offset's spline, a point that is no fit point of the curve, a side without a tip, a tangent of no length, an end a `smooth` constraint holds and a handle whose length and direction its dimensions or relations hold (its `drag` is `fixed`); a `turn` handle keeps its length, a `length` one its direction; see [Tangent handles of fit point splines](#tangent-handles-of-fit-point-splines) |
| `sketch.add_constraint` | `constraint`: as in the definition, without `id` (a point of `coincident`, `horizontal_points`, `vertical_points` and `symmetric` may be a line's or an arc's midpoint `c<n>:mid`, see [Midpoints as constraint points](sketch-constraints.md#midpoints-as-constraint-points)); `auto` (default false); `check` (default false); `near` (`[x, y]`, optional, a position only) | adds the constraint; the result's `constraints` has its id; undo step `Add Constraint to Sketch1`. A curve of a kind the constraint does not take is refused in words before the solve. A `coincident` between the end points of two curves merges them into one point (see [Points that become one](#points-that-become-one)): the result has no new constraint, `removed` lists the removed point (and what the merge dropped), and `merged` is `{"kept": "p3", "removed": "p7"}`. A constraint the others already imply is refused ("the new constraint would over-constrain the sketch: …"); one they imply in part replaces the older geometric constraints it makes redundant: `removed` lists them and `implied_removed` is `[{"constraint": "k1", "type": "horizontal"}]` (see [A constraint replacing a redundant one](sketch-constraints.md#a-constraint-replacing-a-redundant-one)). `auto`: added only when safe, nothing else changes, else refused (see [Automatic drawing constraints](sketch-constraints.md#automatic-drawing-constraints)). `check`: nothing changes; the answer `{"check": true}` (with the `merged` and `implied_removed` the command would give) says it would be added, else it is refused as it would be (see [A constraint only checked](sketch-constraints.md#a-constraint-only-checked)). `near`: where the curves were picked, for a `perpendicular` of a line and a spline or a curve a derived offset computes; ignored for any other constraint (see [Perpendicular to a spline at the picked place](#perpendicular-to-a-spline-at-the-picked-place)) |
| `sketch.add_dimension` | `dimension`: as in the definition, without `id`, `value`, `driven`; `value` (a number, a parameter's name or an expression; default: what it measures), `driven` (default false), `text` [x, y] (a position only: where the value is shown), `scale_sketch` (default false: the first driving dimension scales the sketch to itself, see [Scaling a sketch](#scaling-a-sketch)), `tolerance` (see [Tolerances of dimensions](sketch-constraints.md#tolerances-of-dimensions)) | adds the dimension, driving (with a parameter of its own) or driven; the result's `dimensions` has its id; undo step `Add Dimension to Sketch1`. A driving dimension the others already imply is refused ("the new dimension would over-constrain the sketch: … (it can be added as a driven dimension)"); one that conflicts is refused naming what blocks it (see [Sketch conflict messages as whole messages](#sketch-conflict-messages-as-whole-messages)). The point slots of `distance`, `horizontal_distance`, `vertical_distance` and `point_line_distance` take a line's or an arc's midpoint `c<n>:mid` (see [Sketch dimensions from midpoints](#sketch-dimensions-from-midpoints)) |
| `sketch.set_dimension` | `dimension` (`k3`), `value`, `tolerance` (one of the two at least; `tolerance` `null`: none, left out: kept) | a `tolerance` alone leaves the value, the parameter and a driven dimension as they are (undo step `Change Tolerance in Sketch1`), and an offset's distance label takes none; a number or an expression changes the dimension's own parameter; a parameter name makes the dimension use that parameter; `name = expression` renames its parameter and sets it (see [Values](core.md#values)); a value that uses the dimension's own parameter keeps that parameter as a user parameter, and its bare name only moves it there (result `user_parameters`; see [Values](core.md#values)); a driven dimension becomes driving (its reference parameter becomes its parameter, under the same name); a radius or diameter's `switched` mark is cleared (see [Radius and diameter switched in place](sketch-constraints.md#radius-and-diameter-switched-in-place)); an offset's distance label sets that offset's distance (see [One sketch dimension label per offset distance](#one-sketch-dimension-label-per-offset-distance)); a value the others already fix is refused ("the new value would over-constrain the sketch: …"); undo step `Change Dimension in Sketch1` |
| `sketch.set_driven` | `dimension`, `driven` (default true) | driven: it only measures, and its own parameter becomes its reference parameter under the same name; driving again: it takes the value it measures, and a driving dimension that would over-constrain the sketch is refused in words and stays driven; asking for the state it has changes nothing; undo step `Make Driven in Sketch1` (with `driven` true) or `Make Driving in Sketch1` (see [Make Driven and Make Driving](#make-driven-and-make-driving)) |
| `sketch.set_signed` | `dimension` (a `horizontal_distance` or `vertical_distance`), `signed` (default true) | kept for older scripts: every horizontal and vertical distance keeps its stored direction, so the dimension, its value and its point stay as they are; another dimension type is refused (see [Signed point dimensions](sketch-constraints.md#signed-point-dimensions)) |
| `sketch.set_diameter` | `dimension` (a `radius` or `diameter`), `diameter` (default true; false: a radius) | in place: the dimension keeps its id, curve, `text` and whether it drives, the sketch keeps its size; what uses its parameter keeps its value; any other kind of dimension is refused ("the dimension is not a radius or a diameter"); switching to what it is changes nothing; undo step `Make Diameter in Sketch1` / `Make Radius in Sketch1` (see [Radius and diameter switched in place](sketch-constraints.md#radius-and-diameter-switched-in-place)) |
| `sketch.set_dimension_text` | `dimension` (`k3`), `text` [x, y] (a position only) | where the value is shown; undo step `Move Dimension in Sketch1`. A placed value moves with its geometry in drags and moves (see [Placed values follow translated geometry](sketch-constraints.md#placed-values-follow-translated-geometry)) |
| `sketch.set_active` | `items` (constraints and dimensions, `k3`), `active` (default true), `reason` (optional, with `active` false: stored as `inactive_reason`) | inactive ones are kept but left out of the solve; activating is refused, the sketch left as it was, when the sketch then does not solve ("the activated constraints can't hold with other constraints of the sketch (in conflict: 1)") or an activated one is implied by the others; an equal spacing and its spacing dimension go together (activating the dimension activates its equal spacing; deactivating the dimension alone leaves the equal spacing); `made` lists the items whose state changed; undo step `Activate in Sketch1` / `Deactivate in Sketch1` (see [Inactive constraints and dimensions](sketch-constraints.md#inactive-constraints-and-dimensions)) |
| `sketch.remove` | `items`: `p3`, `c4`, `t5`, `k6` | a point takes the curves that use it, a curve its points no other curve uses, except a point a projection made for itself ([A projection's own point stays](#a-projections-own-point-stays)); constraints and dimensions on removed entities go too; a curve or point a derived offset computes (a spline or ellipse chain's) is refused alone (`… follows offset k6; select all of the offset's curves to delete them together, or use Convert to Unlinked Sketch Geometry`), its source goes with the offset; all of a derived offset's curves (its results and round corners) picked, with or without their points, go with its record, so that nothing makes them again ([Deleting a derived offset's whole result](#deleting-a-derived-offsets-whole-result)); an offset (`k8`) removed leaves its curves as plain sketch geometry, not tied to its source (see `offsets` in [the sketch definition](#sketch)); a pattern (`k5`) removed leaves its originals and copies where they are as plain sketch geometry (Free Pattern), and a pattern's copy removed leaves its instance out of the pattern (`skipped`, see `patterns` in [the sketch definition](#sketch)); a projected point that a curve of the sketch's own uses (its end, its centre or another of its points) stays as an ordinary point of that curve, only its projection goes ([Deleting a projected point a curve uses](sketch-projections.md#deleting-a-projected-point-a-curve-uses)) |
| `sketch.set_construction` | `curves`, `construction` (default true) | makes the curves construction curves (not in profiles) or ordinary ones |
| `sketch.set_centerline` | `lines`, `centerline` (default true) | makes the lines centre lines or not |
| `sketch.set_fixed` | `entities` (points and curves), `fixed` (default true) | fixes them where they are, or frees them |
| `sketch.trim` | `curve`, `at` [x, y] (a position only) | removes the piece around `at` between its cuts: where other curves cross it and at every lone point and other curve's end lying on it (not another curve's centre, an ellipse's major point, a conic's shoulder or a spline's inner point; within a millionth of the sketch's size, the diagonal of its curves' bounds taken as at least 1 mm; never its own ends, centre or fit points, and no cut at an open curve's own end), the piece the application's Trim and Break preview; a curve with no cut, a closed one with fewer than two, is deleted; a cut at a point lying on the curve ends there in that point, whose point-on-curve constraint on the curve goes; a cut end on an existing point becomes that point, so that both curves of a crossing trimmed there share one end; a projected or computed point holds it with a point-to-point `coincident` instead, and elsewhere (a T) the end is a new point on the crossing curve ([Points that become one](#points-that-become-one)); a joined end that meets a curve there tangentially gets a `tangent` to it, and a `tangent` that held the cut-off end to a curve the trimmed curve then misses goes; a curve trimmed in the middle falls into two, a line's pieces `collinear` and an arc's or an elliptical arc's `equal`, so that they stay on one line or curve; of a closed spline the rest becomes a spline by control points; the solve starts from the sketch as shown; a `symmetric` of the whole curve (Mirror's) keeps holding the curve as it was; refusals and the curves first freed: see [Trim, Extend and Break](#trim-extend-and-break) |
| `sketch.extend` | `curve`, `at` [x, y] (a position only) | extends the end nearest `at` (a line or an arc) to the next curve; an arc extended all the way round becomes a circle; reaching an existing point joins it (a shared end; a projected or computed point holds the end with a point-to-point `coincident` instead), elsewhere the end lies on the curve; result `joined`: the point reached, when it joined one ([Points that become one](#points-that-become-one)); the solve starts from the sketch as shown, and a `symmetric` of the whole curve keeps holding the curve as it was ([Trim, Extend and Break](#trim-extend-and-break)) |
| `sketch.extend_to_meet` | `a`, `at_a` [x, y], `b`, `at_b` [x, y] (lines and arcs, each picked on the part that stays; the picks are positions only), `result` (an integer, which result, nearest the picks first: 0, the default; counted round) | extends or shortens both curves to a point where their whole lines and circles meet, the two ends becoming one point; constraints and dimensions on the curves keep their meaning (a length or an arc length takes the new value); refused in words where they never meet; result: the editing commands' fields, `joined` (the shared point), `results` (how many there were), `result` (the one taken); one undo step `Extend to Meet in <sketch>`; see [Extend to Meet in a sketch](#extend-to-meet-in-a-sketch) |
| `sketch.break` | `curve`, `at` [x, y] (with `mode` `point` also an existing point id), `mode` (`crossings`, the default, or `point`) | splits a curve into pieces that all stay, sharing one point at each split: `crossings` (Break) at the cuts that bound the piece around `at`, on one side or both, found as `sketch.trim` finds them; `point` (Split at Point) at the curve point nearest `at`, or at the existing point `at` names, which becomes the pieces' shared end; constraints and dimensions of the curve go to the piece they belong to; result: `made` (the pieces in order along the curve, the curve first), `notes`; one undo step `Break` (`Split at Point` for `point`), and a work step `break` (`split`); the pieces, the hand-over and the refusals: see [Break and Split at Point](#break-and-split-at-point) |
| `sketch.fillet` | `a`, `b` (lines, circular arcs, elliptical arcs or conics, ending together when either is curved), or `curves` and/or `points` (corners) for several corners; `radius` (value) | a tangent arc with a radius dimension; the old corner stays as a point on both curves, a length dimension of either line becomes a distance to it, and its Midpoint, midpoint references and Equal length move to the line's full side between the kept corners; a conic or an elliptical arc is trimmed to its exact piece with Coincident and Tangent at the join; several corners: one arc each, one radius dimension and the others Equal to the first; one undo step `Fillet in <sketch>`; see [Sketch Fillet](#sketch-fillet) |
| `sketch.chamfer` | `a`, `b` (lines), or `curves` and/or `points` (corners of lines) for several corners; `distance`, and `distance2` or `angle` (values); `flip` (with `curves` or `points`: corners, each by its two lines, whose lines swap) | a line across each corner and its distance (and distance or angle) dimensions from the kept corner, the corners after the first dimensioned by expressions of the first one's parameters; a trimmed line's Midpoint, midpoint references and Equal length move to its full side between the kept corners; result `made` (the chamfer lines), `parameters`; one undo step `Chamfer in <sketch>`; see [Sketch Chamfer](#sketch-chamfer) |
| `sketch.drag` | `entity`: a point with `to` [x, y], or a curve with `by` [dx, dy], `radius` (a circle's or an arc's target radius, mm), or `from` [x, y] (the grabbed point of it) and `to`; or `entities` (points and curves) with `by` only, not together with `entity` (an empty list is refused) | pulls as far as the constraints allow; a derived offset's curve or point pulls its source chain by as much; `entities` drags a selection together in one solve (see [Dragging a selection](#dragging-a-selection)); an ellipse's rim by `from` and `to` changes the radii its held points leave free (see [Dragging an ellipse's rim](#dragging-an-ellipses-rim)); one undo step `Drag in Sketch1` |
| `sketch.move` | `entities` and/or `texts` (texts and QR codes moved or copied with them; either list may be empty, not both; see [Moving and copying texts](#moving-and-copying-texts)), and one of: `by` [dx, dy], `from` and `to` (point inputs: Point to Point, by `to` − `from`, both read before the move), `rotate` {`center` (point input; left out: the entities' middle), `angle` (radians)}; `copy` (default false); `hold` (constraints added after the move where it was dropped, a moved entity standing for its copy; see [Holding moved geometry where it was dropped](#holding-moved-geometry-where-it-was-dropped)); a move is read once: a coordinate written as an expression in `by`, `from`, `to` or `rotate`'s `center` is refused in words | a move keeps the constraints (the points are dragged); a copy copies the constraints among the entities, not the dimensions, and a turned copy leaves out the horizontal and vertical ones; a derived offset's curves move their source chain, their copies are ordinary curves; `made` lists the copies, then the copied texts; a rotation turns what holds the moved geometry to the axes, see [Rotating sketch geometry](#rotating-sketch-geometry) and [Moving and copying sketch geometry](#moving-and-copying-sketch-geometry) |
| `sketch.mirror` | `entities`, `axis` (a line `c4`, or the sketch's own axis `"x"` or `"y"`, made in the same undo step when the sketch has none, see [Sketch axes and origin as entities](#sketch-axes-and-origin-as-entities)) | copies tied to their originals by symmetric constraints, each point of the copies held once (see [Mirror holds each point once](#mirror-holds-each-point-once)); an ellipse copy also keeps an equal minor radius, a conic copy its original's Rho; points on the axis are not copied and are held on it; the axis line among `entities` is left out (refused only when nothing else is left), and a point whose curve is mirrored too (a circle's centre picked with the circle) gets no symmetry of its own |
| `sketch.circular_pattern` | `entities`, `center` (point input; a new point is fixed, or, with a coordinate written as an expression, held by signed dimensions from the origin in both coordinates so that it follows the parameters), `count` (originals included), `angle` (value, default a full turn; negative: clockwise), `symmetric` (bool, default false: the originals are the middle instance of an odd `count`, the others turned to both sides, over `angle` in all), `radial_count` (default 1: rows outward along each turned direction, the first row included) and `radial_spacing` (value, positive, needed for more than one row: the distance between rows along the line from `center` through the middle of the originals' points) | a `patterns` record (see [Sketch patterns](#sketch-patterns)); 2 to 1000 instances in all (`count` times `radial_count`); radial rows need the originals' middle away from the centre; result `constraints` [the pattern's id] |
| `sketch.rectangular_pattern` | `entities`, `direction` (default [1, 0]), `direction2` (the second direction, at any angle to the first but not parallel; left out: a quarter turn counter-clockwise from the first), `count` [n1, n2], `spacing` [s1, s2] (values, signed: a negative spacing goes against its direction; not zero), `symmetric` ([bool, bool], default none: per direction the originals are the middle instance, an odd count, and the copies lie on both sides), `guide` and `size_increment` (see [Guided copies and size increments of sketch rectangular patterns](#guided-copies-and-size-increments-of-sketch-rectangular-patterns)), `distance_type` ([t1, t2], each `"spacing"` (default), `"extent"` or `"fit"`) and `gap` ([g1, g2], Fit to Extent's Minimum Gaps) (see [Sketch Rectangular Pattern's Distance Type](#sketch-rectangular-patterns-distance-type)) | a `patterns` record; 2 to 1000 instances in all; result `constraints` [the pattern's id] |
| `sketch.edit_pattern` | `pattern` (`k5`), and any of `count` (n, or [n1, n2]), `angle`, `spacing`, `direction`, `direction2` (`null`: back to a quarter turn from the first; left out: kept), `center` (as `sketch.circular_pattern`'s), `entities` (the originals), `symmetric` (a circular pattern's bool, a rectangular one's [b1, b2]), `radial_count` and `radial_spacing` (a circular pattern's; a spacing stays stored when the rows go back to one), `guide` and `size_increment` (a rectangular pattern's, `null` takes one away, left out: kept; a circular pattern refuses them), `distance_type` and `gap` (a rectangular pattern's; left out: as stored) | the copies follow (the stored record and what a new count keeps: [sketch](#sketch), `patterns`); see [Sketch patterns](#sketch-patterns) |
| `sketch.paste` | `fragment` (a `sketch_fragment` answer's `fragment`), `at` [x, y] (where its base point goes; where it was when left out) | adds the copied geometry with new ids, `made` in the fragment's order; result also `kept`, `left_out`, `values` and `warnings` (dimensions that took their values, constraints dropped); one undo step `Paste into Sketch2`; refuses a 3D sketch's copy, a newer `version`, curves using points the fragment lacks, an empty fragment, a place that is not finite; see [Copy and paste of sketch geometry](#copy-and-paste-of-sketch-geometry) |
| `paste_sketch` | `sketch` (the planar sketch's uid) | a copy of the sketch as a sketch feature of its own at the timeline marker, with parameters of its own; result `uid`, `name` (the next free `Sketch<n>`), `parameters` (the names made for the copy), `status` (as the `feature` query's), `warnings` (when any), and as every command's answer `error` (null, or the failure, with `failed_features`); undo step `Paste Sketch3` (the copy's name); see [Paste a sketch as a new sketch](#paste-a-sketch-as-a-new-sketch) |
| `sketch.offset` | `curves` (a chain of joined curves, or one closed curve), `distance` (value, not zero; its sign picks the side), `corners` (`"sharp"`, default, or `"round"`), `direction` (`"one_side"`, default, `"two_sides"` or `"symmetric"`), `distance2` (with `two_sides` only, and required there: the other side's distance, above zero), `keep_construction` (default `false`), `constrained` (default `true`), `construction` (default `false`) | offsets the chain to the right of its direction (a closed curve: a positive distance is out), held to the source by constraints on one parameter for the distance, as an `offsets` record of the sketch (derived, computed after every solve, when the chain has an ellipse, an elliptical arc or a spline); result `made` (the curves, the first side's then the second's), `constraints` [the offset's id; both sides' with `direction`], `warnings` and `notes`; a curve the same as another counts once; curves that vanish at the distance are left out and their neighbours trimmed to meet, named in the record's `dropped` and the result's `notes`; lines on one line across them are one result (`merged`), and a closed chain may fall into several outlines in one record (`outlines`); curves that are no chain are refused with the reason and its places; `constrained: false` makes the same curves as plain sketch geometry, `construction: true` makes them construction curves; `sketch.trim`, `sketch.extend`, `sketch.fillet`, `sketch.chamfer` or `sketch.convert_projected` on one of its curves, or `sketch.remove` of the offset, frees its curves from the source as plain sketch geometry; one undo step; see [Sketch offsets](#sketch-offsets) |
| `sketch.edit_offset` | `offset` (`k8`), `distance` (value; a negative number is refused: flip the side instead), `flip`, `corners` (`"sharp"` or `"round"`; left out, as they are), `direction` (`"one_side"`, `"two_sides"` or `"symmetric"`; left out, as it is), `distance2` (the other side's distance, Two Sides) | the distance changes, `flip` moves the offset to the other side, other `corners` make it again with them; of an offset with a pair, both sides; `direction` turns an offset to one side into a pair and a pair into an offset to one side; the curves keep their ids; when curves vanish or come back at the new distance the offset is made again, kept curves keeping their ids and a curve that comes back getting a new one; result `made` (the picked side's curves, then the other side's); one undo step; see [Sketch offsets to both sides](#sketch-offsets-to-both-sides) and [Edit Offset between One Side and a pair](#edit-offset-between-one-side-and-a-pair) |
| `sketch.blend_curve` | `curve1`, `at1`; `curve2`, `at2` (each a curve of the sketch, `"c3"`, with `at` [x, y] in sketch coordinates; or a model edge, named `{"body", "edge"}` or an open edge of a surface body `{"body", "free_edges": {"opening", "at"}}`, with `at` [x, y, z] where it was picked, in its component's coordinates; the end of each curve nearest its pick is joined; `curve2` may be `curve1`, its two ends then joined across the gap), `continuity` (`tangent`, the default, or `curvature`), `occurrence1` / `occurrence2` (another component's edge: the occurrence path that shows it), `linked` (default true: a model edge's projection follows the edge; false: a fixed copy whose source is remembered) | Blend Curve: a spline from one curve end to the other, its ends the curves' end points, held by a `tangent` (degree 3) or `smooth` (degree 5) constraint at each end; a model edge is projected into the sketch first, as `sketch.project` makes it; refused for closed curves, a curve a derived offset computes, one end picked twice and ends that already meet; the editing commands' fields, `made` (the spline) and `constraints`; undo step `Blend Curve in <sketch>`; see [Blend Curve in a sketch](#blend-curve-in-a-sketch) |
| `sketch.convert_to_curve` | `curves` (two or more joined pieces, any order), `tolerance` (mm, default 5 % of the median nonzero piece length), `keep_originals` (default false), `linked` (default false; needs `keep_originals`), `max_control_points` (a whole number 4–60), `keep_corners` (default false), `corner_angle` (degrees 0–180, default 30), `endpoint_conditions` (`[{"point", "condition": "position" or "tangent"}]`) | Convert to Curve: one open path or simple closed loop of lines, arcs, elliptical arcs, open splines and conics replaced by (or, with Keep Originals, drawn beside) smooth cubic splines within the tolerance; refused with nothing changed when the path forks or does not join, a piece is kept or computed by something else, or the fit misses the tolerance; the editing commands' fields, `made`, `replaced`, `removed_points`, `dropped`, `moved`, `closed`, `tolerance`, `deviation`, `control_points`, `kept_originals`, `end_conditions`, `stretches` and `fit` (the linked record, else null); undo step `Convert to Curve in <sketch>`; see [Convert to Curve](#convert-to-curve) |
| `sketch.edit_convert_to_curve` | `fit` (`k<n>`, a linked conversion's record), and any of `tolerance` (mm or `"auto"`), `max_control_points` (4–60 or `"auto"`), `keep_corners`, `corner_angle` (degrees 0–180, or null: 30), `start`, `end` (`"position"` or `"tangent"`) | Edit Convert to Curve: the record takes the settings given (the others as stored) and its splines are fitted again, keeping their ids; an out-of-date record becomes current; refused with nothing changed as [Linked and edited Convert to Curve](#linked-and-edited-convert-to-curve) says; result `fit`, `made`, `splines`, `tolerance`, `deviation`, `control_points`, `settings`; undo step `Edit Convert to Curve in <sketch>` |
| `sketch.convert_projected` | `entities`: curves and points; `profiles` (optional, region keys of the sketch: the projected curves of their boundaries, and the face's edges that bound them projected first; see [The face's outline in a sketch on a face](sketch-projections.md#the-faces-outline-in-a-sketch-on-a-face)) | Convert to Unlinked Sketch Geometry: the projected ones become ordinary free sketch geometry; a curve an offset made frees all of that offset's curves from its source; a spline that follows its original pieces drops its record; an [airfoil](#airfoils-in-a-sketch) drops its values; as other edits, and `converted` (the entities converted, an offset's curves and a record's splines too), `kept` (their points that stay projected), `offsets` (the offsets freed, when any; a note says `the offset is no longer linked to its source`), `curve_fits` (the records dropped), `airfoils` (the airfoils made ordinary) and `warnings`; undo step `Convert to Unlinked Sketch Geometry in Sketch1`; see [Convert to Unlinked Sketch Geometry](#convert-to-unlinked-sketch-geometry) |
| `sketch.project` | `source`: an edge, a face (its outline seen along the sketch's normal: its boundary edges without the seams off the outline, and its silhouettes; see [Projecting a curved face](sketch-projections.md#projecting-a-curved-face)) or a vertex of the bodies before the sketch (left out for a whole `body`: its outline seen along the sketch's normal, see [Projecting a whole body](sketch-projections.md#projecting-a-whole-body), or its section), or a curve or point of an earlier sketch, `{"sketch": "F1", "curve": "c4"}` / `{"point": "p3"}`, or `{"sketch": "F1"}` for all its curves (see [Projecting another sketch](sketch-projections.md#projecting-another-sketch)), or a curve feature's curve `{"feature": "F5"}`, or an open edge of a surface body `{"body", "free_edges": {"opening", "at"}}` (see [Project and Blend Curve take open edges of surface bodies](sketch-projections.md#projecting-an-open-edge-of-a-surface-body)), or a construction plane, axis or point or an origin datum, `{"datum": "F5"}` / `{"datum": "z"}` (a guide line or a point, see [Construction planes, axes and points as sketch references](construction-measure.md#construction-planes-axes-and-points-as-sketch-references)); `body` (optional; none for a sketch's geometry or a datum); `linked` (default false); `occurrence` and `context` (optional: geometry of another component, see [Geometry of other components](sketch-projections.md#geometry-of-other-components)); `section` (default false: a face's or a body's section curves, or the crossing points of an edge or of another sketch's curves, instead; see [Section curves in sketches](sketch-projections.md#section-curves-in-sketches)); `construction` (default false: the new curves are construction geometry, see [Projected curves as construction geometry](sketch-projections.md#projected-curves-as-construction-geometry)); `keep_source` (default false: without `linked`, the source is remembered so that the projection can be linked later; not for a section; see [Projection Link of projected geometry](sketch-projections.md#projection-link-and-reused-geometry)); `unlink_if_moved` (default false: with `linked`, geometry that a later feature moves relative to the sketch's component is projected where a sketch edit shows it, without the link, instead of refused; see [Geometry a later feature moves](sketch-projections.md#geometry-a-later-feature-moves)); `assembly_link` (default false: while the design is edited in place, a pick of the assembly around it stays linked to the assembly's file; implies `linked`; see [Assembly projections and Freeze Projection](sketch-projections.md#assembly-projections-and-freeze-projection)); `position` (a saved assembly Position, by name or id: another component's geometry picked with `occurrence` is seen where that Position puts it; implies `linked`; see [Positions of an assembly](assemblies.md#positions-of-an-assembly)) | fixed reference entities, a curve or point the same as another of the source once; a planar B-spline seen edge on is the line between its extreme points, as a conic is; a linked projection follows its source when the model changes, each entity the fresh curve of its kind most like it (`by_geometry` in its record); a projection without `by_geometry` (imports, files written before it was kept) follows only a source whose curves come back of the same kinds, in the same order and joined the same way, or the same curves listed in another order or from another start, only moved or resized (each pairs with one of its kind, none is left over and nothing tears), and otherwise keeps its geometry and warns; one that cannot follow is repaired by [Project Again](sketch-projections.md#project-again); joined to the projected geometry already in the sketch, see [Projected outlines and their offsets](sketch-projections.md#projected-outlines-and-their-offsets) |
| `sketch.project_again` | `projection` (optional: its index in the sketch's `projections`, an entity of it such as `"c4"`, or its source's name; all the sketch's linked projections that do not follow when left out), `successor` (optional: for one whose source edge is gone, one of its `candidates`, the edge on its curve that took its place, which becomes its source; the projection with that candidate when `projection` is left out) | as other edits, and `again` (one per projection: `{"source", "carried": [{"from", "to"}], "kept": [{"entity", "held_by"}], "left": [constraints and dimensions]}`: the old entities and the new ones that took their place, the old ones kept as construction references with the constraints, dimensions, patterns, offsets, texts and curves that hold them, and the constraints and dimensions that stay on them) and `warnings` (what was kept and why, curves the same as another projection's, regions later features use that change their names); undo step `Project Again in Sketch1`; refused for a projection that follows its source and for one whose source is gone (one with `candidates` asks for a `successor`); see [Project Again](sketch-projections.md#project-again) |
| `sketch.clean_up_projections` | `merge` (default true: also lines on or overlapping a collinear one) | as other edits, and `cleaned` (`[{"curve", "kept", "how", "link"}]`; `how`: `same`, `on` or `joined`; `link`: the source the removed curve followed when the kept one does not) and `warnings` (what it removed, links lost, regions later features use that change their names); undo step `Clean Up Projections in Sketch1`; see [Clean Up Projections](sketch-projections.md#clean-up-projections) |
| `sketch.clean_up_stale_projections` | none | as other edits, and `stale` (`{"removed": [curves], "trimmed": [lines], "unlinked": [sources], "kept": [{"curve", "why"}], "preview": {"removed": [{"curve", "type", "geometry"}], "cut": [{"line", "start", "end"}]}}`; `why`: `region`, `user_curve`, `constrained` or `used`; `preview`: the removed curves as they were, geometry as the `sketch` query gives it, and the pieces trimmed off lines, from the old end to the new one, for a preview to draw) and `warnings` (the same in words, and regions later features use that change their names); undo step `Clean Up Stale Projections in Sketch1`; see [Clean Up Stale Projections](sketch-projections.md#clean-up-stale-projections) |
| `sketch.insert_block` | `block` (a name or a number), `at` ([x, y] or a point, default the origin), `angle` (radians, default 0) | Insert Block: an instance, its base point at `at`; refused into the block being edited or a block that holds it; the editing commands' fields, `block`, `name`, `instance`; see [Sketch blocks](#sketch-blocks) |
| `sketch.explode_block` | `instance` (`k9`) | Explode Block: the instance becomes plain sketch geometry with its block's constraints and dimensions; see [Sketch blocks](#sketch-blocks) |
| `add_sketch_block` | `sketch`, `items` (points and curves), `name` (default `Block<n>`), `base` [x, y] (default the first item's first point), `angle` (radians, default 0) | Create Block: the selection becomes block `name` and an instance of it in place, keeping its ids and the sketch's constraints that place it (dropped when the sketch would not solve with them); undo step `Create Block Slot`; result as a sketch edit, with `block`, `name`, `sketch`, `instance`; see [Sketch blocks](#sketch-blocks) |
| `edit_sketch_block` | `block`, `sketch` and `instance` (in place) | Edit Block: opens it; result with the `sketch` it is open in and the `instance` |
| `finish_sketch_block` | `cancel` (default false) | Finish Block: the open block taken (every instance follows; `warnings` count lost constraints) or left as it was |
| `remove_sketch_block` | `block` | refused in words while it has instances in sketches or blocks |
| `rename_sketch_block` | `block` (a name or a number), `name` | a name another block has is refused |
| `sketch.axis` | `axis`: `"x"`, `"y"` or `"origin"` (anything else is refused: `unknown axis “z” (x, y or origin)`) | the entity that stands for the sketch's own axis or origin, made on demand: `entity` (its id) and `new`; one that is there is returned with `"new": false` and nothing changes (no undo step); a new one is one undo step `Axis in Sketch1` and the result also has the editing commands' fields (`entities`, `status`, …); see [Sketch axes and origin as entities](#sketch-axes-and-origin-as-entities) |
| `sketch.import_dxf` | `path` (.dxf), `unit` (of a drawing that names none: `mm` default, `cm`, `m`, `in`, `ft`), `at` (the sketch point the drawing's origin goes to, default [0, 0]), `layers` (only the entities on these layers; all when left out; a layer with nothing on it is refused) | as other edits, and `curves`, `points` (shared points made), `text_count`, `warnings`, `region_count` (the profiles the sketch has after the import); one work step `import_dxf`; undo step `Insert DXF into Sketch1`; see [DXF](import-export.md#dxf-into-sketches) |
| `sketch.import_svg` | `path` (.svg), `scale`, `at`, `angle`, `flip_x`, `flip_y`, `stroke_outline` | one work step `import_svg`; see [SVG](import-export.md#svg-into-sketches) |

### Midpoint lines and normal arcs

**Midpoint line.** `sketch.add_line` with `"mode": "midpoint"` takes the
line's middle `center` and one end `end` (point inputs); the other end is
as far on the other side of `center`. The middle is a sketch point (a new
one, or the existing point given as `center`) held at the line's middle
by a `midpoint` constraint, so the line stays symmetric about it when an
end is dragged or dimensioned:

```json
{"cmd": "sketch.add_line", "sketch": "F1", "mode": "midpoint", "center": [0, 0], "end": [10, 5]}
```

**Normal arc.** `sketch.arc` with `"mode": "normal"` leaves the end point
`from` of a line or a circular arc square to it (where `tangent` leaves
along it), toward the side of the curve that `end` is on. Its centre lies
on the line (a `coincident` of the centre point on the line, the
infinite line), or, from an arc, on that arc's tangent at `from` (a
construction line from the arc's centre to `from`, and a `tangent` of the
new arc to it). The end may not lie straight across from `from` (the arc
would be a line); from a spline or an ellipse the mode is refused.

```json
{"cmd": "sketch.arc", "sketch": "F1", "mode": "normal", "from": "p3", "end": [15, 5]}
```

An arc that sweeps 180 degrees or more ends behind the curve, on the
other side than it leaves toward: `toward`, a position [x, y], gives the
side it leaves toward instead of `end` (the Line tool passes its cursor's
side). From `p3` at (10, 0) at the end of a line along +x, this arc
leaves upward and sweeps 270 degrees round the centre (20, 0) to
(20, -10):

```json
{"cmd": "sketch.arc", "sketch": "F1", "mode": "normal", "from": "p3", "end": [20, -10], "toward": [10, 5]}
```

The sketch Line tool draws both kinds of arc by a drag from a chain's end
or from the end of a line or an arc, and the Midpoint Line tool draws the
midpoint line (`app/COMMANDS-2.md`, "The line tool's arcs and Midpoint
Line").

Tests: `core/model-tests/sketch-curves/src/sketch_line_arcs_1393_tests.rs`.

### Insert Point on a spline

`sketch.insert_spline_point` (`sketch/spline_points.rs`): `sketch`,
`curve` (a `spline` or a `fitted_spline`), `at` [x, y] (a place on or
near the curve). One undo step, `Insert Spline Point in <sketch>`;
result `made`: the new point.

- **Fitted spline:** a new fit point where the curve is nearest to `at`,
  listed between its two neighbours in the curve's order (in a closed
  spline after the last point when the place is on the stretch back to
  the first). The curve still passes through every fit point; between the
  new point's neighbours it may change shape a little, as the cubic
  interpolates one more point. Refused on an existing fit point.
- **Spline by control points:** a knot inserted once at the parameter
  nearest to `at` (Boehm's algorithm; rational splines too): one more
  control point and the same curve, exactly, at every parameter. The
  `knots` (and `weights`) are written out in full. The control points
  next to the new one move to keep the shape (`degree - 1` of them, fewer
  where the knot is there already); they keep their ids. Refused at the
  ends of the curve (a closed spline: where it closes), where the knot is
  there `degree` times already (the curve passes through a control point
  there), and when a point that would move is listed twice in `control`.
- Closed splines work alike: a closed fitted spline, and a spline by
  control points whose ends are one point (or whose knots are unclamped).
- Every existing point keeps its id, its constraints and its dimensions;
  a constraint on a control point that moved may then pull the curve when
  the sketch solves. Refused for a projected curve and for a curve a
  derived offset computes, as Trim is.
- On an equation curve the new point is one more of its points: the next
  placement spaces them all evenly again from the formulas ([Equation
  curves in a sketch](#equation-curves-in-a-sketch)); the application
  does not offer Insert Point there.

### Remove Point on a spline

`sketch.remove_spline_point` (`sketch/spline_points.rs`), the pair of
`sketch.insert_spline_point`: `sketch`, `curve` (a `spline` or a
`fitted_spline`), `point` (one of the points it lists). One undo step,
`Remove Spline Point in <sketch>`; the result's `removed` lists the
point and the constraints and dimensions that went with it. The spline
keeps its id. `sketch.remove` of the point is another edit: it deletes
every curve that uses the point, the spline too.

- **Fitted spline:** the point leaves `points`; the curve is fitted again
  through the rest. Of an open spline an end point removed makes the next
  point the end.
- **Spline by control points:** the point leaves `control`, and one
  interior knot goes with it, the rest of the knots kept; `weights`
  follow, and `knots` and `weights` are written out in full. The knot is
  one of those the point's Greville abscissa averages (the knots whose
  removal changes that point): one whose removal leaves the curve as it
  is wins, else the one nearest the Greville abscissa. The control points
  that knot's removal changes (up to `degree - 1` beside the removed
  one) move, worked out from both sides (The NURBS Book, A5.8 with one
  removal): the curve changes only within that knot's spans. They keep
  their ids. So a point inserted with `sketch.insert_spline_point` and
  removed again gives back the curve it had, within 1e-6 mm, its control
  points where they were. The end point of a clamped spline has no such
  knot: the interior knot nearest its Greville abscissa goes, no other
  point moves, and the next control point becomes the end.
- Constraints and dimensions on the removed point go with it; the others
  stay. A `tangent` or `smooth` at a removed end names the point in its
  `at` and goes with it. One without `at` stays: between a line, circle or
  arc and the spline it touches the spline anywhere, and at an end the
  curves share the point, which is refused.
- An open fitted spline's next fit point, now the end, has no tangent
  handle beyond it: the constraints and dimensions that name that handle
  (driven ones too) go in the same undo step, listed in `removed`. Those
  on its other handle stay, and so does its own tangent, so the curve
  keeps its direction there.
- On a pattern's spline (an original or a copy) that pattern is first
  freed into plain sketch geometry, as `sketch.trim` frees it, with the
  note `the pattern's copies are now plain sketch geometry`.
- Refused, with the reason in words: a curve that is no spline; a point
  the spline does not list; a point another curve uses too; fewer points
  would remain than the spline needs (an open fitted spline 2, a closed
  one 3, a spline by control points `degree + 1`); a projected spline and
  one a derived offset computes (as Insert Point); the point where both
  ends of a spline by control points are (a closed one), or one it lists
  twice; a control point that would move is listed twice in `control`.

```json
{"cmd": "sketch.remove_spline_point", "sketch": "F1", "curve": "c3", "point": "p5"}
```

### Tangent handles of fit point splines

Bezier-style handles of a `fitted_spline` (`sketch/spline_tangents.rs`).
A fit point's tangent is automatic (the cubic through the points chooses
it) or its own: the entity's `tangents` lists those, `[{"point": "p3",
"tangent": [dx, dy]}]`, each point once (left out when empty; a spline
without it has automatic tangents only). The value is `dC/ds` in the
chord length `s` (millimetres along the chords between the fit points):
its direction is the curve's there, its length the tangent's influence,
1 about the speed of an automatic tangent. It does not depend on the
sketch's size, so it stays as points move or the sketch scales; a copy, a
pattern copy or a Move turned or mirrored turns it with the spline.

- The solver keeps that tangent at its point. An inner point's knot is
  doubled: the curve is C1 there (both sides aligned on the one tangent,
  the curvature may change) and C2 elsewhere. An end takes it instead of
  its natural (no curvature) condition, a closed spline's first point
  instead of the periodic one. The curve still passes through every fit
  point.
- Constraints keep acting: at an end a `tangent` constraint holds, the
  direction is the constraint's and only the tangent's length is kept;
  at an end a `smooth` constraint holds, the own tangent gives way.
- `sketch.spline` takes `tangents` (fit points only): one entry per
  point, `[dx, dy]` or `null` for an automatic one (Fit Point Spline
  sends the drags made while placing points).
- The `sketch` query adds `handles` to each solved fit point spline, one
  per fit point in its order: `point`, `at`, `tangent` (the solved
  `dC/ds`, own or automatic), `own`, `before` and `after` (the tips:
  the point minus or plus a third of the neighbouring stretch's chord
  times the tangent, its Bezier control point; an open spline's start
  has no `before`, its end no `after`) and `drag`: `free`, `length`
  (a tangent constraint holds the direction, or a driving `handle_angle`
  to a line or a `handle_horizontal`, `handle_vertical`,
  `handle_parallel`, `handle_perpendicular` or `handle_collinear` to a
  line, or a `handle_tangent`), `held` (a smooth constraint holds the
  end), `turn` (a driving `handle_length` holds the length) or `fixed`
  (both the length and the direction are held, or the tip is held on a
  point, or both across and up from points). Relations to another handle
  (an angle or parallel to it), `handle_equal`, a tip on a curve and a
  single distance of it leave the drag to the solve.
- An equation curve is a `fitted_spline` its formulas shape: the query
  lists no `handles` for it, and `sketch.set_spline_tangent` refuses an
  own tangent on it ("an equation curve follows its formulas and has no
  tangent handles: change its formulas"); `sketch.edit_equation_curve`
  changes it.

`sketch.set_spline_tangent`: `sketch`, `curve` (a `fitted_spline`),
`point` (one of its fit points) and one of `tangent` [dx, dy] (its own
tangent), `to` [x, y] with `side` (`after`, the default, or `before`:
that tip dragged to the place; the tangent is three times the tip's
offset over that side's chord, negated before the point) or `automatic`:
true (automatic again). One undo step, `Change Spline Tangent in
<sketch>`; the application's handle drag sends one per step and merges
them into one. The point stays. Where a tangent constraint holds the
end, only the length along its direction counts (a tip dragged back over
the point is refused). A handle keeps to its own relations as its
`drag` says: `length` keeps the direction, `turn` keeps the length and
takes the direction, and `fixed` is refused. Refused, with the reason in
words: another curve, a projected spline or one a derived offset
computes, an equation curve, a point that is no fit point of it, a side
without a tip, a tangent of no length, an end a smooth constraint holds,
and a handle whose length and direction its dimensions or relations
hold ("dimensions hold this handle's length and direction; change their
values to change the tangent"; for a tip coincident with a point "the
handle's tip is held on a point; move the point or delete the constraint
to change the tangent"). Auto Constrain with `dimensions` holds
every fit point tangent no handle relation frees with a driving
`handle_length` and `handle_angle` ([Auto Constrain holds every fit
point tangent](sketch-constraints.md#auto-constrain-holds-every-fit-point-tangent)).

```json
{"cmd": "sketch.set_spline_tangent", "sketch": "F1", "curve": "c1", "point": "p3", "to": [10, 20]}
```

Converting the sketch to a 3D sketch keeps an own tangent at an open
spline's start or end as a `free` end with that tangent; 3D sketch
splines have tangents at their ends only, so inner fit points' own
tangents become automatic there.

### Splines the kernel cannot build

Insert DXF makes its splines in the form the geometry kernel builds
([Insert DXF splines the geometry kernel
builds](import-export.md#splines-in-the-form-the-geometry-kernel-builds)).
A spline in another form, which the kernel cannot build, is settled when
its design loads, and a curve the kernel refuses is named by the
recompute.

**Saved designs.** When a design file loads, a sketch's spline by
control points whose knots the kernel does not take (an inner knot more
than `degree` times, an end knot more than `degree + 1` times, knots
within 1e-9 one as the view groups them) is made in the form it builds
with Insert DXF's rule (`kernel_pieces`): one spline where its pieces meet
(1e-6 mm), with one control point at each joint; split where they do not;
the extra copies of an end knot dropped with the control points they
leave without influence. The pieces keep the sketch's own point
entities: the first keeps the spline's id (its constraints and
references stay on it), the others get new ids, right after it in
`entities`. A control point no spline uses any more is removed when
nothing else in the sketch names it (no curve, constraint, dimension,
offset, pattern, projection, block or step) and it is not fixed; it stays
otherwise. The load's warnings (`Document::load_warnings`, shown when the
design opens) say what was changed per sketch: `sketch Sketch1: splines
saved in a form the geometry kernel cannot build, so that they were not
shown and bounded no profile, are now in the form it builds, with the
same shape; joined into one spline where their pieces meet: 1` (and
`split where their pieces do not meet: 1, now 2 splines`, `without the
end control points that had no influence on their shape: 1`). A spline
that cannot be a curve at all (a weight that is not positive, decreasing
knots, no length) stays as it is and is named by the recompute. Saved
again, the design opens without the warning. Code:
`core/sketch/src/kernel_splines.rs` (`settle`, `has_unsettled`),
`core/model/src/file/kernel_splines.rs`.

**The recompute names a curve the kernel refuses.** After its solve, a
sketch asks the kernel about every curve the view gets as a spline
(splines by control points, fit point splines, conics), built as the view
builds it (`app/framework/ModelShapes.cpp`: knots within 1e-9 one, a knot
vector of the wrong length the clamped uniform one). A curve the kernel
cannot build is named in the sketch's warnings at the box of its control
points: `a spline of the sketch cannot be built by the geometry kernel, so
it is not shown and bounds no profile: a knot inside it repeats more often
than its degree` (or `a knot at one of its ends repeats more often than
its degree plus one`, `its knots decrease`, `all its knots are the same,
so it has no length`, else the kernel's own reason). Every other curve is
shown and bounds profiles. The view also logs the sketch and curve it
leaves out. `Kernel::curve_refusal` answers (OCCT: the curve built alone
as `free_curves` builds a free edge; the mock kernel: OCCT's rules on
B-spline data and knot multiplicities; other kernels: not supported, no
warning). Finish Sketch stays one undo step.

Tests: `core/sketch/src/kernel_splines_4817_tests.rs` (the problems in
words; a two-piece chain one spline, the same curve at 41 parameters, the
unused joint point removed, the line untouched, nothing done again; a
jump split into two with every point kept; a dropped point a constraint
names kept; an extra end knot dropped; the load warning's text) and
`core/model-tests/sketch-curves/src/sketch_kernel_splines_4817_tests.rs`
(a sketch with a line and a stored spline whose inner knot repeats four
times, built directly: the recompute names it and the line keeps its
geometry; saved and opened, it is one spline or two, the load says so,
the recompute warns no more, saved again it opens without a warning).

### Conic curves in a sketch

A sketch's `conic` runs from `start` to `end`; its end tangents meet at the
shoulder `apex`, and `rho` (0 < rho < 1) shapes it: 0.5 is a parabola, less
an elliptical arc, more a hyperbolic one. It is exactly the rational
quadratic Bezier with the control points `start`, `apex`, `end` and the
weights 1, `rho / (1 - rho)`, 1; the middle of the curve lies `rho` of the
way from the chord's middle to the shoulder. The shoulder is an ordinary
sketch point: constraints and dimensions hold it as any other, and a
dragged shoulder reshapes the conic, its end tangents always running
through it. `rho` is no solver unknown: the solve takes it as given.

```json
{"cmd": "sketch.conic", "sketch": "F1", "start": [0, 0], "end": [20, 0],
 "apex": [10, 10], "rho": 0.7}
{"cmd": "sketch.set_rho", "sketch": "F1", "curve": "c4", "rho": "shoulder / 2"}
```

- **One undo step** each: `Add Conic to <sketch>`, `Change Rho in
  <sketch>`.
- **Rho as a value or a parameter:** a number is the conic's own (`rho` in
  the entity). A parameter's name, or an expression of parameters, makes
  the conic follow it: the sketch's `conic_rhos` lists `{"curve": "c4",
  "value": "<parameter>"}`, the parameter is the named one or the conic's
  own (slot `conics[c4].rho`, a parameter without unit), and the solve
  takes the conic's Rho from it, the entity's `rho` keeping the last value.
  A number given to a conic that follows its own parameter sets that
  parameter; `""` stops it following one (it keeps its value). A value
  outside (0, 1) is refused in words (the sketch fails to evaluate when a
  parameter it follows takes one). Deleting the conic deletes its
  `conic_rhos` record.
- **Copies have their original's Rho:** a pattern's copies, and a mirrored
  conic, which the sketch's `conic_links` ties to its original (`{"curve":
  "c8", "of": "c4"}`). A new Rho or a changed parameter reshapes them all,
  and `sketch.set_rho` on a copy sets the original's. A mirrored conic has
  a Rho of its own once a Symmetric between its points and the original's
  is deleted, the original is deleted, or either is trimmed; one mirrored
  in a design saved before `conic_links` has its own from the start.
- **Refused in words** (`sketch.conic`): `rho` outside (0, 1), two of the
  three points at one place (or one point given twice), and the shoulder on
  the line through the ends. `sketch.set_rho` refuses a curve that is no
  conic.
- **The `sketch` query** shows a conic with its fields, its spline form
  for a reader that wants one (`degree` 2, `control`: the point ids
  `[start, apex, end]`, `weights` `[1, w, 1]`), `rho_parameter` and
  `rho_expression` when it follows a parameter, and its solved `geometry`
  as a spline's (`degree`, `control` positions, `weights`, empty for a
  parabola, `knots` `[0, 0, 0, 1, 1, 1]`).
- **Constraints:** `coincident` at its ends and `tangent` or `smooth` at an
  end work as for an arc or a spline (a tangent line at an end runs
  through the shoulder); Perpendicular refuses a conic in words.
- **Profiles and features:** a conic bounds profile regions with the other
  curves (their area by quadrature, exact to well under a millionth), and
  Extrude, Revolve, offsets (as splines: an offset of a conic is no conic),
  projections into other sketches (as a rational spline) and the DXF
  export (a rational `SPLINE`) take it as the spline it is. A 3D sketch has
  no conics: converted or pasted into one, a conic becomes its rational
  quadratic spline. Copy and Paste keep a conic with its Rho as a number.
- **Edits keep a conic:** a piece of a conic is a conic on the same curve,
  with a new shoulder where the piece's end tangents meet and a Rho of its
  own. Trim, Break and Split at Point leave conics (the pieces of a broken
  conic smooth where they meet, when the sketch still solves with a
  `tangent`); Extend runs a conic on along its own continuation to the
  curve it reaches, as far as that is a conic with a shoulder (a hyperbola
  stops short of its asymptote, an ellipse before half of it). The piece's
  Rho is a number of its own. Blend Curve starts from a conic's end as
  from any open curve. Sketch Fillet rounds its shared corner with a
  line, circular arc or another conic: it trims the conic to the exact
  piece left at the tangent point and joins that end to the new arc with
  Coincident and Tangent; the old sharp remains on the line or circular
  arc when there is one. A radius that does not fit at the conic corner
  is refused in words.
- **The `.solidcraft` import** maps a conic to a `conic` with its ends,
  shoulder and Rho.

Code: `core/geom2d/src/conic.rs` (the curve and its pieces),
`core/sketch/src/conic.rs` (the tool and `SketchEdit::set_conic_rho`),
`EntityKind::Conic` and `ConicRho` (`core/sketch/src/lib.rs`),
`SketchDef::conic_rhos`, `conic_links` and the solve (`core/sketch/src/def.rs`,
`solve.rs`), the edits in `core/sketch/src/modify.rs` (`reshape`,
`extend`).

Tests: `core.sketch` (`conic.rs`' own and `core/sketch/src/conic_tests.rs`),
`core.model.sketch-curves`
(`core/model-tests/sketch-curves/src/sketch_conic_2236_tests.rs`), the
`.solidcraft` import's unit test (`conic.solidcraft.json`), the UI tests
`tools/ui-sketch-conic-test.sh`.

### Equation curves in a sketch

An equation curve is a curve given by formulas in the design's
expression language with its parameters: an explicit `y = f(x)`, a
parametric `x(t), y(t)` or a polar `r(t)` over a range. It is drawn as a
fit point spline (`fitted_spline`) through points the formulas place; the
sketch keeps the formulas beside the spline, in its `equations`, and
places the points again from them whenever a parameter they use, or a
table they look values up in, changes.
`sketch.equation_curve` makes one, `sketch.edit_equation_curve` changes
it (their fields and results: the rows above); both are model commands
of their own (classes). One undo step each: `Add Equation Curve to
<sketch>` and `Edit Equation Curve in <sketch>`; the work steps' kinds are
`equation_curve` and `edit_equation_curve` (the edit's step names the
curve as `changed`). Code: `core/sketch/src/equation.rs` (the record, the
formulas, the points and the edits), `core/model/src/features/sketch.rs`
(the evaluation places them before the solve),
`core/model/src/document/equation_curves.rs` (a renamed parameter renamed
in the formulas), `core/model/src/document/parameter_readers.rs` (a
parameter they use is not deleted: `parameter Rise is used by an Equation
Curve of Sketch1`; a feature's own one stays as a user parameter when the
feature is deleted), `core/model/src/document/table_readers.rs` (a renamed
table or column too; a table they read is not deleted) and
`core/model-api/src/sketch.rs` (the commands).

```json
{"cmd": "sketch.equation_curve", "sketch": "F1", "mode": "parametric",
 "x": "r*(cos(t)+t*sin(t))", "y": "r*(sin(t)-t*cos(t))", "start": 0, "end": 2}
{"cmd": "sketch.equation_curve", "sketch": "F1", "mode": "polar",
 "r": "a + b*t", "start": "0 deg", "end": "720 deg"}
{"cmd": "sketch.edit_equation_curve", "sketch": "F1", "curve": "c9", "y": "x^2/10"}
```

- **The formulas.** The variable is `x` for an explicit curve and `t`
  otherwise; inside the formulas it hides a parameter of the same name. By
  default (`variable_unit` `none`) it is a plain number: an explicit
  curve's `x` in the design's length unit, a parametric curve's `t` as it
  is, a polar curve's `t` in radians, and a plain number given to `sin`,
  `cos` or `tan` is in radians there, so that `x^2/20` and
  `r*(cos(t)+t*sin(t))` read as on paper. Parameters keep their units: a
  formula gives a length, or a plain number in the design's length unit
  (`x^2/20` at `x` = 10 is 5 mm in a millimetre design). A polar curve's
  point is `(r cos t, r sin t)`.
- **The range.** `start` and `end` are kept as expressions: an explicit
  curve's in the design's length unit (a bare number is one; a number
  given to the command, mm, is kept as `-10 mm`), a polar curve's in the
  design's angle unit (`720 deg`), a parametric curve's plain (`2*PI`; an
  angle is read in radians). They may use parameters.
- **The points.** Evenly spaced values of the variable over the range; as
  many as keep the spline within the tolerance of the formulas, checked a
  quarter, half and three quarters of the way between the points (to four
  fifths of the tolerance, so that it holds between those places too), at
  least 8 and at most 200 (a spline through more takes the solver too
  long). A curve that reaches 200 points still farther away is made with
  a warning naming the deviation reached. A curve that ends where it starts
  (within the tolerance) is closed: its point at the end is the one at the
  start, listed once, and the spline is smooth (C2) there.
- **Fixed, and following the parameters.** The curve's points are fixed
  for the solver, so a drag never bends it; other curves may share them
  (a line from the curve's end). Before every solve, the sketch's
  evaluation and every sketch edit place the points again from the
  formulas with the parameters as they are, the same number of them, so a
  changed parameter moves the curve and what is joined to it at the next
  recompute; an edit of the curve places as many as its tolerance needs.
  A curve whose formulas fail after a change (a value without a
  finite result) keeps its last shape with the warning
  `an equation curve keeps its last shape: …`; one that deviates more than
  its tolerance with its points warns to edit it; a profile curve that
  comes to cross itself warns.
- **Kept joined across an edit.** `sketch.edit_equation_curve` keeps the
  start point's id, and an open curve's end point's, so geometry joined
  there stays joined; points the edit leaves unused are deleted with the
  constraints on them, unless another curve uses them (they then stay, not
  fixed).
- **When the formulas go.** A curve that is deleted, or that an edit
  leaves as no fit point spline, loses its formulas and stays the geometry
  it is. So does one that goes into a sketch block, by Create Block or
  drawn while the block is open in place, at Finish Block: it is the
  block's plain spline in the sketch too, its points are no longer fixed, a
  changed parameter leaves its shape, and the instance moves and turns as
  any other ([Sketch blocks](#sketch-blocks)). Insert Point keeps
  them: the curve has one point more, placed with the others from the
  formulas. A copy of one (Copy and Paste, Move/Copy with Create Copy, a
  pattern's or a mirror's copy) is an ordinary fit point spline; a Move of
  the curve itself is undone by the next solve, which puts its points where
  the formulas do.
- **Renamed parameters.** A parameter renamed is renamed in the formulas
  and the range too, in the undo step of the rename. The variable is never
  renamed inside its formulas.
- **A copy of the sketch or its component** (Save Component as Design, a
  design inserted as a copy, Paste New, a sketch pasted as a new sketch)
  keeps the formulas. Into another design it brings the
  parameters and tables they name, with what those use; one that has
  another name in the copy is named so in the copy's formulas.
- **Units of its own.** A curve copied from another design
  keeps that design's default units, as a copied parameter does, in its
  record's `expression_units` (`{"length": "mm", "angle": "deg"}`, both
  needed). Wherever this section says the design's length or angle unit,
  they are meant instead: a plain `x`, the plain numbers of the formulas and
  the bare numbers of the range. So `y = x^2 / 20` over 0 to 10 of a
  millimetre design keeps its size in an inch design. They stay through
  `sketch.edit_equation_curve` (a new formula is read in them), further
  copies and a change of the design's units. A curve made in the design has
  none and leaves them out. A number given to a command for the range is mm
  or radians as ever.
- **Refused in words:** a formula that does not read (`the formula y does
  not read: …`) or names an unknown parameter (the expression's own
  message, `k is not a parameter`), a formula the mode lacks or one it
  does not have, a value that is not finite inside the range (`the formula
  y cannot be evaluated at x = -1: …`), a formula that gives a value with
  other units than a length, an empty or reversed range, the same point
  twice in a row, a tolerance out of its range, and a profile curve that
  crosses itself (`make it construction geometry, or change its range or
  formulas`; a construction curve that crosses itself is made with a
  warning).
- **The definition.** The sketch's `equations` list, each
  `{"curve": "c9", "mode": "parametric", "x": "…", "y": "…", "start": "0",
  "end": "2", "tolerance": 0.01}` (the formulas the mode does not use left
  out); the curve is its `fitted_spline` entity, whose points are fixed. A
  record that names no fit point spline, or a curve twice, is refused.
- **The `sketch` query** lists them as `equations`, each record with
  `point_count` and `variable` (`x` or `t`).
- **Edit Formula** (`formula_help`, see [Formula assistance](parameters.md#formula-assistance)):
  with `variable` (`x`, `t`) the formula is an equation curve's: the
  variable's tokens are `local`, not `unknown`, and `result` is the
  formula's value at `variable_value` (1 when left out) evaluated as the
  curve evaluates it, in mm; with the record's `expression_units` in those
  units.
- **The `.solidcraft` import** keeps SolidCraft's equation curves (format
  44) as these: `explicit` without `x`, `parametric` with it, closed on a
  periodic spline, the parameters by their MitCad names; one whose
  variable takes its range's unit (`variable_unit` `range`) keeps its
  formulas with that unit ([below](#equation-curve-variables-with-a-unit)).

Tests: `core.sketch` (`core/sketch/src/equation_tests.rs`: `y = x^2/20`
on [-10, 10] within the tolerance at 401 values, an involute whose
parameter `r` changes and is followed, a full circle closed and smooth, a
polar spiral `r = a + b*t`, a line joined at the curve's end kept joined
after an edit of the formula, each refusal, renames, numbers of the
range, the file form), `core.model.sketch-curves`
(`sketch_equation_curve_2237_tests.rs`: through the JSON api, a set and a
renamed parameter, one undo step each), `core.model.assembly`
(`copied_curve_units_6908_tests.rs`: both kinds of equation curves copied
from a millimetre design into an inch design), `core.model.api`
(`formula_help`'s variable), `core.import-solidcraft`
(`equation-curves.solidcraft.json`) and the UI test
`tools/ui-scripts/sketch-equation-curve.mitcad-ui` (Linux
`tools/ui-sketch-equation-curve-test.sh`).

#### Equation curve variables with a unit

An equation curve's variable may carry a unit: `variable_unit` is `none`
(a plain number as above, the default and what a record leaves out),
`length` or `angle`. Code: `VariableUnit` in `core/sketch/src/equation.rs`.

| mode | `none` | `length` | `angle` |
|---|---|---|---|
| explicit (`x`) | `x` a plain number in the design's length unit | `x` a length | refused |
| parametric (`t`) | `t` a plain number | `t` a length | `t` an angle |
| polar (`t`) | `t` a plain number in radians | refused | `t` an angle |

- **Inside the formulas** a length or angle variable is that quantity,
  so a formula reads with its units: `t^2 / (10 mm)` is a length when `t`
  is one (with a plain `t` it is the inverse of a length and refused),
  `20 mm + t / 5` adds two lengths, `cos(t)` of an angle needs no
  convention. A formula still gives a length, or a plain number in the
  design's length unit.
- **The range** of a length variable is read as lengths (a bare number in
  the design's length unit; a number given to a command, mm, kept as
  `-10 mm`), of an angle variable as angles (a bare number in the
  design's angle unit; a number given to a command, radians, kept as
  `90 deg`). An explicit curve's range is a length and a polar curve's an
  angle whatever the unit.
- **Refused in words:** `an explicit curve's variable x is a plain number
  or a length, not an angle` and `a polar curve's variable t is its angle:
  a plain number or an angle, not a length`. A value that cannot be
  evaluated names the variable with its unit (`the formula y cannot be
  evaluated at t = 0 mm: …`).
- **The definition** names `"variable_unit": "length"` (or `"angle"`) in
  the record; a plain variable's record has none. The `sketch` query's
  `equations` give every record's `variable_unit` (`none` too).
- **`sketch.edit_equation_curve`** keeps the unit when `variable_unit` is
  left out; a unit given changes how the range kept and the formulas
  read.
- **Edit Formula** (`formula_help`): `variable_unit` (`length`, `angle`)
  makes `variable_value` a value in the design's length or angle unit
  and the variable that quantity.
- **The `.solidcraft` import**: a SolidCraft curve whose variable takes
  its range's unit (`variable_unit` `range`, format 46) gets the unit its
  range has (`length`, `angle`, else `none`), its formulas and range as
  the file writes them ([solidcraft.md](../../../import-solidcraft/docs/solidcraft.md)).

Tests: `core.sketch` (`equation_tests.rs`, `a_variable_with_a_unit`: a
length `t` with `a + t^2 / (10 mm)` following `a`, the record's form, the
range's numbers in mm, an explicit length `x`, parametric and polar angle
`t`, the refusals), `core.model.api` (`formula_help` with a length
variable) and `core.import-solidcraft` (the length curve of
`equation-curves.solidcraft.json` with the file's formulas, its points
where the file's spline has them).

### Points that become one

Curves are joined only through a shared point (Offset's chains, the
chain selection, the free-end markers); two ends held together by a
point-to-point `coincident` are two ends. So (`sketch/points.rs`):

- `sketch.extend`: when the extension's nearest hit lies on an existing
  point (within the tolerance of the full-turn check), the extended end
  becomes that point: a point of the curve reached first, else any other
  (the lower id), never one of the extended curve. A projected point, or
  one a derived offset computes or a pattern makes, is the model's: the
  end is a new point with a point-to-point `coincident` to it. Elsewhere
  the end point stays: when only the extended curve ends it and it is not
  fixed, projected, computed or a pattern's, it moves onto the curve
  reached and keeps its id, its constraints and its dimensions (the extent
  constraints of the curve, its length, arc length and midpoints, go), and
  a `coincident` holds it on the curve; a dimension on it whose parameter
  is a plain number of its own takes the value it measures after the move,
  one with an expression or a shared parameter keeps its value and holds.
  Any other end is a new point on the curve reached. A hit in the middle
  of a curve (a T junction) is not a split; collinear lines stay two
  lines.
- `sketch.trim`: a cut end that lies on an existing point (within the same
  tolerance as Extend's; where the two curves touch, whose computed
  contact is only accurate to about 5e-5 of the sketch size, within that)
  becomes that point by the same rules: a point of the crossing curve
  first, else any other (the lower id), never one of the trimmed curve; a
  point that is none of the crossing curve's points (a lone point, another
  curve's end) is held on it with a point-on-curve `coincident` unless one
  holds it there already; a projected, computed or pattern point holds a
  new end with a point-to-point `coincident`. A point-on-curve of the
  joined point on the trimmed curve, which its end then holds, goes. So
  both curves of a crossing, trimmed there one after the other in either
  order, end in one point, also two arcs that touch. A cut in the middle
  of the crossing curve (a T) is a new point on it. A joined end that
  meets a curve there tangentially (the crossing curve or another curve
  ending at the joined point; directions within 1e-3, as a cut where
  curves touch) gets a `tangent` to it, as the Line and Arc tools add one
  when drawing tangentially: not where an active `tangent` or `smooth`
  between the two holds there already, not between two lines or with an
  ellipse or a derived offset's curve, and not when the others already
  imply it or it conflicts (the solve's redundant or conflicting
  constraints would grow). When such a tangent takes the place of the
  cut-off end (a trim that cuts off one end), a `tangent` that held that
  end to a curve that met it there and no longer touches the trimmed curve
  (the two share no point) goes: it held the joint that is gone. A tangent
  that still constrains something real stays: one at a point the curve
  still has, one between curves that still share a point, and every
  tangent where no new one took the old one's place (a join at an angle, a
  trim that splits a curve in two). So a slot extended by a second one,
  its old top trimmed where its arcs touch the new sides, stays held.
- `sketch.add_constraint` with a `coincident` between two points that are
  both ends of curves (lines, arcs, elliptical arcs, spline ends) merges
  them: one is kept (a fixed point over a free one, else the one more
  constraints and dimensions name, else the lower id) and everything that
  named the other (curve ends, constraints, dimensions, text frames) names
  the kept one. Constraints and dimensions that then say nothing go (a
  distance between the two points, a point-on-curve on a curve the point
  ends after the merge, the same constraint twice); a point symmetric to
  itself about a line becomes a point on the line. Of an inactive and an
  active constraint the merge makes the same, the active one stays (see
  [Inactive constraints and
  dimensions](sketch-constraints.md#inactive-constraints-and-dimensions)).
  The sketch is solved with the coincidence first, where it solves, so the
  kept point is where the solve puts it; a merged sketch that does not
  solve, or that the merge over-constrains, is refused, and nothing
  changes. It stays a constraint when either point is no curve end (a lone
  point, a centre, a spline's inner point), one curve has both points,
  both are fixed, or either is projected, computed by a derived offset or
  a pattern's. Point-to-point `coincident`s a sketch already has stay
  constraints: only a new one merges.

### Constraint commands in sketch-constraints.md

More of `sketch.add_constraint` and `sketch.set_diameter` in
[sketch-constraints.md](sketch-constraints.md): [A constraint replacing a
redundant one](sketch-constraints.md#a-constraint-replacing-a-redundant-one),
[A constraint only checked](sketch-constraints.md#a-constraint-only-checked),
[Automatic drawing
constraints](sketch-constraints.md#automatic-drawing-constraints)
and [Radius and diameter switched in
place](sketch-constraints.md#radius-and-diameter-switched-in-place).

### Perpendicular to a spline

`perpendicular` (`a`, `b`) takes a line and a `spline` or `fitted_spline`
in either order: the line holds a right angle to the spline's tangent
where they meet, one relation that removes one degree of freedom and adds
no helper geometry. Where they meet:

- at a place the line meets already: an end of the spline (clamped knots)
  or a fit point where an end of the line, or a point held on the line,
  is; or a point of the line held on the spline by a `coincident`, also
  between fit points. The relation shares that place (the point's
  parameter on the spline), so the line turns about it and keeps it
  through edits of the spline;
- else at a contact of its own: a spline parameter, starting where the
  spline is nearest to crossing the line at right angles, which the solve
  keeps on the line too; it follows that crossing as the geometry changes.
  A relation picked at a place starts at the crossing nearest that place
  instead (below).

A spline with a circle, an arc or another spline is refused in words
("Perpendicular takes a spline only with a line"); an ellipse, an
elliptical arc, a conic and a point are refused ("Perpendicular takes
lines, circles, arcs and splines, not an ellipse", "… not an elliptical
arc", "… not a conic", "… not a point"). Two lines, a line and a circle or
arc, and two circles or arcs are the definition's `perpendicular`.
Removing the relation removes only it (a `coincident` that holds the
contact stays); one undo step adds or removes it whole.

A line of the sketch at right angles to a curve that a derived offset
computes (an offset of a chain with a spline or an ellipse, whose curves
are not solver unknowns, for instance an offset of a projected spline)
runs along the source curve's normal where it meets the exact offset: the
offset's tangent there is the source's. A `coincident` of a point of the
line on the same result curve gives the place (the solver's
`PointOnOffset` parameter); without one the place is free along the part
of the source the result comes from, starting where the offset is nearest
to crossing the line at right angles, and kept on the line. A round
corner arc of such an offset, and a curve other than a line with a result
curve, are refused in words. The relation follows the offset's distance
and its source.

#### Perpendicular to a spline at the picked place

A `perpendicular` of a line and a `spline` or `fitted_spline` (or a curve
a derived offset computes) whose line and curve share no point holds its
right angle at a contact of its own. Where the line crosses the curve more
than once, or not at all, the place where the curve was picked chooses
that contact:

- `sketch.add_constraint` takes `near` (`[x, y]`, sketch coordinates):
  where the curves were picked. For such a `perpendicular` without an `at`
  of its own, the relation stores `at`, the parameter of the curve's point
  nearest `near` (the curve as the sketch solves at that moment); for any
  other constraint `near` is ignored. The Perpendicular tool sends the
  click on the spline; picks taken from the selection send none.
- `perpendicular`'s `at` (optional, a number; saved with the sketch): each
  solve starts the contact where the line, extended both ways, crosses the
  curve nearest the curve's point at `at` (the curve as it is then), so
  the relation keeps that crossing through edits of the spline or the
  offset, recompute, save and open; where the line crosses the curve
  nowhere, at the curve's point at `at` itself, and the solve brings the
  line there. A parameter is kept rather than a position, so that moving,
  rotating or scaling the sketch's geometry keeps the same crossing. The
  solve slides such a picked contact along the spline far more reluctantly
  than it moves a point, so a line that turns far to reach its right angle
  turns about the picked place; the contact leaves it only where the right
  angle cannot be had there.
- A place the line meets already (a clamped end or a fit point the line
  meets, a point of the line held on the curve by a `coincident`) is the
  contact, whatever `at` says. Without `at` (a pick from the selection)
  the contact starts where the curve is nearest to crossing the line at
  right angles. `at` on a Perpendicular of other curves is ignored.

Example: `{"cmd": "sketch.add_constraint", "sketch": "F1", "constraint":
{"type": "perpendicular", "a": "c2", "b": "c1"}, "near": [21, 1.6]}`, with
`c2` a line and `c1` a spline, stores the Perpendicular with `at`, the
spline's parameter at its point nearest (21, 1.6).

Solver: `Constraint::Perpendicular` of a line and a spline
(`System::setup_spline_perpendicular` gives the relation a contact
parameter of its own), `Constraint::OffsetPerpendicular { line, curve,
left, at }`, and in `prepare.rs` `perpendicular_plan` and
`perpendicular_equations` (`SplineEq::PerpLine`, `EqKind::OffsetLine`);
`System::seat_perpendicular_contact` (`core/solver/src/system.rs`, called
from `Built::new` in `core/sketch/src/solve.rs`) seats a picked contact.
Sketch: `def.rs` (`perpendicular_kinds`, `check_derived`),
`SketchEdit::picked_place` (`core/sketch/src/edit.rs`, called from
`add_constraint_edit` in `core/model-api/src/sketch.rs`) and
`offset_hold.rs` (`Holds::perpendicular`) for an offset's curve. The
sketch overlay draws the symbol at the contact, the crossing at right
angles (`app/sketch/SketchOverlay.cpp`, `perpendicularAt`); the
Perpendicular tool takes a spline with a line (`app/sketch/EditTools.cpp`,
`refusal`) and sends the picked place (`pickedPlace`).

Tests: `core/solver/tests/planar/perpendicular_spline_3902.rs` (degrees of
freedom with each kind of contact, an offset point's contact, refusals),
`core/solver/tests/planar/perpendicular_spline_pick_3946.rs` (either of
two crossings, no crossing, other constraints unchanged),
`core/model-tests/sketch-constraints/src/sketch_perpendicular_spline_3902_tests.rs`
(a line held between fit points, at a fit point, crossing a spline, held
on a spline offset; a drag, the offset's distance, save and open, remove,
undo and redo; refusals),
`core/model-tests/sketch-constraints/src/sketch_perpendicular_spline_pick_3946_tests.rs`
(two crossings, the pick choosing each, kept after fit points are dragged
and after save and open; either pick order; a line that meets the spline
nowhere; a held point that wins over the pick; an offset of a spline
crossed twice).

### Sketch conflict messages as whole messages

A sketch's conflict texts ([Conflicting
constraints](sketch-constraints.md#conflicting-constraints)) and its
partly redundant items ([Rounded corners of offsets and partly implied
constraints](#rounded-corners-of-offsets))
are failures' texts (`notice::FeatureError`): what a person reads is one
whole message for each case, with only counts as values, so that the
application translates it as one (`docs/translations.md`); the sentences
that name the constraints and dimensions in words are the text's detail,
which agents, the log and `notice::FeatureError::agent_text` read. The
items themselves are painted: the refusal's `[conflicts: …]` line, the
`sketch` query's `conflicts`, a notice's `target`.

- **A sketch that does not solve** (`conflict::sentence`, its `error`):
  `conflicting constraints: 3 constraints and dimensions can't all hold
  with projected geometry` (`… with fixed geometry`, or neither), `…: a
  constraint or dimension can't hold with projected geometry` for one,
  `conflicting constraints: the projected geometry contradicts itself` (or
  the fixed geometry) for none; the count a plural template's.
- **A refused edit** (`conflict::blocked`): one message for each change
  (`conflict::Change`: the fillet, the chamfer, the trim, the extension,
  the split, the offset, the mirror, the pattern, the new constraint, the
  new dimension, the new value, the driving dimension, the equal spacing,
  the fix, the activated constraints, the move, the scale, the blend
  curve, the equation curve, the tangent, Auto Constrain, the coordinates
  written as expressions, the change) and case: blocked by the sketch's
  own constraints and dimensions, counted after a colon (`the fillet can't
  hold with other constraints of the sketch (in conflict: 1)`), by
  projected or fixed geometry alone (`the new dimension can't hold with
  fixed geometry`, no detail then: it says it all), or by nothing but what
  the change adds itself (`the fillet can't hold`). A change the others
  already imply in full says so for its kind (`the new constraint would
  over-constrain the sketch: it takes no freedom away, the others already
  fix all it constrains`; for a new dimension with `(it can be added as a
  driven dimension)`). The agents' detail names them: `the Equal between
  two lines can't hold with the fillet`; the `[conflicts: k14]` line
  follows the whole text.
- **A partly redundant item** (`conflict::partly`, information in the
  `sketch` query's `notices`): one message for each kind of constraint and
  dimension and for one or several degrees of freedom (`the Symmetry
  partly repeats the others; it still removes one degree of freedom`, `the
  radius partly repeats the others; it still removes 2 degrees of
  freedom`); its `target` paints it, `partly_redundant` gives its id and
  count.

The application reads the blocking item's words for its Replace notices
from the detail (`sketch/SketchConflict.cpp`, `splitConflict`), and the
Sketch Palette shows a sketch's `error` without its detail
(`SketchModel::load`).

Code: `core/sketch/src/conflict.rs`. Tests: its unit tests
(`constraints_and_dimensions_are_named_by_what_the_user_sees`),
`core/model-tests/sketch-constraints/src/sketch_conflict_message_1566_tests.rs`,
`sketch_partly_redundant_1992_tests.rs`, `app/tests/sketch_conflict.cpp`
and the UI test `tools/ui-scripts/sketch-conflict.mitcad-ui`.

### Sketch dimensions from midpoints

The point slots of the distances between points and of the distance from
a line take the midpoint of a line or an arc, `c<n>:mid`, as constraints
do ([Midpoints as constraint
points](sketch-constraints.md#midpoints-as-constraint-points)):
a slot is positioned from its dashed centre line's middle and measured
from one rounded end's tip to the other's, with no point entity at
either.

- **Where.** `distance` (`a`, `b`), `horizontal_distance` and
  `vertical_distance` (`a`, `b`, signed or not) and `point_line_distance`
  (`point`) in `sketch.add_dimension` and in the sketch (`{"type":
  "distance", "a": "c9:mid", "b": "c11:mid"}`). Nothing else: not the
  other dimension types (`tangent_point_distance`'s `point`,
  `linear_diameter`'s `entity`), and a plain id never reads as a
  midpoint. Written as read; the sketch query lists them so.
- **What.** The midpoint as the curve has it (a line's `(start + end) /
  2`, an arc's point halfway along it). A driving one holds the point of
  the solve's own system that stands in for the midpoint (as for a
  constraint), so the curve follows the value: a slot's middle moves to
  the distance typed, and a distance between its tips sets its full span
  (its centre line becomes the span less the width). A driven one
  measures where the curve is.
- **Refused.** The midpoint of another curve (`k9: c9 is not a line or an
  arc`), before any solve; a line's midpoint from the line itself (`k9: a
  line's midpoint has no distance from the line`).
- **Edits.** Removing the curve removes the dimensions from its midpoint.
  Trim, Extend, Extend to Meet and Fillet treat them as the constraints on
  the midpoint (a fillet's full-side line takes them over); Break and
  Split at Point drop them with the note `a dimension from the split
  curve's midpoint was removed: no piece has the old middle`. Copies name
  the copy's midpoint. Convert to 3D Sketch carries them as dimensions
  from a point held at the midpoint (see sketch-3d.md); a copy into a 3D
  sketch leaves them out with the others it leaves out. Drawings
  (`drawing.rs`) place them at the midpoint.

Sketch Dimension (`app/sketch/EditTools.cpp`): at the middle of a
construction line or arc (a slot's dashed centre line or centre arc) a
click picks its midpoint (the midpoint triangle shows, a point there
wins), and after a midpoint so does a click at another line's or arc's
middle. At a solid line's or arc's middle a click picks the curve (its
length, radius or diameter), and the right-click menu there starts with
*Midpoint*, which picks the midpoint; the arc's Center, Tangent Near and
Tangent Far stay in that menu. A midpoint with a point, another midpoint,
a line, an axis or the origin makes the distances above (a centre line
takes it as a line); with a circle's tangent side it makes none.

Code: `core/sketch/src/lib.rs` (`DimensionKind`, `positions_mut`,
`holds_middle_of`), `solve.rs` (`planar_dimension`, `measure`, the
stand-in points), `def.rs`, `modify.rs`, `modify/breaks.rs`,
`modify/meet.rs`, `spatial_convert.rs`, `spatial_clipboard.rs`,
`core/model-api/src/drawing.rs`. Tests: `cargo test -p mitcad-sketch
midpoint_dimensions_4587`
(`core/sketch/src/midpoint_dimensions_4587_tests.rs`: the ids read and
written; horizontal, vertical and slanted slots' middle and full span;
driving the middle and the span; the dimension following the curve;
removed and split curves; copies; the 3D refusal) and the UI test
`tools/ui-sketch-midpoint-dimensions-test.sh` (a free slot positioned and
sized from its middle and tips, undo and redo; a reported design's slot,
driven, when the private test files have it).

### Make Driven and Make Driving

`sketch.set_driven` (`dimension`, `driven`, default true) is one undo step
named by the switch: **Make Driven in Sketch1** with `driven` true, **Make
Driving in Sketch1** with `driven` false, as `sketch3d.set_driven` names
its steps. Making it driven turns its own parameter into its reference
parameter under the same name. Driving again keeps the measured value; a
driving dimension that would over-constrain the sketch is refused in
words and the dimension stays driven. The sketch's context menu on one
selected dimension sends it (app/COMMANDS.md, Sketch Dimension).

Code: `core/model-api/src/sketch.rs` (`edit_command`'s label),
`SketchEdit::set_driven` (`core/sketch/src/modify.rs`). Tests:
`core/model-tests/sketch-constraints/src/sketch_driven_switch_2055_tests.rs`,
and steps 3 and 4 of `tools/ui-scripts/sketch-tangent-dimension.mitcad-ui`.

### Partly implied and redundant constraints

What the solve and the constraint commands do with constraints that the
others imply in full or in part, with singular points and with arcs that
could turn to the other side of their chord.

- **A constraint implied only in part is kept.** `sketch.add_constraint`
  (and `sketch.add_dimension`, `sketch.set_driven`, `sketch.set_active`
  and the holds of Move/Copy) refuse what the others imply in full: it
  raises the solve's redundant count and takes no degree of freedom away
  (`SketchEdit::require_needed` with `edit::Freedom`). A person reads one
  whole message for each kind of change (`conflict::implied`): "the new
  constraint would over-constrain the sketch: it takes no freedom away,
  the others already fix all it constrains", "the new dimension … (it can
  be added as a driven dimension)"; the agents' detail is "the new
  constraint would over-constrain the sketch: it takes no freedom away,
  the others already fix all it constrains (a dimension can be added as
  driven)". A constraint that contradicts the others is refused by what
  blocks it ("… can't hold with the new constraint", [Conflicting
  constraints](sketch-constraints.md#conflicting-constraints)). One that
  raises the count but takes at least one degree of freedom away is
  added: the centre of an arc tangent to two parallel offset lines slides
  along the corner's bisector (its radius is free); a `coincident` of the
  centre with the corner is two equations of which one (the centre on the
  bisector) follows from the tangents, and it fixes the radius. Where
  removing earlier geometric constraints brings the count back, they go in
  its favour first ([A constraint replacing a redundant
  one](sketch-constraints.md#a-constraint-replacing-a-redundant-one));
  else its redundant part is listed in `redundant` like any other, and
  undo, the constraint list and the sketch's status show it as any
  constraint.
- **A constraint redundant only in part is information.** The solver
  reports the newest constraint of a dependent set as redundant, also when
  only some of its equations follow from the others: a Symmetry of a
  construction arc's ends about the y axis, the arc's centre on the
  origin, is two equations (the ends' middle on the axis, the ends level),
  and with the ends equally far from the centre one follows from the
  other, while the Symmetry still takes a degree of freedom away. The
  `sketch` query tries each of the sketch's own redundant constraints and
  dimensions (at most eight; none of an offset or a pattern) without it,
  from the solved positions (`SketchDef::freedom_taken`): one whose
  leaving out raises the degrees of freedom stays in `redundant`, is
  listed in `partly_redundant` (`{"k9": 1}`: the degrees of freedom it
  takes away; only when there is one), is no warning, and is information
  about it in `notices` (its `target` the constraint's id): "the Symmetry
  partly repeats the others; it still removes one degree of freedom"
  (several: "… removes 2 degrees of freedom"; `conflict::partly`; one
  whole message for each kind of constraint and dimension). One the others
  imply in full takes nothing away and stays a warning ("Redundant: …
  follows from …").
- **Redundant constraints in words.** The sketch's own redundant
  constraints and dimensions (of no offset or pattern), when there are at
  most three and no fixed entity among them, are each a warning with the
  entities it names. A person reads one whole message for its kind of
  constraint or dimension, so that it is translated as one ("Redundant:
  the Coincident follows from the others", `warning_messages`;
  `conflict::redundant`); agents read in `warnings` (the text's detail)
  what it follows from: "Redundant: the Coincident between a point and a
  projected point follows from the Tangent between a line and an arc and
  the projected geometry" (`conflict::follows`). More are counted
  ("Redundant: 4 constraints follow from the others").
- **Singular points** (`mitcad_solver`'s `analysis::regular_nearby`): where
  an arc touches the line it ends on (its circle meets the line in a
  double point) the linearized equations lose rank, so the arc's ends
  would seem free to slide along the lines and a drag would get nowhere.
  Where a part of the sketch has consistent dependent equations and free
  unknowns, the analysis moves every unknown by up to 1e-3 of the sketch
  size (the same pseudo-random amounts every time), solves again from
  there, and takes the rank found there (with a stricter tolerance) where
  it is higher: a rank only drops at special points of the solution set.
  A drag that gets nowhere from such a point is taken again from a point
  beside it, and kept when it gets nearer (`solve::nudge`). Arcs at a
  distance round a triangle's corners, without the tangents, then have 3
  degrees of freedom (each arc's radius), nothing redundant, and dragging
  an arc changes its radius. An end of an offset's result line that a
  curve the offset did not make goes through starts each solve where it is
  along the line (`offset::seed`), not at the offset of its source's end,
  so such a drag stays.
- **A line distance between lines that are not parallel**: `line_distance`
  holds (and measures) the distance of the middle of the second line from
  the first, which is the lines' distance only where they are parallel.
  The solved sketch lists such dimensions in `not_parallel` (the `sketch`
  query, and an edit's `status`, only when there is one; the ends of the
  second line lie at distances from the first that differ by more than
  1e-5 mm), and warns "a distance between lines that are not parallel: it
  holds the middle of one line, not the lines' distance (the Dimension
  tool gives an angle for such lines)" (several: "2 distances between
  lines that are not parallel: …"), a warning of the sketch's evaluation
  and a notice of the query, whose `warning_entities` are their lines. The
  application draws them as in conflict. The equation of `line_distance`
  is the distance of the middle in every case.
- **Arcs keep their side.** A change of driving values (a dimension, a
  parameter, a configuration's value) is solved in steps (the solver's
  continuation); a step after which an arc lies on the other side of its
  chord (the sine of its sweep changed sign, each clearly away from a half
  circle) is taken again in halves, up to 8 times (`System::arc_sides`).
  Linked projections that moved are solved in steps the same way
  (`project::solve_followed`, up to 6 halvings), and one solve after which
  an arc changed its side is taken again in 4 steps. A fillet's arc keeps
  its sweep and its side when its dimensions are scaled by 1.5 and back.

Tests: `core/model-tests/sketch-offset/src/sketch_rounded_offset_1774_tests.rs`
(the triangle with partly implied coincidences, the singular arcs, the
line distance turned, a fillet scaled), the solver's `analysis.rs` and
`solve.rs` tests and
`core/model-tests/sketch-constraints/src/sketch_partly_redundant_1992_tests.rs`.

### Trim, Extend and Break

`sketch.trim`, `sketch.extend` and `sketch.break` change one curve; their
fields, cuts and joins are in their rows above.

- **Refused** for a projected curve, linked or not (with the `reference`
  flag or listed by a linked projection): `sketch.convert_projected`
  first ([Convert to Unlinked Sketch
  Geometry](#convert-to-unlinked-sketch-geometry)); the same holds for
  `sketch.extend_to_meet`, `sketch.fillet` and `sketch.chamfer`.
- **Curves first freed.** On a curve an offset made (either kind) all of
  that offset's curves first become plain sketch geometry, not tied to
  the source nor made again from it, with the note `the offset is no
  longer linked to its source` (see `offsets` in [the sketch
  definition](#sketch)). On a pattern's curve (an original or a copy) that
  pattern is first freed into plain sketch geometry, with the note `the
  pattern's copies are now plain sketch geometry` (see `patterns` in [the
  sketch definition](#sketch)). A linked Convert to Curve record that uses
  the curve is first unlinked, with a note, so that the next refit does
  not undo the edit ([Linked and edited Convert to
  Curve](#linked-and-edited-convert-to-curve)).
  The same holds for `sketch.extend_to_meet`, `sketch.fillet` and
  `sketch.chamfer`.
- A trim or an extension that ends on a derived offset's curve ends in a
  plain point, since its curves take no constraints.

#### Starting from the sketch as shown

`sketch.trim`, `sketch.extend`, `sketch.break` and
`sketch.extend_to_meet` first store the positions of the sketch as it
solves at that moment (as shown) in its definition, and the solve after
the edit starts from them. The stored positions are not those shown
after a parameter changes outside the sketch (the Parameters dialog, an
expression of a dimension): the sketch shows its solve with the new
values, while its definition keeps the positions of the last edit. The
edit makes the solve another system (a trimmed circle becomes an arc,
whose radius is its ends' distance from the centre), and from the stored
positions that system could solve to another of the sketch's solutions.
Starting from the shown positions, a click on a circle's cap above a
chord whose ends are held on the circle removes the cap between the
chord's ends, the rest of the circle becomes an arc ending at them, and
the chord and everything else stay where they were shown; one undo
brings the circle back. `sketch.extend_to_meet` stores the positions once
the picks are taken (curves that never meet, or ends that already meet
there, are refused before it): the ends it moves go to the meeting point
as solved, and every other point starts where it is shown.

Code: `core/sketch/src/modify.rs` (`SketchEdit::trim`,
`SketchEdit::extend`), `core/sketch/src/modify/breaks.rs`,
`core/sketch/src/modify/meet.rs` (`SketchEdit::extend_to_meet`).

#### Trim and Extend keep a mirror's copy

Mirror ties a copied line, circle or arc to its original with a
`symmetric` of the two whole curves ([Mirror holds each point
once](#mirror-holds-each-point-once)). `sketch.trim` and
`sketch.extend` change only the curve the command names; the copy stays
where it was:

- A line or an arc that a `symmetric` holds as a whole curve gets a
  **full side**, as Sketch Fillet's ([Sketch Chamfer and Fillet
  keep midpoints](#sketch-chamfer-and-fillet-keep-midpoints)):
  a new construction line or arc on the curve's old ends (and centre),
  which the `symmetric` moves to. The copy keeps every equation it had,
  so nothing new is redundant. A line trimmed at one end, or extended,
  keeps its old end on the line (a point-on-curve `coincident`, left out
  where the sketch holds it there already), so it runs along its full
  side; an arc shares its full side's centre and kept end and so its
  circle. A line or arc trimmed in the middle has one full side, from its
  first piece's start to its second piece's end: the line's pieces stay
  `collinear`, and an arc's pieces need no `equal`, both ends being on the
  full side's circle. An end that `sketch.extend` moves in place leaves a
  new point at the old place for the full side; an arc extended all the
  way round is `equal` to its full side. A `tangent` or `smooth` that
  held the curve's joint at an end it does not keep moves to the curve
  that keeps that end (the full side, or a split's second piece): left on
  the curve it would only repeat itself, the other curve's end being on
  the same circle or line anyway.
- A circle that `sketch.trim` makes an arc keeps what the `symmetric`
  held: the centres' `symmetric` (as Mirror's of points) and, where it held
  the radii, an `equal` with the other curve (a symmetry of an arc and a
  circle is not supported by the solve).

The sketch's degrees of freedom grow by no more than the same trim or
extension frees without the mirror. Where that one takes freedom away (a
line's cut-off end goes with its two), the mirrored one keeps the freedom
the sketch had: the copy's end is still there, and the full side's old
end, which holds it, slides along its line or circle. `sketch.break`
hands a `symmetric` of the whole curve over differently: it goes (below).

Code: `core/sketch/src/modify.rs` (`SketchEdit::trim`, `extend`,
`whole_full_side`, `circle_symmetries_to_centers`, `hold_on_line`).

#### Break and Split at Point

- **Where:** `crossings` (Break) splits at the cuts that bound the piece
  around `at`, found as `sketch.trim` finds them: crossing curves and
  sketch points lying on the curve. A crossing end on an existing point
  becomes that point, elsewhere a new point held on the crossing curve; a
  cut at a point lying on the curve splits there in that point, whose
  point-on-curve constraint goes. `point` (Split at Point) splits at the
  curve point nearest `at`, or at the existing point `at` names, which
  becomes the pieces' shared end (a projected or computed point holds a
  new end with a point-to-point `coincident`).
- **The pieces** share one point at each split. A line's pieces are
  `collinear`, each with the one before; an arc's or an elliptical arc's
  pieces keep the centre (and an ellipse's major point) and so stay on
  one circle or ellipse without an `equal`; a spline's pieces become
  splines by control points, `tangent` where they meet when the sketch
  still solves with it. A circle or an ellipse breaks between the two
  cuts around `at` into two arcs (the curve keeps the rest, a new curve
  the piece around `at`), a closed spline into two splines.
- **A spline whose own two ends meet**, as one point or as two that a
  `coincident` holds together, breaks (and `sketch.trim` cuts it) as a
  closed spline does. No piece ends at its old end points then: they go
  when nothing else names them, with a `coincident` that only held them
  together and with what held one of its tangent handles or control
  polygon segments. An end point that another curve, constraint or
  dimension names stays, and two named ones stay held together.
- **Constraints and dimensions** of the curve go to the piece they belong
  to: one on an end point keeps naming it (on the piece that has it), a
  point-on-curve goes to the piece the point lies on, a `tangent` or
  `smooth` to the piece at its point or the piece that touches the other
  curve, the rest stay on the first piece, which the others follow (a
  radius, a horizontal, a parallel). A `midpoint` on the curve goes (no
  piece has the old middle), and so do a line's `equal`, a `symmetric` of
  the curve, an arc length and what names a tangent handle of a fit point
  spline ([its pieces have
  none](sketch-constraints.md#constraints-on-fit-point-spline-handles)),
  each counted in `notes` in words; a line's `length` becomes a driven
  `distance` between its old ends, with a note.
- **At a joint**, `point` at an end of the curve where another curve ends
  too, or where a point-to-point `coincident` holds another curve's end,
  separates the joint instead ([Separating a joint](#separating-a-joint)):
  `made` is the curve, `separated` says what was done.
- **Refused** in words for a split at a free end of the curve, where nothing
  crosses it and no point lies on it (`crossings`), for a closed curve
  with fewer than two cuts or that `point` would open at one point, and
  for a projected curve (`sketch.convert_projected` first); an offset's
  or a pattern's curve is first freed with `sketch.trim`'s notes (above).

Code: `core/sketch/src/modify/breaks.rs`, `drop_met_ends` in
`core/sketch/src/modify.rs`.

Tests: `core/sketch/src/trim_met_ends_6888_tests.rs` (a spline whose own two
ends meet, cut by Trim, Break and Merge Regions),
`core/sketch/src/trim_cap_2788_tests.rs` (the cap trimmed with the
positions stored as shown and stored apart from them),
`core/model-tests/sketch-edit/src/sketch_trim_cap_2788_tests.rs` (the cap
trimmed after the diameter parameter changed, and the undo), `core/sketch/src/trim_mirror_4239_tests.rs` (a mirrored
line and arc trimmed at one end and in the middle, a mirrored slot's end
arc and side trimmed at one end and in the middle, a mirrored circle
trimmed into an arc and its copy trimmed too, a mirrored line extended
and an arc extended into a circle; each time the copy's points stay,
nothing new conflicts or repeats, and the freedom grows by no more than
the same change frees without the mirror).

### Extend to Meet in a sketch

`sketch.extend_to_meet` (`core/sketch/src/modify/meet.rs`) extends or
shortens two curves to a point where they meet, so that they end in one
shared corner point: two lines, a line and an arc, or two arcs. One undo
step, `Extend to Meet in <sketch>`; the work step's kind is
`extend_to_meet`, with both curves as `changed`. Its fields and result
are in its row above.

```json
{"cmd": "sketch.extend_to_meet", "sketch": "F1", "a": "c3", "at_a": [2, 0],
 "b": "c4", "at_b": [20, 12]}
```

- **Where they can meet:** on the whole carriers, the endless line
  through a line's ends and the whole circle of an arc: two lines meet in
  one point, a line and an arc or two arcs in none, one (touching, within
  a millionth of the curves' size) or two.
- **What stays:** the part of each curve around its pick, as Trim reads a
  pick. A line's end on the meeting point's side of the pick moves there,
  extending or shortening the line. An arc whose circle meets the other
  curve on the arc moves the end on that side of the pick; at a point in
  the arc's gap it can reach it either way round, giving two results, the
  end nearer the pick first. A result that would leave a curve without
  length, or close an arc, is not one.
- **Which result:** the results are ordered by the sum of the distances
  from their meeting point to the two picks, nearest first; results at
  one point keep the order above. `result` takes one of them, counted
  round (so `result` 2 of two results is the first again): the
  application's Tab steps through them. The application's tool computes
  the same list for its preview (`app/sketch/ExtendToMeet.cpp`).
- **One point:** a moving end that only this curve uses (and that is
  neither fixed nor projected) moves to the meeting point with its
  constraints and dimensions, which then measure the new place (as
  Extend's end does); an end shared with another curve stays with it, and
  the curve gets a new end. The two ends then become one point ([Points
  that become one](#points-that-become-one)).
- **Constraints and dimensions keep their meaning:** a `length` or an
  `arc_length` of either curve takes the new value (a parameter with an
  expression or shared with another dimension keeps its value, and the
  solve then follows it); a `horizontal`, `vertical`, `parallel` or other
  constraint of the curve stays; a `midpoint` on either curve goes, since
  the middle moves. Curves that meet tangentially (a line touching an
  arc's circle, two touching circles) get a `tangent` between them when
  the sketch still solves with it.
- **Starts from the sketch as shown** ([Starting from the sketch as
  shown](#starting-from-the-sketch-as-shown)).
- **Refused in words** (the message names no ids; its detail does for
  agents): one curve picked twice, a curve that is no line or arc, parallel
  lines, lines on one line, a line that misses an arc's circle, arcs
  whose circles do not reach each other or that share a centre, meeting
  points where a curve would shrink to nothing, and ends that already meet
  there. A projected curve or one a derived offset computes is refused as
  for `sketch.extend` (convert it first); a projected one (with the
  `reference` flag or listed by a linked projection) is named in the
  message by its order, `the first picked curve is projected …` or `the
  second …`, since an ordinary curve drawn over a projected one looks the
  same; an offset's or a pattern's curve is first freed, with
  `sketch.trim`'s notes ([Trim, Extend and Break](#trim-extend-and-break)).

Code: `core/geom2d/src/meet.rs` (`meet_results`) and
`core/sketch/src/modify/meet.rs` (`SketchEdit::extend_to_meet`).

Tests: `core.sketch` (`core/sketch/src/extend_meet_tests.rs`, among them
`the_meet_starts_from_the_sketch_as_shown_not_as_stored`;
`core/sketch/src/meet_projected_2840_tests.rs`), `core.model.sketch-edit`
(`core/model-tests/sketch-edit/src/sketch_extend_to_meet_2178_tests.rs`),
the UI test `tools/ui-sketch-extend-to-meet-test.sh`.

### Sketch Fillet

`sketch.fillet` rounds a corner, or several, with tangent arcs of one
radius (`radius`, a value: a number or an expression). A corner is given
by `a` and `b`, or by `curves` and/or `points` (several corners); giving
both forms is refused.

- **The corner is kept:** both curves are trimmed back to the tangent
  points, and the corner stays as a point on both curves (`coincident`
  with each, its constraints and dimensions kept). A length dimension of
  a line becomes the distance from its other end to the corner. A sketch
  fully constrained before stays fully constrained with the radius
  dimension. What held a trimmed line's whole extent moves to its full
  side ([Sketch Chamfer and Fillet keep
  midpoints](#sketch-chamfer-and-fillet-keep-midpoints)).
- **Curves:** lines, circular arcs ([Fillets at corners of
  arcs](#fillets-at-corners-of-arcs)), elliptical arcs ([Sketch Fillet at
  elliptical arcs](#sketch-fillet-at-elliptical-arcs)) and conics, each
  trimmed to its exact piece; a conic gets Coincident and Tangent at the
  join, found on its exact offset as an ellipse's is. Circles, ellipses
  and splines are refused. Two lines need not end together: two lines
  without a shared end are rounded where they meet.
- **Several corners** get one radius dimension (comment `fillet radius`)
  on the first arc and Equal from it to each other arc, so one parameter
  drives all. One command: one undo step, `Fillet in <sketch>`.

#### Rounded rectangles and fillets of several corners

`sketch.rectangle` with `radius` (a value: a number or an expression)
makes the rectangle of its `mode` and rounds its four corners: four
tangent arcs (`made`: the four lines, then the four arcs), the first with
a radius dimension (comment `fillet radius`) and the other three Equal to
it, so the one parameter drives all four. A radius of half the shorter
side or more is refused (`the corner radius 10 mm must be less than half
the shorter side (10 mm)`), and nothing is added.

`sketch.fillet` rounds several corners at once with `curves` and/or
`points` in place of `a` and `b`:

- `curves` (lines): every corner where two of them end at one point.
  Construction lines count only among construction lines, so a
  rectangle's construction diagonal does not spoil its corners; a point
  where three or more lines of one kind end is refused; two lines in
  line make no corner. Two lines without a shared end are the corner
  where they meet, as with `a` and `b`. Two lines whose ends are two
  points held together, as Trim leaves them, are a corner too, by the
  rule for arcs' held corners (below); a place where a third of the
  curves ends too, at a point of its own or at one of these two, is left
  out.
- `points`: each a point where exactly two lines of one kind end (the
  drawn ones, else the construction ones), or either of two line ends
  held together with no third curve at either; any other point is refused
  (`p9 is not the corner of two lines or arcs (no curve ends there)`).

Each corner is filleted as with `a` and `b`. Before anything changes, the
corners on each line must leave some of it: otherwise the refusal names
the line and the largest radius that fits (`the fillet radius 12 mm does
not fit on c2: its corners take 24 mm of its 20 mm, the radius must be
less than 10 mm`). Circular arcs count as lines do; any other curve but
those of the next two sections is refused.

```json
{"cmd": "sketch.rectangle", "sketch": "F1", "mode": "two_point",
 "a": [0, 0], "b": [40, 20], "radius": 5}
{"cmd": "sketch.fillet", "sketch": "F1", "curves": ["c1", "c2", "c3", "c4"], "radius": 5}
{"cmd": "sketch.fillet", "sketch": "F1", "points": ["p5", "p7"], "radius": "r1"}
```

The application's 2-Point and Center Rounded Rectangle and Sketch
Fillet's Curves or Corners send these (`app/COMMANDS.md`).

#### Fillets at corners of arcs

`sketch.fillet` rounds a corner where a circular arc ends together with a
line or with another circular arc, as it rounds two lines. The corner is
the point where the two curves end:

- `a` and `b`: a line and an arc, or two arcs, that end together at one
  point. Curves that end together at both ends (a half disc's line and
  arc, the two arcs of a lens) name no one corner and are refused (`c1
  and c2 end together at p3 and p4: pick the corner point to round`), as
  are curves that do not end together (`c1 and c2 do not end at one
  point: …`).
- `curves`: lines and arcs; every point where two of them end is a
  corner, as for lines (a whole profile of lines and arcs at once).
- `points`: each a point where exactly two lines or arcs of one kind end.

Two ends at the same place (within 0.01 mm) are one corner too when a
`coincident` holds them together: point to point, or one end on the
other curve (point-on-curve), as a Trim or an import leaves a corner. The
two curves, or either end point, name it. Both ends stay, each then a
point on its own curve, held together.

Of the circles of the radius tangent to both curves, the fillet is the
one on the side where the two curves bound the corner (between the
directions in which they leave it, as for two lines), nearest to the
corner: inside an arc's circle where the corner is convex on the arc's
side (a ring's outer corner), outside it where it is concave (a ring's
inner corner). The fillet arc is tangent to both curves (`tangent`). The
arc keeps its centre point and its radius, with their constraints and
dimensions; an arc length dimension of it and the midpoints on it, which
measured the piece cut off, are removed.

Before anything changes, every corner must have a fillet that touches
both curves ahead of the corner, and the corners on each curve must leave
some of it (along an arc, its length); otherwise the refusal names the
curve and the largest radius that fits, found by bisection (an arc's
fillets do not take of it in proportion to the radius): `the fillet
radius 14 mm does not fit on c5: its corners take 22.254033 mm of its 20
mm, the radius must be less than 13.333333 mm`, or, inside an arc's
circle too small for the radius, `the fillet radius 3 mm does not fit on
c3 at its corner with c6, the radius must be less than 2.5 mm`. Curves
tangent where they end together make no corner (a slot's joins):
`curves` leaves them out, `a` and `b` are refused (`c1 and c3 are
tangent at p2: there is no corner to round`), as is such a point (`p2 is
no corner: c1 and c3 are tangent there`). Conics and elliptical arcs use
the same corner selection with their exact offset intersections.

```json
{"cmd": "sketch.fillet", "sketch": "F1", "a": "c5", "b": "c2", "radius": 2}
{"cmd": "sketch.fillet", "sketch": "F1", "points": ["p3"], "radius": 2}
{"cmd": "sketch.fillet", "sketch": "F1", "curves": ["c5", "c2", "c6", "c3"], "radius": 2}
```

The geometry is `core/geom2d/src/fillet.rs` (with unit tests of the
tangent circles), the edit `SketchEdit::fillet_curves` in
`core/sketch/src/modify.rs`. The application's Sketch Fillet takes arcs
and such corner points (`app/COMMANDS.md`).

#### Sketch Fillet at elliptical arcs

`sketch.fillet` rounds a corner where an elliptical arc ends together
with a line (and with a circular arc, a conic or another elliptical arc),
with the corner selection of [Fillets at corners of
arcs](#fillets-at-corners-of-arcs): `a` and `b` ending together at one
point, `curves` (every point where two of them end), `points` (each
corner on its own). An ellipse trimmed by a line leaves the chord and the
arc over it ending together at both corners: either corner point rounds
that corner alone, both points or both curves in `curves` round both,
and the two curves as `a` and `b` are refused (`… pick the corner point
to round`).

The fillet is the circle of the radius tangent to both curves on the
side where they bound the corner, found on the exact offset of the
ellipse (as for conics). The elliptical arc keeps its centre point, major
point and minor radius (and their constraints and dimensions) and ends at
the point where the fillet touches it; the fillet arc and the elliptical
arc share that end, held `tangent` there (the constraint's `at` is the
join). The sharp corner stays as a point on the ellipse and on the other
curve, as for circular arcs. The solver holds a line or a circular arc
tangent to an elliptical arc at an end they share: the line along the
ellipse's tangent at the end's parameter, the circular arc's radius to
the join across it ([core/solver/README.md](../../../solver/README.md));
a circular arc elsewhere on it is held as a Tangent between an ellipse
and a circle or arc, and a line elsewhere is refused (`an elliptical arc
is tangent only to a circle, an arc, or a line or spline that ends at
one of its ends`).

Before anything changes, every corner must have a fillet that touches
both curves ahead of the corner, inside the elliptical arc no rounder
than the ellipse there (a radius above the ellipse's radius of curvature
where the circle would touch it from inside has no fillet), and the
corners on each curve must leave some of it (along an elliptical arc,
its length in mm); otherwise the refusal names the curve and the largest
radius that fits, as for circular arcs, and the sketch stays as it was.

```json
{"cmd": "sketch.fillet", "sketch": "F1", "points": ["p4"], "radius": 2}
{"cmd": "sketch.fillet", "sketch": "F1", "points": ["p3", "p4"], "radius": 2}
```

Tests: `core/model-tests/sketch-curves/src/sketch_rounded_rectangle_867_tests.rs`
(a 40 × 20 rounded rectangle of r 5 fully constrained by width, height,
radius and position, all four arcs following the radius parameter; the
centre variant; Sketch Fillet on a whole rectangle with length dimensions
giving the same, undone in one step; a Center Rectangle with its
diagonal; two corners by their points; the refusals);
`core/model-tests/sketch-curves/src/sketch_fillet_arcs_1192_tests.rs` (a
fully constrained quarter ring: its line–arc corners inside and outside
the arcs' circles by the two curves, a corner by its point and all four
corners at once by curves and by points, fully constrained after the
radius and following its parameter; the two corners of a lens of two arcs
by point, by curves and at once; a corner whose line end is held on the
arc apart from the arc's end, by either point, by curves and as `a` and
`b`; the refusals); `core.model-tests.sketch-curves`
(`sketch_fillet_elliptical_arc_3233_tests.rs`: the trimmed ellipse and
chord rounded at either corner and at both, the ellipse kept and the
joins tangent after the radius and the chord's height change, a radius
that does not fit refused without a change, a trimmed circle's chord
rounded); the unit tests of `core/geom2d/src/fillet.rs` (the fillet on
the ellipse's exact offset, a radius past its curvature has none); the
planar solver tests (`core/solver/tests/planar/ellipse_joins.rs`: a line
and a circular arc tangent at an elliptical
arc's end, the refused pairs).

### Sketch Chamfer

`sketch.chamfer` bevels corners of lines with a line across each. Its
sizes: `distance` alone (Equal Distance), `distance` and `distance2`, or
`distance` and `angle` (both `distance2` and `angle` are refused). The
corner stays as a point on both lines; a length dimension of a line
becomes the distance from its other end to the corner; what held a
trimmed line's whole extent moves to its full side ([Sketch Chamfer
and Fillet keep midpoints](#sketch-chamfer-and-fillet-keep-midpoints)).
With `a` and `b`, `a` takes `distance` (and `angle` is measured from it).

#### Sketch Chamfer at several corners at once

`sketch.chamfer` takes one of two selection forms: `a` and `b`, or
`curves` and/or `points` (together not empty) in their place, as
`sketch.fillet` takes them. Both forms together, `a` or `b` alone, or
neither are refused (`a chamfer takes "a" and "b", or "curves" and/or
"points" (not empty)`).

```json
{"cmd": "sketch.chamfer", "sketch": "F1", "curves": ["c1", "c2", "c3", "c4"], "distance": 5}
{"cmd": "sketch.chamfer", "sketch": "F1", "points": ["p5", "p7"], "distance": 2,
 "distance2": 5, "flip": [["c4", "c1"]]}
```

- The corners are found as `sketch.fillet` finds them (`corners_of`, its
  order too): where two of `curves` end together (construction lines among
  construction lines; a point where three of them end refused; two lines
  in line make no corner), each of `points` where exactly two lines of one
  kind end, and two lines alone without a shared end where they meet. Two
  lines whose ends are two points held together (a point-to-point
  coincident, or one end on the other line), as Trim and imports leave
  them, are a corner too, by either point or by the two lines. A corner
  found twice
  counts once. Only lines: a curve in `curves` that is no line is refused
  (`Sketch Chamfer bevels corners of lines, …`), and so is a corner a
  point finds with an arc or another curve (`a corner of a line and
  another kind of curve cannot be chamfered: …`), a point with no or
  several lines (`p9 is not the corner of two lines (3 curves end
  there)`) and parallel lines.
- Which line takes `distance` (and from which `angle` is measured): with
  exactly two lines in `curves` and no `points`, the first given, as `a`
  does. At every other corner, the line from which a counter-clockwise
  turn about the sketch's normal (seen from the side it points to)
  reaches the other line through less than 180 degrees: at the lower
  left corner of an axis-aligned rectangle the bottom line, at the upper
  right one the top line.
- `flip` (only with `curves` and/or `points`): corners, each given by its
  two lines in either order, whose lines swap. Each must be a corner being
  chamfered (`a corner to flip is not one of the corners the chamfer
  bevels`); naming a corner twice counts once. With `a` and `b` it is
  refused: their order decides.
- Every corner is checked on the sketch as it is before anything changes:
  the size at each corner (`the chamfer angle does not fit the corner`,
  `the chamfer distances must be positive`), and on each line what the
  chamfers at its one or two corners take of it against what is there
  between its corners (or between a corner and the line's far end): taking
  all of it is refused naming the line's length (`the chamfers do not fit
  on a 30 mm line: its two corners take 30 mm of it`; the agent's detail
  names the line and its corners). Nothing changes then.
- Each corner is bevelled as with `a` and `b` (the corner stays as a point
  on both lines; a length dimension of a line becomes the distance from its
  other end to the corner; its Midpoint, midpoint references and Equal
  length move to its full side; two held ends stay, each a point on its
  own line). The first corner gets the dimensions `a` and `b` give
  (comments `chamfer distance`, `chamfer angle`). Each other corner gets
  the same dimensions with parameters of its own whose expressions name
  the first corner's (`d4`, and for the second size its parameter),
  ordinary expressions that can be edited; with Equal Distance one
  parameter of the corner drives both of its distances. `made`: the
  chamfer lines in the order of the corners; `parameters`: the first
  corner's, then the others'. One command, one undo step (`Chamfer in
  <sketch>`).
- The application's Sketch Chamfer sends this form (`app/COMMANDS.md`,
  [Sketch Chamfer's Lines or Corners](../../../../app/COMMANDS.md#sketch-chamfers-lines-or-corners-mitcad3942)).

Code: `core/sketch/src/modify/chamfers.rs` (`chamfer_corners`, `bevel`).

Tests: `core/model-tests/sketch-curves/src/sketch_chamfer_corners_3942_tests.rs`
(the 40 × 30 rectangle: Equal Distance 5 on all four lines in one step,
the first distance set to 4 moving all four in a fully constrained
sketch, save and reopen, Undo and Redo; two corner points; the lines and
points together counted once; Distance and Distance with and without
Flip; Distance and Angle at one and two corners; a 60° corner; a corner
left by Trim and two ends held together; 15 refused naming the 30 mm
side, 14 made; a line–arc corner, a three-line point and a mixed batch
refused with nothing changed; the selection forms and `flip` refused; the
ordered single corner) and the CLI script
`tools/cli/tests/sketch_chamfer_corners.json` (`cli.sketch_chamfer_corners`:
the same rectangle extruded, its volume following the first distance,
Undo and Redo, Flip, Distance and Angle).

### Sketch Chamfer and Fillet keep midpoints

`sketch.chamfer` and `sketch.fillet` trim the lines of each corner and keep
the old corner as a point on both lines (the virtual sharp); a length
dimension of a trimmed line becomes the distance from its far end to that
point. Constraints that hold a trimmed line's whole extent keep meaning
it too (a chamfer of a rectangle whose sides each hold a point at their
middle is not blocked by those points):

- A Midpoint on the line, the line's midpoint named by another constraint
  (`c4:mid` in a coincident, level, plumb or symmetry), an Equal length
  with another line, a Symmetric of the line as a curve (its ends
  mirrored) and an Equal Spacing anchor at the line's middle move to the
  line's **full side**: a new construction line from the line's far end to
  the kept corner, made only when such a constraint is there. Its ends are
  points the sketch has, so the sketch keeps its degrees of freedom and
  solves to the same places: no point moves but the trimmed ends.
  Constraints on the infinite line (a point on it, Horizontal, Parallel,
  an axis) stay on the line.
- A line trimmed at both ends (one corner after another, or all corners
  in one step, by lines or by corner points) has one full side, between
  its two kept corners: the shared corner point stays the full side's
  end. Where a corner's two lines, given as `a` and `b`, end in two points
  held together, Sketch Chamfer replaces them with one new corner point
  (a multi-corner Sketch Chamfer and every Sketch Fillet keep the held
  ends, each on its own curve): a full side
  made at the line's other corner, and a length dimension made a distance
  there, move to the new point.
- A conflict that remains is refused in words: the change and the
  constraints by their kind and what they are on, painted in the view
  ([conflict.rs](../../../sketch/src/conflict.rs) `blocked`, [Sketch
  conflict messages as whole
  messages](#sketch-conflict-messages-as-whole-messages)). A
  fillet of a line and an arc that shortens the line is not blocked by
  an Equal of the line with a line that cannot be shorter: the Equal keeps
  the line's whole side. An Equal blocks a fillet of two lines that meet
  only where they are extended, when the kept corner makes the line's
  whole side longer than the line it is Equal to can be.

Code: `core/sketch/src/modify.rs` (`SketchEdit::keep_corner`,
`keep_shared_corner`, `keep_full_side`, `move_full_sides`,
`carry_extent`), one place for Sketch Fillet, Sketch Chamfer and the
multi-corner chamfer (`modify/chamfers.rs` `bevel`).

Tests: `core.model.sketch-curves`' `sketch_chamfer_midpoints_4086_tests`
(a 40 × 30 rectangle centred by a diagonal, a point held at the middle of
each side, an axis and a centre line between them, a point mirrored about
the axis, a line Equal to the bottom, a point plumb with the top's
midpoint, fully constrained: one corner and all four chamfered (by lines,
by corner points, one after another) and filleted, the sketch solving
with nothing moved and still fully constrained, the width still driving;
held ends at a corner kept by a multi-corner chamfer and replaced by a
two-line chamfer after the next corner; a plain rectangle chamfered with
no full side); `cli.sketch_chamfer_midpoints_reported`
(`tools/cli/sketch-chamfer-midpoints-reported-test.py`, a reported design
from `cloud-1545/` under `MITCAD_MITCAD_REPORTED`, skipped without it: its
166 × 93 rectangle chamfered and filleted at one corner and at all four,
every point of the sketch where it was);
`core.model.sketch-constraints`' `sketch_conflict_message_1566_tests`
(`a_fillet_the_equal_blocks_names_the_equal_without_ids`: the
refusal on the extended corner, then the fillet holding with the lower
line made long enough) and the UI tests on
`tools/ui-scripts/sketch-conflict.json` and
`tools/ui-scripts/sketch-conflict.mitcad-ui` (the same extended corner).

### Dragging a selection

`sketch.drag` with `entities` (points and curves) and `by` [dx, dy]
drags them together, as sketch mode does when the press is on one of
several selected curves or points:

```json
{"cmd": "sketch.drag", "sketch": "F1", "entities": ["c1", "c4", "p3"], "by": [5, 3]}
```

- Every point of the entities (a curve's ends, centre and control
  points) is pulled by the offset from where it is, as far as the
  constraints allow; a point that several of them share, such as a
  selected end of a selected curve, is pulled once. All of it is one
  solve, as a single drag's, and one undo step `Drag in Sketch1`.
- Constraints and dimensions hold: those among the entities keep the set
  rigid, fixed geometry holds and geometry constrained to something
  outside the set pulls back as the solver decides, and geometry outside
  the set follows its constraints and shared points.
- A derived offset's curve or point pulls its source chain, as in a
  single drag.
- `entities` takes `by` only, and not together with `entity`; an empty
  list is refused.

### Moving and copying sketch geometry

`sketch.move` moves its `entities` (points and curves) and `texts` once:
by an offset (`by`), Point to Point (`from`, `to`) or by a rotation
(`rotate`); with `copy` it moves copies and leaves the originals.

```json
{"cmd": "sketch.move", "sketch": "F1", "entities": ["c1", "c2", "c3", "c4"], "from": "p5", "to": "p10"}
{"cmd": "sketch.move", "sketch": "F1", "entities": ["c1"], "rotate": {"angle": 1.5707963267948966}}
```

(`angle` is a number in radians.)

- A move drags the points to their new places as far as the constraints
  allow; the constraints are kept. A derived offset's curves move their
  source chain.
- Point to Point moves by `to` − `from`, each an existing point (`"p5"`)
  or a position ([x, y]), both read before the move: a point of the
  moved entities is where it was. It takes neither `by` nor `rotate`.
- A move is read once, so its positions cannot follow parameters: a
  coordinate written as an expression in `by` (`"by" of a move is read
  once, so it cannot follow parameters: give numbers`), `from`, `to` or
  `rotate`'s `center` (`… give numbers or an existing point`) is refused
  in words.
- `copy`: the copies get the constraints among the copied entities, not
  the dimensions (an inactive constraint's copy is inactive too); a copy
  turned by any rotation leaves out the horizontal and vertical
  constraints of every kind (`horizontal`, `vertical`,
  `horizontal_points`, `vertical_points`, an equal spacing's horizontal
  and vertical modes, level and plumb handles, horizontal and vertical
  control polygon segments). A derived offset's copies are ordinary
  curves. `made` lists the copied entities, then the copied texts.
- Placed dimension values move and turn with the geometry they measure:
  [Placed values follow translated
  geometry](sketch-constraints.md#placed-values-follow-translated-geometry).

#### Rotating sketch geometry

- Without `center`, the turn is about the entities' middle: the center
  of the box round their points, a circle's whole round included (with
  texts: also the frames' rectangles and the other texts' anchors).
- A rotation drags the points to their turned places as far as the
  constraints allow. The constraints and dimensions that hold the moved
  geometry to the sketch's axes, those whose points all move, turn with
  it, since kept as they were they would pull it back (a horizontal line
  turned by 90 degrees would collapse to a point):
  - By a quarter or three quarters of a turn, a `horizontal` becomes
    `vertical` and the other way round (also `horizontal_points`,
    `vertical_points`, an equal spacing's `horizontal` and `vertical`
    modes, and a `horizontal_distance` or `vertical_distance`); a half
    turn keeps them. A horizontal or vertical distance whose offset's sign
    the turn would change turns its stored direction around (`reversed`,
    a stored field), so that its value holds.
  - By any other angle the horizontal and vertical lines are held to the
    first of them instead, `parallel` to it where they ran the same way
    and `perpendicular` where they did not; a horizontal or vertical
    distance between two points level or plumb becomes their `distance`
    (one whose value is below zero is deactivated instead);
    the other directional constraints and dimensions are deactivated
    (`turned off the sketch's axes by a rotation`). The result's `notes`
    say which.
- A copy (`copy`) leaves out the directional constraints of turned
  copies (above).

#### Holding moved geometry where it was dropped

`hold`: constraints, as `sketch.add_constraint` takes them, that hold the
moved geometry where the user dropped it on a point or a curve (the
application's Move/Copy: its Target Point, its handle). They are added
after the move, in its undo step:

```json
{"cmd": "sketch.move", "sketch": "F1", "entities": ["c4"], "from": "p3", "to": "p7", "copy": true,
 "hold": [{"type": "coincident", "point": "p3", "entity": "p7"}]}
```

- With `copy`, a moved entity a hold names stands for its copy: above,
  the copy's centre is held on `p7`, the original stays free.
- Two curve ends held together stay two points (unlike
  `sketch.add_constraint`, which makes them one, [Points that become
  one](#points-that-become-one)), so the copy's `made` ids stay what they
  are.
- A hold the sketch refuses (it conflicts with the others, or they imply
  it) is left out and the sketch is as it was without it; the move is
  kept, and the result's `warnings` say so (`not held where it was
  dropped: …`, the constraint for agents in the detail).
- Code: `SketchEdit::hold_moved` (`core/sketch/src/modify.rs`).

#### Moving and copying texts

`texts`: the sketch's texts (QR codes too) moved or copied with the
`entities`, by any of the moves (`by`, `from` and `to`, `rotate`); either
list may be empty, not both:

```json
{"cmd": "sketch.move", "sketch": "F1", "texts": ["t3"], "by": [10, 0]}
{"cmd": "sketch.move", "sketch": "F1", "entities": ["c1"], "texts": ["t3"], "rotate": {"angle": 1.5707963267948966}, "copy": true}
```

- A text without a frame or a path moves its anchor (`at`) where the
  move takes it; a rotation also turns its `angle` (kept in (-π, π]).
- A text in a frame follows its frame's rectangle: its corner points,
  the fourth corner where a line from the x corner and one from the y
  corner meet, and the lines between those corners move with the
  entities (a rotation turns their horizontal and vertical constraints,
  as in [Rotating sketch geometry](#rotating-sketch-geometry)); the
  text's `at` and `angle` become its frame's corner and direction.
- A text on a path follows its curve and is refused, `a text on a path
  follows its curve: move the curve instead` (the text and the curve
  for agents in the detail): move the curve.
- With `copy`, each text is copied (a text in a frame with a copy of its
  rectangle), and the copy follows the text parameter the text follows
  where that is a parameter or an expression of parameters; `made` lists
  the copied entities and then the copied texts (`t<n>`).
- Code: `core/sketch/src/text_move.rs`.

Tests: `core/model-tests/sketch-edit/src/sketch_move_hold_1645_tests.rs`
(holds), `core/model-tests/sketch-text/src/sketch_move_text_1911_tests.rs`
(texts).

### Scaling a sketch

`sketch.scale` (`sketch/scale.rs`): `sketch`, `factor` (a
number greater than zero), `center` (a point id or [x, y] of numbers: a
scale is made once, and a coordinate written as an expression is refused
in words; the sketch origin when left out). It scales the whole sketch
about `center`, one undo step `Scale <sketch>`:

```json
{"cmd": "sketch.scale", "sketch": "F1", "factor": 2.5}
```

- Every point of the sketch's own geometry moves away from or towards
  `center` by the factor; circles' radii and ellipses' minor radii, the
  texts' places, heights and line spacings (a QR code's module size) and
  the places of the dimensions' values scale with it. The sketch's origin
  point and axes stay where they are.
- The values of its driving length dimensions (every kind but `angle`),
  of its offsets' distances and of its rectangular patterns' spacings are
  multiplied by the factor, so that the sketch keeps its shape and its
  constraints. Angles stay.
- Refused for a sketch with projected, intersected or linked geometry
  (it follows its source), and when one of those length values is
  another parameter or an expression of one (change that instead).
- Result: as other edits; `made` (the copies, with `copy`).

**Scaling a selection (Sketch Scale).** `entities` (points, curves and
texts of the sketch: `p3`, `c4`, `t5`) scales only them, with the points their curves use, about `center`;
`dimensions` says what their driving lengths do: `scale` (default) or
`keep`; `copy` (default false) scales their copies instead and leaves
them where they are. The application's **Sketch Scale** sends it; one
undo step `Scale <sketch>`:

```json
{"cmd": "sketch.scale", "sketch": "F1", "entities": ["c3", "c4", "t5"], "factor": 1.5, "center": "p2"}
{"cmd": "sketch.scale", "sketch": "F1", "entities": ["c3"], "factor": 2, "center": [10, 0], "dimensions": "keep", "copy": true}
```

- The points move by the factor about `center`; the selected circles'
  radii and ellipses' minor radii, the selected texts' heights and line
  spacings scale. A text in a frame takes its frame's rectangle with it;
  a text on a path is refused unless its curve is selected too. The
  sketch's origin point and axes in the selection stay where they are.
- **Inside the selection** (every curve and point a constraint or a
  dimension refers to scaled): the constraints are kept. With `scale`,
  the values of the driving length dimensions (every kind but `angle`),
  of the offsets' distances and of the rectangular patterns' spacings
  among them are multiplied by the factor; one that is a parameter or an
  expression is refused in words ("a dimension of the selection takes its
  value from a parameter"), its id on the refusal's `[conflicts: …]` line
  so that the application paints it. With `keep`, they keep their values
  and the scaled geometry is solved with them, pulled toward where the
  scale put it while the geometry its ties to the rest refer to is held
  where it is; refused in words when they can't hold, or when they fix
  every size of the selection (a rectangle with its width and height
  kept), their ids on the `[conflicts: …]` line.
- **Ties to the rest** (a constraint or a dimension between scaled and
  other geometry, or on a curve with a scaled point): kept when it still
  holds after the scale (a coincident at `center`, a parallel), removed
  otherwise; the result's `notes` count them ("Constraints that tied the
  scaled geometry to the rest were removed: 1", "Dimensions that …",
  "Constraints and dimensions that … were removed: 1 and 2") and
  `removed` lists them. Nothing outside the selection moves.
- An offset or a pattern the selection takes only in part is refused in
  words, its id on the `[conflicts: …]` line (what is left out would no
  longer follow it); a circular pattern's center counts as taken when it
  is `center`. Projected, intersected or linked geometry in the
  selection is refused (it follows its source); outside it, it does not
  block the scale.
- `copy`: the copies are scaled, with the constraints among them (no
  dimensions, as Move/Copy's Create Copy); `made` lists the copies of
  `entities` in their order, then of the texts.
- Without `entities` but with `keep`, `copy` or an `angle`, the selection
  is every point, curve and text of the sketch's own.
- Code: `core/sketch/src/scale.rs`.

**Turning while scaling.** `angle` (radians, counter-clockwise, default 0) turns what Sketch Scale
scales about the same `center`, in the same undo step: every point goes
to `center + factor · turn(point − center)`. An angle of 0 is the scale
alone.

```json
{"cmd": "sketch.scale", "sketch": "F1", "entities": ["c3", "c4", "c5", "c6", "c7"], "factor": 0.75, "angle": 0.5235987755982988}
```

- The directional constraints and dimensions inside the selection turn
  by Move/Copy's rotation rules ([Rotating sketch
  geometry](#rotating-sketch-geometry)), each said in the result's
  `notes`. Ties to the rest that do not hold after the turn are
  removed and counted as for a scale alone.
- `dimensions` works as without a turn: `scale` multiplies the driving
  lengths, `keep` solves the scaled and turned geometry with them.
- A text without a frame turns its angle with the turn; one in a frame
  takes its frame's turned direction. A rectangular pattern taken whole
  turns its directions; a fit point spline taken whole turns its own
  tangents.
- `copy`: the copies are scaled and turned; a turned copy leaves out the
  horizontal and vertical constraints of what it copies, as Move/Copy's
  Create Copy does.

**The first dimension scales the sketch.** `sketch.add_dimension` with `"scale_sketch": true` (default false; the
application sends it while the preference *Scale the sketch to its first
dimension* is on, its default) applies the first-dimension rule to a
driving dimension: when the sketch was drawn out of proportion, its
geometry is first scaled uniformly about the sketch origin by the
dimension's value over what it measures, as `sketch.scale` does, so that
the dimension holds; then the dimension is added as usual. Both are one
undo step, `Add Dimension to <sketch>`.

- Only a length, distance, radius or diameter (every kind but `angle`),
  and only when the sketch has no other dimension, offset or rectangular
  pattern, no projected, intersected or linked geometry, and no fixed
  entity other than its origin point and axes (`sketch.axis`). Otherwise,
  and for a driven dimension, nothing is scaled, as without the flag.
- The constraints are kept; text heights scale too. The dimension's
  `text` place, given on the sketch as drawn, scales with it.
- Result: as other edits, and `scaled` (the factor) when the sketch was
  scaled. A value equal to what the geometry measures scales nothing; so
  a drawing tool's typed value, which draws its shape at that size,
  scales the sketch only where the shape was drawn at another size.

Tests: `core/model-tests/sketch-edit/src/sketch_scale_860_tests.rs` (the
whole sketch and the first dimension),
`core/model-tests/sketch-edit/src/sketch_scale_selection_2109_tests.rs`
(a selection), `core/model-tests/sketch-edit/src/sketch_scale_rotate_2811_tests.rs`
(turning while scaling).

### Mirror holds each point once

`sketch.mirror` ties each copy of a line, circle or arc to its original
so that every point of the copies is held once, also where the mirrored
curves share points (a slot's sides and end arcs, an offset, a chain of
lines and arcs, a mirror of an earlier mirror's copies). The copies
follow the originals and keep no freedom of their own; the sketch's
`redundant` lists none of the mirror's constraints.

- **How it chooses** (`core/sketch/src/mirror_holds.rs`, `hold`): by the
  sketch's own solve. Each candidate is added and the sketch solved; it
  stays when the sketch's degrees of freedom go down by as many equations
  as it has and nothing more is redundant, else it goes again, until the
  sketch has the freedom it had before the copies (measured after the
  points on the mirror line are held on it). So nothing stays that the
  solve would call redundant. A sketch that does not solve before the
  mirror gets a Symmetry of each whole curve.
  Arcs and circles first, then lines: for each the Symmetry of the whole
  curves (an arc's also with the copy first, which holds the other end in
  full); then, for a curve whose Symmetry would repeat a point, an arc's
  Symmetry of its ends alone (`"centres": false`, below), the Symmetries
  of its points and the Equal of an arc's or a circle's radius, the
  first that repeats nothing. The arcs and circles are held whole
  or by their parts before any line: a line held first would pin both
  ends of an arc whose centre another copy holds (an offset's line
  between its arcs), and that arc's end held by its direction would then
  repeat. What is still free after that takes, in the same order, what
  takes freedom away at all, so the copies are always held whole: only an
  arc that needs one equation no constraint holds by itself keeps one
  repeat (a half circle whose ends other mirrored curves hold needs its
  centre along one line).
- **An arc whose centre another copied arc holds:** an exact offset's
  arc shares its source arc's centre point, as do arcs drawn about one
  centre point. The copy of the first holds the centre; the other takes a
  Symmetry with `"centres": false` (`symmetric` of `sketch.add_constraint`
  takes it too, for two arcs about a line only): the end of `a` and the
  start of `b` mirrored, and the end of `b` in the mirrored direction of
  the start of `a`, the centres left to the other constraints (the
  solver's `SymmetricEnds`). It is written only when false.
- **An arc's end held by its direction:** a Symmetry of two arcs holds
  one end of the copy in full and the other by its direction from the
  centre (the arc's own equation keeps it on its circle). Where nothing
  else holds that end, the direction alone decides it, so the solver's
  equation for it (`MirrorDir` in `core/solver/src/equations.rs`) is the
  angle from the mirrored direction times the mirrored radius: at the
  solution the value and gradient of a plain direction equation, with no
  second solution in the opposite direction, so a large edit of the
  original (its centre moved further than the radius) cannot flip the
  copy's end to the far side of its centre.
- **Points on the mirror line** are the copies' own (not copied). A
  curve that touches the line takes no Symmetry of its own; its other
  points are held as above, and each point on the line is held on it by
  a Coincident (`Coincident` of the point on the line), once, unless it
  is an end of the line, already has a Coincident or Midpoint on it, or
  the rest of the sketch holds it there (the solve after the mirror finds
  that Coincident redundant and Mirror leaves it out).
- **Held by the plain Symmetries:** a point's own Symmetry (a picked
  point no curve holds), ellipses (their points' Symmetries and the Equal
  of the minor radius) and splines. A Symmetry added by hand
  (`sketch.add_constraint`, with its `radii`) and the other Modify
  commands do not use these rules.

**Mirror Symmetries that hold points twice.** A sketch whose mirror is
held by a Symmetry of every whole curve (as a design saved by an earlier
MitCad has it) keeps it: nothing is rewritten when the design opens
(`docs/ui-conventions.md`, *Repairing older designs: Auto Fix*). The
sketch feature warns, beside the sketch's own Redundant warnings, `A
mirror's symmetries hold some points twice: 22 constraints follow from
the others` (`1 constraint follows …` for one), counting the Symmetries
of such a mirror that the solve finds redundant. A mirror's Symmetries
are recognised as Mirror writes them: Symmetries of two lines, circles
or arcs about one line, the second where the first is mirrored, whose
copies nothing else holds (no other constraint or dimension names a copy
but as the original of another Symmetry, and no offset, pattern, block
or equation has it, none fixed or projected); Symmetries of curves the
user constrained otherwise are left with their warnings.

**Auto Fix** ([Auto Fix](core.md#auto-fix), `auto_fix` of the sketch,
`Auto Fix Sketch1`) offers and fixes it: the timeline's `auto_fix` counts
it. It rewrites each such mirror's Symmetries as `sketch.mirror` chooses
them (`mirror_holds::hold_once`): a Symmetry kept as it is keeps its id,
the others go, the new constraints come after the sketch's others. It is
taken only when the sketch solves with the document's values to the same
places and radii with the same degrees of freedom, no conflict and fewer
redundant constraints (`held_once` in
`core/model-commands/src/document/auto_fix.rs`); else the warning stays and Auto
Fix says `holding each point once would change the sketch's shape or
freedom, or leave the repeats`. It never removes a dimension, a fixed
point, projected geometry or a constraint other than such a mirror's
Symmetries, and has no command or button of its own.

Tests: `core/sketch/src/mirror_holds_3491_tests.rs` (a slot mirrored
about one line and both about another, the copies following a move of
the original; Symmetries of every whole curve warned and held once with
the same shape and freedom; Symmetries of copies the user constrained
left; half an outline drawn from the mirror line; an arc slot keeping no
freedom of its own (its own constraints repeat each other where it is
drawn, so its copy may too); two arcs about one centre point, one held
by its ends alone, following a large move of the centre; a line and an
ellipse held by their plain Symmetries), the solver's
`a_mirrored_direction_has_no_opposite_root`
(`core/solver/src/equations.rs`) and
`core/model-tests/sketch-edit/src/sketch_mirror_3491_tests.rs` (a
reported case, a Slot and its Offset mirrored twice: nothing redundant,
the same degrees of freedom as the copies held by a Symmetry of every
curve (not the count before the copies: the offset's lines touch its
arcs at their shared corners, where the solve counts the freedom of a
regular point beside them only while the system is small,
`regular_nearby` in `core/solver/src/analysis.rs`, and with the copies
tied to the originals it counts that of the corners themselves, 2 more,
whatever holds the copies), the copies following a drag, save and
reopen, undo and redo; the same design with a Symmetry of every curve,
saved: the warning and Auto Fix offered, Auto Fix in one undo step with
the same places and freedom, Undo bringing the warning back).

### Sketch patterns

`sketch.circular_pattern` and `sketch.rectangular_pattern` add a
`patterns` record (its stored form, the solve's bindings, skipped
instances and freed patterns: [sketch](#sketch), `patterns`), and
`sketch.edit_pattern` changes one; the copies follow the originals and
add no degrees of freedom.

- A pattern has 2 to 1000 instances in all, the originals included (`a
  pattern has 2 to 1000 instances`): a circular pattern's `count` times
  its `radial_count`, a rectangular pattern's two counts multiplied (a
  Fit to Extent direction computes its own count, below).
- A circular pattern's `center` written with an expression is a new
  point held by signed `horizontal_distance` and `vertical_distance`
  dimensions from the origin in both coordinates (a number coordinate as
  a length of its own, `"0 mm"`) instead of being fixed, so that the
  pattern follows the parameters ([3D sketch coordinates
  as expressions](core.md#3d-sketch-coordinates-as-expressions)):

```json
{"cmd": "sketch.circular_pattern", "sketch": "F1", "entities": ["c1"], "center": ["w/2", 0], "count": 6}
```

- A circular pattern's radial rows need the originals' middle away from
  the centre (`radial rows need the patterned objects away from the
  center`).
- A rectangular pattern's second direction may lie at any angle to the
  first, but not parallel to it.

#### Guided copies and size increments of sketch rectangular patterns

A row of copies that follows a curve, and copies whose size changes by a
step: a sketch `rectangular` pattern takes two optional fields, in
`sketch.rectangular_pattern` and in the stored record (left out when
unset; no new file version, so a MitCad that does not know them refuses
a design with one, as an unknown field):

```json
{"cmd": "sketch.rectangular_pattern", "sketch": "F3", "entities": ["c2", "c3", "c4", "c5"],
 "direction": [1, 0], "count": [5, 1], "spacing": [10, 10],
 "guide": {"curve": "c1", "point": "p7"}}
{"cmd": "sketch.rectangular_pattern", "sketch": "F1", "entities": ["c1"],
 "count": [5, 1], "spacing": [20, 10],
 "size_increment": {"dimension": "k3", "step": -2}}
```

- **`guide`**: `curve` a line, circle or arc of the sketch that is not
  patterned, `point` the guided point, a point of the originals that no
  curve keeps at a distance (not an arc's end; a slot's cap centre, a
  circle's centre). One row only (`count` [n, 1]). Each copy keeps the
  pitch along the first direction; its guided point slides along the
  second direction (its reach: `direction2`, or a quarter turn from the
  first) until it lies on the guide, and the points of the patterned
  curves centred on the guided point move with it (a cap arc's ends,
  which are the ends of the slot's sides), so the curves between them
  stretch. The solve binds the guided point's copy by `Slid` (the source
  point moved by the pitch, then any distance along the reach) and
  `PointOnCurve` to the guide (its whole line or circle), the points
  moving with it by `TurnedVector` (turned by nothing) next to it; the
  rest as for any copy, so the copies add no degrees of freedom and
  follow the guide, the originals and the spacing. Where a copy starts:
  the intersection of its reach with the guide line or arc nearest to its
  plain place. `sketch.rectangular_pattern` and `sketch.edit_pattern`
  refuse, in words, a guide that is no line, circle or arc (`a guide
  curve is a line, a circle or an arc`), a patterned one, a guided point
  that is not the originals' or an arc's end, two rows (`a pattern with a
  guide curve has one row: set the second quantity to 1`), a guide line
  along the reach, a reach that misses the guide line or arc (`the guide
  curve does not cross the second direction through every copy`) and one
  that meets it at two places equally near (`… the copy's place is
  ambiguous`). After every solved edit a guided copy that lies past the
  end of its guide line or arc refuses the edit (`the guide curve does not
  reach every copy of the pattern`). A guide curve or guided point
  deleted takes the guide away with a note (`the pattern's guide curve
  is gone: its copies are plain copies again`).
- **`size_increment`**: `dimension` a driving diameter or radius
  dimension of a patterned circle, `step` a value (signed; zero allowed),
  the pattern's own parameter `patterns[k5].size_increment` (its third
  value, after the two spacings) or a parameter named. The copy at
  `[i, j]` measures the dimension plus `step` times its copy order `(i -
  i0) + n1 (j - j0)` (`[i0, j0]` the originals' index, `n1` the first
  count; negative before the originals of a symmetric direction): a 12 mm
  circle with `"step": -2` and five instances gives 12, 10, 8, 6 and 4 mm.
  The solve binds each copy of the circle by `RadiusStep` to its source
  (its neighbour toward the originals), the step times the copies between
  them (halved for a diameter), instead of `EqualSize`. A size of zero or
  less is refused (`the size increment makes a copy's size zero or
  less`), when the pattern is made or edited and when the dimension or
  the step changes later. A dimension deleted takes the increment away
  with a note.
- **`sketch.edit_pattern`** takes `guide` and `size_increment` of a
  rectangular pattern in the same form, `null` taking either away (left
  out: kept); a circular pattern refuses them. The `sketch` query lists
  both on the pattern, with the step among `values`.

The solver's `Slid { a, b, by, direction }` is `(b - a - by) x direction
= 0`, its `RadiusStep { a, b, by }` `r_b - r_a - by = 0`
(`core/solver/README.md`). Code: `PatternGuide`, `SizeIncrement`,
`SketchPattern::bindings`, `SketchEdit::rectangular_pattern_with`,
`check_guide`, `guide_shift`, `check_guides` (`core/sketch/src/pattern.rs`).

#### Sketch Rectangular Pattern's Distance Type

`sketch.rectangular_pattern` and `sketch.edit_pattern` take, per
direction, what the direction's `spacing` value is:

- **`distance_type`**: `[t1, t2]`, each `"spacing"` (the default: from
  one instance to the next), `"extent"` (from the first instance
  position to the last: the step is the value divided by the count minus
  one; a symmetric direction's two outer positions; a direction of count
  1 has no step) or `"fit"` (Fit to Extent, below). Left out of
  `sketch.rectangular_pattern`: both `"spacing"`; left out of
  `sketch.edit_pattern`: as stored. A negative value goes against the
  direction in every type (Flip).
- **`gap`**: `[g1, g2]`, the Minimum Gaps of Fit to Extent (numbers,
  expressions or parameter names, zero or more; slots
  `patterns[k<n>].gap1` and `.gap2`, after the spacings and the size
  increment's step). Made with the first `"fit"` direction (0 when not
  given) and kept when the directions go back to `"spacing"` or
  `"extent"`.
- **Fit to Extent** (`"fit"`): the direction's count is computed, the
  given `count` for it is not read (any number from 1). It is as many
  complete instances of the originals as `|spacing|` holds, measured from
  the near edge of the first instance to the far edge of the last, each
  the originals' width plus the gap from the next, the originals
  included; odd for a symmetric direction. The width is the originals'
  range in the pattern's placement basis: along the first direction, of
  the coordinate a move along it changes and a move along the second
  direction keeps (and the other way round), so a grid at an angle packs
  its cells. Lines, circles, arcs, ellipses and elliptical arcs are
  measured exactly, splines by dense samples, fit point splines by their
  fit points, points as points. The step is the width plus the gap.
  Refused, with the reason in words: originals without width along the
  direction and a gap of 0 ("enter a Minimum Gap greater than zero"),
  originals wider than the extent, an extent that holds only the
  originals (no copy), more than 1000 instances, and a guide or a size
  increment with a `"fit"` direction (they change each copy's size).
- **Counts follow.** The count is computed whenever the patterns are
  synced (every sketch edit) and stored in the pattern. An edit whose
  solve gives the originals another width syncs and solves again; an
  evaluation with parameter values set outside the sketch (the extent, a
  dimension of the originals) makes the definition again for that
  evaluation when the count or the width changed, as an offset is made
  again (the `sketch` query and the next edit read that definition). A
  deleted copy's instance stays in `skipped` while it is an instance.
- **Stored:** `distance_type` is written only when a direction is not
  `"spacing"`, `gap` only once made; a pattern without them reads as
  Spacing in both directions. The `sketch` query's patterns carry both,
  and `values` lists the gaps after the spacings and the step.

Code: `core/sketch/src/pattern_fit.rs` (`PatternDistance`, `fit_count`,
`curve_range`, `SketchPattern::placement_values`,
`SketchEdit::fit_pattern_counts`, `refit_for_evaluation`),
`core/sketch/src/pattern.rs`, `SketchEdit::finish`
(`core/sketch/src/edit.rs`), the sketch evaluation
(`core/model/src/features/sketch.rs`).

Tests: `core/model-tests/sketch-patterns/src/sketch_pattern_guide_3525_tests.rs`
(a reported row of slots on an arc, its cut, the arc changed, saved and
opened again; a circle row on a guide line; a circle row of 12 mm and
-2 mm; growth, zero, sizes refused; missing and ambiguous guides), the
solver's Jacobian check of `Slid` and `RadiusStep`,
`cli.sketch_pattern_guide_reported`
(`tools/cli/sketch-pattern-guide-reported-test.py`: a reporter's design
from `MITCAD_MITCAD_REPORTED`, a slot in a row of five 14 mm apart with
an arc as guide and the lower cap centre as guided point: the tops
level, the lower cap centres on the arc, every slot closed and cut by its
extrude, the arc's radius changed and followed, the design saved and
opened again), `core/sketch/src/pattern_fit_3957_tests.rs` (Quantity 5
and a 100 mm Extent, symmetric and flipped; a 12 mm circle, 2 mm gap and
a 40 mm span give 3; two directions, a grid at 60°, mixed geometry, a
point alone, too short, no copy, the limit, a guide refused, edits
across a count threshold, a wider original, back to Spacing, stored and
read) and `core/model-tests/sketch-patterns/src/sketch_pattern_fit_3957_tests.rs`
(parameters set outside the sketch, undo, redo, saved and opened again,
Edit Pattern between the types, a short span refused, a deleted copy).
The panels' UI tests: `app/COMMANDS.md`'s sections.

### Copy and paste of sketch geometry

Copy, Cut and Paste of sketch geometry: the `sketch_fragment` query
copies selected points, curves and texts of a sketch as a fragment, and
`sketch.paste` adds a fragment to a sketch, of this design or of another
(the fragment is plain JSON). Cut is a copy and then `sketch.remove` of
the same items.

```json
{"query": "sketch_fragment", "sketch": "F1", "items": ["c2", "t5"]}
→ {"sketch": "F1", "sketch_name": "Sketch1", "base": [10, 10],
   "outline": [[[10, 10], [40, 10]], ...], "points": [],
   "entities": 3, "texts": 1, "kept": 3, "left_out": 1, "held": [false, true],
   "fragment": {"version": 1, "base": [10, 10], "entities": [...], "texts": [...],
                "constraints": [...], "dimensions": [...],
                "references": [{"id": "p1", "is": "origin"}], "left_out": 1}}
{"cmd": "sketch.paste", "sketch": "F2", "fragment": {...}, "at": [30, 10]}
→ {"made": ["p2", "p3", "c4"], "kept": 3, "left_out": 1,
   "entities": [...], "constraints": [...], "dimensions": [...], "status": {...}}
```

- **What is copied.** The selected points, curves and texts (`p3`, `c4`,
  `t5`; constraints and dimensions listed are ignored: they come with
  their geometry), the points the curves use, and for a text the points of
  its frame and the curve it runs along. Projected and intersected
  geometry becomes ordinary geometry: free, not reference geometry and
  following nothing. Patterns and offsets come as the geometry they made.
  Construction and centre lines, splines of both kinds, arcs, conics,
  points and texts (with their fonts and stored outlines) keep what they
  are. A copy of a whole block instance: [Sketch blocks](#sketch-blocks).
- **Constraints and dimensions** are kept when every entity they
  reference is copied or is the sketch's origin or one of its axes; an
  equal spacing's common spacing goes with its equal spacing. Those that
  reference copied geometry and something else are left out and counted
  (`left_out`); the others are not about the copy. Inactive ones stay
  inactive.
- **The origin and the axes** are not copied: the fragment's `references`
  name the ids that stood for them (`origin`, `x`, `y`, and `x_end`,
  `y_end` for an axis's far end), and a paste uses the target sketch's
  own, made when it has none (as `sketch.axis` makes them). A curve that
  starts at the origin point starts at the target's.
- **Values.** A driving dimension keeps its value (`value`, mm or
  radians) and, when its parameter uses other parameters (or it uses a
  parameter of the design as it is), its `expression` and the
  `parameters` it uses. A paste takes the expression where every one of
  those parameters exists in the target design, else the value, and lists
  the dimension in the answer's `values` with a warning. A text that
  follows a text parameter keeps it the same way, else its text.
- **The base point** (`base`) is the first selected item's first point
  (a line's or an arc's start, a circle's centre, a spline's first point,
  a text's anchor). `sketch.paste` moves the fragment by `at - base`;
  without `at` it goes where it was. The coordinates are the sketch's own,
  so a paste into a sketch on another plane keeps the 2D coordinates.
- **Held directions.** Constraints and dimensions kept to the origin and
  the axes hold the fragment where it was in the directions they fix, and
  the solve puts it back there whatever `at` says. The query's `held`
  (`[x, y]`) gives those directions: a point at the origin (or an axis's
  end) holds both; a point or line on the x axis, a vertical distance
  from the origin or a level alignment with it (`horizontal_points`)
  hold y (the y axis, a horizontal distance or `vertical_points`: x); a
  distance from the origin holds both; parallels, perpendiculars, angles
  and sizes hold none, nor inactive ones. The application places a paste
  only in the free directions.
- **Warnings** of a paste: the constraints and dimensions it dropped
  itself (of a fragment that names entities it lacks; what the copy left
  out is said at the copy, and `left_out` counts both), and dimensions
  that took their values.
- **One undo step** `Paste into Sketch2`; the new entities and texts get
  new ids, in `made` in the fragment's order. Refused: a fragment of a
  newer version (`version`), one whose curves use points it lacks, an
  empty one, a place that is not finite.
- `outline` (the curves and the texts' glyph contours as polylines) and
  `points` (lone points) are for a preview, in the source sketch's
  coordinates; `sketch.paste` takes only the `fragment`.
- **3D sketches:** the query copies a 3D sketch's geometry too (`kind`
  `3d`), which `sketch3d.paste` takes, as does a planar copy;
  `sketch.paste` refuses a 3D sketch's copy. See [Copy and paste of 3D
  sketch geometry](sketch-3d.md#copy-and-paste-of-3d-sketch-geometry).

The application keeps the query's answer on the clipboard under the type
`application/x-mitcad-sketch-fragment+json` (`app/COMMANDS.md`, Sketch
mode, "Copy, Cut and Paste").

Classes: the model's. Code: `core/sketch/src/clipboard.rs`,
`core/model-api/src/sketch_clipboard.rs`. Tests:
`core/model-tests/sketch-edit/src/sketch_clipboard_tests.rs`,
`tools/ui-sketch-clipboard-test.sh`.

### Paste a sketch as a new sketch

`paste_sketch` copies a planar sketch and pastes it as a sketch of its
own, which Redefine Sketch Plane can then move to another plane while
the source stays where it is:

```json
{"cmd": "paste_sketch", "sketch": "F1"}
```

- **What the copy is:** a new sketch feature with its own uid and default
  name, added at the timeline marker in the source's component (whatever
  component is active), with the source's definition: its plane or face
  (and the frame stored with a face, `placed`), its own frame and
  placement (offset, move, rotation, flip), its entities, constraints,
  dimensions, projections, texts, patterns, offsets and blocks. Its
  light bulb, Show Dimensions and a Suppress When condition come along;
  a suppressed source gives a suppressed copy.
- **Its own parameters:** the parameters the source owns (its dimensions,
  the placement's values) are copied with their expressions: dimensions
  get the next free `d<n>` names, other own names the first free
  `name_1`, `name_2`…; an expression that uses another own parameter of
  the source uses the copy's. Driven dimensions stay reference
  parameters. The design's parameters the source uses (user parameters,
  another feature's dimensions) are shared. So editing a dimension of the
  copy, moving the copy with `sketch.redefine_plane`, or deleting it
  leaves the source, its parameters and the features that use it as they
  are; nothing uses the copy until a feature takes it.
- **Its references:** the source's references to earlier geometry (the
  face it lies on, the edges and faces of linked projections, another
  component's plane) stay as they are. They are evaluated at the marker,
  after the features between the source and the marker; a face sketch
  with a stored frame is carried onto the face as it is there, as any
  face sketch is (see [A face sketch on a tilted
  face](core.md#a-face-sketch-on-a-tilted-face)). A
  reference that does not resolve there (a face a later feature removed)
  fails or warns on the copy as on any feature: the copy's timeline item
  shows it, and the answer's `status`, `error` and `warnings` say so. The
  copy is still added, so that Redefine Sketch Plane or Edit Sketch can
  put it right.
- **Refused in words:** a 3D sketch ("a 3D sketch cannot be pasted as a
  new sketch: only a planar sketch can"), a feature that is no sketch
  ("only a sketch can be pasted as a new sketch: pick a sketch to
  copy"), a sketch after the timeline marker ("the copied sketch is
  after the timeline marker: move the marker past it to paste it"), and
  a sketch of a component that cannot be edited.
- **One undo step:** `undo` takes the copy and its parameters away,
  `redo` brings them back.

The app: Copy on a sketch's row in the Browser or its item in the
Timeline (or Ctrl+C with it selected), then Paste on a sketch's row or
item, on the row of the source's component, over empty space in the view
or by Ctrl+V (`app/COMMANDS-2.md`, "Copy and Paste of a sketch"). Copy and Paste of geometry inside an open
sketch is `sketch_fragment` and `sketch.paste` ([Copy and paste of
sketch geometry](#copy-and-paste-of-sketch-geometry)).

Code: `core/model-commands/src/document/sketch_paste.rs`
(`Document::paste_sketch`, with `copy_parameters` and `copy_def` of
`copy.rs`), `core/model-api/src/sketch_paste.rs`, the schema
`core/mcp/src/schemas/sketch_paste.rs`; the app:
`app/browser/BrowserController.cpp` (`copySketch`, `pasteSketch`).
Tests: `core/model-tests/sketch/src/sketch_paste_2904_tests.rs`.

### Sketch offsets

`sketch.offset` copies a chain of joined curves, or one closed curve, at a
distance, and `sketch.edit_offset` changes such a copy. The copy is an
offset record of the sketch (`offsets` in [the sketch's
definition](#sketch), which gives its stored form): the source chain, the
distance on a parameter of its own, the side and the curves made. A chain
of lines and arcs, or a circle, is offset exactly, by constraints that
hold the results to the source; a chain with an ellipse, an elliptical arc
or a spline is derived: its curves are computed from the solved source
after every solve. Either way the results follow the source and the
distance. The offset runs to the right of the chain's direction for a
positive distance (a closed curve: out); a distance of zero is refused
("the offset distance must not be zero").

```json
{"cmd": "sketch.offset", "sketch": "F1", "curves": ["c1", "c2", "c3", "c4"], "distance": 2}
{"cmd": "sketch.offset", "sketch": "F1", "curves": ["c1"], "distance": 3, "direction": "two_sides", "distance2": 5}
{"cmd": "sketch.offset", "sketch": "F1", "curves": ["c1", "c2"], "distance": 2, "constrained": false, "construction": true}
{"cmd": "sketch.edit_offset", "sketch": "F1", "offset": "k8", "distance": 3}
{"cmd": "sketch.edit_offset", "sketch": "F1", "offset": "k8", "direction": "two_sides", "distance2": 5}
```

Code: `core/sketch/src/offset.rs`, `SketchEdit::offset_cornered_as`,
`offset_both_sides_as` and `offset_with` in `core/sketch/src/modify.rs`;
the command in `core/model-api/src/sketch.rs`.

#### Offset chains

- **Curves counted once.** Curves that are the same (within 1e-7 of the
  sketch's size, a line or a spline either way round) count once: of such
  a pair, picked or not, Offset takes the one that shares its ends with
  more of the other listed curves, the listed one when that is as good,
  and `warnings` says so ("c3 lies on c9 (the same curve twice): c9 is
  offset"). A curve taken in place of the picked one must be editable as
  the picked one must.
- **Ends joined by a Coincident.** A Coincident between two curve ends
  merges them into one point ([Points that become
  one](#points-that-become-one)), except where a point may not be merged:
  a linked projection's end, a pattern's or a block instance's point, one
  a derived offset computes, or two fixed points. There the constraint
  stays and each curve keeps its point. The sketch's evaluation adds to
  `offset_point_aliases` the joins of its active `coincident` constraints
  between a point and a point that end different curves
  (`offset_joins::with_coincident_joins` in `core/sketch`), merged with
  the linked projections' joins: every point of a joined group names its
  lowest id. The points and the projection keep their ids; the link keeps
  following. `sketch.offset` (explicit curves in either order), Chain
  Selection in the application (`chainOf`, which reads the same map), the
  offset's solve after a change of the source and `sketch.edit_offset` all
  use that map, so a line drawn to a projected arc's end and held there
  by a Coincident offsets with the arc as one chain, and their copies
  meet at the corner. One undo removes the offset. Double-click selection
  uses shared points only.
- **What is no chain.** Ends that only lie at the same place, ends held by
  an inactive `coincident`, the two ends of one curve and a point that
  ends no curve join nothing, and three curves joined at one end are a
  branch: such curves are refused as "not one connected chain", with the
  reason in words, without ids or coordinates:
  - where they branch;
  - ends held by an existing, inactive point-to-point `coincident` (each
    as Offset takes it, through `offset_point_aliases`), wherever the ends
    lie (an inactive constraint may let them drift apart): "the curves are
    not one connected chain: a curve's end is held at another curve's end
    by a Coincident constraint that is inactive; turn the constraint on to
    join them" (`SketchEdit::inactive_coincident_end` in
    `core/sketch/src/modify.rs`; its detail for agents names the two
    points, the two curves and the constraint);
  - two ends at one place (or within 0.01 mm) on points of their own: a
    Coincident constraint joins them;
  - the curve that does not join the others, and how far its nearest end
    is from theirs.
- **The refusal's places.** The refusal carries `places` (`FeatureError`,
  the `[placed: …]` tail), so that hovering its message paints where it
  is about: the branch point for a branch; for ends held by an inactive
  Coincident, ends at one place on points of their own and a curve that
  does not join, the two ends the message is about (one place when they
  lie at exactly the same point). Each place is a `point` where the sketch
  point lies in its component: through the sketch's frame as its last
  evaluation placed it, and onto the face for a sketch on a cylindrical or
  conical face (`SketchEdit::set_space`, which `Document::edit_sketch`
  sets; `SketchEdit::point_place`). An editor without it (the sketch
  crate's own tests) takes the XY plane.
- An open chain whose free end lies within 0.01 mm of another curve's end
  on a point of its own (of the same construction kind) warns. The exact
  offset's refusal at a corner names the two curves.
- Chain Selection in the application (Offset) starts from the curve a
  picked one lies on when the picked one joins nothing and that one does.

Tests: `core/sketch/src/offset_joins_3832_tests.rs` (the joins);
`core/model-tests/sketch-refs/src/offset_coincident_3832_tests.rs` (a
drawn line held at a linked arc's end offsets with it by `wall_thk` =
3 mm, sharp, picked either way round, follows the source, is edited again
and undone in one step; the line projected too as the control; the same
place without a Coincident and with an inactive one refused;
`an_inactive_coincident_at_the_ends_says_to_turn_it_on`: the inactive
Coincident's refusal says to turn it on, without ids, ends at the same
place without one keep the suggestion, and the places at the corner with
and without the inactive Coincident;
`a_branch_is_the_refusal_s_place_on_the_sketch_s_plane`: a branch on the
YZ plane).

#### Rounded corners of offsets

Corners: Round (`sketch.offset` and `sketch.edit_offset` with `"corners":
"round"`, the record's `round`): at each corner where two curves of the
chain meet at an angle (two lines, a line and an arc, or two arcs) and
the chain turns away from the offset (it turns left there for an offset
to its right, a positive distance; the ends of the two results lie apart
by more than 1e-7 of the chain's size, as a derived offset's outer
corners are judged), the two results do not meet; an arc about the
source's corner point (its centre is that point, so it follows the
source) joins their ends, counter-clockwise, and is listed in the
record's `corners` (`{"join": 0, "arc": "c12"}`, `join` the result before
it). Its radius is the distance: a line's result lies at the distance
from the corner, an arc's result ends at the distance from it along the
arc's radius, so that the corner arc touches both.

- The corner arc has no dimension: the solve holds it tangent to both
  results at their ends (`offset::tangent_corners`, the offset's own, not
  stored), and leaves out the own dimension of the curve after each arc
  (`offset::independent`: the arc places it, its radius that of the curve
  before it): a line's distance, an arc's helper length. So the outline is
  fully defined by the offset and its arcs follow a new distance.
- Of an outline whose every result is so placed (a closed chain rounded
  at every corner, or rounded and tangent all round), the first result
  keeps its own dimension, and the loop of tangencies that closes on it is
  the offset's own, not listed in `redundant` (`Extra::restating`).
- The offsets of a line and an arc, or of two arcs, need not cross at an
  outer corner: with Round they are not sought there, and what vanishes at
  the distance is found with the outer corners round, as for a derived
  offset (`exact_vanishing`'s `sharp`).
- Corners the chain turns toward the offset at (inner corners) stay
  trimmed, and tangent joins stay one shared point.
- A changed `corners` makes the offset again
  (`SketchEdit::set_offset_corners`), the user's constraints on its curves
  kept. Freed from its source, a corner arc gets a centre of its own and
  its tangencies become `tangent` constraints, as an offset's tangent
  corners do.

Tests: `core/model-tests/sketch-offset/src/sketch_rounded_offset_1774_tests.rs`
(a rounded outline round a projected triangle, the Round offset; corners
at arcs: a line and an arc closed at two corners outward, a line and an
arc meeting at a tangent join, two arcs at an angle, and inward, trimmed,
corners) and, with `MITCAD_MITCAD_REPORTED`, the reported design in
`core/model-tests/files-designs/src/sketch_rounded_offset_reported_1774_tests.rs`.

#### Sketch offsets to both sides

`direction` is `"one_side"` (the default), `"two_sides"` or
`"symmetric"`. Two Sides makes the offset by `distance` (its sign picks
its side) and, in the same command, a second offset of the same chain on
the other side by `distance2` (a value of its own, above zero; required
with `two_sides`, "two_sides needs distance2, the other side's distance",
and refused otherwise, "distance2 is the other side's distance of
two_sides only"). Symmetric makes the second offset by the first one's
parameter, so that one value is the distance from the source to each side.

- Each side is an offset record of its own, made by the same code as one
  side (`SketchEdit::offset_both_sides_as` calls `offset_cornered_as` and
  `offset_with`): the same chain, the same `corners`, the same handling of
  what vanishes, the same constraints holding it to the source. The two
  records name each other in `pair` (`"pair": "k9"`), and a Symmetric pair
  has `"symmetric": true` on both and the same `distance` parameter.
  Records without `pair` are offsets to one side.
- The answer's `made` lists the first side's curves, then the second's. A
  side that cannot be made fails the command, and nothing of either side
  is kept; the message says which side: `the first side cannot be offset:
  <why>` or `the second side cannot be offset: <why>` (the first is
  `distance`'s).
- `sketch.edit_offset` of an offset with a pair edits both
  (`SketchEdit::edit_offset_sides`): `distance` is the picked offset's,
  `distance2` the other side's (Two Sides; refused for Symmetric: "a
  symmetric offset has one distance for both sides; leave out the
  second"), each left as it is when left out. A Symmetric pair's distance
  is set through either side and is both sides'. `direction`
  (`"two_sides"` or `"symmetric"`) changes the pair: Symmetric gives the
  other side the picked side's parameter, Two Sides gives it a parameter
  of its own (`distance2`, or the value it has). `flip` turns both sides
  round (each is made again on its other side), `corners` applies to both
  (`set_offset_corners`). The edit's `made` lists the picked side's
  curves, then the other side's.
- An offset without a pair refuses `distance2` without `direction` ("the
  offset runs to one side only: it has no second distance or direction");
  `direction` turns an offset to one side into a pair and a pair into One
  Side ([Edit Offset between One Side and a
  pair](#edit-offset-between-one-side-and-a-pair)).
- A record made again (`remake_offset`, `build_again`) keeps its `pair`
  and `symmetric`. When one side is removed or freed from its source
  (`sketch.remove` of it, Trim, Convert to Unlinked Sketch Geometry,
  deleting its whole result), the edit's finish unlinks the other
  (`SketchEdit::unpair_gone`): it is an offset to one side.
- The Offset panel's **Direction** (One Side, Two Sides, Symmetric) sends
  these; Edit Offset shows Direction and Offset Distance 2 for a pair
  (`app/COMMANDS.md`).

Tests: `core/model-tests/sketch-offset/src/sketch_offset_sides_3215_tests.rs`
(a line, an open chain and a closed loop to both sides, one Undo, a side
that fails naming itself, a Symmetric and a Two Sides pair saved and
reopened and edited from either side, a changed source, Direction, Flip
and Corners of a pair, One Side as the default, a removed side) and
`tools/ui-sketch-offset-sides-test.sh` (the panel's preview of both sides
and Edit Offset from the other side).

#### Edit Offset between One Side and a pair

`sketch.edit_offset`'s `direction` changes an offset between one side and
a pair of both sides, each change one command and one undo step
(`SketchEdit::edit_offset_sides`):

- An offset to one side with `"two_sides"` and `distance2` (required:
  `two_sides needs distance2, the other side's distance`), or with
  `"symmetric"` (no `distance2`: `a symmetric offset has one distance for
  both sides; leave out the second`): `distance` and `flip` edit it as for
  an offset to one side, then its other side is made as `sketch.offset`
  makes it (`SketchEdit::add_other_side`, which `offset_both_sides_as`
  uses too): the same chain (the record's `curves`) on the other side of
  the source, the same `corners`, by `distance2` (above zero) or,
  Symmetric, by the offset's own parameter. The two records name each
  other in `pair`. A second side that cannot be made fails the command
  and nothing changes: `the second side cannot be offset: <why>` (an
  error of the edited side's own edit is `the first side cannot be
  offset: <why>`).
- A pair with `"one_side"`: the picked offset is kept and edited by
  `distance` and `flip` as an offset to one side; the other side goes with
  the curves it made and the points only they use, as deleting those
  curves does (an offset of them goes, its curves stay). The kept record
  has no `pair` and no `symmetric`; a Symmetric pair's parameter stays the
  kept side's. `distance2` is refused with it (`distance2 is the other
  side's distance of two_sides only`).
- An offset to one side with `"one_side"` is edited as without
  `direction`.
- Without a pair or a change of direction, `distance` sets the offset's
  own parameter (a number below zero is refused: "the offset distance is
  not negative; flip the side instead"), `flip` makes it again on the
  other side (its helper lines go with the results and are made again),
  and the curves keep their ids; when other curves vanish or come back at
  the new distance the offset is made again, kept curves keeping their ids
  and a curve that comes back getting a new one.

The edit's `made` lists the picked side's curves, then the other side's
(one side only after `"one_side"`). Edit Offset's panel offers
**Direction** One Side, Two Sides and Symmetric on every offset and sends
these (`app/COMMANDS.md`).

Tests: `core/model-tests/sketch-offset/src/sketch_offset_switch_sides_3374_tests.rs`
(a line and an open chain made Two Sides and Symmetric, a pair of each
made One Side from either side, each saved and reopened and taken back by
one Undo; a second side that cannot be made changes nothing and names
the second side; the refusals) and `tools/ui-sketch-offset-sides-test.sh`
(the pair made One Side in Edit Offset, and the offset left made Symmetric
again).

#### Offset's Maintain Source Construction Mode

`keep_construction` (Maintain Source Construction Mode): with `true` the
copy of a construction curve is a construction curve and the copy of an
ordinary curve an ordinary one; left out or `false`, every copy is an
ordinary curve when it is made.

```json
{"cmd": "sketch.offset", "sketch": "F1", "curves": ["c2"], "distance": 0.5,
 "keep_construction": true}
```

- Stored with the offset: the `offsets` record of the sketch definition
  (and of the `sketch` query) has `"keep_construction": true`; an offset
  without it leaves the key out and makes ordinary copies.
- Per source curve, after the chain is ordered and what vanishes is left
  out (the record's `curves`, `dropped` and `results`): a result is
  construction when its source curve is and every curve whose offset runs
  on along it (`merged`) is too; a corner arc (`corners`: Corners: Round,
  or a derived offset's round join) when the sources of both results it
  joins are. Exact and derived offsets alike; with `direction`
  `"two_sides"` or `"symmetric"` both records keep it, and
  `sketch.edit_offset` that adds the other side gives the new record the
  first one's.
- Made again (`sketch.edit_offset`, a source change that makes a result
  vanish or come back): a result there before and after (the same id) and
  a corner arc between the same results keep their flag, also one
  `sketch.set_construction` changed; a result that comes back or is new
  takes its sources' flag then. A source's flag changed later does not
  change its results.
- The exact offset's distance dimensions and the construction lines across
  the gap at arcs and circles (`helpers`) are made whatever the flags;
  construction results bound no profile. An outward offset of a whole
  loop of the automatic face outline whose results are all construction
  curves leaves the loop's profiles as they were (no band profile, [An
  outward offset of the automatic face outline bounds a
  band](#an-outward-offset-of-the-automatic-face-outline-bounds-a-band)).

Code: `core/sketch/src/offset_construction.rs`
(`SketchEdit::keep_source_construction`). Tests:
`core/model-tests/sketch-offset/src/sketch_offset_construction_3835_tests.rs`
(a construction circle and an ordinary line at 0.5, the same without the
option, a mixed chain and its round corner in One Side, Two Sides and
Symmetric, lines merged across a notch, a derived spline chain with a
round join and an elliptical arc in every direction, Edit Offset's other
side, a rebuild that removes and restores results with a flag set by
hand, Undo, Redo, save and reopen) and
`core/sketch/src/offset_construction_3835_tests.rs` (the automatic
outline loop's profiles, the stored option).

#### Offset's Constrain to Source and Geometry Type

Two optional fields; a call without them makes a linked offset of normal
curves.

- `constrained` (default `true`, Constrain to Source): `false` makes the
  same curves as the linked offset would (every `direction`, `corners`,
  exact and derived chains) and turns them into plain sketch geometry in
  the same step and undo step (`SketchEdit::unlink_new_offsets` in
  `core/sketch/src/offset.rs`): no `offsets` record, none of its
  dimensions or parallels, no helper line across an arc with its points,
  and no `tangent` at round corners (where `sketch.convert_projected` adds
  one). The curves of each chain keep the points they share; a result arc
  or circle about its source's centre, a round corner's arc included, gets
  a centre point of its own. The result's `made` lists the curves; its
  `constraints`, `dimensions`, `parameters` and `removed` list nothing of
  the offset, and the distance's parameter is gone. The curves do not
  follow the source; a drag or a dimension edits them as any curve. With
  `keep_construction` the curves keep the flags it gave them.
- `construction` (default `false`, Geometry Type: Construction): every
  curve the offset makes, results and corner arcs, lines, arcs and
  splines, gets the entity's `construction` flag, so it bounds no profile
  (`SketchEdit::offset_cornered_as`, `offset_both_sides_as`), whatever
  `keep_construction` would give. An offset outward around a whole loop
  of the automatic face outline then leaves the loop's `boundaries` as
  they were. Either `constrained`.
- The flag stays through a linked offset made again (`build_again` in
  `core/sketch/src/offset.rs`: a source change of an exact chain,
  `sketch.edit_offset`'s distance, `corners`, `flip` and `direction`): a
  curve made again with its id keeps the flag it had, a new one (a corner
  arc) gets it when every curve of the offset had it (and otherwise what
  `keep_construction` gives it, when on). The other side that
  `sketch.edit_offset` adds to an offset to one side is construction
  geometry when every curve of the first is, and then leaves the
  outline's profiles as they were. This also keeps the flag of results
  set with `sketch.set_construction` after the offset was made. The
  record has no field of its own for it: the entities' flags are saved.

Tests: `core/sketch/src/offset_kind_3860_tests.rs` (registered at the end
of `offset.rs`; a construction offset of the automatic outline, one side
and both, leaves its boundaries empty; an unlinked symmetric offset, sharp
and round, leaves no record, constraint, helper or report entry and gives
the corner arcs centres of their own) and
`core/model-tests/sketch-offset/src/sketch_offset_kind_3860_tests.rs`
(the defaults; an unlinked line stays when its source's dimension and end
change and is dragged on its own; unlinked Symmetric and Two Sides loops
with round corners, normal and construction: shared corner points, own
centres, no tangent, no parameter, three or one profiles, the source
dragged alone, Undo; a linked round construction offset through a drag,
Edit Offset's distance, Sharp, Round and Two Sides, save and open, Undo;
linked Two Sides and Symmetric construction pairs bound no profile; a
spline's derived offset with each setting, followed or left in place, its
flag kept after opening again).

#### An outward offset of the automatic face outline bounds a band

`sketch.offset` of a whole closed loop of the face's outline that the
sketch got when it was made (every curve of the chain a curve of a
projection the `sketch` query marks `automatic`, the chain closed) to its
outside also makes that loop's curves bound profiles, as
`sketch.set_profile_boundary` with them would ([Profile
Boundary](sketch-projections.md#profile-boundary)): they are
added to the projection's `boundaries` in the same command (one undo
step). The band between the loop and its offset is then a profile of its
own, with the loop as its hole, and an Extrude of it is a wall around the
face, open in the middle; the face inside the loop is a profile too. The
loop's curves stay the linked outline: the band's inner boundary follows
the face, and the choice is saved with the design. (Without the choice,
the automatic outline does not split an area the sketch's own curves
close, so an offset outward around it gives one profile.)

- The outside is told by the loop's direction: the offset runs to the
  right of the chain's direction (a positive distance), which is the
  outside when the loop runs counter-clockwise (its signed area, from
  points along its solved curves, is positive).
- Only the loop the offset was made of is chosen: the outline's other
  curves (the circles of bosses on the face, another loop) stay
  automatic, and a shape the user draws across them stays one profile.
- Not chosen: an offset inward, an offset of part of the loop, a chain
  with a curve the user drew or projected, an offset made again by an
  edit (`sketch.edit_offset`), and an offset whose curves are all
  construction curves (`keep_construction`, `construction`). The other
  side that `sketch.edit_offset` adds to an offset is chosen as
  `sketch.offset` chooses it (`add_other_side`).
- Designs without the choice keep their offsets without it, so their
  profiles and the bodies made from them stay; Profile Boundary turns the
  choice off or on by hand.

Code: `core/sketch/src/modify.rs` (`SketchEdit::offset_cornered_as`,
`automatic_loop_offset_outward`), `core/sketch/src/boundary.rs`
(`outward_loop`). Tests: `core/sketch/src/offset_band_3184_tests.rs`
(outward and inward, part of the loop, a loop with a drawn line, the
outward side of a counter-clockwise, a clockwise and a circle loop) and
`core/model-tests/sketch-refs/src/offset_band_3184_tests.rs` (a block
with bosses on its top face: the band a profile with the face's outline
its hole, its Extrude a wall with four outer and four inner sides; saved,
read again and following the block made 1 mm wider; a circle drawn across
a boss's circle one disc; an inward offset choosing nothing; a design
without the choice keeping its whole rectangle and its body).

#### One sketch dimension label per offset distance

An exact offset (of lines, arcs and circles) holds its distance with a
`line_distance` between each source line and its result and a `length` on
a construction helper across the gap at each arc or circle, all on the
offset's parameter. The definition keeps them all and the solve its
equations; the `sketch` query marks each of these distance dimensions
with `offset_label`:

```json
{"id": "k22", "type": "line_distance", "a": "c13", "b": "c21", "value": "d1",
 "offset_label": {"offset": "k20", "rank": 0}}
```

- `offset`: the offset whose distance the dimension shows; of a Symmetric
  pair (both sides on one parameter) the side with the lower id, so the
  pair has one distance. Two Sides has two, one per side.
- `rank`: the order a view takes the label in. 0 is the label; a later
  one is drawn only when those before it cannot be drawn. Of a Symmetric
  pair the first side's come first; on each side the line distances, then
  the lengths, each in the order they were made.
- A distance dimension is one the offset holds (the ownership rule of the
  redundancy groups, `offset::constraints_of`) whose value is the
  offset's parameter. Dimensions the user adds are never marked, also not
  when they use the same parameter or expression, and separate offsets
  with the same expression keep separate distances. Nothing is stored:
  every design is marked when it is read, also one saved with a single
  distance dimension of an offset.
- `sketch.set_dimension` of a distance dimension sets the offset's
  distance as `sketch.edit_offset` with `distance` does (the offset, every
  one of its distance dimensions and a Symmetric pair's other side follow;
  a negative number is refused as Edit Offset refuses it).
- The app draws one label per `offset` in sketch mode, with Show
  Dimensions, on the printed sketch and in the parameter picker
  ([app/COMMANDS.md](../../../../app/COMMANDS-3.md#one-sketch-dimension-label-per-offset-distance-mitcad3468)).

A derived offset (of a chain with an ellipse, an elliptical arc or a
spline, or of another derived offset's curves) has no dimension. While
the sketch solves, the `sketch` query gives the label of each such
distance in `derived_offset_labels` (left out when there is none):

```json
{"derived_offset_labels": [
  {"offset": "k5", "source": "c3", "copy": "c20", "from": [0, -57], "to": [0, -64],
   "value": "d1", "measured": 7.0, "expression": "7 mm", "comment": "Sketch1 offset"}]}
```

- One per distance, in the offsets' order: `offset` is the offset itself,
  of a Symmetric pair the side with the lower id; Two Sides has two.
- `from` and `to`: the label's ends, across the gap from the `source`
  curve to its `copy`, on the chain's first curve that has a copy. The
  first label on a curve stands at the middle of its parameter range; the
  labels of further offsets of it, or of its copies, stand beside that, so
  that their values do not cover each other. Where the copy is trimmed
  short of that place, the label stands at the nearest place it reaches.
- `value`, `measured`, `expression`, `comment`, `parameter_link`,
  `limited` and `limit_message` are the offset's parameter's, as on a
  dimension:
  `measured` is the offset's own distance, also from another offset's copy.
- `sketch.set_dimension` with the offset's id as `dimension` sets its
  distance, as for a distance dimension above. The other dimension
  commands do not take it: the label is worked out when it is read and is
  not stored. `sketch.remove` of that id frees the offset's curves from
  their source, as for any offset.

Code: `core/sketch/src/offset_labels.rs` (`offset_labels`,
`derived_labels`, `offset_of_label`), `SketchEdit::set_dimension` in
`core/sketch/src/modify.rs`. Tests:
`core/sketch/src/offset_labels_3468_tests.rs`,
`core/model-tests/sketch-offset/src/sketch_offset_labels_3468_tests.rs`,
`core/model-tests/sketch-offset/src/sketch_offset_derived_labels_7206_tests.rs`.

#### Circles tangent to derived offsets

A `tangent` (`sketch.add_constraint`, `a` and `b`, no `at`) between a
circle or an arc of the sketch and a curve a derived offset computes (an
offset of a chain with a spline or an ellipse, the line and arc pieces of
a mixed chain too) holds the circle tangent to the exact offset of the
source curve, not to the fitted spline, and keeps the result linked to
Sketch Offset:

- The circle's centre is on the exact offset of the source by the
  distance plus or minus its radius, `c = S(t) + (d ± r) n(t)` (`n` the
  source's unit normal on the offset's side, `d` the distance read for
  every solve as a known value; the solver's `TangentToOffset`), solved
  with the source in the same solve: the circle touches the offset where
  its normal is the source's.
- The side (the circle beyond the offset, or between it and the source)
  and the contact are taken for every solve where the circle's centre is
  when the solve starts: the side of the offset it is on, measured against
  the offset as the sketch last stored it (the distance its curve's ends
  are at from the sources, so that a circle beyond an offset whose
  distance grows past it stays beyond and moves out with it), and the
  place on the picked curve nearest the centre. Of several candidate
  contacts (a wavy curve, a curve with several parts) the nearest is
  taken, and the contact `t` stays within the part of the source curve the
  picked curve shows (what is cut where it meets a neighbour's offset, and
  stretches that fold over, are left out), as a point held on the curve
  does.
- Every solve starts the circle where it touches (its centre moved along
  the normal there, an arc moved whole with its ends), unless it is fixed
  or its centre is, so that a new Tangent moves the circle onto the offset
  and leaves the source where it is.
- The circle stays tangent as the source changes, as the distance changes
  (`sketch.edit_offset`), through undo and redo and in the saved design
  (the constraint is the ordinary `tangent`, `{"type": "tangent", "a":
  "c7", "b": "c9"}`).
- Refused in words, before any geometry moves: a round corner arc of the
  offset ("… is a round corner of an offset of a spline or an ellipse: a
  circle or an arc is held tangent to the offset's other curves, not to
  its round corners"), a curve other than a circle or an arc ("… only a
  circle or an arc of the sketch can be held tangent to it; constrain its
  source for the rest"), two computed curves, and a Tangent at a chosen
  end (`at`). A contact the solve cannot reach (the part the circle
  touched gone, or the circle fixed away from the offset) is a conflict:
  the change is refused and nothing moves. Converting such a sketch to a
  3D sketch is refused until the Tangent is removed.
- Every other constraint and dimension on what a derived offset computes
  is refused, but a `coincident` (a point held on the offset, see
  `offsets` in [the sketch's definition](#sketch)). Tangent between
  ordinary curves and with exact offsets (of lines and arcs, which are
  solver curves) is the ordinary `tangent`.

Tests: `core/model-tests/sketch-offset/src/sketch_offset_tangent_3847_tests.rs`
(through the api: source drag, distance edits, undo, redo, reopening and
a radius dimension; a round corner and a line refused; a contact out of
reach refuses the change and moves nothing),
`core/sketch/src/offset_tangent_3847_tests.rs` (both sides of a spline
offset, two candidate contacts on a wavy offset, an ellipse's offsets
outward and inward, circles and an arc on the line piece of a mixed chain
kept within it, refusals) and
`core/solver/tests/planar/tangent_offset_3847.rs`.

#### Deleting a derived offset's whole result

An offset's curves are freed from their source as plain sketch geometry
by `sketch.trim`, `sketch.extend`, `sketch.fillet`, `sketch.chamfer` or
`sketch.convert_projected` (Convert to Unlinked Sketch Geometry) on one
of them, and by `sketch.remove` of the offset by its id (`k6`). An exact
offset's (lines, arcs and circles) curves are deleted one by one, the
record going with its last result. A derived offset (one of a chain with
a spline or an ellipse, `derived` in the record, whose curves the sketch
computes from the source after every solve) has two paths in
`sketch.remove`:

- **All of its curves picked**, each result and each round corner of
  `SketchOffset::made`, with or without the points they use: they go with
  the offset's record in the one command (one undo step), so that nothing
  makes them again when the source or the distance changes. The points
  picked with them go with the curves, unless a curve outside the result
  still uses one, which then stays. What goes with deleted curves goes as
  for any curve (`drop_entities`): their constraints and dimensions (a
  point held on a result with a Coincident stays where it is, free), their
  helper lines. The source, the sketch's other geometry and the other side
  of a Two Sides or Symmetric offset stay; that side is an offset to one
  side from then on (its `pair` goes).
- **A part of it picked** (some of its curves, or only points it
  computes): refused, nothing changes, in words that say how to delete it:
  `… follows offset k6; select all of the offset's curves to delete them
  together, or use Convert to Unlinked Sketch Geometry` (the app shows `A
  curve follows an offset; …`).

The app's Delete (the key, the sketch's context menu, the sketch item
list) and Cut send the selection in one `sketch.remove`, so each takes the
whole result; Cut copies it first.

Code: `SketchEdit::whole_derived` (`core/sketch/src/offset.rs`) and
`SketchEdit::remove` (`core/sketch/src/modify.rs`). Tests:
`core/model-tests/sketch-offset/src/sketch_offset_free_1755_tests.rs`
(Trim, Convert to Unlinked Sketch Geometry and deleting the offset free
its curves), `sketch_offset_delete_whole_4525_tests` (the whole result
with curves only and with their points, the drag after it and Undo; a
part refused with the sketch unchanged; one side of a Two Sides offset;
the offset by its id),
and `tools/ui-sketch-offset-delete-test.sh` (a part refused through
Delete, the whole result through Delete, Cut and the context menu's
Delete, each undone in one step, after reopening the sketch).

### Blend Curve in a sketch

`sketch.blend_curve` (`sketch/blend.rs`) joins the ends of two curves with
a smooth spline that stays attached to them. One undo step,
`Blend Curve in <sketch>`; the work step's kind is `blend_curve`. Its
fields and result: its row above.

```json
{"cmd": "sketch.blend_curve", "sketch": "F1", "curve1": "c3", "at1": [9, 0],
 "curve2": "c4", "at2": [20, 11], "continuity": "curvature"}
```

- **The spline:** one Bézier span by control points, degree 3 for
  `tangent` and degree 5 for `curvature`, so that each end has free
  control points to meet its conditions. Its first and last control points
  are the curves' end points themselves (the existing points, not new ones
  beside them). The inner ones leave each end along the curve's direction
  outward from the end, a fifth (`curvature`) or a third (`tangent`) of
  the distance between the ends apart; for `curvature` the third control
  point from each end is set off to the side so that the blend's curvature
  there is the curve's. The blend so runs on from each curve smoothly,
  never in a cusp back over it.
- **Attached:** a `tangent` (G1) or `smooth` (G2) constraint with `at` the
  end point holds each joint, so when a curve moves, is dimensioned again
  or the sketch is edited, the solve keeps the blend joined with its
  continuity. A curve deleted later takes its constraint with it, as any
  constraint.
- **Which ends:** lines, arcs, elliptical arcs and open splines (by
  control points or fitted), sketch or projected. The solver holds a
  `tangent` or `smooth` between a spline's end and an elliptical arc's end
  (the spline's leg along the arc's tangent there, and for `smooth` the
  curvature `|A| b / |E'(t)|^3` of the arc at that end). A projected end
  (or a pattern's point) is held, not moved: the blend ends at a new
  point with a point-to-point `coincident` on it, listed before the end's
  `tangent` or `smooth` in `constraints`.
- **A model edge as an end:** `curve1` or `curve2` may be a named edge
  `{"body", "edge"}` or an open edge `{"body", "free_edges": {"opening",
  "at"}}` instead of a curve of the sketch:

  ```json
  {"cmd": "sketch.blend_curve", "sketch": "F3",
   "curve1": {"body": "F2.b0", "free_edges": {"opening": {"faces": ["F2:side(c1)"]}, "at": [[15, 0, 10]]}},
   "at1": [15, 0, 10],
   "curve2": "c1", "at2": [30, 10], "continuity": "tangent"}
  ```

  The edge is projected into the sketch first, as `sketch.project` makes
  it (`Document::project_blend_end`): linked unless `linked` is false
  (then a fixed copy whose source is remembered); another component's
  edge through `occurrence1` / `occurrence2`, the occurrence path that
  shows it. An edge projected before gives the curve the sketch has
  already. `at1` / `at2` of a model edge is where it was picked, `[x, y,
  z]` in its component's coordinates; it is moved into the sketch as the
  edge is, and the blend joins the projected curve's end nearer it. Of a
  sketch curve it is `[x, y]` in sketch coordinates. The projections and
  the blend are one undo step, `Blend Curve in <sketch>`; a refusal of
  either (an edge that projects to a point, closed curves, ends that
  meet) leaves the design as it was. The answer is the blend's (`made`:
  the spline). How an open edge is projected: [Projecting an open edge of
  a surface body](sketch-projections.md#projecting-an-open-edge-of-a-surface-body).
- **Refused in words:** a circle, an ellipse or a closed spline (no end),
  a curve a derived offset computes (it takes no constraints), two picks
  at the same end of one curve, and ends that already meet. The message
  names no ids; its detail does for agents.

Code: `core/sketch/src/blend.rs`, `core/model-api/src/sketch_blend_edges.rs`
(an end on a model edge).

### Convert to Curve

`sketch.convert_to_curve` replaces one path of joined sketch pieces with
smooth, editable cubic splines within a tolerance, as one undo step
`Convert to Curve in <sketch>`. The Sketch tab's Modify › Convert to
Curve… runs it on the selected pieces (app/COMMANDS.md). Its fields in
short: its row above; in full:

| Field | Type | Meaning |
|---|---|---|
| `sketch` | feature uid | The sketch. |
| `curves` | curve ids (`c11`, …) | The pieces, in any order: two or more joined lines, arcs, elliptical arcs, open splines (by control points or fitted) and conics in any mix, one open path or one simple closed loop. |
| `tolerance` | mm, optional | How far the spline may be from the path, both ways (the path's samples to the spline and the spline's to the path, along every piece and at the joins). Left out: 5 % of the median nonzero piece length (`to_curve::default_tolerance`), worked out once from all pieces. Zero or less: "the tolerance must be greater than zero". |
| `keep_originals` | bool, default false | Keep Originals: the pieces stay, as construction geometry, with their points, constraints and dimensions. |
| `linked` | bool, default false | The splines follow their original pieces ([Linked and edited Convert to Curve](#linked-and-edited-convert-to-curve)); needs `keep_originals`. |
| `max_control_points` | whole number 4–60, optional | Maximum Control Points: replaces the automatic budget, also to raise it. 3, 61 or 4.5: "Maximum Control Points must be a whole number from 4 to 60". |
| `keep_corners` | bool, default false | Keep Sharp Corners (open paths): a join where the pieces' one-sided directions turn by more than `corner_angle` (+1e-9 rad) stays a corner. |
| `corner_angle` | degrees 0–180, default 30 | The corner angle. |
| `endpoint_conditions` | `[{"point": "p<n>", "condition": "position" \| "tangent"}]`, optional | At the path's end points: Position (on the point) or Tangent (on the point, in the end piece's own direction there, its length free). A point that is not an end, an end named twice, a closed loop or another word is refused. |

```json
{"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": ["c11", "c12", "c13"], "tolerance": 0.2}
{"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": ["c4", "c5"],
 "keep_originals": true, "max_control_points": 12,
 "endpoint_conditions": [{"point": "p1", "condition": "tangent"}]}
```

- **The path.** The pieces are ordered by how they join (shared points
  and point-to-point Coincidents), so the pick order does not matter. A
  closed loop of lines needs three or more; a closed loop with arcs (a
  slot) is fitted as a closed spline by the closed fit. An open path
  keeps its two end points; a closed loop closes at its one joint that
  something outside the path is attached to (two such joints are
  refused, unless Keep Originals), else at its first joint. Refused: a
  single piece ("pick at least two joined pieces of a path to convert"),
  a joint where three or more of the pieces meet ("the pieces fork:
  Convert to Curve takes one path without branches"), pieces that do not
  join into one path, circles, ellipses, closed splines and centerlines
  ("Convert to Curve takes joined lines, arcs, elliptical arcs, open
  splines and conics"), and a mix of construction and ordinary pieces.
- **Pieces kept or computed by something else**, refused with the reason
  in words: a piece that is projected (use Convert to Unlinked Sketch
  Geometry first), the source or a result of an offset, a pattern's
  original or copy, part of a block instance (Explode Block first),
  fixed, a text's path, an equation curve, a conic whose Rho follows a
  parameter, or a spline that follows its original pieces (unlink it
  first).
- **The fit.** The pieces are sampled (24 samples a piece, the joints at
  their exact kept positions) and fitted with `point_fit::fit` (open or
  closed ends) to as few control points as the budget allows: without
  Maximum Control Points, what the pieces need (a line one, an arc or an
  elliptical arc one plus one a quarter turn, a spline its control count
  less one, at least two) plus three, at most 60 (`to_curve::fit_budget`);
  a closed fit starts with fewer than its three spans when the budget
  leaves no room. The deviation is measured both ways at 48 samples a
  piece. Over the tolerance, the sketch keeps its pieces and the command
  fails: "the closest smooth curve is X mm off the path, more than the
  tolerance of Y mm: raise the tolerance or convert fewer pieces" (with
  Maximum Control Points: "the closest smooth curve with at most N
  control points is X mm off the path, more than the tolerance of Y mm:
  raise the tolerance or Maximum Control Points").
- **End conditions.** At each end, by default Tangent where the end piece
  has a Tangent or Smooth relation there to a curve outside the path (at
  that end point, or without `at` on a curve that uses it), else
  Position. Without Keep Originals such a Tangent relation moves to the
  spline (its piece replaced by the spline, listed in `moved`); with
  Position there it is refused as a tie ("a Tangent constraint at an end
  of the path ties it to other geometry: make that end Tangent or delete
  the constraint, then convert"), and a Smooth relation on an end piece
  that goes is refused either way. With Keep Originals the relations
  stay on the originals. The fit (`point_fit::fit_with`, `EndTangents`)
  puts the second control point on the end piece's direction from the
  end point (the last but one against it), at the distance that fits
  best; a fit that would turn the direction back is refused ("no smooth
  curve keeps the direction of the path at its ends within the
  tolerance"). A closed loop takes no end conditions ("a closed loop has
  no ends to give end conditions to").
- **Keep Sharp Corners.** The path is split at its corners
  (`to_curve::corner_stretches`); each stretch of two or more pieces
  becomes its own spline on the corner points, leaving and arriving in
  its own end pieces' one-sided directions there; a one-piece stretch
  stays as it is, with its constraints. The Auto tolerance is worked out
  once from all pieces, the budget per stretch. All or nothing: one
  stretch that misses the tolerance keeps the whole path. A closed loop
  with it is refused ("Keep Sharp Corners takes an open path: turn it
  off to convert a closed loop"); a path whose every join is a corner
  says there is nothing to convert. Constraints between a converted
  piece and a piece left as it is go with the converted piece.
- **What stays and what goes** (without Keep Originals). The path's two
  end points keep their ids (an open path) and so every curve, constraint
  and dimension attached there; a closed spline starts and ends on its
  kept join point and is tangent-continuous there, and its region stays a
  profile. The spline is construction when every piece was. The points
  between the pieces go. Nothing changes, with the reason in words,
  when:
  - another curve meets the path at such a point or uses it;
  - a removed point is fixed or cannot be merged;
  - a constraint ties a piece or a removed point to other geometry ("a
    constraint ties the path to other geometry: delete it first, then
    convert");
  - a dimension holds a piece: a driving one, or a driven one to other
    geometry ("a dimension holds the path: delete it first, then
    convert").

  Constraints and driven dimensions among the pieces themselves (a
  Horizontal on one line, a Coincident at an inner joint) are dropped
  with them and listed in `dropped`.
- **Keep Originals.** The pieces turn construction and keep their points,
  constraints and dimensions; no constraint is added to the spline. The
  spline keeps the path's construction status and reuses the open path's
  end points or the closed loop's join. What blocks only because the
  pieces go does not block with it: other curves on inner points,
  constraints tying the pieces to other geometry, driving dimensions,
  fixed or shared inner points, a loop held at more than one joint.
  Without `linked` it is a one-time fit: editing the originals later
  does not refit the spline; its shared end points still move with their
  constraints.
- **Later features.** A later feature of the timeline that uses a profile
  the path bounds, or one of its curves or removed points (a sweep's
  path, a projection in a later sketch), refuses the conversion, with
  Keep Originals too (the pieces turning construction changes that
  profile): "<feature> uses a profile the path bounds: converting the
  path would break it".
- **Result.** The editing commands' result plus `made` (every spline in
  path order), `replaced` (the pieces converted, in path order; kept as
  construction with Keep Originals), `removed_points`, `dropped`,
  `moved` (the Tangent relations moved onto a spline), `closed`, `tolerance`
  (the one used, Auto's value too), `deviation` and `control_points` (the
  largest of the splines'), `kept_originals`, `end_conditions`
  (`["position" | "tangent", …]` at the start and the end, empty for a
  closed loop), `stretches` (per stretch in path order `{"pieces",
  "spline", "deviation", "control_points"}`, or `{"pieces": ["c<n>"],
  "unchanged": true}` for a piece left as it was) and `fit` (the linked
  record's id, null without `linked`).

Code: `core/sketch/src/to_curve.rs` (`ConvertOptions`,
`SketchEdit::curve_chain_with`, `SketchEdit::convert_to_curve_with`,
`default_tolerance`, `fit_budget`, `corner_stretches`),
`core/sketch/src/point_fit.rs` (`fit_with`, `EndTangents`),
`core/model-api/src/sketch_convert_curve.rs` (the command, `options` and
the later-feature check).

Tests: `core/sketch/src/to_curve_3633_tests.rs` (an arc of seven lines in
shuffled order, two lines, a line and an arc in both pick orders, a line
and a spline, a closed 12-gon, attached ends, the fork, joint, disjoint,
single-piece, circle, outside-constraint, dimension, fixed and tolerance
refusals); `core/sketch/src/to_curve_4133_tests.rs` (a base fixture of a
line, an arc and a line, two arcs, the slot, a Tangent tie moved or
refused with Position, Keep Originals with its relations, dimensions and
attachments, kept end points, construction paths, the budget 9 / 4 / 20
on six lines, Maximum Control Points capped or refused, the refusals,
Keep Sharp Corners on six lines and a post ending along (−0.991445,
0.130526), all or nothing, end conditions, the fit's end tangents);
`core/model-tests/sketch-curves/src/sketch_convert_curve_4133_tests.rs`
(the option cases through the api with undo and redo, Keep Originals
after save and reopen, values out of range, the slot extruded, a later
feature's profile refused with Keep Originals);
`cli.sketch_convert_curve_options`
(`tools/cli/tests/sketch_convert_curve_options.json`);
`cli.sketch_convert_curve_reported`
(`tools/cli/sketch-convert-curve-reported-test.py`, the real kernel): an
open path of seven joined lines rebuilt by
`tools/cli/tests/convert_curve_reported_rebuilt.json` and saved as
`seven-line-path-rebuilt.mitcad` (its SHA-256 printed for the private
test files' journal), and, from the reported design's folder under
`MITCAD_MITCAD_REPORTED`, the reported design itself (an open path of
seven joined lines of 32 to 46 mm, a default tolerance of about 1.77
mm), taken out of the report's archive by content id: the path, found from the `sketch` query alone and given in
reverse order, becomes one spline on its two end points within the
default tolerance (measured again both ways by the test), nothing else
in the sketch changes, the spline stays after a save and an open, and
Undo and Redo take it back and again.

### Linked and edited Convert to Curve

`sketch.convert_to_curve` with `linked` (and `keep_originals`, else
"Linked needs Keep Originals: …", nothing changed) makes splines that
follow their original pieces. The pieces are refused as for any
conversion, and so is a spline that already follows its pieces ("a piece
of the path is a spline that follows its original pieces: unlink it
first"). The result's `fit` is the record's id (`k<n>`, sharing the
numbers of constraints).

**The record.** The sketch definition's `curve_fits`, one per linked
conversion (`core/sketch/src/curve_fits.rs`, `SketchCurveFit`):

```json
{"id": "k8", "sources": [{"curve": "c5"}, {"curve": "c7", "reversed": true}, {"curve": "c8"}],
 "settings": {"tolerance": "auto", "max_control_points": "auto", "keep_corners": true,
              "corner_angle": 30, "start": "position", "end": "tangent"},
 "results": [{"spline": "c13", "pieces": ["c5", "c7"]}],
 "state": "current"}
```

`sources` is the whole path in order, each piece's direction along it
(`reversed` when it runs against its own); `settings` as Convert to Curve
took them (`tolerance` and `max_control_points` a number or `"auto"`,
worked out again at every refit; the end conditions resolved, at the
path's start and end); `results` each spline with the pieces it was
fitted to (a piece left as it is between sharp corners has none);
`state` `current` or `out_of_date` with `reason` (the refit's refusal).
Membership is by id: renaming a piece or changing its construction flag
keeps the record.

**The refit.** Every solve fits the splines again from the solved pieces
with the stored settings (`curve_fits::regenerate`, after the derived
offsets'), by Convert to Curve's own fit (`to_curve::fit_stretch`), all
of them or none: the splines and their inner control points are left out
of the solve (as a derived offset's curves) and computed after it; their
first and last control points are the pieces' own points, which the
solve places. An edit stores the refit splines with their ids
(`SketchEdit::settle_curve_fits`; an inner control point added or
removed when the fit needs more or fewer). The splines are fully
constrained when all their pieces are.

**Out of date.** When the refit fails (a spline misses the tolerance),
the pieces do not join end to end in the stored order, or Keep Sharp
Corners would group them into other splines, the edit stays; the
splines keep their last inner control points and knots, their ends on
the pieces' points where they are; the record turns `out_of_date` with
the reason, and the sketch warns "a spline made by Convert to Curve no
longer follows its original pieces: <reason>" (a feature warning, its
`warning_entities` the splines). The next good refit clears it. Where a
parameter set outside the sketch makes the evaluation's refit fail, the
`sketch` query reports the record out of date from that evaluation.

**On a spline that follows its pieces:**

- a drag or a move of it (or of one of its inner control points with
  others, in a Move) moves the points of all its pieces, each once, with
  their constraints; a drag of an inner control point alone, Insert
  Point, Remove Point and Spline Tangent are refused, and so are a
  constraint or a dimension that names the spline or an inner control
  point (`sketch.add_constraint`, `sketch.add_dimension`, also at the
  edit's end): "the spline follows its original pieces: edit them, or
  unlink it". Its end points are the pieces' and take constraints as any
  points do; measuring works;
- Trim, Extend, Extend to Meet, Fillet, Chamfer and Split unlink the
  record first and then edit, one undo step, with the note "the spline is
  no longer linked to its original pieces";
- deleting it deletes the record and its other splines (with their inner
  control points); the originals stay.

**On a piece:** Delete, Trim, Split, Fillet and Chamfer unlink every
record that uses it first (the note above), one undo step; a failed or
cancelled edit leaves the links. Drags, dimensions and constraints of a
piece refit.

**Unlink.** `sketch.convert_projected` (Convert to Unlinked Sketch
Geometry) takes a spline that follows its pieces: its record goes, all
its splines become ordinary splines with their ids, current control
points (the stale ones of an out-of-date record) and shared end points;
the result lists them in `converted` and the records in `curve_fits`.

**`sketch.edit_convert_to_curve`** (Edit Convert to Curve, one undo step
`Edit Convert to Curve in <sketch>`): the record `fit` takes the
settings given, the others as stored, and its splines are fitted again
with them, keeping their ids; an out-of-date record becomes current.

| Field | Type | Meaning |
|---|---|---|
| `sketch` | feature uid | The sketch. |
| `fit` | `k<n>` | The record. |
| `tolerance` | mm or `"auto"`, optional | Tolerance. |
| `max_control_points` | whole number 4–60 or `"auto"`, optional | Maximum Control Points. |
| `keep_corners` | bool, optional | Keep Sharp Corners (open paths). |
| `corner_angle` | degrees 0–180 or null (30), optional | Corner Angle. |
| `start`, `end` | `"position"` or `"tangent"`, optional | The end conditions (open paths). |

```json
{"cmd": "sketch.edit_convert_to_curve", "sketch": "F1", "fit": "k8", "tolerance": 0.5}
```

Refused with nothing changed: a record that does not exist, a value out
of range, end conditions or Keep Sharp Corners for a closed loop, a fit
that misses the tolerance (the refusal of Convert to Curve), and settings
that would group the pieces into other splines ("the corners of the
original pieces changed: they would make other splines"). The result:
`fit`, `made` (the splines), `splines` (each one's `spline`, `deviation`,
`control_points`), `tolerance` (Auto's value too), `deviation`,
`control_points` (the largest) and `settings` as stored.

**The `sketch` query** lists `curve_fits` (as stored, `state` and
`reason` from this evaluation, `reason_message` what a person reads) and
marks the splines and their inner control points `"fitted": true` in
`entities`.

Code: `core/sketch/src/curve_fits.rs` (`SketchCurveFit`, `refit`,
`regenerate`, `check_fitted`, `SketchEdit::edit_convert_to_curve`,
`unlink_curve_fit`, `free_curve_fits_of`, `forget_in_curve_fits`,
`settle_curve_fits`), `core/sketch/src/to_curve.rs` (`linked`,
`fit_stretch`), `core/sketch/src/def.rs` (`curve_fits`, the solve),
`core/model-api/src/sketch_convert_curve.rs` (`edit_convert_to_curve`).

Tests: `core/sketch/src/curve_fits_4153_tests.rs` (the reported fixture:
the record with Auto; A's length 50 refits from (0, 0) to (70, 60) with
the same id within 2; a drag by (5, 5) moves A, the arc and C, and
nothing on the fully constrained fixture; Insert Point, Remove Point, an
inner point's drag, a Coincident on the spline and a length on it
refused; out of date by a failed refit and by a changed grouping, the
inner control points kept, and current again; Trim, Delete, Split and
Convert to Unlinked Sketch Geometry unlink; two splines deleted together;
Edit to 0.5 (with at most 20 control points, so that the result does not
depend on whether the pieces' own budget of seven reaches 0.5) within 0.5
and a refused change; a piece turned ordinary keeps the link; Linked
without Keep Originals refused),
`core/model-tests/sketch-curves/src/sketch_convert_curve_4153_tests.rs`
(the same through the api with Undo and Redo, the warning and its
entities, save and reopen) and `cli.sketch_convert_curve_linked`
(`tools/cli/tests/sketch_convert_curve_linked*.json`).

### Convert to Unlinked Sketch Geometry

`sketch.convert_projected` (`sketch/convert.rs`) turns the projected
curves and points among `entities` (with the `reference` flag, or listed
by a linked projection without it) into ordinary sketch geometry: not
`reference`, not `fixed`, out of their linked projection's `entities`:

- a curve takes its points with it, except a point a projected curve that
  stays also uses: that point stays projected (fixed, still following), the
  converted curve joined to it, and it is listed in `kept`;
- a projected point given (a projected vertex) converts the same way when
  no projected curve that stays uses it;
- a projection with nothing left goes; the others follow their sources for
  what is left. One without `by_geometry` (an import's, or of a file
  written before it was kept) follows only a source whose curves come
  back as it listed them, so with some of its entities converted it keeps
  its geometry from then on, which `warnings` says;
- constraints and dimensions stay (the sketch may get degrees of freedom);
  region keys do not change (a key naming a face edge a converted curve
  lies on finds its region by that curve, see
  [The face's outline in a sketch on a face](sketch-projections.md#the-faces-outline-in-a-sketch-on-a-face));
  a stale curve converted is not stale any more;
- a curve an offset made frees that offset: all of its curves become
  plain sketch geometry, not tied to the source nor made again from
  it (see `offsets` in the sketch definition, "Freed from the source");
  they are listed in `converted`, the offset in `offsets`, and a note
  says `the offset is no longer linked to its source`;
- a spline that follows its original pieces drops its record (see
  [Linked and edited Convert to
  Curve](#linked-and-edited-convert-to-curve), "Unlink");
- other entities that are not projected are left as they are
  (`warnings`); the command is refused when none of `entities` is
  projected, an offset's curve or a linked conversion's spline, or when
  nothing would convert (only points projected curves that stay use).

`profiles` converts the projected curves of the boundaries of those
regions, projecting first the face's edges that bound them ([The face's
outline in a sketch on a
face](sketch-projections.md#the-faces-outline-in-a-sketch-on-a-face)),
of a face seen in a saved Position where that Position has it.

The application names the action Convert to Unlinked Sketch Geometry,
which says that the link to the source goes; the command id is
`sketch.convert_projected`. The undo step (`Convert to Unlinked Sketch
Geometry in Sketch1`) and the refusals that point to the action use that
name: a trim, an extension, a fillet or a chamfer of a projected curve
is refused with `c4 is projected and keeps the shape of its source; use
Convert to Unlinked Sketch Geometry first`, Convert to Curve with a
projected piece with `a piece of the path is projected and keeps the
shape of its source: use Convert to Unlinked Sketch Geometry first`, and
Create Block with projected or intersected geometry with `projected or
intersected geometry cannot go into a block: use Convert to Unlinked
Sketch Geometry first`.

### A projection's own point stays

`sketch.remove` of a curve takes its end and centre points that no other
curve uses, except a point a projection made for itself rather than as a
point of its own curves: a projected vertex or sketch point, or the point
where the sketch's plane crosses an edge (`section` of an edge). Curves a
later projection joined to that point (a body's or a face's section
through it) take only their own points when they go; the point stays with
its projection, as reference geometry. Listed in `items` itself, the
point goes.

The application's Intersect takes a pick back with such a
`sketch.remove` (its section curves, without what the other picks
reused): an edge's point picked before a body stays when the body's pick
is taken back.

Code: `core/sketch/src/modify.rs` (`SketchEdit::remove`,
`projected_on_its_own`).

Tests: `core/sketch/src/remove_own_point_4128_tests.rs` (the edge's point
kept when the joined line goes, deleted by name it goes, a curve's end
points its own projection made go with it).

### Sketch blocks

A sketch block is sketch geometry saved as a named block of the design;
instances of it go into any sketch of the design, each a rigid copy
placed and turned by the sketch's constraints and dimensions, and an
edit of the block remakes every instance. The commands (`add_sketch_block`,
`rename_sketch_block`, `remove_sketch_block`, `edit_sketch_block`,
`finish_sketch_block`, `sketch.insert_block`, `sketch.explode_block`) and
the `sketch_blocks` query: their rows above and in [Sketch
queries](#sketch-queries); each command is one undo step.

```json
{"sketch_blocks": [{"id": 1, "name": "Slot",
  "content": {"version": 1, "base": [0, 0], "entities": [], "constraints": [], "dimensions": []}}]}
{"blocks": [{"id": "k9", "block": 1, "base": "p20", "direction": "c22",
  "entities": {"p3": "p3", "c1": "c1"}, "shape": []}]}
```

- **The block** (the design file's `sketch_blocks`): its `name` (unique),
  and its `content`, a copied fragment ([Copy and paste of sketch
  geometry](#copy-and-paste-of-sketch-geometry)) in the block's own
  frame: the base point at the origin, the base direction along +x; its
  points and curves, the constraints and dimensions between them (a
  dimension keeps its value and, where it uses other parameters, its
  expression). Its `instances` are instances of other blocks inside it
  (nested blocks), in the content's ids; a block holding itself, directly
  or through others, is refused. Projected and intersected geometry,
  texts and [airfoils](#airfoils-in-a-sketch) cannot go into a block
  (refused in words); the sketch's origin and axes are not taken.
- **An instance** (a sketch's `blocks`, `k<n>` with the constraints,
  dimensions, patterns and offsets): the block's points and curves as
  ordinary sketch entities (`entities` maps the block's ids to the
  sketch's), a base point (`base`) and a base direction (`direction`, a
  construction line from the base point). It keeps the block's entities
  as it was made from them (`shape`), so the sketch solves on its own:
  each solve holds every point of the block at its distance and direction
  from the base point (an arc's end by its direction from its centre),
  circles and ellipses at their sizes, and the direction line at its
  length. The instance therefore has three degrees of freedom: where its
  base point is and its turn. The block's own constraints and dimensions
  are not in the sketch. An equation curve in it is a plain spline without
  its formulas ("When the formulas go", [Equation curves in a
  sketch](#equation-curves-in-a-sketch)).
- **As drawn now:** the block commands take the sketch as its
  last evaluation drew it, not as the last sketch edit stored it. After a
  change of a parameter alone, a block of an equation curve or of geometry
  that a dimension sizes has the present shape, and the default `base` is
  where the first item's point is now.
- **Placing it:** its points and curves (its base point and direction
  line among them) are picked for constraints and dimensions with the
  sketch's own geometry: a coincident of its base point with a corner, a
  distance, an angle of its direction line. A constraint or dimension
  between its own points and curves is refused in words (it keeps its
  block's shape: explode it first, or edit the block); horizontal and
  vertical constraints and distances, which turn or place it, are not its
  own. Trim, Extend, Fillet, Chamfer and Convert to Curve of its curves
  are refused the same way. Deleting any of its entities deletes the
  whole instance. `sketch.remove` with its id (`k9`) deletes it too. Its
  curves bound profiles and regions as any curves do.
- **Edits of a block** remake every instance, in every sketch and in the
  blocks that hold it, where each is: the entities it keeps (by the
  block's ids) keep their sketch ids and the constraints on them; new
  ones get new ids. A constraint or dimension of a sketch on what the edit
  removed goes, and the instance keeps it as lost (`lost`: its type and
  where its geometry was): the sketch warns "a constraint lost its
  geometry when its block was edited" with those places, and still
  solves.
- **Edit Block** (`edit_sketch_block`) opens the block: in place
  (`sketch` and `instance`), its geometry free, the block's constraints
  and dimensions in the sketch (a turned instance has the block's
  horizontals and verticals parallel and perpendicular to its direction
  line; its horizontal and vertical alignments and distances are left
  out, said in a warning), or, without them, in a sketch made for the
  edit ("Block Slot", on XY, the base point at the origin). Everything
  drawn while it is open joins the block (its numbers are never below the
  open instance's `since`, also after the sketch's newest curve or text was
  deleted meanwhile); `finish_sketch_block` takes the
  open geometry, with the constraints and dimensions between it, as the
  block (instances of other blocks among it nest), and every instance
  follows (a text among it is refused: "a text cannot go into a block:
  delete it, or finish the block without it"; so is an airfoil drawn while
  the block is open: "an airfoil cannot go into a block: delete it, or make
  it ordinary geometry first (Convert to Unlinked Sketch Geometry)", which
  is `sketch.convert_projected` with one of its curves; the block stays
  open, and an airfoil that the sketch had before stays the sketch's);
  `cancel` leaves the block as it was. A sketch made for the edit goes when
  it ends. One block is open at a time.
- **A curve on a point outside the open block:** a curve drawn while the
  block is open may use a point that the sketch has outside it (`"p3"` as
  an end; also the sketch's origin, a projected point or a point of
  another instance). `finish_sketch_block` gives the block a point of its
  own at that place, so every instance has the whole curve. The sketch's
  own geometry keeps its point, and a new `coincident` constraint holds
  the instance's point to it (left out where the sketch's other
  constraints hold the two together already). The constraints and
  dimensions between that point and the block's geometry go into the
  block, as those of a selection's points do in Create Block. A curve on
  the instance's base point takes the base point itself into the block.
- **Explode Block** (`sketch.explode_block`) turns an instance into plain
  sketch geometry with its block's constraints and dimensions; nested
  instances stay instances. Its base point and direction line go unless
  the sketch's constraints use them.
- **Cancel Block** (`finish_sketch_block` with `cancel`) also removes what
  was drawn while the block was open, an airfoil too. An
  [airfoil](#airfoils-in-a-sketch) that the sketch had before stays whole
  with the values it has now, also when `sketch.edit_airfoil` changed it
  while the block was open.
- **Copy and paste:** a copy of a whole instance (`sketch_fragment`)
  keeps it as an instance (the fragment's `instances`) and brings the
  blocks it uses (`blocks`, with those they hold). A paste into the same
  design makes instances of the same block; into another design, a block
  of the same name (or a numbered name of it, `Slot (2)`) and content is
  that block, another of the name takes the copy renamed `Slot (2)`, and a
  missing block is added, in the paste's undo step. A component copied from
  another design (`insert_component` with `"link": false`) brings the
  blocks its sketches use the same way.
- **Steps:** Create Block, Insert Block, Explode Block and Edit Block are
  steps of the sketch (`create_block`, `insert_block`, `explode_block`,
  `edit_block`).
- **Unused blocks:** a block without instances is among what
  `remove_unused_resources` removes ([its
  section](app-and-agents.md#optimize-design-unused-resources)).
- **What `finish_sketch_block` with `cancel` leaves beside the block:**
  points, curves and texts numbered from the opening on go, a text with the
  values made for it. A curve that the sketch had before and that is not the
  block's stays as it is now, with the points it uses: a line trimmed
  meanwhile (`sketch.trim`) keeps its new end, and both pieces of a line
  trimmed in its middle or broken (`sketch.break`) stay, and so does the arc
  or line of a fillet or chamfer between two such curves
  (`sketch.fillet`, `sketch.chamfer`). A pattern made while
  the block was open goes with its copies; what it copied stays. A constraint
  or dimension between such a new point and the block's geometry stays only
  where the block's geometry did not change, so that the curve is not pulled
  after the block that was put back.
- **What `finish_sketch_block` leaves beside the block:** the pieces that a
  trim or a break made of a curve that is not the block's, the arc or line of
  a fillet or chamfer between two such curves with the corner point it keeps,
  the copies that an older pattern got meanwhile, the curves that an older
  offset was made again with, and the new points of such curves. They stay
  ordinary geometry of the sketch and do not go into the block. A point that
  a curve drawn in the block uses too goes into the block with that curve.
  The `sketch` query lists them while the block is open: `beside` of the open
  instance in `blocks` (`["p12", "c14"]`; null for a closed one). The open
  instance's record keeps `constraints_since` (the constraints and patterns
  numbered from it on were made meanwhile) and `beside` (the pieces, the
  fillets and chamfers, and what a freed older pattern or offset had made)
  beside `since`.
- **Patterns and offsets when `finish_sketch_block` closes the block:** none
  of the sketch computes geometry that went into the block. A pattern made
  while the block was open goes, with its parameters, and its copies are
  plain curves of the block. An older pattern leaves out only the copy that
  shares a point with the block's geometry (its `skipped`). An offset made
  meanwhile goes too: when its source went into the block with it, its
  distance stays there as dimensions of the block, also when the source uses
  a point that the sketch has outside the block (a circle about the end of a
  line beside it; the block gets a point of its own there, as above). A
  derived one (of a spline or an ellipse) has no such dimensions: its curves
  are plain curves of the block. When the source is beside
  the block, its curves are plain curves of the block, no longer tied to the
  source. An older offset goes as well when a curve of the block shares an
  end with one of its curves. The answer's `notes` say of each pattern that
  went, and of each offset untied from its source, that it is plain geometry
  now.
- **Patterns and offsets when `add_sketch_block` takes their curves:** the
  same. Copies of a pattern in `items`, with or without their original,
  become plain curves of the block; the pattern leaves out those copies
  (its `skipped`) and goes, with its parameters, when none is left. A pattern
  whose originals alone are in `items` stays, and its copies follow the
  instance. An offset in `items` with all of its source keeps its distance as
  dimensions of the block, with its helper lines, which need not be in
  `items`; a derived one (of a spline or an ellipse) goes into the block as
  plain curves. Without its source, or with a part of it, the offset is untied
  from the source: its curves are plain curves, and a circle or arc of it gets
  a centre point of its own, which goes into the block in place of the
  source's. An offset whose source alone is in `items` stays. `notes` as
  above.
- **`add_sketch_block` while another block is open in place:** when any of
  `items` is geometry of the sketch beside the open block, the new instance
  is the sketch's, whole: its base point, direction line and tip, and what
  `items` has from the edit, are in the open instance's `beside`, and
  `finish_sketch_block` leaves the instance as it is, with `cancel` or
  without. An instance made only of what was drawn in the open block goes
  into that block, and goes with `cancel`. A curve of the open block that
  uses a point of an instance that stays the sketch's gets a point of its
  own there when the block is finished, with a Coincident between the two.

Code: `core/sketch/src/block.rs` (the block, the instances' solve, Create,
Insert, Explode and Edit Block in a sketch),
`core/model-commands/src/document/sketch_blocks.rs` (the design's blocks, each
command one undo step) and `core/model-api/src/sketch_blocks.rs`.

Tests: `core/sketch/src/block_tests.rs` (a block from a selection, exact
geometry of an inserted instance, placing by a coincident and an angle,
an edited block followed, a lost constraint, explode, refusals, nesting,
an edit in place, copy and paste, the formulas that an older design keeps
in an instance, curves on points outside the open block, Cancel Block after a
trim), `sketch_block_equation_6907_tests` (model sketch-curves tests: a block
of an equation curve, and one drawn in place, after a changed parameter,
moved and turned), `sketch_block_airfoil_6909_tests` (model sketch-curves
tests: an airfoil drawn in an open block refused, then converted; one beside
the block), `sketch_block_cancel_6914_tests` (model sketch-edit tests: Cancel
Block with a trimmed line, texts and an airfoil made ordinary geometry),
`sketch_block_beside_6916_tests` (the same crate: a line trimmed at its end
and in its middle, a break and a pattern beside the open block, Finish and
Cancel Block), `sketch_block_records_6919_tests` (the same crate: patterns
and offsets of curves in and beside the open block, fillets and chamfers
beside it, an offset of a circle about a point outside the block),
`sketch_block_create_6921_tests` (the same crate: Create Block of
a pattern's copies, its original, an offset with and without its source, and a
line from an offset's end), `sketch_block_instance_6928_tests` (the same
crate: Create Block while another block is open, of lines beside it, of lines
drawn in it and of both, Finish and Cancel Block),
`core/model-commands/src/sketch_block_tests.rs`
(two sketches, an edit in place and in a sketch of its own, the lost
constraint's warning, explode, removal, the cycle, the file, an
instance's region extruded), `sketch_block_cancel_airfoil_6910_tests`
(model sketch-curves tests: Cancel Block with airfoils beside the block and
drawn while it was open), `sketch_block_numbers_6922_tests` (model
sketch-edit tests: the sketch's newest line or text deleted while a block is
open and another made, Finish and Cancel Block),
`sketch_block_drawn_6905_tests` (model sketch-curves tests: blocks after a
change of a parameter alone), and the UI test
`tools/ui-scripts/sketch-blocks.mitcad-ui`.

## Sketch queries

| Query | Fields | Result |
|---|---|---|
| `sketch` | `uid` | the sketch's definition with its last solve: `uid`, `name`, `plane`, `frame`, `solved`, `error`, `warnings`, `entities` with solved geometry, `constraints`, `dimensions`, `texts`, `patterns`, `offsets`, `regions`, `dof`, `fully_constrained`, `redundant`, `conflicts`, `order`, `steps` and more; see [The sketch query](#the-sketch-query) |
| `sketch_surface` | `sketch`; any of `points` (sketch points `[[u, v], …]`), `rays` (`[{"origin": […], "direction": […]}, …]`), `near` (model points `[[x, y, z], …]`), `around` (a sketch point `[u, v]`, default the origin: rays and model points are taken on the turn of the face nearest to it, so that a pointer going on past the far side keeps going on in the sketch), `curves` (true), `segment` (mm, default 0.5), `only` (`["c3", …]`) | a sketch's points on its face and back, for the view and the pointer; always `surface` (as the `sketch` query's; on a plane `{"kind": "plane", "frame": …}`, a sketch on a plane answering the same way on its plane); `points`: each `{"at": [x, y, z], "normal": […]}` (the face's outward normal there); `rays`: each `{"hit": true, "point": [u, v], "at": […], "normal": […], "distance": d}` for the nearest place ahead where the ray meets the unbounded cylinder or cone (a cone's other nappe left out), else `{"hit": false}`; `near`: each the sketch point of the face's point nearest to it, null on the axis (snaps to body vertices and edges); `curves`: each of the sketch's curves (those of `only` when given) `{"id": "c3", "polyline": [[x, y, z], …], "length": L}` on the face, in pieces at most `segment` long, with its length on the face; see [Sketches on round faces](#sketches-on-round-faces) and, for general cones and cylinders, [Surface Loft to a point from curves or edges; sketches on general cones and cylinders](sweeps-surfaces.md#sketches-on-general-cones-and-cylinders) |
| `sketch_fragment` | `sketch`, `items` (points, curves and texts: `p3`, `c4`, `t5`; constraints and dimensions listed are ignored, they come with their geometry) | a copy of the items for `sketch.paste`: `sketch`, `sketch_name`, `base`, `outline` and `points` (for a preview), `entities`, `texts`, `kept`, `left_out`, `held` ([x, y]: the directions the copy's ties to the origin and axes hold), `fragment` (`version`, `base`, `entities`, `texts`, `constraints`, `dimensions`, `references`, `left_out`); of a 3D sketch: `kind` `3d`, `references` (a count) and its fragment for `sketch3d.paste`; see [Copy and paste of sketch geometry](#copy-and-paste-of-sketch-geometry) |
| `sketch_blocks` | | `blocks`: `id`, `name`, `instances` (in sketches and blocks), `holds` (the blocks it holds), `entities`, `outline` (its curves as polylines in its frame, for a preview), `bounds` [x0, y0, x1, y1]; `open`: `sketch`, `instance`, `block` while a block is being edited; see [Sketch blocks](#sketch-blocks) |
| `sketch_curve_ends` | `curve`: a planar or a 3D sketch's curve `{"sketch", "curve"}`, a model edge `{"body", "edge"}`, an open edge of a surface body `{"body", "free_edges"}` or a curve feature's whole curve `{"feature"}`; for a curve feature also `at` ([x, y, z] on its curve) or `run` | `start`, `end`: where the curve starts and ends at the timeline marker, `[x, y, z]` in the coordinates of its sketch's (or body's, or feature's) component, as a Blend Curve takes its ends (for the panels' End 1 and End 2 markers); refused as the blend is for a closed curve, another reference or a curve gone from its sketch; with `at` on a curve in several runs apart the ends of the run there and its `run`, or `no_ends`; with `run` where that run's ends are now ([One run of a curve in several, as an end](sketch-3d.md#one-run-of-a-curve-in-several-as-an-end)); see [blend_curve](#blend_curve) |

The closed loop a sketch curve bounds, what a double-click selects: [The
closed loop of a sketch curve](#the-closed-loop-of-a-sketch-curve).

### The sketch query

`{"query": "sketch", "uid": "F1"}` answers:

- `uid`, `name`, `plane`, `plane_link`, `frame` (`origin`, `x_axis`,
  `y_axis`, `normal` in the coordinates of the sketch's component, moved
  into the design by an occurrence's `world` placement; null when the
  sketch did not evaluate), `surface` (null on a plane; a sketch on a
  cylindrical or conical face, see [Sketches on round
  faces](#sketches-on-round-faces)), `solved`, `error`;
- `warnings`: the sketch evaluation's (as the timeline's), such as linked
  projections that could not follow their sources; then the solve's
  redundant constraints, one warning per offset, pattern and the
  sketch's own for each kind it has (dimensions, constraints, fixed
  entities), counted, without ids: `An offset: 2 dimensions follow from
  the others`, `A pattern: 1 constraint follows from the others`,
  `Redundant: 1 dimension follows from the others`, `Redundant: 1 fixed
  entity follows from the others` (an offset's own are its lines'
  distances and parallels, its helpers' lengths and point-on-curve
  constraints, and its held corners; a pattern's its bindings). The
  entries are strings, the same strings as the `timeline` and `feature`
  queries'. `warning_messages` beside them says each in plain words, as
  the application shows it;
- `warning_entities`: one list of entity ids per warning, in the order of
  `warnings`, of what the warning is about, so that a client need not
  read the text: a linked projection's warning lists all of its entities
  when it is `kept` or `lost`, else its `stale` curves when it has any,
  else its `unfollowed` entities; the warning about collapsed curves (a
  line of no length, a circle or arc of no radius, which make no region)
  lists those curves, also as `degenerate` beside `dof` and `redundant`;
  a warning about redundant constraints lists the entities they name (an
  offset's or a pattern's own bindings: its results or entities; a fixed
  entity itself); a warning about anything else (a font replaced) has an
  empty list;
- `feature_warnings` and `warnings_acknowledged`: which warnings are the
  sketch feature's own and whether they are acknowledged
  ([A sketch's own warnings](#a-sketchs-own-warnings));
- `entities`: the definition's (linked projections, and what is
  constrained to them, where the last evaluation put them: their
  sources' current geometry), with solved `at` for points, `geometry` for
  curves (line `start`, `end`; circle `center`, `radius`; arc also
  `start_angle`, `end_angle`, `start`, `end`; ellipse `major_radius`,
  `minor_radius`, `rotation`; splines `degree`, `control`, `weights`,
  `knots`) and `fully_constrained`; entities a derived offset computes
  have `"derived": true`;
- `offset_point_aliases`: a map from projected endpoint ids to
  representative ids where linked curves share a source sketch point or
  a body vertex, seen through the same occurrences and in the same saved
  Position, if any. Offset uses these joins while each projection keeps its
  own endpoints. Curve ends an active point-to-point `coincident` holds
  while they keep a point each are joined there too (see [Offset across
  a Coincident at a projected
  end](#offset-chains));
- `constraints`, `dimensions` (with parameter names, `measured`, and for
  a driving one its parameter's `expression` and `comment`, and
  `parameter_link` when it only uses that parameter, see [Dimensions
  linked to a
  parameter](sketch-constraints.md#dimensions-linked-to-a-parameter);
  one with a `tolerance` has it and `tolerance_text`, its words in the
  design's length unit, `±0.005`),
  `projections` (each also, after an evaluation where it did not follow
  all the way: `unfollowed`, its entities that found nothing like them in
  the source; `unmatched`, how many of the source's curves and points
  none of its entities follows; `lost`: the source is gone; `kept`: its
  curves do not match the source's, so it kept its last geometry:
  following by geometry would tear an arc from the curves it shares
  points with, or one without `by_geometry` found them changed; `stale`:
  its curves that match none of the source's current curves, all of them
  for a lost source; `successor`: the edge on the same curve it followed
  in its source's place; `candidates`: for a lost source, the edges on a
  curve of its kind that could have taken its place, none of them alone,
  and `candidate_curves`, each one's kind and size for a list a person
  reads; see [A source edge merged or
  split](solid-features.md#a-source-edge-merged-or-split));
- `texts`, also `family` (the font used), `fallback` (the bundled font
  instead of the one asked for), `stored_outlines` (true when the
  outlines are the text's stored `glyphs`, its font missing, or its own
  outlines, `glyphs.own`; `family` is then the text's font and `fallback`
  false), `lines` (the lines it was laid out in: its `\n` breaks and,
  with `wrap`, the breaks that fit it to its frame's width; not for a QR
  code) and `outline`: `[{"id": "t9.g0.c0", "curves": [geometry, …]}]`; a
  text's stored `glyphs` are left out, `has_glyphs` true in their place;
- `patterns` and `offsets`, also `values` and `value`: `parameter`,
  `value`, `expression`;
- `regions`: `key`, `area`, `centroid`, `loops` (segment keys, outer loop
  first), `perimeter` (mm, the length of all its loops, holes included:
  lines, circles and arcs exactly, ellipses to a few parts in a million;
  left out when a loop has a spline; what the selection card shows); a
  glyph's region also `text` and `letter` (false for a counter);
- `outline_set` (the keys of the regions in the sketch's outline set, a
  plate less its holes; empty when its closed curves cross) and
  `curves_cross` (true when two of its closed curves cross through each
  other), see [The outline
  set](sketch-projections.md#the-outline-set);
- `open_ends`: `[{"point": [x, y], "curve": "c10"}]`, the ends of the
  profile curves that meet no other (empty when every end meets one), and
  with `"loop_break": true` the joins where a closed loop is lost, see
  [Open ends of profile curves](#open-ends-of-profile-curves);
- `touching_ends`: `[{"point": [x, y], "curve": "c10", "end": "p7",
  "touches": "c5"}]`, the ends that touch a curve but are not attached to
  any there, see [Ends touching a curve
  unattached](#ends-touching-a-curve-unattached);
- `dof`, `fully_constrained` (entity ids), `redundant` (constraint ids
  implied by the others, all of them; the `warnings` group them, and
  fixes that follow only from other fixes are not listed),
  `partly_redundant` (only when not empty: those of them that still take
  degrees of freedom away, with how many, `{"k9": 1}`; information, not
  warnings, see [Rounded corners of offsets and partly implied
  constraints](#rounded-corners-of-offsets))
  and `conflicts` (sets of ids that contradict each other; `error` says
  it in words, see [Conflicting
  constraints](sketch-constraints.md#conflicting-constraints));
- `degenerate`: the collapsed curves (above); `not_parallel`: the line
  distances between lines that are not parallel, which the application
  draws as in conflict (see [Rounded corners of offsets and partly
  implied
  constraints](#rounded-corners-of-offsets));
- `unmet_inactive` (only when not empty): the inactive constraints and
  dimensions the geometry does not meet ([Inactive constraints and
  dimensions](sketch-constraints.md#inactive-constraints-and-dimensions));
- `notices` (only when any): the solve's notices, its error, redundant
  constraints as warnings and partly redundant ones as information
  ([Notices](core.md#notices));
- `order`: the ids of the points, curves, constraints and dimensions in
  the order they were made (see [The order of a sketch's
  items](#the-order-of-a-sketchs-items));
- `steps`: the work steps that made them, in that order (see [The work
  steps of a sketch](#the-work-steps-of-a-sketch)):
  `{"id": "s2", "kind": "rectangle", "items": ["c1", "p5", …]}` (a trim's
  or an extension's also `changed`, the curves it changed), an item no
  step holds as `{"items": ["p7"]}`.

Keys described with their subjects: `handles` on solved fit point
splines ([Tangent handles of fit point
splines](#tangent-handles-of-fit-point-splines)), `curve_fits` ([Linked
and edited Convert to Curve](#linked-and-edited-convert-to-curve)),
`equations` ([Equation curves in a
sketch](#equation-curves-in-a-sketch)), a conic's fields
([Conic curves in a sketch](#conic-curves-in-a-sketch)),
`blocks` ([Sketch blocks](#sketch-blocks)), `offset_label` on an offset's
distance dimensions and `derived_offset_labels` ([One sketch dimension
label per offset distance](#one-sketch-dimension-label-per-offset-distance)),
`assembly_projections` ([Assembly projections and Freeze
Projection](sketch-projections.md#assembly-projections-and-freeze-projection))
and `unlinked_projections` ([Projection Link of projected
geometry](sketch-projections.md#projection-link-and-reused-geometry)).

The positions, curves and status come from the sketch's last evaluation
while it succeeded and was made from the definition and the parameter
values the document has (`Document::evaluated_solve`: the definition the
result cache keeps with the evaluation, and the values it read). A
sketch with projections, one that failed, is rolled back or suppressed,
or whose definition or values changed after its evaluation is solved by
the query, with the same result. The document also keeps the last
answers (`Document::known_sketch_answer`), each with the sketch's
definition, its evaluation, warnings and the parameters it was made
from: asked again while none of them changed, the query answers at once.
A drag's edit stores the drag's own solve instead of solving its result
again, so one `sketch.drag` solves twice: the drag and the recompute.

#### A sketch's own warnings

The `sketch` query tells which of its `warnings` the sketch feature has
itself and whether they are acknowledged, so that a client acknowledges
them where it shows them (the Sketch Palette while the sketch is
edited):

- `feature_warnings`: how many of `warnings` (and `warning_messages`,
  `warning_entities`), from the first, are the feature's own, the ones
  the `timeline` query's notices give it. The rest are the query's own
  (the solve's redundant constraints, one per offset, pattern or the
  sketch). 0 for a sketch without warnings and for one that fails.
- `warnings_acknowledged`: true while those are acknowledged, as the
  `timeline` query's `acknowledged` (false otherwise, also without
  warnings).

`acknowledge_warnings` with the sketch's uid acknowledges them together
or shows them again ([Acknowledged
warnings](app-and-agents.md#acknowledged-warnings)): one undo
step, nothing recomputed; refused for a sketch that fails or has no
warning of its own. A sketch edit after which they read otherwise lapses
the acknowledgement. The query's own warnings are never acknowledged.

Tests: `core/model-tests/sketch/src/sketch_acknowledged_warnings_3956_tests.rs`.

## Dragging an ellipse's rim

`sketch.drag` ([its entry](#sketch-commands))
takes a curve with `from` (the point of it that was
grabbed) and `to` (where the pointer is), so that an ellipse whose centre
and major point the constraints hold, with its minor radius as the degree
of freedom left, changes as its rim is dragged:

```json
{"cmd": "sketch.drag", "sketch": "F4", "entity": "c3", "from": [-6.05, 30], "to": [-6.05, 35]}
```

- Any curve: its points move by `to` - `from`, as with `by`.
- An ellipse or an elliptical arc dragged alone: after that pull, where
  its grabbed point stays short of `to` because its centre or major
  point is held, the same command solves again with its radii: the point
  at the grabbed ellipse parameter goes to `to` along each axis, the
  minor radius by its own goal, the major radius by the major point along
  its axis, the centre held where it is. A radius a driving dimension or
  the constraints hold stays; a grab near the end of one axis leaves the
  other axis's radius as it is. The radii may cross: the curve stays an
  ellipse. An elliptical arc's ends keep their ellipse parameters as far
  as the constraints allow, so its sweep stays; when the first pull left
  the ellipse itself in place, that pull is dropped so its free ends do
  not slide along it.
- No dimension or constraint is added; the drag is one undo step
  (`Drag in Sketch2`), as other drags.

Sketch mode sends `from` and `to` for an ellipse's or elliptical arc's
rim; a circle's rim sends `radius`, other curves `by`. The solver's
`DragGoal::Radius` names an ellipse's or elliptical arc's minor radius
too.

Code: `core/sketch/src/modify.rs` (`DragTarget::Grab`,
`SketchEdit::drag_ellipse_rim`), `core/solver/src/solve.rs`
(`goal_params`), `app/sketch/SketchController.cpp` (`applyDrag`).
Tests: `core/sketch/src/ellipse_rim_drag_3899_tests.rs` (the report's
layout: the minor radius follows a drag past the major radius and back,
off the axes too, the held points stay; a driving dimension holds it,
edited below and above the major radius and removed; a free ellipse moves
with its rim; a held elliptical arc grows with its ends at their ellipse
parameters; crossed radii keep one closed profile of the whole area).

## Separating a joint

Where the ends of two or more curves are one point (a `coincident`
between two curve ends merged them, a curve was drawn from another's end,
`sketch.extend`, `sketch.trim` or `sketch.break` joined them), the curves
share that point, and nothing but undo would part them.
`sketch.separate_point` parts them again:

```json
{"cmd": "sketch.separate_point", "sketch": "F1", "point": "p3"}
```

| Command | Fields | Effect |
|---|---|---|
| `sketch.separate_point` | `point` (the shared point, or a curve's end that point-to-point `coincident` constraints hold at other curves' ends); `curves` (optional: only these curves get ends of their own) | each curve ending at `point` but the first (in the sketch's order) gets a new end point at the same place, and the point-to-point `coincident` constraints that hold other curves' ends at `point` are removed; with `curves`, only those curves are freed (the others keep the point; naming every curve there frees all but the first) and only the constraints that hold their ends go; result: `made` (the new points), `separated`, `notes`; one undo step (`Separate Joint in Sketch1`) and a work step `separate_point` |

- **What goes where.** A constraint or a dimension on the point goes with
  the end of the first curve of the joint it names (in the joint's
  order): a `tangent` of the second curve with another curve at the point
  goes to the second curve's new end. One that names no curve of the
  joint (a distance to another point, a point on another curve) stays on
  the point, the first curve's end. A `tangent` of two curves of the
  joint stays at the first one's end.
- **The answer.** `separated`: `point`, `freed` (`{curve, point}` for
  each curve that got an end of its own), `released` (the `coincident`
  constraints removed), `moved` and `stayed` (the constraints and
  dimensions on the point that went with a freed curve's end or stayed).
  `notes` say the same in words for the status line ("the joint was
  separated: a curve got an end of its own where the curves met", "a
  constraint or dimension went with the end of the curve it names").
- **Refused** in words for a point where nothing is joined (no other
  curve ends there and no `coincident` holds another curve's end there:
  "nothing is joined at this point"), for a curve in `curves` that does
  not end there, and for a shared point of projected geometry, of an
  offset that follows its source, of a pattern or of a block instance.
  The sketch's axis lines keep the origin and are never freed.
- **Split at Point.** `sketch.break` with `mode` `point` at an end of the
  curve does the same where curves are joined there: `made` is the curve
  and `separated` the answer above. At a free end it is refused: "the
  curve already ends there and nothing is joined there".
- **The joints.** The `sketch` query lists `joints`: each point where the
  ends of two or more curves meet that `sketch.separate_point` separates,
  `{point, curves}` with the curves in the sketch's order (not the points
  of projected geometry, offsets, patterns or blocks, and not the axes'
  origin alone). Sketch mode draws the Coincident symbol at each; its
  selection item is `joint:<point>`, and Delete (the key or the context
  menu) sends `sketch.separate_point`. Separate ends that a `coincident`
  holds show that constraint's own symbol, whose Delete removes it.

Code: `core/sketch/src/separate.rs` (`SketchEdit::separate_point`,
`joints`), `core/sketch/src/modify/breaks.rs`
(`SketchEdit::break_or_separate`), `app/sketch/SketchOverlay.cpp`
(`glyphEntries`), `app/sketch/SketchController.cpp` (`deleteSelection`).
Tests: `core/sketch/src/separate_point_5551_tests.rs` (a merged joint of
two lines separated and one line dragged away alone; Split at Point at
the merged joint by its place and by its point; three curves at one
point; only the curves named; a joint with a dimension and a tangent, the
tangent staying or going with the freed line; separate ends held by a
`coincident`, by `separate_point` and by Split at Point; a free end
refused; the axes keep the origin), `tools/cli/tests/sketch_separate_point.json`
(`cli.sketch_separate_point`: the joint listed, separated, undone, split
at, refused at a free end) and the UI test
`tools/ui-sketch-separate-joint-test.sh` (two lines
joined with Coincident, the joint's symbol deleted and one line
dragged away alone, the same with Split at Point).

## Simplify Spline

`sketch.simplify_spline` removes the points a
spline's shape does not need, within a tolerance. The spline changes in
place: the same id and kind, the same degree and rationality, no new
point.

```json
{"cmd": "sketch.simplify_spline", "sketch": "F1", "curve": "c12", "tolerance": 0.01,
 "keep_constrained": true, "keep_end_directions": true}
```

| Field | Meaning |
|---|---|
| `curve` | one `spline` (by control points, rational too) or `fitted_spline`, open or closed |
| `tolerance` | how far the result may be from the original, mm; default 0.01; refused unless a number above 0 |
| `keep_constrained` | default true: points with a constraint or a dimension, fixed points and fit points with their own tangent stay; false lets them go, their constraints and dimensions with them |
| `keep_end_directions` | default true: an open spline keeps its end directions |

- **How:** greedy removal by Remove Point's own operation
  ([`sketch.remove_spline_point`](#remove-point-on-a-spline)). Each step
  tries removing every point that may go (a fitted spline fitted again
  through the rest, a control point removed with one knot), takes the
  trial nearest the original (on a tie the first in the stored order) and
  makes it when it is within the tolerance; the spline is solved again
  after each removal, and the steps end when no trial fits.
- **Deviation:** measured both ways by sampling, as Convert to Curve's
  check: from points along the spline as it was when the command started
  to the trial, and from points along the trial back; the larger counts.
- **Kept:** an open spline's ends; a closed spline by control points'
  closing point; points other curves use; with `keep_constrained` the
  constrained, dimensioned and fixed points and own tangents; a spline by
  control points' corners (an interior knot as often as the degree): the
  corner's point and knot stay and its directions on both sides do not
  turn, likewise a closed one's directions where it closes; with
  `keep_end_directions` a spline by control points keeps its end
  directions (within rounding: an exact knot removal does), and a fitted
  spline's ends get their own tangents in the directions they had (an end
  a Tangent or Smooth already holds keeps that). A trial that would move a
  point that stays put (shared, fixed, constrained, an end or a corner's
  point) is not made. Conditions on the curve itself stay.
- **Checked:** the sketch is solved once more at the end; a solved spline
  further from the original than the tolerance, or a sketch that no
  longer solves, is refused in words and nothing changes.
- **Unchanged, not refused:** when no point goes the design and its undo
  history stay as they are and `unchanged` says why: `fewest_points` (an
  open fitted spline has 2, a closed one 3, a spline by control points
  its degree + 1), `all_kept` (every point is kept) or
  `none_within_tolerance`.
- **Refused in words:** a curve that is no spline, a projected spline, a
  derived offset's spline (also a linked Convert to Curve's spline and a
  block instance's), an equation curve, a fixed spline, a tolerance that
  is not a number above 0.
- A pattern's spline is freed from its pattern, as Remove Point frees it
  (a note says so).
- One undo step `Simplify Spline in <sketch>`; none when nothing changed.

The answer has the editing commands' fields (when points went) and
`simplify`: `curve`, `status` (`simplified` or `unchanged`), `unchanged`
and `reason` (null when points went), `points_before`, `points_after` (a
closed control point spline's closing point counted once),
`removed_points`, `removed_conditions` and `removed_condition_kinds`
(each `{"id", "dimension", "type"}`: what went with the points),
`deviation` and `tolerance` (mm), and `original` (`type` and `geometry`
of the spline as it was, as the `sketch` query gives a curve's; the
panel draws it behind the preview).

The app: **Simplify Spline…** in the sketch's Modify group and in a
spline's context menu, with Tolerance, Keep Constrained Points, Keep End
Directions and Show Curvature ([app/COMMANDS.md](../../../../app/COMMANDS.md#simplify-spline-mitcad5550)).

Code: `core/sketch/src/simplify_spline.rs`,
`core/model-api/src/sketch_simplify_spline.rs`,
`mitcad_solver::fitted_spline_2d` (the solve's interpolation for the
trials). Tests: `core/sketch/src/simplify_spline_5550_tests.rs` (exact
knot removal, a rational quadratic, collinear points, a sine with and
without end directions, protected points, a corner knot, a closed
spline, nothing to simplify, refusals),
`core/model-tests/sketch-curves/src/sketch_simplify_spline_5550_tests.rs`
(the answer, undo and redo, no undo step when unchanged, each preview
from the original, a dimensioned point kept or going with its dimension,
a pattern freed, refusals, saved and opened again) and
`tools/cli/tests/sketch_simplify_spline.json`.

## Sketch Fillet on a mirrored arc

`sketch.fillet` at a corner of a circular arc that a `symmetric` of the
whole curve ties to another arc (as `sketch.mirror` ties a copied arc, or
such a constraint added directly, also one of the ends only) rounds only
the picked corner:

- Before the arc's end moves to the fillet, the symmetry moves to a new
  construction arc along the arc's old extent (its **full side**: the
  same centre and the old ends), as `sketch.trim` and `sketch.extend` do
  ([`whole_full_side`](../../../sketch/src/modify.rs)). The symmetry keeps
  its strength (`radii`, `centres`). So the other arc keeps its ends where
  they were, joined to its neighbours, and its own corners can be rounded
  in turn, by curves or by corner points, one after another in either
  order or all at once.
- Either arc of the pair, and either arc of a line–arc or arc–arc corner,
  is handled; a line's symmetry already moved to the line's full side
  ([Sketch Chamfer and Fillet keep
  midpoints](#sketch-chamfer-and-fillet-keep-midpoints)).
- The old corner stays as a point on the arc's circle. While the arc and
  its full side still share the arc's other end, the full side holds the
  corner there; the point-on-curve that a fillet of an arc otherwise adds
  is left out, as it would repeat that. A fillet at the arc's other end
  adds it, which ties the arc to the full side's circle.
- The sketch solves with no new conflict or repeat and the freedom it had;
  a later dimension change still moves both arcs together. Each fillet is
  one undo step.

Code: `core/sketch/src/modify.rs` (`SketchEdit::fillet_curves`,
`keep_shared_corner`, `on_concentric_arc`). Tests:
`core/sketch/src/fillet_mirror_5730_tests.rs` (a shallow arc mirrored
about a fixed line and its copy joined by sides 63.5 mm long: the pairs
rounded one after another in both orders, sides sharing the ends or held
to them, a side arc for arc–arc corners, a pair tied directly at full
strength, without radii and by the ends only, all four corners at once by
points and by curves, a height change afterwards; an arc without a
symmetry keeps its point-on-curve) and
`core/model-tests/sketch-curves/src/sketch_fillet_mirror_5730_tests.rs`
(the same profile through the commands: curve and point picks, both
orders, all four at once, one closed region with four tangent fillets,
undo and redo of each step).

## One sketch per DXF layer

`sketch.import_dxf_layers` (Insert DXF's **One sketch per layer**) brings the chosen layers of a DXF drawing into new sketches, one
sketch per layer, each named as its layer, in one command:

```json
{"cmd": "sketch.import_dxf_layers", "plane": "xy", "path": "/drawings/plate.dxf",
 "at": [10, 10], "layers": ["Outline", "Notes"]}
```

| Field | Meaning |
| --- | --- |
| `plane`, `occurrence`, `context` | the plane of every new sketch, as `sketch.create`'s: an origin plane, a construction plane, a planar face (`{"face", "body"}`), and where it was picked |
| `path` | the `.dxf` file |
| `unit` | the unit of a drawing that names none: `mm` (default), `cm`, `m`, `in`, `ft`; a drawing's own unit wins |
| `at` | where the drawing's origin goes, in sketch coordinates, the same for every sketch (default [0, 0]); the application works it out once from the box of all the checked layers (Lower left corner, Center) |
| `layers` | the layers, one sketch each, in this order (required; a layer named twice makes one sketch). The reader's layer `0` is the layer of an entity whose file names none |

- The file is read and converted to millimetres once and split by layer
  in one pass (`mitcad_dxf::Drawing::on_each_layer`) before any geometry
  goes in. Each layer's entities are inserted as `sketch.import_dxf`
  inserts a drawing, on their own: no end of one layer is joined to an
  end of another.
- A sketch is named as its layer; two sketches, or a sketch and an older
  feature, may share the name. A blank layer name gets the ordinary
  generated name (`Sketch3`). Address the sketches by the `uid`s the
  answer gives, not by name.
- One undo step `Insert plate.dxf` for all of them; Redo brings them all
  back. Nothing is made when the list is empty, when the drawing has
  nothing on a listed layer, or when a layer cannot be inserted, also one
  whose entities are all left out (nothing a sketch can take): the refusal
  names the layer, and every sketch made for the file before it goes
  again. The design, Undo and Redo are then as before the command, also
  when a cancel stopped it.
- The answer: `sketches`, one per layer in the order of `layers`, each
  `{"uid", "name", "layer", "curves", "points", "text_count",
  "region_count", "warnings"}` (`warnings` the entities left out of that
  layer), and the totals `curves`, `points`, `text_count` and `warnings`
  (the reader's warnings and every layer's).
- A file IO command: refused to external clients, as `sketch.import_dxf`.
  `sketch.import_dxf` stays as it was: one sketch, all the layers or the
  ones listed.

Code: `core/model-api/src/sketch_dxf_layers.rs`,
`core/dxf/src/types.rs` (`Drawing::on_each_layer`); the dialog
`app/files/FileDialogs.cpp` (`askDxfInsert`) and
`app/files/MainWindowFiles.cpp` (`MainWindow::importDrawing`). Tests:
`core/model-tests/api/src/dxf_layer_sketches_5748_tests.rs`, the shared
UI script `tools/ui-scripts/dxf-layer-sketches.mitcad-ui`.

## Open ends of profile curves

The `sketch` query's `open_ends` lists each end of a profile curve that no other profile curve meets:
`{"point": [x, y], "curve": "c10"}`, the end in sketch coordinates and the
curve that ends there, in the order of the curves. One such end keeps the
curves round it from closing a region; the Sketch Palette's **Open Ends**
marks each with a hollow red square and counts them (**Open ends: 6**).

- **Found with the regions.** The ends are the vertices of the regions'
  own arrangement that exactly one piece ends at, taken before the
  pieces with a free end are dropped: the same cuts, the same merged
  points, the same overlap handling and tolerances as the profiles. A line
  that ends within the contact tolerance of another curve meets it
  ([`RESOLUTION`](../../../sketch/src/regions.rs), 1e-5 mm); a T-junction's
  stem meets the bar; a curve drawn twice over itself has its two ends
  once; the joins inside a chain are not open, its two extremities are.
- **What has none.** Points and construction curves are not profile
  curves; closed curves (circles, ellipses, closed splines) have no ends.
  In a sketch on a face, a line that ends on the face's edge meets it, as
  it does for the region it closes with the edge; the face's edges and the
  outline projected when the sketch was made (the automatic boundaries)
  show no open ends of their own.
- **Where a closed loop breaks.** After the ends come the joins, if any, at
  which a loop with no open end is lost to the regions, each with
  `"loop_break": true` and one of the curves that meet there:
  `{"point": [x, y], "curve": "c24", "loop_break": true}`. The regions of
  each connected part of a sketch must be as many as its pieces and joins
  ask (Euler's `V - E + F = 2`); when some are missing, the pieces about a
  join were not put in the order they lie in, and the joins where curves
  leave in nearly the same direction (1e-3 rad) are listed, or every join
  of more than two pieces when there is none. Tangent curves have no such
  break: pieces that leave a join in the same direction are ordered by
  their curvature, at a spline's own knot by its derivatives on the piece's
  side, and so are pieces a hair off tangent that cross back within the
  regions' tolerance. A line between two closed loops bounds nothing and is
  no break.
- **One answer.** The list comes from the sketch's evaluation and changes
  with each edit, Undo and Redo; the application reads it, it does not
  intersect the curves again. It repairs nothing.

Example: a slot of two lines and two arcs whose upper line stops 0.1 mm
short of its arc, and two lines on their own, has six open ends: the
line's end, the arc's end, and the four ends of the two lines. Dragging
the line's end onto the arc's (`sketch.drag`) leaves four, and the slot's
region is there; `undo` gives six again.

Code: `core/sketch/src/regions.rs` (`Layout::open_ends`,
`Arrangement::open_ends`, `Layout::loop_breaks`,
`Arrangement::loop_breaks`, `Arrangement::sorted_around`,
`regions_and_layout`, `own_area_regions`),
`core/model-api/src/sketch.rs` (`sketch_json`). Tests:
`core/sketch/src/tangent_ends_7298_tests.rs` (tangent joins of lines, arcs
and splines, at a spline's end and at its inner knot, and a hair off
tangent; a lost loop's marks), `cli.headstock_profile_reported` (a reported
sketch with the real kernel),
`core/sketch/src/open_ends_5753_tests.rs` (the slot with its gap and two
lines: six, joined four with the region, the slot alone none; a gap within
the tolerance; a line from a circle's centre half and twice the resolution
short of it; open and closed splines, a circle, an ellipse; a chain, a
T-junction, a line drawn twice; a line ending on a face's edge and an
automatic boundary's open line) and
`core/model-tests/api/src/open_ends_5753_tests.rs` (the same through the
`sketch` query: the drag, Undo and Redo; a construction line and a point;
the closed slot alone).

## A sketch's curves, listed alone

The `sketch_curves` query lists a sketch's curves and nothing else: what
the Browser shows under a sketch's row while a command's input takes
sketch curves. The `sketch` query answers far more (the sketch solved,
its regions and dimensions); a sketch with projections is solved again
for it, which takes long for a dense sketch.

```json
{"query": "sketch_curves", "uid": "F3"}
```

| Query | Fields | Result |
|---|---|---|
| `sketch_curves` | `uid` (a 2D sketch) | `uid`, `curves`: each `{"id": "c5", "type": "line"}`, with `"construction": true` for a construction curve and `"centerline": true` for a centre line; the curves the sketch's last evaluation solved, in the order of its definition, without its points and the lines that stand for its axes; none for a sketch that is not evaluated. A 3D sketch is refused (the `sketch3d` query lists its curves) |

- The curves are those of the `sketch` query's `entities` that have
  `geometry` there, with the same `id` and `type`; linked projections
  where their sources are now.
- Read from the evaluation: nothing is solved again.

Code: `core/model-api/src/sketch_curves.rs`; the Browser's rows
`app/MainWindowBrowserCurves.cpp` (`updateBrowserSketchCurves`) and
`app/browser/SketchCurveRows.cpp`. Tests:
`core/model-tests/api/src/sketch_curves_5714_tests.rs`,
`app/tests/browser_sketch_curves.cpp`.

## Sketch repair for imported outlines

Imported drawings (`sketch.import_svg`, `sketch.import_dxf`) often have
small gaps, repeated curves and overlapping outlines that keep their
profiles from being closed regions for Extrude, Pocket, Contour and
V-Carve. These commands repair them; Insert SVG and Insert DXF themselves
stay as they were (their own joins within 0.0001 mm). Each repair works on
the sketch's own profile curves: not construction geometry, center lines,
projected curves or the axes, nor the curves of offsets, patterns, texts'
paths, linked Convert to Curve records and block instances. `curves`
(`["c3", …]`) limits a repair to those curves; picked curves none of which
a repair takes are refused in words.

How curves join: two ends join where they are one point, or where an
active point-to-point `coincident` holds them together. An **outline** is
a set of curves joined end to end; it is **open** when it has a **loose
end** (an end no other curve ends at), closed otherwise. A circle, an
ellipse and a closed spline are closed outlines of their own.

| Command | Fields | What it does |
|---|---|---|
| `sketch.join_open_ends` | `curves`, `tolerance` (mm, default 0.05), `bridge` (mm, none by default) | loose ends of different curves at most `tolerance` apart become one point, nearest pairs first, each end once (a spline's two ends may join; a line's or an arc's may not). A line's or a spline's end moves onto an arc's or an elliptical arc's end, which stays; two ends of one kind meet halfway, the point a constraint or dimension names (else the older) kept; a fixed end (a fixed or projected point, an end of a fixed curve) stays where it is and the other moves onto it; a Bézier's next control point moves with its end. A `fitted_spline`'s own two ends, one or both with a tangent of their own, meet halfway and a `coincident` holds them together (below). With `bridge`, the gaps wider than `tolerance` up to `bridge` are then closed with lines, nearest first. Refused in words: a `tolerance` not above 0, a `bridge` not above `tolerance` |
| `sketch.close_with_line` | `curve` | the two loose ends of the open outline `curve` is in joined by a new line; ends that meet already are only joined. Refused in words: a closed outline, an outline with more than two loose ends, a single line |
| `sketch.remove_duplicates` | `curves` | pieces of no length (at most 1e-7 of the sketch's size) go, their two ends joined into one; curves of any kind the same as another (fit point splines and conics too) go into the older; lines lying on a longer collinear one go, and two collinear lines that overlap become one, as Clean Up Projections does. Constraints, dimensions, other curves' ends, text frames and pattern centres on a removed curve move to the kept one |
| `sketch.merge_regions` | `curves` | closed outlines that cross each other are welded into the outline of the area they cover together (below) |
| `sketch.fit_lines_and_arcs` | `curves`, `tolerance` (mm, default 0.01), `max_angle` (degrees, default 30), `keep_originals` (default false) | splines, Bézier curves, conics, ellipses, elliptical arcs and polylines become lines, arcs and circles within `tolerance` (below) |
| `sketch.check` | `curves`, `v_carve` (default false), `repair` (default false) | lists the places that keep the outlines from being closed regions (below); changes nothing unless `repair` |
| `sketch.clean_up` | `curves`, `tolerance`, `bridge`, `merge_regions` (default false), `fit` (default false), `fit_tolerance`, `max_angle`, `keep_originals`, `v_carve` | Remove Duplicates, Join Open Ends, Merge Regions (with `merge_regions`), Fit to Lines and Arcs (with `fit`), then Check Sketch, as one undo step |

```json
{"cmd": "sketch.clean_up", "sketch": "F1", "tolerance": 0.05, "merge_regions": true}
```

**What a joined point keeps.** Two points the repairs make one keep what
named either, as a `coincident` that merges two ends does: constraints,
dimensions, text frames and a circular pattern's centre name the kept
point, which is fixed when either was; a `symmetric` pair that becomes one
point becomes a `coincident` on its axis. A point of a pattern's originals
or copies, of a block instance or of an offset of a spline or an ellipse
is the one kept; where both are such points, Join Open Ends holds them
together with a `coincident` instead, and Remove Duplicates leaves the
curve.

**A Fit Point Spline's own two ends.** A fit point has one tangent, so as
one point both ends would run along the same tangent. When either end has
a tangent of its own (a dragged handle, or one a handle constraint
solved), Join Open Ends therefore keeps both points, puts them at one
place and adds a `coincident` between them, as `sketch.add_constraint`
does for the two ends of one curve: the outline is closed, each end keeps
its tangent, its handle and the constraints on it, and the corner between
them stays. A constraint or dimension that then says nothing (a distance
between the two ends) goes. With automatic tangents at both ends they
become one point. The same holds where Clean Up joins them, where Close
with a Line finds them at one place, and where Remove Duplicates takes a
piece of no length between them.

**Merge Regions.** The closed outlines that do not branch (exactly two
curves meet at each place) are compared: two overlap where a curve of one
passes into the other (its points just before and after the meeting
point lie on different sides of the other outline). Outlines that overlap,
directly or through others, are one group; an outline that crosses no
other (a counter inside a letter) stays as it is, so the counters are kept.
Each curve of a group is split where the others cross it with Split at
Point's own operation (a closed curve, a spline whose own two ends meet
among them, first broken between its first two crossings); a piece stays
where the group's area lies on one of its sides and not on the other, so
pieces inside another outline and pieces two outlines share back to back
go. The kept pieces' ends at each crossing are
joined, and pieces two outlines share the same way round become one.
Outlines that branch or are open are left out (`branched` counts the
branching ones).

**Fit to Lines and Arcs.** The curves are followed end to end into
stretches through places where exactly two curves meet and turn by at
most `max_angle`; a sharper turn is a corner and stays where it is. A
stretch is fitted when it has a spline, a conic, an ellipse or an
elliptical arc, or three lines or more (a polyline, fitted through its
corners); one of lines and arcs alone that the fit would not make fewer
stays as it is, and circles stay. The points along each curve are close
enough that `tolerance` is the new curves' distance from the old; the fit
is Trace Image's (`trace_fit.rs`, splines off), so a closed stretch within
the tolerance of one circle becomes that circle. The new curves of an
open stretch end at its old end points, so its neighbours stay joined.
`keep_originals` keeps the fitted curves as construction geometry, with
their points and constraints; otherwise they go with the points nothing
else uses. A `coincident` that only held the ends of the curves that go
together (a Fit Point Spline's own two ends, above) goes too, with each of
the two points nothing else names; where something else names both, both
points and the `coincident` stay. The same holds for the pieces Merge
Regions removes.

The same holds for a loop with one sharp corner, a stretch that starts and
ends at one place: the new outline ends at the old corner point, so a line
that ended there stays joined, and constraints and dimensions on the point
hold the new outline. Where the corner is two points that a `coincident`
holds together (a Fit Point Spline's own two ends, above), the two become
one point without `keep_originals`, as lines and arcs have no tangents to
keep apart: a fixed one stays, else the one more constraints and dimensions
name, and what named the other names it. With `keep_originals` both points
and the `coincident` stay, and the new outline ends at both.

**Check Sketch.** Each problem is one place:

| `kind` | `message` |
|---|---|
| `loose_end` | an outline ends here without meeting another curve (an end lying on another curve, a T, is no problem) |
| `crossing` | two outlines cross here (curves of different outlines crossing between their ends) |
| `self_intersection` | an outline crosses itself here (curves of one outline crossing, or a spline crossing itself) |
| `duplicate` | a curve lies on another here (what Remove Duplicates removes) |
| `zero_length` | a piece of no length is here |

Curves that only touch (their directions the same where they meet) are no
crossing. With `v_carve`, a crossing of two closed outlines that do not
cross themselves is a valid overlap (V-Carve carves the area they fill
together, as a font's overlapping strokes) and is told with `tolerated`
true, not counted. With `repair`, exact duplicates (`same`) and pieces of
no length are removed first, as one undo step; nothing else changes.

**Answers.** Every repair is worked out on a copy first: when it would
change nothing the design stays as it is, with no undo step, and the
answer has `changed` false and `made` `[]`. Otherwise it is one undo step
(`Join Open Ends in Sketch1`, `Close with a Line in …`, `Remove
Duplicates in …`, `Merge Regions in …`, `Fit to Lines and Arcs in …`,
`Check Sketch in …`, `Clean Up in …`) with the editing commands' fields
and `changed` true. `repair` holds what it did:

- outline counts `{"open", "closed", "loose_ends"}` (`before`, `after`,
  Check Sketch's `counts`);
- `sketch.join_open_ends`: `joined` (`[{"point", "gone", "held", "gap",
  "at", "place"}]`; `gone` is the point that became `point`, or null when
  `held` names the `coincident` that holds a Fit Point Spline's own two
  ends together), `bridged` (the lines), `wider` (the gaps still open between
  `tolerance` and the larger of 1 mm, 20 tolerances and `bridge`, mutual
  nearest, `[{"width", "at", "place", "ends"}]`: what a person may bridge),
  `tolerance`, `bridge`;
- `sketch.close_with_line`: `line`, `gap`;
- `sketch.remove_duplicates`: `removed` (`[{"curve", "kept", "how", "at",
  "place"}]`, `how` `zero_length`, `same`, `on` or `joined`);
- `sketch.merge_regions`: `groups`, `outlines`, `removed`, `pieces` (the
  new curves the splits made), `branched`;
- `sketch.fit_lines_and_arcs`: `replaced`, `made`, `lines`, `arcs`,
  `circles`, `deviation` (mm), `tolerance`, `max_angle`, `keep_originals`;
- `sketch.check`: `problems` (`[{"kind", "message", "at", "place",
  "curves", "point", "tolerated"}]`, by kind and then along x), `kinds`
  (how many of each are left), `unresolved`, `tolerated`, `counts`,
  `repaired` (as `removed`), `v_carve`;
- `sketch.clean_up`: `before`, `after`, `duplicates`, `joined` (Join Open
  Ends' `repair`), `merged` and `fitted` (null when not run), and Check
  Sketch's `problems`, `kinds`, `unresolved`, `tolerated`.

`at` is in the sketch's coordinates; `place` is the same place in the
design, a notice place `{"kind": "point", "at": [x, y, z]}` that the
application paints and zooms to.

`sketch.import_svg` and `sketch.import_dxf` give `outlines` (the counts
of the sketch's own profile curves after the insert, from the definition
alone): the application offers Clean Up when one is open.

The app: **Join Open Ends…**, **Close with a Line**, **Remove
Duplicates**, **Merge Regions**, **Fit to Lines and Arcs…**, **Check
Sketch** and **Clean Up…** in the sketch's Modify group
([app/COMMANDS.md](../../../../app/COMMANDS.md#sketch-repair-for-imported-outlines-mitcad5835)).

Code: `core/sketch/src/repair.rs` (outlines, Join Open Ends, Close with a
Line, Remove Duplicates, Clean Up), `repair_merge.rs`, `repair_fit.rs`,
`repair_check.rs`, `cleanup.rs` (`cleanups_of`),
`core/model-api/src/sketch_repair.rs`. Tests:
`core/sketch/src/repair_5835_tests.rs` (joins within the tolerance and
bridging on request, an arc's end kept, Close with a Line, every kind of
duplicate, two overlapping squares welded with a counter kept, a Bézier
quarter circle and a polyline circle fitted, Keep Originals, each kind of
problem and V-Carve's tolerated overlap, the safe repairs, Clean Up in one
edit, refusals), `core/sketch/src/repair_6870_tests.rs` (the held ends of a
spline or of two joined curves that Fit to Lines and Arcs or Merge Regions
removes),
`core/sketch/src/repair_6586_tests.rs` and
`core/model-tests/sketch-curves/src/sketch_spline_lost_handles_6586_tests.rs`
(a Fit Point Spline's own two ends with tangents of their own; the latter
also Remove Point at an end with a constrained handle) and
`core/model-tests/sketch-curves/src/sketch_repair_5835_tests.rs` (a messy
SVG and a messy DXF repaired by Clean Up in one undo step that Undo takes
back, the inserts' `outlines`, no undo step when nothing changes, Check
Sketch's places). `core/sketch/src/repair_6872_tests.rs`: loops with one
sharp corner fitted. `core/sketch/src/trim_met_ends_6888_tests.rs` has Merge
Regions of a spline whose own two ends meet.

## Tangent arcs from a shared point

`sketch.arc` with `"mode": "tangent"` or `"normal"` continues a curve that
ends at `from`. Where two or more curves end there (a joint
of a profile, curves drawn from the same point), `curve` names the one to
continue:

```json
{"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": "p3", "curve": "c5", "end": [20, 15]}
```

Without `curve`, the arc continues the curve whose direction out of `from`
(the way the curve would go on past its end) is nearest the way from
`from` to `end`, so an arc drawn to either side of a joint leaves along
the curve on that side; the first such curve in the sketch on a tie. A
point where one curve ends keeps that curve whatever the end, also an end
behind it. Construction curves count only for a construction arc, as
before. The `tangent` constraint (for `normal`, the centre's hold) goes to
the chosen curve. A `curve` that does not end at `from` (for `tangent`:
nor passes through it, see [Tangent arcs from inside a
curve](#tangent-arcs-from-inside-a-curve)), or a construction
curve for an arc that is not construction geometry, refuses the command.

The sketch's Tangent Arc tool, the Line tool's drag from a curve's end and
the 3D sketch's Tangent Arc choose the same curve as the pointer moves,
so the preview and the made arc agree, and send it as `curve`.

Code: `core/sketch/src/tools.rs` (`SketchEdit::leaving`),
`app/sketch/LineArcs.cpp` (`nearestLeaving`), `app/sketch/DrawTools.cpp`,
`app/sketch/Sketch3dDraw.cpp` (`continuedCurve`). Tests:
`core/model-tests/sketch-curves/src/sketch_tangent_arc_joint_6010_tests.rs`,
`app/tests/line_arcs.cpp` (`nearestLeavingTests`),
`app/tests/sketch3d_draw.cpp` (`curveTests`).

## A sketch's plane, read alone

The `sketch_plane_def` query gives what a 2D sketch's definition stores of
where it lies, and nothing of its geometry: what the selection card, the
Timeline's and the Browser's tooltips and the Sketch Palette need to say
what the sketch lies on. The `feature` query gives the same fields inside
its `def`, with every entity, constraint and dimension of the sketch: for
a dense drawing that is written out and read again at each selection of
the sketch and each entry into sketch mode.

```json
{"query": "sketch_plane_def", "uid": "F3"}
```

| Query | Fields | Result |
|---|---|---|
| `sketch_plane_def` | `uid` (a 2D sketch) | `uid`, `type` (`"sketch"`), `plane` (an origin plane, a construction plane, a face), and where the definition has them `plane_link` (a plane of another component), `frame` (the sketch's own frame), `origin` (the origin chosen on the plane) and `placement` (`offset`, `x`, `y`, `angle`, `flip`, as Redefine Sketch Plane stores them; a value that follows a parameter by the parameter's name): each as the `feature` query's `def` has it. A 3D sketch, which lies on no plane, and any other feature are refused |

- Read from the definition alone: nothing is evaluated or solved.
- The application reads it for a sketch's "On: …" line once after each
  change of the design (`MainWindow::sketchPlaneLine`). The card's summary
  of a sketch reads no definition (no command edits a sketch from a
  panel), and a double-click on a sketch's row takes its type from the
  window's snapshot.

Code: `core/model-api/src/sketch_plane_def.rs`; the application's
`app/MainWindow.cpp` (`sketchPlaneLine`, `editFeature`) and
`app/browser/FeaturePresentation.hpp`. Tests:
`core/model-tests/api/src/sketch_plane_def_5910_tests.rs`, and the
dense drawing's UI timing test, `ui-dense-dxf` (no read of the sketch's
whole definition from the row's hover to sketch mode's answer).

## Tangent arcs from inside a curve

`sketch.arc` with `"mode": "tangent"` also starts partway along a line, a
circle, an arc, an ellipse or an elliptical arc named by `curve`: `from`
is then a position [x, y] of numbers on the curve, or an existing point
on it that ends no curve there:

```json
{"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": [5, 0], "curve": "c3", "end": [15, 10]}
```

- **The start**: a position becomes a new point on the curve (the nearest
  place of the curve; within 0.01 mm, else "the arc's start is not on the
  curve it leaves"); the result's `inputs.from` is that point. A position
  at an end of an open curve is that end's point, as a `from` point id
  that ends the curve is: the arc continues the curve as above. An
  existing point is used as it is.
- **What holds it**: the start is held on the curve by a `coincident`
  (none is added when the start is held there already: by a `coincident`
  with the curve or its midpoint, by a `midpoint` of the curve, or as the
  end of the ellipse's own major axis) and the arc is held tangent
  to the curve with a `tangent` whose `at` is the start, so it stays on
  the curve and tangent there when the curve or the arc's end is dragged.
  The curve is not split. All in one undo step.
- **Which way**: the arc leaves along the curve's direction at the start
  in the sense toward `end` (the shorter of the two arcs from the start to
  the end), the curve's own sense when `end` lies square to it.
- **Refused**: without `curve` a position (only a point id that ends a
  curve finds its curve), a spline, conic or other curve partway along
  ("from another curve it starts at one of the curve's ends"), a
  construction curve for an arc that is not construction geometry, an
  existing point neither at an end of nor on the curve, and an end
  straight ahead along the curve's direction. `normal` still starts at a
  curve's end only.

The sketch's Tangent Arc tool takes a first click anywhere along such a
curve (snapped onto it, its middle, a quadrant or a crossing) and sends
its place with `curve`; its preview leaves the same way (`alongCurveLeaving`).
A click on an existing point that lies on such a curve and ends no curve
sends the point's id as `from` instead; of several curves through the
point, the tool names the one running nearest the way to the arc's end
(`nearestAlong`). A click at the sketch's origin on such a curve, where
the sketch has no point yet, makes the origin's fixed point in the same
undo step and sends that.
The 3D sketch's Tangent Arc still starts at a curve's end.

Code: `core/sketch/src/tools.rs` (`SketchEdit::tangent_start`),
`app/sketch/LineArcs.cpp` (`alongCurveLeaving`), `app/sketch/DrawTools.cpp`
(`curveStart`). Tests:
`core/model-tests/sketch-curves/src/sketch_tangent_arc_partway_6025_tests.rs`,
`app/tests/tangent_arc_partway.cpp`.

## Where a sketch edit shows the components

A component can be placed by a feature after its sketch: a joint, a Move.
Edit Sketch rolls the timeline back to just after the sketch, so at the
marker the component is where the features before the joint leave it,
usually at the design's origin. `set_marker` with `hold_placements` true
keeps showing every occurrence where it was before the move:

```json
{"cmd": "set_marker", "position": 3, "hold_placements": true}
→ {"recomputed": 0, "error": null, …}
{"query": "components"}
→ {"occurrences": [{"name": "Pulley:1", "world": [[1, 0, 0, 60], …], …}], …}
```

- It also holds the results, as `hold_results` does
  ([Rolled-back results held](#rolled-back-results-held)).
- Everything that says where the design shows something reads the held
  placements: `components` (`transform`, `world`), `instances`, and the
  queries that place their answer in the design. An occurrence that a
  rolled-back feature makes (a component pattern's) is not there.
- What features evaluate is not changed by it. A sketch's plane and its
  linked projections on another component's geometry take the placements at
  the sketch's point of the timeline, before the joint, as they do once the
  timeline is rolled forward. What is picked meanwhile is where it is shown
  ([Geometry a later feature moves](sketch-projections.md#geometry-a-later-feature-moves)).
- The hold ends when the marker leaves the sketch (the move back, its undo,
  any other move) or the sketch is deleted; Recompute All keeps it. A move
  forward, or to where the marker is, holds nothing. It is not part of the
  design: never saved, no undo step of its own.
- Left out, a marker move shows the occurrences where the timeline has them
  at the marker.

Code: `Document::set_marker_holding_placements` in
`core/model/src/document/held_placements.rs`, read by
`Document::placement`. Test:
`core/model-tests/joints/src/held_sketch_placements_6125_tests.rs`.

## Airfoils in a sketch

An airfoil is drawn from its values and kept as one object of the sketch.
Its definition, ranges and tolerance are the shared model's
([airfoils.md](../../../../docs/airfoils.md)); `sketch.import_points`, which
draws an airfoil file once, is separate.

| Command | Fields | Result |
|---|---|---|
| `sketch.airfoil` | `sketch`; `designation` (`NACA 2412`, `0012`, `23012`, `63-212`), `profile` (`type` and the type's values) or both (the designation first, then the values given); `trailing_edge` (`{"type": "standard"}`, the default, `{"type": "sharp"}` or `{"type": "custom", "thickness": 1}`); `chord` (default 100 mm), `incidence_angle` (0), `pivot_ratio` (0: the leading edge), `x`, `y` (0: where the pivot lies) | `made`: the curves; `airfoil`: `id` (`k<n>`) and by name `upper`, `lower`, `trailing_edge` (null when sharp), `chord`, `leading_edge`, `upper_end`, `lower_end`, `chord_end`, `pivot`, `quarter_chord`, `deviation` (mm); `parameters`: those made |
| `sketch.edit_airfoil` | `sketch`, `airfoil` (`k<n>`); any of the fields above, `profile` with only the values that change, or with another `type` for [another family](#an-airfoils-profile-values); `replace_formulas` (default false: the designation's numbers, or with another `type` alone the numbers they give now, in place of formulas) | `airfoil` as above; `kept`: the formulas the designation left although they give another value, `dropped`: the formulas of values that the new family, or an airfoil file, does not have, also with `replace_formulas`; both as `airfoil_profile` lists them and left out when there are none |

`profile` also takes [an airfoil file's text](#an-airfoil-from-a-file); the
result then has `file`.

```json
{"cmd": "sketch.airfoil", "sketch": "F1", "designation": "NACA 2412", "chord": "Chord = 300 mm",
 "profile": {"thickness_ratio": "Thickness = 12 %"}, "incidence_angle": "3 deg", "pivot_ratio": "25 %"}
{"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": "k1", "chord": 400,
 "trailing_edge": {"type": "sharp"}}
{"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": "k1",
 "profile": {"type": "naca_six_a_series", "series": "64A", "design_lift_coefficient": "Lift = 0.2"}}
```

- **Every value is a parameter** of the sketch, a number too, and takes what
  any value takes: a name (`Chord = 300 mm`), an expression, another
  parameter. With `Chord` and `Thickness` above, a dimension of
  `Chord * Thickness` elsewhere is 36 mm, and 48 mm at a chord of 400 mm.
- **It follows its values** before every solve, also when a parameter
  changes outside the sketch. Its points are fixed there; other geometry may
  be constrained and dimensioned to its curves, their ends and its reference
  points, not to the control points inside the surfaces, which come and go
  with the shape.
- **Its ids stay** whatever the values and the family are, and with them the profile and
  the faces made from it. A trailing edge that becomes sharp loses its line
  and the lower surface's own end point (`lower_end` is then `upper_end`);
  one that no longer is gets new ones.
- **It bounds one closed region**: the two surfaces and the trailing edge's
  line. The chord is a construction line, the pivot and the quarter chord
  are construction points (a hole on every point of the sketch leaves them
  out).
- **It is one object**: a trim, a fillet, a move, Fix, Construction, a mirror,
  a pattern or a [sketch block](#sketch-blocks) of its geometry is refused in
  words (an offset, a projection and a copy are not); deleting one of its
  curves, or its own id (`k<n>`), deletes it whole;
  `sketch.convert_projected` with one of its curves makes it ordinary
  geometry and answers its id in `airfoils`.
- **Values with no valid section** are refused in words and nothing changes.
  When a parameter changed elsewhere leads to them, the sketch fails with
  that reason and the definition stays.
- **`sketch` query**: `airfoils`, each with the ids above, `section` (the
  definition, each value its parameter's name), `values` (the same in mm,
  radians and shares), `parameters` (by field: `parameter`, `value`,
  `expression`) and `designation` (null for a profile that is no code's).
  The inner control points are marked `fitted`.

Code: `core/sketch/src/sketch_airfoil.rs`, `core/model-api/src/sketch_airfoils.rs`.
Tests: `core/sketch/src/sketch_airfoil_6184_tests.rs`,
`core/model-tests/sketch-curves/src/sketch_airfoil_6184_tests.rs`,
`tools/cli/tests/sketch_airfoil.json` (extrusion and loft with the kernel);
the families beside the four-digit one:
`core/model-tests/sketch-curves/src/sketch_airfoil_family_6187_tests.rs`,
`cli.airfoil_families`.

### An airfoil's profile values

| Query | Fields | Result |
|---|---|---|
| `airfoil_profile` | `profile` (optional: the inputs as they are now, `type` and the type's values, as the airfoil commands take them), `family` (optional: a `type` of the table below to change them to, or `file`), `designation` (optional: `NACA 2412` or `2412`, set into them), `replace_formulas` (default false: the designation's numbers, or with `family` alone the numbers they give now, in place of formulas), `owner` (optional: the feature whose own parameters the inputs name); or `file` alone: the text of [an airfoil file](#an-airfoil-from-a-file) | `profile` (the inputs to send), `texts` (each value as a field shows it, a ratio in percent), `values` (what each gives now, `null` when it cannot be read), `designation` (of exactly these values, `null` for a custom profile), `kept` (the formulas a designation left although they give another value: `field`, `formula`, `value`, `text`, `preset`, `preset_text`), `dropped` (the formulas of values that the answer's family does not have: `field`, `formula`), `file` (of a file's section: `name`, `points`, `deviation`, and for a `file` read now `layout` and `warnings`). A designation that is none, a file that is no airfoil, and no field given, are refused in words |

```json
{"query": "airfoil_profile", "designation": "2412",
 "profile": {"type": "naca_four_digit", "camber_ratio": "0 %", "camber_position_ratio": "0 %",
             "thickness_ratio": "Thick / 2"}}
{"query": "airfoil_profile", "family": "naca_five_digit",
 "profile": {"type": "naca_four_digit", "camber_ratio": "Bend", "camber_position_ratio": "40 %",
             "thickness_ratio": "Thick / 2"}}
```

- **Nothing changes**: the answer's `profile` goes into a command of its
  own. A designation is a preset, never stored: it sets the plain numbers
  and keeps the formulas, whose values may make the profile a custom one.
- **A family** is the profile's `type`. Values with one name mean the same in
  every family, and those that end in `_ratio` are shares of the chord
  ([Ratios in percent](parameters.md#ratios-in-percent)):

  | `type` | Codes | Values |
  |---|---|---|
  | `naca_four_digit` | `2412`, `0012` | `camber_ratio` (the greatest height of the mean line, 0 to 0.5), `camber_position_ratio` (where it is, 0.01 to 0.99), `thickness_ratio` (0.001 to 1) |
  | `naca_five_digit` | `23012`, reflexed `23112` | `design_lift_coefficient` (0 to 2), `camber_position_ratio` (0.05 to 0.25, reflexed 0.1 to 0.25), `reflexed` (true or false, left out when false), `thickness_ratio` |
  | `naca_four_digit_modified` | `0012-64`, `2409-34` | those of `naca_four_digit`, `leading_edge_index` (0.1 to 10; 6 is the four-digit profile's), `thickness_position_ratio` (0.2 to 0.6) |
  | `naca_six_series` | `63-212`, `65-415 a=0.5` | `series` (`"63"`, `"64"`, `"65"`, `"66"`), `design_lift_coefficient`, `uniform_load_ratio` (0 to 0.99, or 1), `thickness_ratio` (0.01 to 0.3) |
  | `naca_six_a_series` | `63A210` | `series` (`"63A"`, `"64A"`, `"65A"`), `design_lift_coefficient`, `thickness_ratio` (0.01 to 0.3) |

  `series` and `reflexed` are choices, not parameters.
- **A designation** is read with its leading zeros, hyphen and letter; `NACA`,
  spaces and capitals do not matter. Codes whose shape is another family's or
  not one shape (`23012-64`, `65,3-218`, `0012-93`) are refused with the
  reason ([what a designation
  means](../../../../docs/airfoils.md#what-a-designation-means)).
- **Another family**, by `family` or by a designation of one, keeps the inputs
  that both have, numbers and formulas; the others take the values of the
  family's first profile, and so does a number out of the family's range. A
  formula with no place in the family is in `dropped`: read it before sending
  the answer's `profile`. The 6-series and the 6A-series keep their thickness
  form (`64` and `64A`). An airfoil file has a place for no formula: with the
  family `file` the inputs come back as they are and `dropped` has all of
  them, before a file is read.

The definition, the formulas, the tolerance and the ranges are in
[airfoils.md](../../../../docs/airfoils.md).

Code: `core/model-api/src/airfoil_profile.rs`. Tests: its unit tests.

### An airfoil from a file

The section of a Selig or Lednicer coordinate file as an airfoil's profile,
in a sketch, at a [wing's](solid-features.md#wing-a-solid-panel-from-two-airfoils)
root and tip and at a
[propeller's](solid-features.md#propeller-a-hub-and-equal-blades) stations. A command gives the file's text, never a path; the design keeps
the fitted section, so a recompute and a reopened design need no file.

```json
{"cmd": "sketch.airfoil", "sketch": "F1", "chord": "Chord = 300 mm",
 "profile": {"type": "file", "text": "ROOT SECTION\n1.0000 0.0010\n0.7500 0.0540\n…"}}
{"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": "k1",
 "profile": {"text": "…another file's lines…"}}
{"query": "airfoil_profile", "file": "…the file's lines…"}
```

| Field of the profile | Meaning |
|---|---|
| `type` | `file`; may be left out beside `text` in the sketch's commands |
| `text` | the file's lines, each with x and y, x from 0 to 1 |
| `name` | what to call it; left out: the file's first line when that is no point |

- **What the file says** is in the `file` of the sketch commands' results and
  of `airfoil_profile`: `name`, `points` (how many), `deviation` (the largest
  distance of a point from its curve, a share of the chord), `layout`
  (`selig` or `lednicer`) and `warnings` (lines skipped, further columns
  ignored). `add_feature` and `edit_feature` with a wing do not answer it: ask
  `airfoil_profile` first and send its `profile`.
- **Stored** it is `{"type": "file", "name", "points", "deviation", "upper",
  "lower"}` with the curves' control points; the `feature` query and the
  `sketch` query's `airfoils[].section` give it so, and a wing's definition
  is sent back with it unchanged. `airfoils[].values` leaves the curves out.
- **No values of its own**, and no designation is read from the file's name
  or shape. The chord, the incidence, the pivot, the place and a custom
  trailing edge are parameters as for any profile: a dimension of
  `Chord * 0.25` is 75 mm at a chord of 300 mm and 100 mm at 400 mm.
- **Replacing** the source by an edit keeps those parameters, their names
  and what uses them, and every curve's id. A file that is refused leaves the
  design as it was; the refusal says what is wrong with it (the layout, a
  section that crosses itself, points no smooth curve follows).
- **At a wing's ends** a file goes with a generated profile or another file.
  With the `standard` trailing edge each end keeps its own: a file whose
  surfaces meet in a point and a NACA profile, which has a finite edge, are
  refused together; `sharp` or `custom` gives both the same.
  A file whose ends are nearly together is refused as a trailing edge that is
  too thin; `sharp` closes it.

The reading, the fit and its tolerances are in
[airfoils.md](../../../../docs/airfoils.md#sections-from-a-file).
`sketch.import_points` draws a file once, as ordinary geometry.

Code: `core/sketch/src/airfoil/file_section.rs`,
`core/model-api/src/airfoil_profile.rs`, `sketch_airfoils.rs`. Tests: their
unit tests, `core/model-tests/sketch-curves/src/sketch_airfoil_file_6186_tests.rs`,
`core/model-tests/features-construction/src/wing_file_6186_tests.rs`,
`cli.airfoil_file` (extrusion and wing with the kernel).

## Ends touching a curve unattached

An end that touches another curve is no open end: the regions take the two
as joined. Nothing need hold it there, though, and then a drag pulls it
off. The `sketch` query's `touching_ends` lists each such end:
`{"point": [x, y], "curve": "c8", "end": "p6", "touches": "c5"}`, where it
is, the curve that ends there, its end point and the first of the curves it
touches (`curve` itself when only its own other end is there). The Sketch
Palette's **Open Ends** draws a hollow red circle round each and does not
count them.

- **Which ends.** The ends of the sketch's own profile curves that are not
  in `open_ends`, from the same cuts and tolerances; no end is in both.
  Points, construction curves and closed curves have none, and neither has
  the outline projected when a sketch on a face was made. An own line that
  ends on that outline or on the face's edge touches it as any other curve.
- **What attaches an end** to a curve it meets: the curve has the same point
  (its end, a fit point); an active `coincident`, `midpoint`,
  `segment_coincident` or `segment_midpoint` holds the end on the curve, or
  on a point or a midpoint (`c5:mid`) of it, also through further points
  held together; or both ends are linked projections of one point of their
  source. One curve is enough: an end held on one of three curves that meet
  there is attached. An inactive constraint attaches nothing.
- **To attach one:** `{"cmd": "sketch.add_constraint", "sketch": "F1",
  "constraint": {"type": "coincident", "point": "p6", "entity": "c5"}}`
  with its `end` and `touches`.
- **Imports.** The curves of a DXF or an SVG drawing that end at one place
  come in with one shared point, so an inserted outline has none; a line
  that ends on the middle of another's has one.
- It changes no region and nothing in the sketch.

Example: two lines from one point, and an arc about it that ends on both
with a `coincident` at one end only: `open_ends` has the lines' two far
ends, `touching_ends` the arc's other end. With a `coincident` there too it
is empty; `undo` brings the end back, and dragged off the line the end is in
`open_ends` instead.

Code: `core/sketch/src/regions.rs` (`Arrangement::end_joins`,
`Layout::end_joins`), `core/sketch/src/touching_ends.rs`,
`core/model-api/src/sketch.rs` (`sketch_def_json`). Tests:
`core/model-tests/api/src/open_ends_5753_tests.rs` (the example, and each
way to hold an end), `core/sketch/src/touching_ends_7657_tests.rs` (a face
sketch's outline; a plate from DXF and from SVG, with and without a line
across it).
