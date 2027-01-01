// SPDX-License-Identifier: MIT
//! Sketch commands (`sketch.*`) and the `sketch` query; see `reference/sketch-geometry.md`.

use mitcad_model_commands::prelude::*;
use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::{Value, json};

use super::dispatch::named_enum;
use super::sketch_airfoils::{self, AirfoilFields};
use super::sketch_clipboard::SketchClipboardOps;
use super::sketch_region_uses::region_uses;
use super::{ApiError, parse};
use mitcad_model::Document;
use mitcad_model::features::sketch::{FrameDef, SketchDef, SketchOutput};
use mitcad_model::features::{FeatureDef, OccurrencePath, SketchPlane, ValueInput};
use mitcad_model::ids::{BodyUid, EntityUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::notice::{self, Notice};
use mitcad_model::sketch::cleanup::Removal;
use mitcad_model::sketch::edit::{EditReport, Freedom, PointInput, SketchEdit};
use mitcad_model::sketch::equation::{EquationInput, EquationMade};
use mitcad_model::sketch::geometry::Curve2;
use mitcad_model::sketch::inputs::{DrawnInputs, InputPoints};
use mitcad_model::sketch::modify::{DragTarget, Item, Map2, point_input};
use mitcad_model::sketch::offset::derived_entities;
use mitcad_model::sketch::pattern::{
    CircularOptions, PatternChange, PatternDistance, PatternGuide, PatternKind, RectangularOptions,
    SizeIncrement,
};
use mitcad_model::sketch::regions::Region;
use mitcad_model::sketch::scale::{ScaleDimensions, ScaleMap};
use mitcad_model::sketch::solve::{SketchStatus, SolverItem};
use mitcad_model::sketch::spacing::{SpacingDimension, SpacingInput};
use mitcad_model::sketch::stale::Keep;
use mitcad_model::sketch::text_numbers::TextNumberKind;
use mitcad_model::sketch::tools::{ArcMode, CircleMode, RectangleMode, SlotMode};
use mitcad_model::sketch::{
    ConstraintKind, ConstraintUid, DimensionKind, EntityIndex, EntityKind, Ref, SketchText,
    SpacingMode, TextAlign, TextPath, TextVAlign,
};
use mitcad_model::topo::{RegionKey, TopoName};
use mitcad_model::{AnnotationFormat, MeasureKind, Tolerance};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", deny_unknown_fields)]
    pub(super) enum SketchCommand {
        "sketch.create" => Create {
            #[serde(default)]
            plane: SketchPlane,
            #[serde(default)]
            frame: Option<FrameDef>,
            #[serde(default)]
            name: Option<String>,
            /// Where the plane was picked: the occurrence path from the root
            /// to its component (mitcad#100); another component's plane is
            /// linked.
            #[serde(default)]
            occurrence: Option<OccurrencePath>,
            /// Where the active component is seen (its first occurrence path
            /// when left out).
            #[serde(default)]
            context: Option<OccurrencePath>,
            /// Without `frame`: the sketch gets the own frame that shows
            /// the design upright when it opens, the design's +Z up (+Y on
            /// a horizontal plane; mitcad#692, `FrameDef::upright`). Create
            /// Sketch in the application asks for it. A coordinate system
            /// and a joint origin keep their own X and Y (mitcad#5469).
            #[serde(default)]
            upright: bool,
            /// On a planar face of a body: the face's outline projected
            /// into the sketch, linked, in the same undo step (mitcad#2051;
            /// the application's Sketch preference). Other planes get
            /// nothing.
            #[serde(default)]
            project_face: bool,
            /// With `project_face`: the outline's curves are construction
            /// geometry, linked and automatic as ever, bounding no profile
            /// (mitcad#4700; the application's Project panel's Geometry
            /// Type). Left out or false: normal curves, as before.
            #[serde(default)]
            project_face_construction: bool,
            /// The origin chosen on the plane (mitcad#3204): a planar
            /// face's `"face_center"`, a vertex, an edge's centre or a
            /// construction point; left out, the plane's own origin.
            #[serde(default)]
            origin: Option<mitcad_model::sketch::origin::SketchOrigin>,
        },
        "sketch.add_rectangle" => AddRectangle {
            sketch: FeatureUid,
            corner: [f64; 2],
            width: ValueInput,
            height: ValueInput,
        },
        "sketch.add_circle" => AddCircle {
            sketch: FeatureUid,
            center: [f64; 2],
            diameter: ValueInput,
        },
        "sketch.add_point" => AddPoint {
            sketch: FeatureUid,
            /// A position [x, y], whose coordinates may be expressions
            /// (mitcad#1897).
            at: Value,
            #[serde(default)]
            fixed: bool,
        },
        "sketch.add_line" => AddLine {
            sketch: FeatureUid,
            /// `two_point` (the default: `start`, `end`) or `midpoint`
            /// (`center`, `end`; mitcad#1393).
            #[serde(default)]
            mode: Option<String>,
            #[serde(default)]
            start: Option<Value>,
            #[serde(default)]
            center: Option<Value>,
            end: Value,
            #[serde(default)]
            construction: bool,
            #[serde(default)]
            centerline: bool,
        },
        "sketch.rectangle" => Rectangle {
            sketch: FeatureUid,
            mode: String,
            // Corners and the centre: point inputs (mitcad#1269); `c` of
            // three points is a position.
            #[serde(default)]
            a: Option<Value>,
            #[serde(default)]
            b: Option<Value>,
            #[serde(default)]
            c: Option<[f64; 2]>,
            #[serde(default)]
            center: Option<Value>,
            #[serde(default)]
            corner: Option<Value>,
            #[serde(default)]
            construction: bool,
            /// Rounded corners of this radius (mitcad#867).
            #[serde(default)]
            radius: Option<ValueInput>,
        },
        "sketch.circle" => Circle {
            sketch: FeatureUid,
            mode: String,
            #[serde(default)]
            center: Option<Value>,
            #[serde(default)]
            radius: Option<f64>,
            // Points the circle passes through: point inputs (mitcad#1269).
            #[serde(default)]
            a: Option<Value>,
            #[serde(default)]
            b: Option<Value>,
            #[serde(default)]
            c: Option<Value>,
            #[serde(default, with = "curves_opt")]
            lines: Option<Vec<EntityUid>>,
            #[serde(default)]
            near: Option<[f64; 2]>,
            #[serde(default)]
            construction: bool,
        },
        "sketch.arc" => Arc {
            sketch: FeatureUid,
            mode: String,
            #[serde(default)]
            start: Option<Value>,
            #[serde(default)]
            through: Option<Value>,
            #[serde(default)]
            end: Option<Value>,
            #[serde(default)]
            center: Option<Value>,
            #[serde(default)]
            clockwise: bool,
            // A point id; a tangent arc's also a position on `curve`
            // (mitcad#6025).
            #[serde(default)]
            from: Option<Value>,
            // A normal arc's side (mitcad#1608).
            #[serde(default)]
            toward: Option<[f64; 2]>,
            #[serde(default)]
            construction: bool,
            // The curve a tangent or normal arc continues at `from`
            // (mitcad#6010); without it the one leaving nearest the way
            // to `end`.
            #[serde(default, with = "mitcad_model::sketch::internal::curve_opt_serde")]
            curve: Option<EntityUid>,
        },
        "sketch.polygon" => Polygon {
            sketch: FeatureUid,
            // Point inputs (mitcad#1269): an existing centre point is the
            // polygon's centre.
            center: Value,
            vertex: Value,
            sides: usize,
            #[serde(default = "yes")]
            inscribed: bool,
            #[serde(default)]
            construction: bool,
        },
        "sketch.slot" => Slot {
            sketch: FeatureUid,
            mode: String,
            width: f64,
            // The centres: point inputs (mitcad#1269); an arc slot's `end`
            // is a direction.
            #[serde(default)]
            a: Option<Value>,
            #[serde(default)]
            b: Option<Value>,
            #[serde(default)]
            center: Option<Value>,
            #[serde(default)]
            start: Option<Value>,
            #[serde(default)]
            end: Option<Value>,
            /// The outline as construction geometry too (mitcad#3321).
            #[serde(default)]
            construction: bool,
        },
        "sketch.ellipse" => Ellipse {
            sketch: FeatureUid,
            center: Value,
            major: Value,
            minor_radius: f64,
            #[serde(default)]
            start: Option<Value>,
            #[serde(default)]
            end: Option<Value>,
            #[serde(default)]
            construction: bool,
        },
        "sketch.spline" => Spline {
            sketch: FeatureUid,
            points: Vec<Value>,
            #[serde(default)]
            degree: Option<u32>,
            /// A closed fit point spline (mitcad#783).
            #[serde(default)]
            closed: bool,
            #[serde(default)]
            construction: bool,
            /// Fit points only (mitcad#2627): each point's own tangent
            /// `dC/ds` in the chord length, or null for an automatic one.
            #[serde(default)]
            tangents: Option<Vec<Option<[f64; 2]>>>,
        },
        "sketch.add_text" => AddText {
            sketch: FeatureUid,
            /// May be left out with a `value` (mitcad#664).
            #[serde(default)]
            text: String,
            /// Each a number (mm) or a parameter's name or an expression
            /// the text's anchor follows (mitcad#4328).
            #[serde(default)]
            at: Option<[ValueInput; 2]>,
            /// A number (mm) or a parameter or expression (mitcad#4328).
            height: ValueInput,
            /// Radians, or a parameter or expression (mitcad#4328).
            #[serde(default)]
            angle: Option<ValueInput>,
            #[serde(default)]
            font: String,
            #[serde(default)]
            bold: bool,
            #[serde(default)]
            italic: bool,
            #[serde(default)]
            align: TextAlign,
            #[serde(default)]
            valign: TextVAlign,
            /// Percent, or a parameter or expression (mitcad#4328).
            #[serde(default)]
            spacing: Option<ValueInput>,
            #[serde(default)]
            frame: Option<Value>,
            #[serde(default)]
            path: Option<TextPath>,
            #[serde(default)]
            flip_x: bool,
            #[serde(default)]
            flip_y: bool,
            #[serde(default)]
            cap_height: bool,
            #[serde(default)]
            wrap: bool,
            #[serde(default)]
            line_spacing: Option<ValueInput>,
            #[serde(default)]
            pen_align: bool,
            #[serde(default)]
            ink_top: bool,
            #[serde(default)]
            no_kerning: bool,
            #[serde(default)]
            glyphs: Option<mitcad_model::sketch::StoredGlyphs>,
            /// A font file instead of an installed font (mitcad#473).
            #[serde(default)]
            font_file: Option<String>,
            /// A text parameter or a text expression the text follows
            /// (mitcad#664).
            #[serde(default)]
            value: Option<ValueInput>,
            /// The characters' width, percent (default 100), and a text in
            /// a frame's margin, mm, each a number or a parameter or
            /// expression; Fit to Frame (mitcad#5708).
            #[serde(default)]
            width_scale: Option<ValueInput>,
            #[serde(default)]
            frame_margin: Option<ValueInput>,
            #[serde(default)]
            fit_frame: bool,
        },
        // Sketch text edited afterwards (P3).
        "sketch.edit_text" => EditText {
            sketch: FeatureUid,
            id: String,
            #[serde(default)]
            text: Option<String>,
            /// The anchor's x and y, the height, the angle and the spacing:
            /// each a number or a parameter's name or an expression the
            /// text follows (mitcad#4328); a number stops it following one.
            #[serde(default)]
            at: Option<[ValueInput; 2]>,
            #[serde(default)]
            height: Option<ValueInput>,
            #[serde(default)]
            angle: Option<ValueInput>,
            #[serde(default)]
            font: Option<String>,
            #[serde(default)]
            bold: Option<bool>,
            #[serde(default)]
            italic: Option<bool>,
            #[serde(default)]
            align: Option<TextAlign>,
            #[serde(default)]
            valign: Option<TextVAlign>,
            #[serde(default)]
            spacing: Option<ValueInput>,
            #[serde(default)]
            path: Option<TextPath>,
            #[serde(default)]
            flip_x: Option<bool>,
            #[serde(default)]
            flip_y: Option<bool>,
            #[serde(default)]
            cap_height: Option<bool>,
            #[serde(default)]
            wrap: Option<bool>,
            #[serde(default)]
            line_spacing: Option<ValueInput>,
            #[serde(default)]
            pen_align: Option<bool>,
            #[serde(default)]
            ink_top: Option<bool>,
            #[serde(default)]
            no_kerning: Option<bool>,
            /// A font file (mitcad#473); "" leaves it for the installed `font`.
            #[serde(default)]
            font_file: Option<String>,
            /// A text parameter or a text expression the text follows
            /// (mitcad#664); "" stops it following one.
            #[serde(default)]
            value: Option<ValueInput>,
            /// Width Scale (%), Frame Margin and Fit to Frame
            /// (mitcad#5708); the line spacing, width scale and margin each
            /// a number or a parameter or expression the text follows.
            #[serde(default)]
            width_scale: Option<ValueInput>,
            #[serde(default)]
            frame_margin: Option<ValueInput>,
            #[serde(default)]
            fit_frame: Option<bool>,
        },
        "sketch.add_constraint" => AddConstraint {
            sketch: FeatureUid,
            constraint: ConstraintKind,
            /// Only when safe, as a drawing tool adds the constraints its
            /// geometry already satisfies (mitcad#1024): refused when the
            /// others imply it, it conflicts, or the solve moves anything.
            #[serde(default)]
            auto: bool,
            /// Nothing changes (mitcad#2184): the answer says that the
            /// constraint would be added (`"check": true`), or the command
            /// is refused as it would be. Horizontal/Vertical asks with it
            /// which direction it can add.
            #[serde(default)]
            check: bool,
            /// Where the curves were picked, sketch coordinates
            /// (mitcad#3946): a Perpendicular of a line and a spline (or a
            /// curve a derived offset computes) keeps its right angle at
            /// the crossing nearest that place when the two share no point.
            #[serde(default)]
            near: Option<[f64; 2]>,
        },
        "sketch.add_dimension" => AddDimension {
            sketch: FeatureUid,
            dimension: DimensionKind,
            #[serde(default)]
            value: Option<ValueInput>,
            #[serde(default)]
            driven: bool,
            #[serde(default)]
            text: Option<[f64; 2]>,
            /// The first driving dimension scales the sketch to itself
            /// (mitcad#860, `scale.rs`): the application's preference.
            #[serde(default)]
            scale_sketch: bool,
            /// Its own tolerance, as an annotation's (mitcad#8219).
            #[serde(default)]
            tolerance: Option<Tolerance>,
        },
        /// A new value, a new tolerance (`null`: none any more,
        /// mitcad#8219) or both. A tolerance alone leaves a driven dimension
        /// driven.
        "sketch.set_dimension" => SetDimension {
            sketch: FeatureUid,
            dimension: ConstraintUid,
            #[serde(default)]
            value: Option<ValueInput>,
            #[serde(default, deserialize_with = "super::annotations::present")]
            tolerance: Option<Option<Tolerance>>,
        },
        "sketch.set_driven" => SetDriven {
            sketch: FeatureUid,
            dimension: ConstraintUid,
            #[serde(default = "yes")]
            driven: bool,
        },
        "sketch.set_signed" => SetSigned {
            sketch: FeatureUid,
            dimension: ConstraintUid,
            #[serde(default = "yes")]
            signed: bool,
        },
        /// A radius made a diameter, or with `diameter` false a diameter a
        /// radius, in place (mitcad#3213).
        "sketch.set_diameter" => SetDiameter {
            sketch: FeatureUid,
            dimension: ConstraintUid,
            #[serde(default = "yes")]
            diameter: bool,
        },
        "sketch.remove" => Remove {
            sketch: FeatureUid,
            items: Vec<String>,
        },
        "sketch.set_construction" => SetConstruction {
            sketch: FeatureUid,
            #[serde(with = "curves")]
            curves: Vec<EntityUid>,
            #[serde(default = "yes")]
            construction: bool,
        },
        "sketch.set_centerline" => SetCenterline {
            sketch: FeatureUid,
            #[serde(with = "curves")]
            lines: Vec<EntityUid>,
            #[serde(default = "yes")]
            centerline: bool,
        },
        "sketch.set_fixed" => SetFixed {
            sketch: FeatureUid,
            entities: Vec<Ref>,
            #[serde(default = "yes")]
            fixed: bool,
        },
        "sketch.drag" => Drag {
            sketch: FeatureUid,
            #[serde(default)]
            entity: Option<Ref>,
            /// A selection dragged together by `by` (mitcad#837), instead
            /// of one `entity`.
            #[serde(default)]
            entities: Option<Vec<Ref>>,
            #[serde(default)]
            to: Option<[f64; 2]>,
            #[serde(default)]
            by: Option<[f64; 2]>,
            #[serde(default)]
            radius: Option<f64>,
            /// The point of the curve that was grabbed, with `to` the
            /// position it goes toward (mitcad#3899): the curve's points
            /// move by `to` - `from`; an ellipse or elliptical arc then
            /// changes its radii where its points are held.
            #[serde(default)]
            from: Option<[f64; 2]>,
        },
        "sketch.move" => Move {
            sketch: FeatureUid,
            #[serde(default)]
            entities: Vec<Ref>,
            /// Texts moved or copied with the entities (mitcad#1911):
            /// `["t5"]`.
            #[serde(default)]
            texts: Vec<String>,
            #[serde(default)]
            by: Option<Value>,
            /// Point to Point (mitcad#1563): the move by `to` − `from`,
            /// each an existing point or a position, read before the move.
            #[serde(default)]
            from: Option<Value>,
            #[serde(default)]
            to: Option<Value>,
            #[serde(default)]
            rotate: Option<Rotation>,
            #[serde(default)]
            copy: bool,
            /// Constraints that hold the moved geometry where it was
            /// dropped on a point or a curve (mitcad#1645), added after the
            /// move; with `copy`, a moved entity they name is its copy.
            #[serde(default)]
            hold: Vec<ConstraintKind>,
        },
        "sketch.trim" => Trim {
            sketch: FeatureUid,
            #[serde(with = "mitcad_model::internal::ids::curve_serde")]
            curve: EntityUid,
            at: [f64; 2],
        },
        "sketch.extend" => Extend {
            sketch: FeatureUid,
            #[serde(with = "mitcad_model::internal::ids::curve_serde")]
            curve: EntityUid,
            at: [f64; 2],
        },
        "sketch.fillet" => Fillet {
            sketch: FeatureUid,
            #[serde(default, with = "mitcad_model::sketch::internal::curve_opt_serde")]
            a: Option<EntityUid>,
            #[serde(default, with = "mitcad_model::sketch::internal::curve_opt_serde")]
            b: Option<EntityUid>,
            /// Several corners at once (mitcad#867): where two of these
            /// lines end together, and at these corner points.
            #[serde(default, with = "curves_opt")]
            curves: Option<Vec<EntityUid>>,
            #[serde(default, with = "points_opt")]
            points: Option<Vec<EntityUid>>,
            radius: ValueInput,
        },
        "sketch.chamfer" => Chamfer {
            sketch: FeatureUid,
            #[serde(default, with = "mitcad_model::sketch::internal::curve_opt_serde")]
            a: Option<EntityUid>,
            #[serde(default, with = "mitcad_model::sketch::internal::curve_opt_serde")]
            b: Option<EntityUid>,
            /// Several corners at once (mitcad#3942): where two of these
            /// lines end together, and at these corner points.
            #[serde(default, with = "curves_opt")]
            curves: Option<Vec<EntityUid>>,
            #[serde(default, with = "points_opt")]
            points: Option<Vec<EntityUid>>,
            /// Corners of `curves` and `points` whose two lines swap, each
            /// by its two lines: `[["c3", "c4"]]` (mitcad#3942).
            #[serde(default, with = "curve_pairs_opt")]
            flip: Option<Vec<(EntityUid, EntityUid)>>,
            distance: ValueInput,
            #[serde(default)]
            distance2: Option<ValueInput>,
            #[serde(default)]
            angle: Option<ValueInput>,
        },
        "sketch.offset" => Offset {
            sketch: FeatureUid,
            #[serde(with = "curves")]
            curves: Vec<EntityUid>,
            distance: ValueInput,
            /// `"sharp"` (default) or `"round"`: an arc about the source's
            /// corner at each outer corner between lines (mitcad#1774).
            #[serde(default)]
            corners: OffsetCorners,
            /// `"one_side"` (default), `"two_sides"` (a second offset on
            /// the other side by `distance2`) or `"symmetric"` (by the same
            /// distance), mitcad#3215.
            #[serde(default)]
            direction: OffsetDirection,
            #[serde(default)]
            distance2: Option<ValueInput>,
            /// Maintain Source Construction Mode (mitcad#3835): the results
            /// of construction curves are construction curves; left out,
            /// false: every result an ordinary curve.
            #[serde(default)]
            keep_construction: bool,
            /// Constrain to Source (mitcad#3860): true (default) keeps the
            /// curves an offset of the source; false makes the same curves
            /// plain, freely editable sketch geometry in the same step.
            #[serde(default = "yes")]
            constrained: bool,
            /// Geometry Type: Construction (mitcad#3860): the curves made
            /// are construction geometry; false (default) Normal.
            #[serde(default)]
            construction: bool,
        },
        "sketch.mirror" => Mirror {
            sketch: FeatureUid,
            entities: Vec<Ref>,
            /// A line (`c4`), or the sketch's own axis `"x"` or `"y"`,
            /// made in the same step when the sketch lacks it (mitcad#876).
            axis: String,
        },
        "sketch.circular_pattern" => CircularPattern {
            sketch: FeatureUid,
            entities: Vec<Ref>,
            center: Value,
            count: u32,
            #[serde(default = "full_turn")]
            angle: ValueInput,
            // The originals in the middle of an odd count, the others
            // turned to both sides (mitcad#2693).
            #[serde(default)]
            symmetric: bool,
            // Radial rows outward and their spacing (mitcad#2693).
            #[serde(default)]
            radial_count: Option<u32>,
            #[serde(default)]
            radial_spacing: Option<ValueInput>,
        },
        "sketch.rectangular_pattern" => RectangularPattern {
            sketch: FeatureUid,
            entities: Vec<Ref>,
            #[serde(default = "x_axis")]
            direction: [f64; 2],
            // The second direction; left out, a quarter turn from the
            // first (mitcad#1969).
            #[serde(default)]
            direction2: Option<[f64; 2]>,
            count: [u32; 2],
            spacing: [ValueInput; 2],
            // Per direction: the originals in the middle (an odd count).
            #[serde(default)]
            symmetric: [bool; 2],
            // A guide curve and a size increment (mitcad#3525).
            #[serde(default)]
            guide: Option<PatternGuide>,
            #[serde(default)]
            size_increment: Option<SizeIncrement<ValueInput>>,
            // Per direction: Spacing, Extent or Fit to Extent, and the
            // Minimum Gaps of Fit to Extent (mitcad#3957).
            #[serde(default)]
            distance_type: [PatternDistance; 2],
            #[serde(default)]
            gap: Option<[ValueInput; 2]>,
        },
        // Sketch patterns and offsets edited afterwards (P4).
        "sketch.edit_pattern" => EditPattern {
            sketch: FeatureUid,
            pattern: ConstraintUid,
            #[serde(default)]
            count: Option<Value>,
            #[serde(default)]
            angle: Option<ValueInput>,
            #[serde(default)]
            spacing: Option<[ValueInput; 2]>,
            #[serde(default)]
            direction: Option<[f64; 2]>,
            // `null` takes the second direction away (mitcad#1969).
            #[serde(default, deserialize_with = "crate::annotations::present")]
            direction2: Option<Option<[f64; 2]>>,
            #[serde(default)]
            center: Option<Value>,
            #[serde(default)]
            entities: Option<Vec<Ref>>,
            // The originals in the middle: a circular pattern's `true` or
            // `false`, a rectangular one's `[bool, bool]`; radial rows of a
            // circular pattern and their spacing (mitcad#2693).
            #[serde(default)]
            symmetric: Option<Value>,
            #[serde(default)]
            radial_count: Option<u32>,
            #[serde(default)]
            radial_spacing: Option<ValueInput>,
            // A rectangular pattern's guide curve and size increment;
            // `null` takes them away (mitcad#3525).
            #[serde(default, deserialize_with = "crate::annotations::present")]
            guide: Option<Option<PatternGuide>>,
            #[serde(default, deserialize_with = "crate::annotations::present")]
            size_increment: Option<Option<SizeIncrement<ValueInput>>>,
            // A rectangular pattern's Distance Types and Minimum Gaps
            // (mitcad#3957).
            #[serde(default)]
            distance_type: Option<[PatternDistance; 2]>,
            #[serde(default)]
            gap: Option<[ValueInput; 2]>,
        },
        "sketch.edit_offset" => EditOffset {
            sketch: FeatureUid,
            offset: ConstraintUid,
            #[serde(default)]
            distance: Option<ValueInput>,
            #[serde(default)]
            flip: bool,
            /// Sharp or round corners (mitcad#1774); left out, as they are.
            #[serde(default)]
            corners: Option<OffsetCorners>,
            /// Of an offset made to both sides (mitcad#3215): the other
            /// side's distance (Two Sides), and `"two_sides"` or
            /// `"symmetric"` to change the direction; left out, as they are.
            /// `"one_side"` keeps the offset's side only, and an offset to
            /// one side made `"two_sides"` (with `distance2`) or
            /// `"symmetric"` gets its other side (mitcad#3374).
            #[serde(default)]
            distance2: Option<ValueInput>,
            #[serde(default)]
            direction: Option<OffsetDirection>,
        },
        "sketch.project" => Project {
            sketch: FeatureUid,
            /// Left out for a whole `body`: its section (mitcad#736) or its
            /// outline seen along the sketch's normal (mitcad#8213);
            /// another sketch's curve, point or curves (mitcad#904).
            #[serde(default)]
            source: Option<ProjectSource>,
            #[serde(default)]
            body: Option<BodyUid>,
            #[serde(default)]
            linked: bool,
            /// As in `sketch.create` (mitcad#100).
            #[serde(default)]
            occurrence: Option<OccurrencePath>,
            #[serde(default)]
            context: Option<OccurrencePath>,
            /// Section curves (mitcad#389): where the sketch's plane cuts the
            /// source face instead of its projection; of an edge, the points
            /// where the plane crosses it, of a whole body every face's
            /// section (Intersect, mitcad#736).
            #[serde(default)]
            section: bool,
            /// The new curves are construction geometry (mitcad#2786):
            /// Project with the sketch's Construction mode on.
            #[serde(default)]
            construction: bool,
            /// Link to Assembly (mitcad#3496): while the design is edited
            /// in place, an edge, face or vertex (mitcad#3557) of the
            /// assembly around it stays linked to the assembly's file
            /// instead of being fixed where it is; implies `linked`.
            #[serde(default)]
            assembly_link: bool,
            /// A saved assembly Position (mitcad#3395), by name or id: the
            /// source, an edge, a face or a vertex of another component's
            /// body picked with `occurrence`, is seen where the Position
            /// puts it, and stays there; implies `linked`.
            #[serde(default)]
            position: Option<String>,
            /// Projection Link off with the source remembered (mitcad#3836):
            /// without `linked`, the projection keeps its geometry where it
            /// is but records its source in the sketch's
            /// `unlinked_projections`, so that `sketch.set_projection_link`
            /// can link it later. Not for a section; left out, nothing is
            /// recorded, as before.
            #[serde(default)]
            keep_source: bool,
            /// With `linked` (mitcad#6140): geometry of another component
            /// that a feature after the sketch moves relative to the
            /// sketch's component is projected where the sketch edit shows
            /// it, without the link, and `notes` say so; left out, a linked
            /// projection of it is refused.
            #[serde(default)]
            unlink_if_moved: bool,
        },
        // Sketch mode (U2): a dimension's value dragged to another place.
        "sketch.set_dimension_text" => SetDimensionText {
            sketch: FeatureUid,
            dimension: ConstraintUid,
            text: [f64; 2],
        },
        // Files (U6): a DXF drawing's geometry into the sketch.
        "sketch.import_dxf" => ImportDxf {
            sketch: FeatureUid,
            path: String,
            /// The unit of a drawing that names none (`mm` by default).
            #[serde(default)]
            unit: Option<String>,
            /// Where the drawing's origin goes, in sketch coordinates.
            #[serde(default)]
            at: Option<[f64; 2]>,
            /// Only the entities on these layers (P9); all when left out.
            #[serde(default)]
            layers: Option<Vec<String>>,
        },
        // Equal spacing (mitcad#221).
        "sketch.add_equal_spacing" => AddEqualSpacing {
            sketch: FeatureUid,
            anchors: Vec<Ref>,
            mode: SpacingMode,
            #[serde(default, with = "mitcad_model::sketch::internal::curve_opt_serde")]
            direction: Option<EntityUid>,
            #[serde(default)]
            keep_order: bool,
            /// A common spacing dimension: driving with `spacing` (or the mean
            /// of the current intervals), or `driven`.
            #[serde(default)]
            dimension: bool,
            #[serde(default)]
            spacing: Option<ValueInput>,
            #[serde(default)]
            driven: bool,
            #[serde(default)]
            text: Option<[f64; 2]>,
        },
        "sketch.edit_equal_spacing" => EditEqualSpacing {
            sketch: FeatureUid,
            constraint: ConstraintUid,
            #[serde(default)]
            anchors: Option<Vec<Ref>>,
            #[serde(default)]
            mode: Option<SpacingMode>,
            #[serde(default, with = "mitcad_model::sketch::internal::curve_opt_serde")]
            direction: Option<EntityUid>,
            #[serde(default)]
            keep_order: bool,
        },
        // Duplicate and overlapping projected curves (mitcad#232).
        "sketch.clean_up_projections" => CleanUpProjections {
            sketch: FeatureUid,
            /// Also lines on or overlapping a collinear one.
            #[serde(default = "yes")]
            merge: bool,
        },
        // Projected curves that no longer match their source (mitcad#252).
        "sketch.clean_up_stale_projections" => CleanUpStaleProjections { sketch: FeatureUid },
        // A linked projection that stopped following its source projected
        // anew, its constraints and dimensions carried over (mitcad#1303):
        // one by its index, an entity of it or its source's name, or all of
        // the sketch's when left out.
        "sketch.project_again" => ProjectAgain {
            sketch: FeatureUid,
            #[serde(default)]
            projection: Option<Value>,
            // A projection whose source edge is gone: the edge on its curve
            // that took its place, one of its `candidates` (mitcad#1784).
            #[serde(default)]
            successor: Option<String>,
        },
        // Projected geometry into ordinary sketch geometry (mitcad#257).
        "sketch.convert_projected" => ConvertProjected {
            sketch: FeatureUid,
            #[serde(default)]
            entities: Vec<Ref>,
            /// Profiles of the sketch by their region keys (mitcad#2051):
            /// the projected curves of their boundaries, and the supporting
            /// face's edges that bound them, projected first.
            #[serde(default)]
            profiles: Vec<RegionKey>,
        },
        // An SVG drawing's geometry and texts into the sketch (mitcad#473).
        "sketch.import_svg" => ImportSvg {
            sketch: FeatureUid,
            path: String,
            /// Sketch millimetres per millimetre of the drawing.
            #[serde(default = "one")]
            scale: f64,
            /// Where the drawing's lower left corner goes.
            #[serde(default)]
            at: Option<[f64; 2]>,
            /// Turned counter-clockwise about that corner, radians, after
            /// the flips (mitcad#8204).
            #[serde(default)]
            angle: f64,
            /// Mirrored left to right and top to bottom at that corner, in
            /// the drawing's own directions.
            #[serde(default)]
            flip_x: bool,
            #[serde(default)]
            flip_y: bool,
            /// Stroked paths also as bands of their stroke width.
            #[serde(default)]
            stroke_outline: bool,
        },
        // QR codes (mitcad#473): a text drawn as a code of its content.
        "sketch.add_code" => AddCode {
            sketch: FeatureUid,
            text: String,
            /// The lower left corner of the modules, [0, 0] by default:
            /// each a number (mm) or a parameter's name or an expression
            /// the code follows (mitcad#4390).
            #[serde(default)]
            at: Option<[ValueInput; 2]>,
            /// A module's size, 1 mm by default: a number (mm) or a
            /// parameter's name or an expression the code follows
            /// (mitcad#4390).
            #[serde(default)]
            module: Option<ValueInput>,
            #[serde(default)]
            angle: f64,
            #[serde(default)]
            kind: mitcad_model::sketch::CodeKind,
            #[serde(default)]
            ecc: mitcad_model::sketch::CodeEcc,
        },
        "sketch.edit_code" => EditCode {
            sketch: FeatureUid,
            id: String,
            #[serde(default)]
            text: Option<String>,
            /// The corner's x and y and the module size: each a number or a
            /// parameter's name or an expression the code follows
            /// (mitcad#4328); a number stops it following one.
            #[serde(default)]
            at: Option<[ValueInput; 2]>,
            #[serde(default)]
            module: Option<ValueInput>,
            #[serde(default)]
            angle: Option<f64>,
            #[serde(default)]
            ecc: Option<mitcad_model::sketch::CodeEcc>,
        },
        // The sketch's own axes and origin as entities (mitcad#500): the one there
        // is, or a new one.
        "sketch.axis" => Axis { sketch: FeatureUid, axis: String },
        // Inactive constraints and dimensions (mitcad#721).
        "sketch.set_active" => SetActive {
            sketch: FeatureUid,
            items: Vec<ConstraintUid>,
            #[serde(default = "yes")]
            active: bool,
            #[serde(default)]
            reason: Option<String>,
        },
        // Copy, Cut and Paste of sketch geometry (mitcad#788,
        // `sketch_clipboard.rs`): a `sketch_fragment` answer's fragment.
        "sketch.paste" => Paste {
            sketch: FeatureUid,
            fragment: Value,
            /// Where the fragment's base point goes; where it was when left
            /// out.
            #[serde(default)]
            at: Option<[f64; 2]>,
        },
        // Redefine Sketch Plane (mitcad#787, `sketch_plane.rs`).
        "sketch.redefine_plane" => RedefinePlane(super::sketch_plane::RedefinePlane),
        // Insert Point on a spline (mitcad#836): a fit point, or a control
        // point by knot insertion that keeps the shape.
        "sketch.insert_spline_point" => InsertSplinePoint {
            sketch: FeatureUid,
            #[serde(with = "mitcad_model::internal::ids::curve_serde")]
            curve: EntityUid,
            at: [f64; 2],
        },
        // Remove Point on a spline (mitcad#2326): the pair of Insert Point;
        // the spline stays with one point fewer.
        "sketch.remove_spline_point" => RemoveSplinePoint {
            sketch: FeatureUid,
            #[serde(with = "mitcad_model::internal::ids::curve_serde")]
            curve: EntityUid,
            #[serde(with = "mitcad_model::sketch::internal::point_serde")]
            point: EntityUid,
        },
        // The whole sketch scaled by a factor about a point (mitcad#860,
        // `scale.rs`), or selected points, curves and texts (Sketch Scale,
        // mitcad#2109).
        "sketch.scale" => Scale {
            sketch: FeatureUid,
            factor: f64,
            /// A point id or `[x, y]`; the sketch origin when left out.
            #[serde(default)]
            center: Option<Value>,
            /// The points, curves and texts to scale (`p3`, `c4`, `t5`);
            /// the whole sketch when left out.
            #[serde(default)]
            entities: Option<Vec<String>>,
            /// What the driving lengths among them do: `scale` or `keep`.
            #[serde(default)]
            dimensions: ScaleDimensions,
            /// Their copies are scaled; they stay.
            #[serde(default)]
            copy: bool,
            /// Radians, counter-clockwise: the scaled geometry also turns
            /// by it about `center`, in the same edit (mitcad#2811).
            #[serde(default)]
            angle: f64,
        },
        // Auto Constrain (mitcad#2019, `sketch_auto_constrain.rs`): the
        // relations the geometry has, then dimensions for what is left free.
        // Sketch blocks (mitcad#2110, `sketch_blocks.rs`): an instance of a
        // design's block, its base point `at` (`[x, y]` or a point) turned
        // by `angle` (radians); and an instance made plain geometry.
        "sketch.insert_block" => InsertBlock {
            sketch: FeatureUid,
            block: String,
            #[serde(default)]
            at: Option<Value>,
            #[serde(default)]
            angle: f64,
        },
        "sketch.explode_block" => ExplodeBlock {
            sketch: FeatureUid,
            instance: ConstraintUid,
        },
        "sketch.auto_constrain" => AutoConstrain {
            sketch: FeatureUid,
            /// The curves and points to constrain; the whole sketch when
            /// left out.
            #[serde(default)]
            entities: Option<Vec<Ref>>,
            #[serde(default = "yes")]
            relations: bool,
            #[serde(default = "yes")]
            dimensions: bool,
            /// mm.
            #[serde(default)]
            length_tolerance: Option<f64>,
            /// Degrees.
            #[serde(default)]
            angle_tolerance: Option<f64>,
        },
        // Break and Split at Point (mitcad#2108, `modify/breaks.rs`): a
        // curve split into pieces that all stay.
        "sketch.break" => Break {
            sketch: FeatureUid,
            #[serde(with = "mitcad_model::internal::ids::curve_serde")]
            curve: EntityUid,
            /// `[x, y]`, or (mode `point`) an existing point id.
            at: Value,
            /// `crossings` (the default) or `point`.
            #[serde(default)]
            mode: Option<String>,
        },
        // Blend Curve (mitcad#2107, `blend.rs` of the sketch crate): a
        // spline from the end of `curve1` nearest `at1` to the end of
        // `curve2` nearest `at2`, tangent or curvature-continuous.
        "sketch.blend_curve" => BlendCurve {
            sketch: FeatureUid,
            /// A curve of the sketch, `"c3"`, or a model edge (mitcad#4138),
            /// `{"body", "edge"}` or an open edge of a surface `{"body",
            /// "free_edges"}`, projected into the sketch first.
            curve1: super::sketch_blend_edges::BlendPick,
            /// `[x, y]` in sketch coordinates; of a model edge `[x, y, z]`
            /// where it was picked, in its component's coordinates.
            at1: Vec<f64>,
            curve2: super::sketch_blend_edges::BlendPick,
            at2: Vec<f64>,
            #[serde(default)]
            continuity: mitcad_model::sketch::blend::Continuity,
            /// Where a model edge was picked: another component's through
            /// the occurrence that shows it (mitcad#4138), as Project's.
            #[serde(default)]
            occurrence1: Option<OccurrencePath>,
            #[serde(default)]
            occurrence2: Option<OccurrencePath>,
            /// A model edge's projection follows the edge (the default) or,
            /// false, is a fixed copy whose source is remembered.
            #[serde(default = "yes")]
            linked: bool,
        },
        // Explode Text (mitcad#2163, `sketch_explode_text.rs` of the
        // model): a text or QR code as plain lines and splines.
        "sketch.explode_text" => ExplodeText {
            sketch: FeatureUid,
            /// The text, `t5`.
            text: String,
        },
        // Extend to Meet (mitcad#2178, `modify/meet.rs` of the sketch
        // crate): two lines or arcs extended or shortened to where they
        // meet, ending in one point.
        "sketch.extend_to_meet" => ExtendToMeet {
            sketch: FeatureUid,
            #[serde(with = "mitcad_model::internal::ids::curve_serde")]
            a: EntityUid,
            #[serde(with = "mitcad_model::internal::ids::curve_serde")]
            b: EntityUid,
            /// The picks: the part of each curve that stays.
            at_a: [f64; 2],
            at_b: [f64; 2],
            /// Which of the results, nearest the picks first (0), counted
            /// round.
            #[serde(default)]
            result: usize,
        },
        // Insert Points (mitcad#2232, `point_file.rs` and `point_fit.rs`
        // of the sketch crate): a file's x y coordinates as one spline or
        // as points, an airfoil's at its chord and angle of attack.
        "sketch.import_points" => ImportPoints {
            sketch: FeatureUid,
            /// The `.csv`, `.txt` or `.dat` file read; or `text`.
            #[serde(default)]
            path: Option<String>,
            /// The file's text instead of `path`: nothing is read.
            #[serde(default)]
            text: Option<String>,
            /// `spline` (the default) or `points`.
            #[serde(default, rename = "as")]
            shape: PointsAs,
            /// The file's numbers in the design's length unit, times this.
            #[serde(default = "one")]
            scale: f64,
            /// Where the file's origin goes (an airfoil's leading edge), mm.
            #[serde(default)]
            at: Option<[f64; 2]>,
            /// Default: when the first and last points coincide.
            #[serde(default)]
            closed: Option<bool>,
            /// mm; default the larger of 0.01 mm and half the file's last
            /// decimal place times the scale (an airfoil's chord).
            #[serde(default)]
            tolerance: Option<f64>,
            /// Default: when the file is an airfoil.
            #[serde(default)]
            airfoil: Option<bool>,
            /// An airfoil's chord length, mm (default 100).
            #[serde(default)]
            chord: Option<f64>,
            /// An airfoil's angle of attack, radians.
            #[serde(default)]
            angle: f64,
            /// The share of the chord `at` places and `angle` turns about.
            #[serde(default)]
            pivot: f64,
            /// An airfoil mirrored across its chord.
            #[serde(default)]
            flip: bool,
            #[serde(default = "yes")]
            close_trailing_edge: bool,
        },
        // Conic Curve (mitcad#2236, `conic.rs` of the sketch crate): from
        // `start` to `end`, its end tangents meeting at the shoulder
        // `apex` (point inputs), shaped by `rho` (0.5 by default; a number,
        // a parameter's name or an expression).
        "sketch.conic" => Conic {
            sketch: FeatureUid,
            start: Value,
            end: Value,
            apex: Value,
            #[serde(default)]
            rho: Option<ValueInput>,
            #[serde(default)]
            construction: bool,
        },
        // A conic's Rho changed (mitcad#2236): a number, a parameter's name
        // or an expression; an empty text stops it following a parameter.
        "sketch.set_rho" => SetRho {
            sketch: FeatureUid,
            #[serde(with = "mitcad_model::internal::ids::curve_serde")]
            curve: EntityUid,
            rho: ValueInput,
        },
        // Equation Curve (mitcad#2237, `equation.rs` of the sketch crate):
        // a curve of formulas of the design's parameters, a fit point
        // spline through the points they place.
        "sketch.equation_curve" => EquationCurve {
            sketch: FeatureUid,
            /// `explicit` (the default), `parametric` or `polar`.
            #[serde(default)]
            mode: Option<mitcad_model::sketch::equation::EquationMode>,
            #[serde(default)]
            x: Option<String>,
            #[serde(default)]
            y: Option<String>,
            #[serde(default)]
            r: Option<String>,
            start: ValueInput,
            end: ValueInput,
            #[serde(default)]
            tolerance: Option<f64>,
            #[serde(default)]
            construction: bool,
            /// What the variable is (mitcad#2264): `none` (a plain
            /// number, the default), `angle` or `length`.
            #[serde(default)]
            variable_unit: Option<mitcad_model::sketch::equation::VariableUnit>,
        },
        "sketch.edit_equation_curve" => EditEquationCurve {
            sketch: FeatureUid,
            #[serde(with = "mitcad_model::internal::ids::curve_serde")]
            curve: EntityUid,
            #[serde(default)]
            mode: Option<mitcad_model::sketch::equation::EquationMode>,
            #[serde(default)]
            x: Option<String>,
            #[serde(default)]
            y: Option<String>,
            #[serde(default)]
            r: Option<String>,
            #[serde(default)]
            start: Option<ValueInput>,
            #[serde(default)]
            end: Option<ValueInput>,
            #[serde(default)]
            tolerance: Option<f64>,
            #[serde(default)]
            construction: Option<bool>,
            #[serde(default)]
            variable_unit: Option<mitcad_model::sketch::equation::VariableUnit>,
        },
        // Airfoil (mitcad#6184, `sketch_airfoils.rs`): a section drawn from
        // its values and kept as one object.
        "sketch.airfoil" => Airfoil {
            sketch: FeatureUid,
            /// The profile's type and values.
            #[serde(default)]
            profile: Option<Value>,
            /// `NACA 2412`: fills the profile's values.
            #[serde(default)]
            designation: Option<String>,
            #[serde(default)]
            trailing_edge: Option<mitcad_model::sketch::airfoil::TrailingEdge<ValueInput>>,
            #[serde(default)]
            chord: Option<ValueInput>,
            #[serde(default)]
            incidence_angle: Option<ValueInput>,
            #[serde(default)]
            pivot_ratio: Option<ValueInput>,
            #[serde(default)]
            x: Option<ValueInput>,
            #[serde(default)]
            y: Option<ValueInput>,
        },
        "sketch.edit_airfoil" => EditAirfoil {
            sketch: FeatureUid,
            /// `k7`, as the `sketch` query lists it.
            airfoil: ConstraintUid,
            /// The profile's type and values.
            #[serde(default)]
            profile: Option<Value>,
            /// `NACA 2412`: fills the profile's values.
            #[serde(default)]
            designation: Option<String>,
            /// The designation's numbers also in place of formulas.
            #[serde(default)]
            replace_formulas: bool,
            #[serde(default)]
            trailing_edge: Option<mitcad_model::sketch::airfoil::TrailingEdge<ValueInput>>,
            #[serde(default)]
            chord: Option<ValueInput>,
            #[serde(default)]
            incidence_angle: Option<ValueInput>,
            #[serde(default)]
            pivot_ratio: Option<ValueInput>,
            #[serde(default)]
            x: Option<ValueInput>,
            #[serde(default)]
            y: Option<ValueInput>,
        },
        // Profile Boundary (mitcad#2551, `boundary.rs` of the sketch
        // crate): curves of the automatic face outline chosen to bound
        // profiles as the user's own curves do, or no longer.
        "sketch.set_profile_boundary" => SetProfileBoundary {
            sketch: FeatureUid,
            #[serde(with = "curves")]
            curves: Vec<EntityUid>,
            #[serde(default = "yes")]
            boundary: bool,
        },
        // A fit point's tangent handle (mitcad#2627, `spline_tangents.rs`
        // of the sketch crate): its own tangent, its handle's tip dragged
        // to a place, or automatic again.
        "sketch.set_spline_tangent" => SetSplineTangent {
            sketch: FeatureUid,
            #[serde(with = "mitcad_model::internal::ids::curve_serde")]
            curve: EntityUid,
            #[serde(with = "mitcad_model::sketch::internal::point_serde")]
            point: EntityUid,
            #[serde(default)]
            tangent: Option<[f64; 2]>,
            #[serde(default)]
            to: Option<[f64; 2]>,
            #[serde(default)]
            side: mitcad_model::sketch::spline_tangents::HandleSide,
            #[serde(default)]
            automatic: bool,
        },
        // Freeze Projection (mitcad#3496, `assembly_projection.rs` of the
        // sketch crate): the linked projections and assembly projections
        // of these entities no longer follow their sources; their entities
        // stay where they are, fixed.
        "sketch.freeze_projection" => FreezeProjection {
            sketch: FeatureUid,
            entities: Vec<Ref>,
        },
        // Convert to Curve (mitcad#3633, `sketch_convert_curve.rs`): a path
        // of joined pieces replaced by one smooth spline within `tolerance`
        // (mm; 5 % of the median piece length when left out). mitcad#4133:
        // Keep Originals, Maximum Control Points (4 to 60), Keep Sharp
        // Corners with their angle (degrees) and the end conditions.
        "sketch.convert_to_curve" => ConvertToCurve {
            sketch: FeatureUid,
            #[serde(with = "curves")]
            curves: Vec<EntityUid>,
            #[serde(default)]
            tolerance: Option<f64>,
            #[serde(default)]
            keep_originals: bool,
            #[serde(default)]
            max_control_points: Option<f64>,
            #[serde(default)]
            keep_corners: bool,
            #[serde(default)]
            corner_angle: Option<f64>,
            #[serde(default)]
            endpoint_conditions: Vec<super::sketch_convert_curve::EndpointConditionInput>,
            // mitcad#4153: the splines follow their pieces (needs
            // `keep_originals`).
            #[serde(default)]
            linked: bool,
        },
        // Printable Circle (mitcad#3791, `printable_circle.rs` of the
        // sketch crate): a major arc around `center` (a point input) and
        // two flanks tangent to it meeting at a tip along +Y; `diameter`
        // and `cap_angle` (90 degrees by default) become its driving
        // dimensions. `rotation` (mitcad#5821) turns it about the centre,
        // counter-clockwise from +Y.
        "sketch.printable_circle" => PrintableCircle {
            sketch: FeatureUid,
            center: Value,
            diameter: ValueInput,
            #[serde(default)]
            cap_angle: Option<ValueInput>,
            #[serde(default)]
            construction: bool,
            #[serde(default)]
            rotation: Option<ValueInput>,
        },
        // Projection Link (mitcad#3836, `projection_link.rs` of the sketch
        // crate and of the document): the Project results that list any of
        // these entities follow their sources again (`linked`) or keep their
        // geometry where it is, their sources remembered; one undo step.
        "sketch.set_projection_link" => SetProjectionLink {
            sketch: FeatureUid,
            entities: Vec<Ref>,
            linked: bool,
        },
        // Project Sketch Again (mitcad#4678, `sketch_again.rs` of the
        // document and of the api, `whole_again.rs` of the sketch crate):
        // a whole sketch's linked projection brought up to date with the
        // sketch, or with another earlier sketch (`replacement`) in its
        // place; one undo step.
        "sketch.project_sketch_again" => ProjectSketchAgain {
            sketch: FeatureUid,
            source: FeatureUid,
            #[serde(default)]
            replacement: Option<FeatureUid>,
            #[serde(default)]
            occurrence: Option<OccurrencePath>,
        },
        // Edit Convert to Curve (mitcad#4153, `sketch_convert_curve.rs`):
        // the linked conversion `fit` fitted again with the settings given
        // (the others as stored), keeping its splines' ids; one undo step.
        "sketch.edit_convert_to_curve" => EditConvertToCurve {
            sketch: FeatureUid,
            fit: ConstraintUid,
            #[serde(default)]
            tolerance: Option<Value>,
            #[serde(default)]
            max_control_points: Option<Value>,
            #[serde(default)]
            keep_corners: Option<bool>,
            #[serde(default)]
            corner_angle: Option<Value>,
            #[serde(default)]
            start: Option<String>,
            #[serde(default)]
            end: Option<String>,
        },
        // A joint separated again (mitcad#5551, `separate.rs` of the
        // sketch crate): the curves ending at `point` get ends of their own
        // there (all but the first, or the `curves` named), and the
        // Coincident constraints that hold other curves' ends at it go.
        "sketch.separate_point" => SeparatePoint {
            sketch: FeatureUid,
            #[serde(with = "mitcad_model::sketch::internal::point_serde")]
            point: EntityUid,
            #[serde(default)]
            curves: Option<Vec<String>>,
        },
        // Simplify Spline (mitcad#5550, `sketch_simplify_spline.rs`): the
        // spline's points its shape does not need removed within
        // `tolerance` (mm, 0.01 when left out); one undo step, none when no
        // point goes.
        "sketch.simplify_spline" => SimplifySpline {
            sketch: FeatureUid,
            #[serde(with = "mitcad_model::internal::ids::curve_serde")]
            curve: EntityUid,
            #[serde(default)]
            tolerance: Option<f64>,
            #[serde(default = "yes")]
            keep_constrained: bool,
            #[serde(default = "yes")]
            keep_end_directions: bool,
        },
        // Insert DXF's one sketch per layer (mitcad#5748,
        // `sketch_dxf_layers.rs`): a new sketch for each of `layers`, named
        // as the layer, on one plane, as one undo step; a layer that fails
        // takes all of them back.
        "sketch.import_dxf_layers" => ImportDxfLayers {
            /// The plane of every new sketch, as `sketch.create`'s.
            #[serde(default)]
            plane: SketchPlane,
            #[serde(default)]
            occurrence: Option<OccurrencePath>,
            #[serde(default)]
            context: Option<OccurrencePath>,
            path: String,
            /// The unit of a drawing that names none (`mm` by default).
            #[serde(default)]
            unit: Option<String>,
            /// Where the drawing's origin goes, in sketch coordinates; the
            /// same for every sketch.
            #[serde(default)]
            at: Option<[f64; 2]>,
            /// The layers, a sketch each, in this order.
            layers: Vec<String>,
        },
        // Sketch repair for imported outlines (mitcad#5835,
        // `sketch_repair.rs`): each worked out on a copy first, one undo
        // step when it changes something, none otherwise. `curves` limits
        // a repair to those curves (all the sketch's own profile curves
        // when left out).
        "sketch.join_open_ends" => JoinOpenEnds {
            sketch: FeatureUid,
            #[serde(default, with = "curves_opt")]
            curves: Option<Vec<EntityUid>>,
            /// Ends at most this far apart are joined, mm (0.05).
            #[serde(default)]
            tolerance: Option<f64>,
            /// Wider gaps up to this, mm, bridged with lines; none when
            /// left out.
            #[serde(default)]
            bridge: Option<f64>,
        },
        "sketch.close_with_line" => CloseWithLine {
            sketch: FeatureUid,
            #[serde(with = "mitcad_model::internal::ids::curve_serde")]
            curve: EntityUid,
        },
        "sketch.remove_duplicates" => RemoveDuplicates {
            sketch: FeatureUid,
            #[serde(default, with = "curves_opt")]
            curves: Option<Vec<EntityUid>>,
        },
        "sketch.merge_regions" => MergeRegions {
            sketch: FeatureUid,
            #[serde(default, with = "curves_opt")]
            curves: Option<Vec<EntityUid>>,
        },
        "sketch.fit_lines_and_arcs" => FitLinesAndArcs {
            sketch: FeatureUid,
            #[serde(default, with = "curves_opt")]
            curves: Option<Vec<EntityUid>>,
            /// mm (0.01).
            #[serde(default)]
            tolerance: Option<f64>,
            /// Degrees (30).
            #[serde(default)]
            max_angle: Option<f64>,
            #[serde(default)]
            keep_originals: bool,
        },
        "sketch.check" => CheckSketch {
            sketch: FeatureUid,
            #[serde(default, with = "curves_opt")]
            curves: Option<Vec<EntityUid>>,
            #[serde(default)]
            v_carve: bool,
            /// The safe repairs: exact duplicates and pieces of no length.
            #[serde(default)]
            repair: bool,
        },
        "sketch.clean_up" => CleanUp {
            sketch: FeatureUid,
            #[serde(default, with = "curves_opt")]
            curves: Option<Vec<EntityUid>>,
            #[serde(default)]
            tolerance: Option<f64>,
            #[serde(default)]
            bridge: Option<f64>,
            #[serde(default)]
            merge_regions: bool,
            #[serde(default)]
            fit: bool,
            #[serde(default)]
            fit_tolerance: Option<f64>,
            #[serde(default)]
            max_angle: Option<f64>,
            #[serde(default)]
            keep_originals: bool,
            #[serde(default)]
            v_carve: bool,
        },
    }
}

/// What `sketch.import_points` makes of the points (mitcad#2232).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum PointsAs {
    #[default]
    Spline,
    Points,
}

fn one() -> f64 {
    1.0
}

/// `sketch.explode_text` (mitcad#2163): the sketch edit's answer with the
/// new curves in `made` (contour by contour, piece by piece), the later
/// features whose names of the text's pieces were rewritten in `rewritten`
/// (`{"uid", "name"}` each), and the names that could not be mapped and
/// the contours left out in `warnings`.
fn explode_text<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    text: &str,
) -> Result<Value, ApiError> {
    let uid = mitcad_model::internal::ids::parse_number(text, "t")
        .map(EntityUid)
        .ok_or_else(|| ApiError(format!("{text} is not a text like \"t5\"")))?;
    let exploded = doc.explode_sketch_text(sketch, uid)?;
    let mut value = report_json(&exploded.report, doc.sketch_def(sketch));
    value["made"] = json!(
        exploded
            .curves
            .iter()
            .map(|c| Ref::Curve(*c).to_string())
            .collect::<Vec<_>>()
    );
    value["rewritten"] = json!(
        exploded
            .rewritten
            .iter()
            .map(|(uid, name)| json!({"uid": uid, "name": name}))
            .collect::<Vec<_>>()
    );
    let mut warnings = exploded.report.warnings.clone();
    warnings.extend(exploded.warnings);
    if !warnings.is_empty() {
        value["warnings"] = json!(warnings);
    }
    Ok(value)
}

/// A code's content, size and place checked before it is added or
/// changed (mitcad#473): a content a QR code holds, a module's size above
/// zero.
fn code_fits(text: &SketchText) -> Result<(), String> {
    if text.text.is_empty() {
        return Err("the code's content is empty".to_owned());
    }
    if !(text.height.is_finite() && text.height > 0.0) {
        return Err(format!(
            "the module size must be greater than zero, got {}",
            text.height
        ));
    }
    if let Some(code) = &text.code {
        mitcad_model::sketch::code::modules(&text.text, code)?;
    }
    Ok(())
}

/// An SVG file read (mitcad#473); a panic of the reader is its error
/// (mitcad#922: it runs in the application's process).
pub(super) fn read_svg(
    path: &str,
    options: &mitcad_model::sketch::svg::SvgOptions,
) -> Result<mitcad_model::sketch::svg::SvgDrawing, ApiError> {
    mitcad_model::reader_guard::catch_panic(
        path,
        || {
            let text =
                std::fs::read_to_string(path).map_err(|e| ApiError(format!("{path}: {e}")))?;
            mitcad_model::sketch::svg::read(&text, options)
                .map_err(|e| ApiError(format!("{path}: {e}")))
        },
        ApiError,
    )
}

/// A DXF file read (P9); a panic of the reader is its error (mitcad#922:
/// it runs in the application's process).
pub(super) fn read_dxf(path: &str) -> Result<mitcad_dxf::Drawing, ApiError> {
    mitcad_model::reader_guard::catch_panic(
        path,
        || mitcad_dxf::read_file(path).map_err(|e| ApiError(format!("{path}: {e}"))),
        ApiError,
    )
}

/// The most points of the `svg_info` query's `preview` (mitcad#5709).
const SVG_PREVIEW_POINTS: usize = 50_000;

/// The `svg_info` query (mitcad#473): what Insert SVG's panel shows, the
/// drawing's size in millimetres and what it holds, and (mitcad#5709) its
/// box and its preview lines at scale 1 with its lower left at the origin,
/// which the panel scales and moves as its corner handles are dragged.
pub(super) fn svg_info_json(path: &str) -> Result<Value, ApiError> {
    use mitcad_model::sketch::svg;
    let drawing = read_svg(path, &svg::SvgOptions::default())?;
    let paths: usize = drawing.shapes.iter().map(|s| s.paths.len()).sum();
    let (preview, complete) = svg::preview_lines(&drawing, SVG_PREVIEW_POINTS);
    Ok(json!({
        "size": drawing.size,
        "shapes": drawing.shapes.len(),
        "paths": paths,
        "filled": drawing.shapes.iter().filter(|s| s.fill.is_some()).count(),
        "stroked": drawing.shapes.iter().filter(|s| s.stroke.is_some()).count(),
        "texts": drawing.texts.len(),
        "warnings": drawing.warnings,
        "box": drawing.frame,
        "preview": preview,
        "preview_complete": complete,
    }))
}

/// A point file read (mitcad#2232), from its path or its text, with the
/// name its undo step gets (the file's name; `Points` for a text). A
/// panic of the reader is its error (mitcad#922).
fn read_point_file(
    path: Option<&str>,
    text: Option<&str>,
) -> Result<(mitcad_model::sketch::point_file::PointFile, String), ApiError> {
    use mitcad_model::sketch::point_file;
    match (path, text) {
        (Some(path), None) => {
            let file = mitcad_model::reader_guard::catch_panic(
                path,
                || {
                    let bytes =
                        std::fs::read(path).map_err(|e| ApiError(format!("{path}: {e}")))?;
                    point_file::read(&String::from_utf8_lossy(&bytes))
                        .map_err(|e| ApiError(format!("{path}: {e}")))
                },
                ApiError,
            )?;
            let name = std::path::Path::new(path)
                .file_name()
                .map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned());
            Ok((file, name))
        }
        (None, Some(text)) => point_file::read(text)
            .map(|file| (file, "Points".to_owned()))
            .map_err(ApiError),
        _ => Err(ApiError(
            "give the points' file as path or their text as text, one of the two".to_owned(),
        )),
    }
}

/// The `points_info` query (mitcad#2232): what the Insert Points dialog
/// shows of a point file: its points, its name, whether it is an airfoil
/// and in which layout, its extent, and whether its first and last points
/// coincide.
pub(super) fn points_info_json(path: &str) -> Result<Value, ApiError> {
    use mitcad_model::sketch::point_file::SAME_POINT;
    let (file, _) = read_point_file(Some(path), None)?;
    let extent = |axis: usize| {
        let values = file.points.iter().map(|p| p[axis]);
        [
            values.clone().fold(f64::INFINITY, f64::min),
            values.fold(f64::NEG_INFINITY, f64::max),
        ]
    };
    let (first, last) = (file.points[0], file.points[file.points.len() - 1]);
    Ok(json!({
        "points": file.points.len(),
        "name": file.name,
        "airfoil": file.airfoil.is_some(),
        "layout": file.airfoil.as_ref().map(|a| a.layout.name()),
        "profile_points": file.airfoil.as_ref().map(|a| a.profile.len()),
        "not_airfoil": (!file.not_airfoil.is_empty()).then_some(&file.not_airfoil),
        "x": extent(0),
        "y": extent(1),
        "closed": (first[0] - last[0]).hypot(first[1] - last[1]) <= SAME_POINT,
        "decimals": file.decimals,
        "warnings": file.warnings,
    }))
}

/// The `dxf_info` query (P9): what the Insert DXF dialog offers, its
/// unit, its layers and where its entities lie.
pub(super) fn dxf_info_json(path: &str) -> Result<Value, ApiError> {
    let drawing = read_dxf(path)?;
    let unit = match drawing.units {
        mitcad_dxf::Units::Unitless => Value::Null,
        units => json!(dxf_unit_name(units)),
    };
    let bounds_json = |bounds: Option<(mitcad_dxf::Point2, mitcad_dxf::Point2)>| {
        bounds.map(|(min, max)| json!({"min": [min.x, min.y], "max": [max.x, max.y]}))
    };
    let layers: Vec<Value> = drawing
        .used_layers()
        .into_iter()
        .map(|(name, entities)| {
            let layer = drawing.layer(&name);
            let bounds = bounds_json(drawing.layer_bounds(&name));
            json!({"name": name, "entities": entities,
                   "visible": layer.is_none_or(|l| l.visible && !l.frozen),
                   "bounds": bounds})
        })
        .collect();
    let mut value = json!({
        "unit": unit,
        "unit_mm": drawing.units.millimeters(),
        "entities": drawing.entities.len(),
        "layers": layers,
    });
    if let Some(bounds) = bounds_json(drawing.bounds()) {
        value["bounds"] = bounds;
    }
    Ok(value)
}

/// The short name of a drawing unit: `mm`, `in`, ..., or its `$INSUNITS`
/// code for the rarer ones.
fn dxf_unit_name(units: mitcad_dxf::Units) -> String {
    use mitcad_dxf::Units;
    match units {
        Units::Millimeters => "mm".to_owned(),
        Units::Centimeters => "cm".to_owned(),
        Units::Meters => "m".to_owned(),
        Units::Inches => "in".to_owned(),
        Units::Feet => "ft".to_owned(),
        Units::Microns => "um".to_owned(),
        // The other units a MitCad design can be in (mitcad#1408).
        Units::Kilometers => "km".to_owned(),
        Units::Yards => "yd".to_owned(),
        Units::Miles => "mi".to_owned(),
        Units::Mils => "mil".to_owned(),
        other => format!("$INSUNITS {}", other.code()),
    }
}

/// A unit for a DXF drawing that names none.
pub(super) fn dxf_unit(unit: Option<&str>) -> Result<mitcad_dxf::Units, ApiError> {
    use mitcad_dxf::Units;
    Ok(match unit.unwrap_or("mm") {
        "mm" => Units::Millimeters,
        "cm" => Units::Centimeters,
        "m" => Units::Meters,
        "in" => Units::Inches,
        "ft" => Units::Feet,
        other => {
            return Err(ApiError(format!(
                "unknown drawing unit “{other}” (mm, cm, m, in, ft)"
            )));
        }
    })
}

/// `sketch.project`'s `source`: model geometry by its topological name,
/// or another sketch's geometry (mitcad#904): `{"sketch": "F5", "curve":
/// "c3"}`, `{"sketch": "F5", "point": "p2"}`, or `{"sketch": "F5"}` for
/// every curve of the sketch.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum ProjectSource {
    Topo(TopoName),
    Sketch {
        sketch: FeatureUid,
        entity: Option<Ref>,
    },
    /// The curve of an Intersection Curve (mitcad#1405): `{"feature": "F5"}`.
    Curve(FeatureUid),
    /// A construction plane, axis or point (mitcad#3238): `{"datum": "F5"}`
    /// or an origin datum, `{"datum": "xy"}`.
    Datum(mitcad_model::sketch::datum_project::DatumSource),
    /// An open edge of a surface body (mitcad#4138): `{"body": "F2.b0",
    /// "free_edges": {"opening": {...}, "at": [[x, y, z]]}}`, the body
    /// there or as the command's `body`.
    FreeEdge {
        body: Option<BodyUid>,
        free: mitcad_model::sketch::free_edge_source::FreeEdgeSource,
    },
}

impl<'de> Deserialize<'de> for ProjectSource {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error as _;
        match Value::deserialize(d)? {
            Value::String(text) => text
                .parse::<TopoName>()
                .map(Self::Topo)
                .map_err(D::Error::custom),
            // An open edge of a surface body (mitcad#4138).
            Value::Object(mut map)
                if map.contains_key("free_edges")
                    && map.keys().all(|k| k == "free_edges" || k == "body") =>
            {
                let body = match map.remove("body") {
                    Some(Value::String(text)) => {
                        Some(text.parse::<BodyUid>().map_err(D::Error::custom)?)
                    }
                    None => None,
                    Some(_) => {
                        return Err(D::Error::custom("\"body\" is a body's uid like \"F2.b0\""));
                    }
                };
                let free = mitcad_model::sketch::free_edge_source::FreeEdgeSource::from_value(
                    map.remove("free_edges").unwrap_or_default(),
                )
                .map_err(D::Error::custom)?;
                Ok(Self::FreeEdge { body, free })
            }
            Value::Object(map) if map.len() == 1 && map.contains_key("sketch") => {
                let sketch: FeatureUid = map["sketch"]
                    .as_str()
                    .ok_or_else(|| D::Error::custom("\"sketch\" is a sketch's uid like \"F5\""))?
                    .parse()
                    .map_err(D::Error::custom)?;
                Ok(Self::Sketch {
                    sketch,
                    entity: None,
                })
            }
            // An Intersection Curve's curve (mitcad#1405).
            Value::Object(map) if map.len() == 1 && map.contains_key("feature") => {
                let feature: FeatureUid = map["feature"]
                    .as_str()
                    .ok_or_else(|| D::Error::custom("\"feature\" is a feature's uid like \"F5\""))?
                    .parse()
                    .map_err(D::Error::custom)?;
                Ok(Self::Curve(feature))
            }
            // A construction plane, axis or point (mitcad#3238).
            Value::Object(map) if map.len() == 1 && map.contains_key("datum") => map["datum"]
                .as_str()
                .and_then(mitcad_model::sketch::datum_project::DatumSource::parse)
                .map(Self::Datum)
                .ok_or_else(|| {
                    D::Error::custom(
                        "\"datum\" is a construction feature's uid like \"F5\" or an origin \
                         datum like \"xy\"",
                    )
                }),
            other => mitcad_model::sketch::SketchEntityRef::from_json(&other)
                .map(|e| Self::Sketch {
                    sketch: e.sketch,
                    entity: Some(e.entity),
                })
                .map_err(D::Error::custom),
        }
    }
}

/// The corners of an offset made by constraints (mitcad#1774): where the
/// results cross (Sharp), or an arc about the source's corner at each corner
/// where two curves meet at an angle (lines or arcs, mitcad#1786) that the
/// chain turns away from the offset at (Round).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum OffsetCorners {
    #[default]
    Sharp,
    Round,
}

impl OffsetCorners {
    fn round(self) -> bool {
        self == Self::Round
    }
}

/// Where an offset runs from its source (mitcad#3215): to the side its
/// distance's sign picks (One Side), and to the other side as well, by a
/// distance of its own (Two Sides) or by the same one (Symmetric).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum OffsetDirection {
    #[default]
    OneSide,
    TwoSides,
    Symmetric,
}

impl OffsetDirection {
    fn sides(self) -> mitcad_model::sketch::offset::OffsetSides {
        use mitcad_model::sketch::offset::OffsetSides;
        match self {
            Self::OneSide => OffsetSides::OneSide,
            Self::TwoSides => OffsetSides::TwoSides,
            Self::Symmetric => OffsetSides::Symmetric,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rotation {
    /// The pivot; left out, the middle of the entities (mitcad#1563).
    #[serde(default)]
    center: Option<Value>,
    angle: f64,
}

fn yes() -> bool {
    true
}

fn full_turn() -> ValueInput {
    ValueInput::Number(std::f64::consts::TAU)
}

/// A pattern count: `n` or `[n1, n2]`.
fn pattern_count(value: &Value) -> Result<[u32; 2], String> {
    let count = |v: &Value| {
        v.as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| "a count is a whole number, or [n1, n2]".to_owned())
    };
    match value {
        Value::Array(items) if items.len() == 2 => Ok([count(&items[0])?, count(&items[1])?]),
        other => Ok([count(other)?, 1]),
    }
}

/// `sketch.edit_pattern`'s `symmetric` (mitcad#2693): `true` or `false`
/// (a circular pattern's, the first direction's), or `[bool, bool]`.
fn pattern_symmetric(value: &Value) -> Result<[bool; 2], String> {
    let flag = |v: &Value| {
        v.as_bool()
            .ok_or_else(|| "symmetric is true or false, or [bool, bool]".to_owned())
    };
    match value {
        Value::Array(items) if items.len() == 2 => Ok([flag(&items[0])?, flag(&items[1])?]),
        other => Ok([flag(other)?, false]),
    }
}

fn x_axis() -> [f64; 2] {
    [1.0, 0.0]
}

/// Lists of curve ids: `["c1", "c2"]`.
mod curves {
    use serde::Deserialize;

    use mitcad_model::ids::EntityUid;

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<EntityUid>, D::Error> {
        Vec::<String>::deserialize(d)?
            .iter()
            .map(|n| EntityUid::parse_curve(n).map_err(serde::de::Error::custom))
            .collect()
    }
}

mod curves_opt {
    use mitcad_model::ids::EntityUid;

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        d: D,
    ) -> Result<Option<Vec<EntityUid>>, D::Error> {
        super::curves::deserialize(d).map(Some)
    }
}

/// An optional list of pairs of curve ids: `[["c3", "c4"]]` (Sketch
/// Chamfer's `flip`, mitcad#3942).
mod curve_pairs_opt {
    use serde::Deserialize;

    use mitcad_model::ids::EntityUid;

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        d: D,
    ) -> Result<Option<Vec<(EntityUid, EntityUid)>>, D::Error> {
        let parse = |n: &str| EntityUid::parse_curve(n).map_err(serde::de::Error::custom);
        Vec::<[String; 2]>::deserialize(d)?
            .iter()
            .map(|[a, b]| Ok((parse(a)?, parse(b)?)))
            .collect::<Result<Vec<_>, _>>()
            .map(Some)
    }
}

/// An optional list of point ids: `["p3", "p4"]`.
mod points_opt {
    use serde::Deserialize;

    use mitcad_model::ids::EntityUid;
    use mitcad_model::sketch::internal::point_serde;

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        d: D,
    ) -> Result<Option<Vec<EntityUid>>, D::Error> {
        Vec::<String>::deserialize(d)?
            .iter()
            .map(|n| point_serde::parse(n).map_err(serde::de::Error::custom))
            .collect::<Result<Vec<_>, _>>()
            .map(Some)
    }
}

fn point(value: &Value) -> Result<PointInput, String> {
    point_input(value)
}

/// Whether a position has a coordinate written as text (an expression,
/// mitcad#1897).
fn written_as_text(value: &Value) -> bool {
    value
        .as_array()
        .is_some_and(|xy| xy.iter().any(Value::is_string))
}

/// A pattern's centre written with an expression, its number coordinates
/// written as lengths in millimetres too (mitcad#1912): the new centre
/// point is held by dimensions in both coordinates, where a centre given
/// by numbers is fixed.
fn held_whole(value: &Value) -> Value {
    match value {
        Value::Array(xy) => Value::Array(
            xy.iter()
                .map(|v| match v.as_f64() {
                    Some(mm) => json!(format!("{mm} mm")),
                    None => v.clone(),
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

/// `sketch.add_constraint`'s edit, also for its `check` (mitcad#2184):
/// with `auto` only when safe (mitcad#1024); else a coincident of two
/// curve ends joins them (mitcad#260) and an older constraint the new one
/// makes redundant goes in its favour (mitcad#287). `joined` takes the
/// answer's `merged` and `implied_removed`.
fn add_constraint_edit(
    edit: &mut SketchEdit<'_>,
    constraint: ConstraintKind,
    auto: bool,
    near: Option<[f64; 2]>,
    joined: &mut Option<Value>,
) -> Result<(), String> {
    // Where a Perpendicular with a spline was picked (mitcad#3946): the
    // place on the spline it keeps its contact by.
    let constraint = match near {
        Some(near) => edit.picked_place(constraint, near),
        None => constraint,
    };
    if auto {
        // Added automatically by a drawing tool, only when safe
        // (mitcad#1024): nothing else changes.
        edit.add_constraint_if_safe(constraint)?;
        return Ok(());
    }
    let solved_before = edit.solved().ok();
    // Two curve ends made coincident become one point (mitcad#260).
    let merge = edit.coincident_merge(&constraint);
    let id = edit.add_constraint(constraint);
    // A curve of a kind it does not take is refused in words before the
    // solve (mitcad#2114).
    edit.def.check_new_constraint(id)?;
    // A point put on a circle, an arc or an ellipse goes to the place on it
    // nearest where it stood, the curve held still (mitcad#4497).
    if let Some(solved) = &solved_before {
        edit.place_on_round(id, solved);
        // A handle related to other geometry goes to it, not the geometry
        // to the handle (mitcad#6707).
        edit.place_handle(id);
    }
    let before = solved_before.map(|s| {
        // With the freedom the tangent of a handle named first gives.
        let freed = edit.freed_by(id, &s);
        let mut status = s.status;
        status.dof += freed;
        status
    });
    if let Some((keep, drop)) = merge {
        edit.merge_coincident(id, keep, drop)?;
        *joined = Some(json!({
            "merged": {"kept": Ref::Point(keep), "removed": Ref::Point(drop)}
        }));
    }
    if let Some(before) = before {
        // A Symmetry of circles or arcs whose radii are fixed already
        // mirrors their positions only (mitcad#865).
        edit.fit_symmetric(id, &before);
        // An older constraint the new one makes redundant goes in its
        // favour (mitcad#287).
        let implied = edit.drop_implied(id, &before);
        if !implied.is_empty() {
            let list: Vec<Value> = implied
                .iter()
                .map(|c| {
                    json!({"constraint": c.id.to_string(),
                           "type": c.kind.type_name()})
                })
                .collect();
            joined.get_or_insert_with(|| json!({}))["implied_removed"] = json!(list);
        }
        edit.require_needed(Freedom::of(&before))?;
    }
    Ok(())
}

/// A circular pattern's new centre point no longer fixed: the dimensions
/// of its coordinates written as expressions hold it (mitcad#1912).
fn free_center(edit: &mut SketchEdit<'_>, pattern: ConstraintUid) {
    let center = edit.def.patterns.iter().find_map(|p| match &p.kind {
        PatternKind::Circular { center, .. } if p.id == pattern => Some(*center),
        _ => None,
    });
    if let Some(entity) = center.and_then(|c| edit.def.entity_mut(c)) {
        entity.fixed = false;
    }
}

/// A command's `inputs` (mitcad#1897): each point input field with the
/// point it became (`null` where the command made none), a list field
/// (a spline's `points`) as a list in its order.
fn input_points_json(inputs: &InputPoints) -> Value {
    let mut fields = serde_json::Map::new();
    for input in &inputs.points {
        let point = match input.point {
            Some(p) => json!(Ref::Point(p).to_string()),
            None => Value::Null,
        };
        match input.index {
            None => {
                fields.insert(input.field.clone(), point);
            }
            Some(i) => {
                let list = fields
                    .entry(input.field.clone())
                    .or_insert_with(|| json!([]));
                if let Value::Array(list) = list {
                    if list.len() <= i {
                        list.resize(i + 1, Value::Null);
                    }
                    list[i] = point;
                }
            }
        }
    }
    Value::Object(fields)
}

/// Where a point input is: its position, or where the existing point is.
fn place_of(edit: &SketchEdit<'_>, value: &Value) -> Result<[f64; 2], String> {
    match point(value)? {
        PointInput::At(at) => Ok(at),
        PointInput::Existing(p) => edit.at(p),
    }
}

/// Mirror's line (mitcad#876): a line `c4`, or the sketch's own axis
/// `"x"` or `"y"`, made (with the origin point) in the edit when the
/// sketch has none, as `sketch.axis` makes it.
fn mirror_axis(edit: &mut SketchEdit<'_>, axis: &str) -> Result<EntityUid, String> {
    use mitcad_model::sketch::SketchAxis;
    match axis {
        "x" => Ok(edit.axis(SketchAxis::X)),
        "y" => Ok(edit.axis(SketchAxis::Y)),
        _ => EntityUid::parse_curve(axis)
            .map_err(|_| format!("invalid mirror line “{axis}” (expected c<number>, x or y)")),
    }
}

/// The copies a pattern made of its listed entities, instance by instance.
fn pattern_made(def: &SketchDef, id: ConstraintUid) -> Vec<String> {
    def.patterns
        .iter()
        .find(|p| p.id == id)
        .map(|p| {
            p.copies
                .iter()
                .flat_map(|c| {
                    p.entities
                        .iter()
                        .filter_map(|r| c.entities.get(r).map(ToString::to_string))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// What an equation curve made or edited is (mitcad#2237): the curve, its
/// points in order, how many, whether it closed, and the largest deviation
/// of the spline from the formulas, mm.
fn equation_made_json(made: &EquationMade) -> Value {
    let points: Vec<String> = made
        .points
        .iter()
        .map(|p| Ref::Point(*p).to_string())
        .collect();
    json!({
        "curve": Ref::Curve(made.curve),
        "points": points,
        "point_count": made.points.len(),
        "closed": made.closed,
        "deviation": made.deviation,
        "capped": made.capped,
    })
}

/// What a separated joint is (mitcad#5551), the answer's `separated`: the
/// point, the curves freed with their new points, the Coincident
/// constraints removed, and the constraints and dimensions that went with
/// a freed curve's end or stayed on the point.
fn separation_json(s: &mitcad_model::sketch::separate::Separation) -> Value {
    let ids =
        |ids: &[ConstraintUid]| -> Vec<String> { ids.iter().map(ToString::to_string).collect() };
    json!({
        "point": Ref::Point(s.point),
        "freed": s
            .freed
            .iter()
            .map(|(c, p)| json!({"curve": Ref::Curve(*c), "point": Ref::Point(*p)}))
            .collect::<Vec<_>>(),
        "released": ids(&s.released),
        "moved": ids(&s.moved),
        "stayed": ids(&s.stayed),
    })
}

/// The change a sketch edit makes, as its refusal for conflicting
/// constraints names it ("the fillet can't hold with other constraints of
/// the sketch (in conflict: 1)", mitcad#1566, #3159).
fn refused_change(command: &SketchCommand) -> mitcad_model::sketch::conflict::Change {
    use SketchCommand as C;
    use mitcad_model::sketch::conflict::Change as Ch;
    match command {
        C::Fillet { .. } => Ch::Fillet,
        C::Chamfer { .. } => Ch::Chamfer,
        C::Trim { .. } => Ch::Trim,
        C::Extend { .. } | C::ExtendToMeet { .. } => Ch::Extension,
        C::Break { .. } => Ch::Split,
        C::Offset { .. } | C::EditOffset { .. } => Ch::Offset,
        C::Mirror { .. } => Ch::Mirror,
        C::CircularPattern { .. } | C::RectangularPattern { .. } | C::EditPattern { .. } => {
            Ch::Pattern
        }
        C::AddConstraint { .. } => Ch::NewConstraint,
        C::AddDimension { .. } => Ch::NewDimension,
        C::SetDimension { .. } => Ch::NewValue,
        C::SetDriven { .. } => Ch::DrivingDimension,
        C::AddEqualSpacing { .. } | C::EditEqualSpacing { .. } => Ch::EqualSpacing,
        C::SetFixed { .. } => Ch::Fix,
        C::SetActive { .. } => Ch::Activated,
        C::Move { .. } => Ch::Move,
        C::Scale { .. } => Ch::Scale,
        C::BlendCurve { .. } => Ch::BlendCurve,
        C::EquationCurve { .. } | C::EditEquationCurve { .. } => Ch::EquationCurve,
        C::Airfoil { .. } | C::EditAirfoil { .. } => Ch::Airfoil,
        C::SetSplineTangent { .. } => Ch::Tangent,
        _ => Ch::Other,
    }
}

/// Sketch Scale's objects (mitcad#2109): the points and curves, and the
/// texts, of `entities`; without them, every point, curve and text of the
/// sketch's own (not projected).
fn scale_objects(
    edit: &SketchEdit<'_>,
    entities: Option<Vec<String>>,
) -> Result<(Vec<Ref>, Vec<EntityUid>), String> {
    let Some(entities) = entities else {
        let own = edit
            .def
            .entities
            .iter()
            .filter(|e| !e.reference && e.axis.is_none())
            .map(|e| e.as_ref())
            .collect();
        return Ok((own, edit.def.texts.iter().map(|t| t.id).collect()));
    };
    if entities.is_empty() {
        return Err("\"entities\" is empty: give the points, curves and texts to scale".to_owned());
    }
    let mut refs = Vec::new();
    let mut texts = Vec::new();
    for e in &entities {
        match e.parse::<Item>()? {
            Item::Entity(r) => refs.push(r),
            Item::Text(t) => texts.push(t),
            Item::Constraint(k) => {
                return Err(format!(
                    "{k} is a constraint or a dimension: give the points, curves and texts to \
                     scale"
                ));
            }
        }
    }
    Ok((refs, texts))
}

fn need<T>(value: Option<T>, field: &str, mode: &str) -> Result<T, String> {
    value.ok_or_else(|| format!("\"{mode}\" needs \"{field}\""))
}

fn names<T: ToString>(items: &[T]) -> Value {
    json!(items.iter().map(ToString::to_string).collect::<Vec<_>>())
}

fn item(item: &SolverItem) -> String {
    match item {
        SolverItem::Constraint(id) => id.to_string(),
        SolverItem::Fixed(entity) => entity.to_string(),
    }
}

pub(super) fn status_json(status: &SketchStatus, def: &SketchDef) -> Value {
    let refs: Vec<String> = status
        .fully_constrained
        .iter()
        .filter_map(|uid| def.entity(*uid).map(|e| e.as_ref().to_string()))
        .collect();
    let mut value = json!({
        "dof": status.dof,
        "fully_constrained": refs,
        "redundant": status.redundant.iter().map(item).collect::<Vec<_>>(),
        "conflicts": status.conflicts.iter()
            .map(|set| set.iter().map(item).collect::<Vec<_>>())
            .collect::<Vec<_>>(),
    });
    // Only when something collapsed (mitcad#365): the status stays as it was.
    if !status.degenerate.is_empty() {
        value["degenerate"] = degenerate_ids(status);
    }
    // Only when a line distance is between lines that are not parallel
    // (mitcad#1774).
    if !status.not_parallel.is_empty() {
        value["not_parallel"] = not_parallel_ids(status);
    }
    value
}

/// The line distances between lines that are not parallel (mitcad#1774) as
/// the JSON list of their ids.
pub(super) fn not_parallel_ids(status: &SketchStatus) -> Value {
    json!(
        status
            .not_parallel
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    )
}

/// A sketch command's result with what a person reads of its warnings and
/// notes (mitcad#1612, `docs/ui-conventions.md` "What a message says"):
/// `warnings` and `notes` keep the agents' texts, with the sketch's ids
/// and the names of what it projects; `warning_messages` and
/// `note_messages` beside them say the same in plain words
/// ([`notice::user_message`]), which the application shows.
pub(super) fn with_shown_texts(mut value: Value) -> Value {
    if !value.is_object() {
        return value;
    }
    for (key, shown) in [("warnings", "warning_messages"), ("notes", "note_messages")] {
        let Some(texts) = value[key].as_array() else {
            continue;
        };
        let errors: Vec<notice::FeatureError> = texts
            .iter()
            .filter_map(Value::as_str)
            .map(notice::FeatureError::from_text)
            .collect();
        value[key] = json!(errors.iter().map(|e| e.agent_text()).collect::<Vec<_>>());
        value[shown] = json!(
            errors
                .iter()
                .map(|e| e.message.as_str())
                .collect::<Vec<_>>()
        );
    }
    value
}

/// The kind of the work step a `sketch.*` command records (mitcad#1750):
/// its name without `sketch.` (`rectangle`, `project`, `fillet`), and
/// `intersect` for a `sketch.project` with `section`.
pub(super) fn step_kind(command: &Value) -> Option<String> {
    let name = command["cmd"].as_str()?.strip_prefix("sketch.")?;
    if name == "project" && command["section"].as_bool() == Some(true) {
        return Some("intersect".to_owned());
    }
    // Split at Point (mitcad#2108) is a step of its own.
    if name == "break" && command["mode"].as_str() == Some("point") {
        return Some("split".to_owned());
    }
    Some(name.to_owned())
}

/// The curves a `sketch.*` command changes that its work step names as
/// `changed` (mitcad#1750): a `sketch.trim`'s or `sketch.extend`'s
/// `curve`, a `sketch.extend_to_meet`'s `a` and `b` (mitcad#2178), a
/// `sketch.edit_equation_curve`'s `curve` (mitcad#2237). They stay with
/// the step that made them.
pub(super) fn step_changes(command: &Value) -> Vec<EntityUid> {
    let name = command["cmd"].as_str().unwrap_or_default();
    // Extend to Meet (mitcad#2178) changes both its curves.
    if name == "sketch.extend_to_meet" {
        return ["a", "b"]
            .iter()
            .filter_map(|key| command[*key].as_str())
            .filter_map(|curve| EntityUid::parse_curve(curve).ok())
            .collect();
    }
    // Remove Point on a spline (mitcad#2326) makes nothing: the spline it
    // changes is its step's item.
    if name != "sketch.trim"
        && name != "sketch.extend"
        && name != "sketch.break"
        && name != "sketch.edit_equation_curve"
        && name != "sketch.remove_spline_point"
        && name != "sketch.set_spline_tangent"
        && name != "sketch.simplify_spline"
    {
        return Vec::new();
    }
    command["curve"]
        .as_str()
        .and_then(|curve| EntityUid::parse_curve(curve).ok())
        .into_iter()
        .collect()
}

/// A sketch command's answer with the work step its edits recorded
/// (mitcad#1750): `"step": "s3"`.
pub(super) fn with_step(mut answer: Value, step: Option<(FeatureUid, u32)>) -> Value {
    if let Some((_, id)) = step
        && answer.is_object()
    {
        answer["step"] = json!(format!("s{id}"));
    }
    answer
}

/// The result of an edit: what it made and the sketch's status.
pub(super) fn report_json(report: &EditReport, def: Option<&SketchDef>) -> Value {
    let texts: Vec<String> = report.texts.iter().map(|t| format!("t{}", t.0)).collect();
    let mut value = json!({
        "entities": names(&report.entities),
        "constraints": names(&report.constraints),
        "dimensions": names(&report.dimensions),
        "parameters": report.parameters,
    });
    if !texts.is_empty() {
        value["texts"] = json!(texts);
    }
    if !report.removed.is_empty() {
        value["removed"] = json!(report.removed);
    }
    if !report.warnings.is_empty() {
        value["warnings"] = json!(report.warnings);
    }
    if !report.notes.is_empty() {
        value["notes"] = json!(report.notes);
    }
    // The sketch's entities a projection used instead of new ones
    // (mitcad#3836): Project's picks keep them when another is taken back.
    if !report.reused.is_empty() {
        value["reused"] = names(&report.reused);
    }
    // Own parameters kept as user parameters (mitcad#1535).
    if !report.kept.is_empty() {
        let kept: Vec<Value> = report
            .kept
            .iter()
            .map(|k| {
                json!({"name": k.name, "dimension": k.dimension.to_string(),
                       "parameter": k.parameter})
            })
            .collect();
        value["user_parameters"] = json!(kept);
    }
    if let Some(def) = def {
        value["status"] = status_json(&report.status, def);
    }
    value
}

pub(super) fn curve_json(curve: &Curve2) -> Value {
    match curve {
        Curve2::Line { a, b } => json!({"start": a, "end": b}),
        Curve2::Circle { center, radius, .. } => json!({"center": center, "radius": radius}),
        Curve2::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let (a, b) = curve.ends().expect("an arc has ends");
            json!({"center": center, "radius": radius, "start_angle": start, "end_angle": end,
                   "start": a, "end": b})
        }
        Curve2::Ellipse {
            center,
            major,
            minor,
            rotation,
        } => json!({"center": center, "major_radius": major, "minor_radius": minor,
                    "rotation": rotation}),
        Curve2::EllipticalArc {
            center,
            major,
            minor,
            rotation,
            start,
            end,
        } => {
            let (a, b) = curve.ends().expect("an arc has ends");
            json!({"center": center, "major_radius": major, "minor_radius": minor,
                   "rotation": rotation, "start_angle": start, "end_angle": end,
                   "start": a, "end": b})
        }
        Curve2::Nurbs(n) => json!({"degree": n.degree, "control": n.control,
                                   "weights": n.weights, "knots": n.knots}),
    }
}

/// The document's methods of this module used across the api, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(crate) trait SketchOps<K: Kernel> {
    fn run_sketch_command(&mut self, command: SketchCommand) -> Result<Value, ApiError>;

    /// The `sketch` query's text: the last answer while nothing it is made
    /// from changed (mitcad#679, [`Document::known_sketch_answer`]), else
    /// made and kept.
    fn sketch_answer(&self, uid: FeatureUid) -> Result<String, ApiError>;

    /// The `plane_geometry` query: the visible bodies' edges and vertices
    /// in the sketch's plane, in sketch coordinates, each with the `source`,
    /// `body` and `occurrence` that `sketch.project` takes; with
    /// `out_of_plane` the others too, projected, with `in_plane`, `path`
    /// and `height` (mitcad#866). With `section` instead the curves where
    /// the plane cuts those bodies, each with its face as `source` and
    /// `"section": true` (mitcad#2324).
    fn plane_geometry_json(
        &self,
        sketch: FeatureUid,
        out_of_plane: bool,
        section: bool,
    ) -> Result<Value, ApiError>;

    /// The `plane_geometry_key` query (mitcad#1646): `{"key": "<hex>"}`,
    /// the same while the `plane_geometry` answer of the sketch (in the
    /// plane and out of it) stays the same.
    fn plane_geometry_key_json(&self, sketch: FeatureUid) -> Result<Value, ApiError>;
}

impl<K: Kernel> SketchOps<K> for Document<K> {
    fn run_sketch_command(&mut self, command: SketchCommand) -> Result<Value, ApiError> {
        Ok(match command {
            SketchCommand::Create {
                plane,
                frame,
                name,
                occurrence,
                context,
                upright,
                project_face,
                project_face_construction,
                origin,
            } => {
                let plane_link = match &occurrence {
                    Some(path) => mitcad_model::internal::links::link_for(
                        self.assembly(),
                        self.active_component(),
                        &path.0,
                        context.as_ref().map(|c| &c.0[..]),
                    )
                    .map_err(|e| ApiError(format!("plane: {e}")))?,
                    None => None,
                };
                // A sketch on a curved face lies in its developed
                // coordinates, upright on the face already (mitcad#1768).
                // A coordinate system or a joint origin keeps its own X and
                // Y (mitcad#5469).
                let upright = upright
                    && frame.is_none()
                    && !plane.is_developed()
                    && !keeps_its_frame(self, &plane);
                let def = SketchDef {
                    plane_link,
                    frame: frame.map(Box::new),
                    origin: origin.map(Box::new),
                    ..SketchDef::new(plane)
                };
                let depth = self.undo_depth();
                let face = match (&def.plane, project_face) {
                    (SketchPlane::Face { face, body, .. }, true) => Some((face.clone(), *body)),
                    _ => None,
                };
                let added = self.add_feature(&FeatureDef::Sketch(def.clone()), name.as_deref())?;
                if upright {
                    self.stand_upright(added.uid, def, &occurrence, &context, depth, &added.name)?;
                }
                let mut value = json!({"uid": added.uid, "name": added.name});
                if let Some((face, body)) = face {
                    self.project_plane_face(
                        added.uid,
                        &face,
                        body,
                        &occurrence,
                        &context,
                        project_face_construction,
                        &mut value,
                    );
                    self.merge_undo(depth, &format!("Add {}", added.name));
                }
                value
            }
            SketchCommand::AddRectangle {
                sketch,
                corner,
                width,
                height,
            } => {
                let added = self.add_rectangle(sketch, corner, &width, &height)?;
                shape_added(&added, self.sketch_def(sketch))
            }
            SketchCommand::AddCircle {
                sketch,
                center,
                diameter,
            } => {
                let added = self.add_circle(sketch, center, &diameter)?;
                shape_added(&added, self.sketch_def(sketch))
            }
            SketchCommand::Project {
                sketch,
                source,
                body,
                linked,
                occurrence,
                context,
                section,
                construction,
                assembly_link,
                position,
                keep_source,
                unlink_if_moved,
            } => {
                // Link to Assembly is a linked projection kept linked to the
                // assembly's file (mitcad#3496).
                let linked = linked || assembly_link;
                let occurrence = occurrence.as_ref().map(|o| &o.0[..]);
                let context = context.as_ref().map(|c| &c.0[..]);
                // In a saved assembly Position (mitcad#3395): an edge, a
                // face or a vertex of another component's body, or the
                // section of one, always linked.
                if let Some(position) = position {
                    if assembly_link {
                        return Err(ApiError(
                            "sketch.project takes a position or assembly_link, not both".to_owned(),
                        ));
                    }
                    let topo = match &source {
                        Some(ProjectSource::Topo(name)) => Some(name),
                        None if section || body.is_some() => None,
                        _ => {
                            return Err(ApiError(
                                "only an edge, a face or a vertex of another component's body, or \
                                 the whole body, can be projected in a saved position"
                                    .to_owned(),
                            ));
                        }
                    };
                    let report = self.project_in_position(
                        sketch,
                        topo,
                        body,
                        occurrence,
                        context,
                        section,
                        construction,
                        &position,
                    )?;
                    return Ok(report_json(&report, self.sketch_def(sketch)));
                }
                let topo = match &source {
                    Some(ProjectSource::Topo(name)) => Some(name),
                    _ => None,
                };
                // The sources that take no body, and a projection without
                // a source and a body, refused before anything is projected.
                if body.is_some() {
                    match &source {
                        Some(ProjectSource::Curve(_)) => {
                            return Err(ApiError(
                                "sketch.project of an intersection curve takes no body".to_owned(),
                            ));
                        }
                        Some(ProjectSource::Datum(_)) => {
                            return Err(ApiError(
                                "sketch.project of a construction plane, axis or point takes no \
                                 body"
                                    .to_owned(),
                            ));
                        }
                        Some(ProjectSource::Sketch { .. }) => {
                            return Err(ApiError(
                                "sketch.project of a sketch's geometry takes no body".to_owned(),
                            ));
                        }
                        Some(ProjectSource::FreeEdge {
                            body: Some(own), ..
                        }) if Some(*own) != body => {
                            return Err(ApiError(
                                "sketch.project of an open edge names its body once: the \
                                 source's body and the command's are not the same"
                                    .to_owned(),
                            ));
                        }
                        Some(ProjectSource::Topo(_) | ProjectSource::FreeEdge { .. }) | None => {}
                    }
                }
                if source.is_none() && !section && body.is_none() {
                    return Err(ApiError(
                        "sketch.project needs a source, or a body to project whole".to_owned(),
                    ));
                }
                // An open edge of a surface body (mitcad#4138): Project only,
                // of the body named in the source or by the command.
                let free_edge = match &source {
                    Some(ProjectSource::FreeEdge { body: own, free }) => {
                        if section {
                            return Err(ApiError(
                                "sketch.project of an open edge of a surface projects it; a \
                                 section of it is not made"
                                    .to_owned(),
                            ));
                        }
                        let Some(owner) = own.or(body) else {
                            return Err(ApiError(
                                "sketch.project of an open edge needs its body, \"body\": \
                                 \"F2.b0\""
                                    .to_owned(),
                            ));
                        };
                        Some((owner, free.clone()))
                    }
                    _ => None,
                };
                let project = |doc: &mut Document<K>| match (&source, section) {
                    (Some(ProjectSource::FreeEdge { .. }), _) => match &free_edge {
                        Some((owner, free)) => doc.project_free_edge(
                            sketch,
                            *owner,
                            free,
                            linked,
                            occurrence,
                            context,
                            construction,
                        ),
                        None => Err(mitcad_model::ModelError::Invalid(
                            "sketch.project of an open edge needs its body".to_owned(),
                        )),
                    },
                    // An Intersection Curve's curve (mitcad#1405); as a section,
                    // where the plane crosses it. Another component's through
                    // the occurrence that shows it (mitcad#1417).
                    (Some(ProjectSource::Curve(from)), _) => doc.project_feature_curve(
                        sketch,
                        *from,
                        linked,
                        section,
                        occurrence,
                        context,
                        construction,
                    ),
                    // A construction plane, axis or point (mitcad#3238):
                    // Project of a point or an axis, Intersect of a plane
                    // or an axis.
                    (Some(ProjectSource::Datum(datum)), _) => doc.project_datum(
                        sketch,
                        *datum,
                        linked,
                        section,
                        occurrence,
                        context,
                        construction,
                    ),
                    // Another sketch's geometry (mitcad#904); as a section,
                    // where the plane crosses it (mitcad#998).
                    (
                        Some(ProjectSource::Sketch {
                            sketch: from,
                            entity,
                        }),
                        _,
                    ) => {
                        let entities = entity.map(|e| vec![e]);
                        doc.project_sketch_geometry(
                            sketch,
                            *from,
                            entities.as_deref(),
                            linked,
                            occurrence,
                            context,
                            section,
                            construction,
                        )
                    }
                    (_, true) => doc.section_from(
                        sketch,
                        topo,
                        body,
                        linked,
                        occurrence,
                        context,
                        construction,
                    ),
                    (Some(ProjectSource::Topo(source)), false) => doc.project_from(
                        sketch,
                        source,
                        body,
                        linked,
                        occurrence,
                        context,
                        construction,
                    ),
                    // The whole body's outline (mitcad#8213).
                    (None, false) => match body {
                        Some(body) => doc.project_body(
                            sketch,
                            body,
                            linked,
                            occurrence,
                            context,
                            construction,
                        ),
                        None => Err(mitcad_model::ModelError::Invalid(
                            "sketch.project needs a source, or a body to project whole".to_owned(),
                        )),
                    },
                };
                // Projection Link off with the source remembered
                // (mitcad#3836): Project's own; a section keeps none.
                let (report, linked_to_assembly) = self.taken_back_if_failed(|doc| {
                    let report = if keep_source && !linked && !section {
                        doc.keeping_unlinked_sources(project)?
                    } else if unlink_if_moved && !assembly_link {
                        // Geometry a later feature moves: without the link
                        // instead of refused (mitcad#6140).
                        doc.unlinking_moved(project)?
                    } else {
                        project(doc)?
                    };
                    // The projection of the assembly stays linked to its
                    // file instead of being fixed after the command
                    // (mitcad#3496). Geometry that cannot be linked takes
                    // the projection back (mitcad#6778).
                    let linked_to_assembly = if assembly_link {
                        doc.link_in_place_projections(sketch)?
                    } else {
                        0
                    };
                    Ok::<_, ApiError>((report, linked_to_assembly))
                })?;
                let mut value = report_json(&report, self.sketch_def(sketch));
                if linked_to_assembly > 0 {
                    value["assembly_projections"] = json!(linked_to_assembly);
                    let name = self
                        .state()
                        .entry(sketch)
                        .map(|e| e.name.clone())
                        .unwrap_or_default();
                    value["in_place_notices"] = json!([format!(
                        "{name}: its projection of the assembly stays linked to the assembly's \
                         file; Update Assembly Projections brings it up to date"
                    )]);
                }
                value
            }
            SketchCommand::ImportDxf {
                sketch,
                path,
                unit,
                at,
                layers,
            } => {
                let unitless = dxf_unit(unit.as_deref())?;
                let mut drawing = read_dxf(&path)?.to_millimeters(unitless);
                if let Some(layers) = layers {
                    let used = drawing.used_layers();
                    if let Some(missing) =
                        layers.iter().find(|l| !used.iter().any(|(n, _)| n == *l))
                    {
                        return Err(ApiError(format!("{path} has nothing on a layer {missing}")));
                    }
                    drawing = drawing.on_layers(&layers);
                }
                let (inserted, report) =
                    self.edit_sketch(sketch, "Insert DXF into {sketch}", |edit| {
                        mitcad_model::sketch::dxf::insert_drawing(
                            edit,
                            &drawing,
                            at.unwrap_or_default(),
                        )
                    })?;
                let mut value = report_json(&report, self.sketch_def(sketch));
                let mut warnings = drawing.warnings.clone();
                warnings.extend(inserted.skipped);
                value["curves"] = json!(inserted.curves);
                value["points"] = json!(inserted.points);
                value["text_count"] = json!(inserted.texts);
                value["warnings"] = json!(warnings);
                // How many profiles the sketch has now (mitcad#4966): the
                // window logged them from a whole `sketch` query, read on
                // its own thread after a drawing of tens of thousands of
                // curves.
                value["region_count"] = json!(
                    self.sketch_output(sketch)
                        .map_or(0, |o| o.region_info.len())
                );
                // The open and closed outlines, for the offer of Clean Up
                // (mitcad#5835).
                value["outlines"] = super::sketch_repair::outlines_json(self.sketch_def(sketch));
                value
            }
            SketchCommand::CleanUpProjections { sketch, merge } => {
                self.clean_up_projections(sketch, merge)?
            }
            SketchCommand::CleanUpStaleProjections { sketch } => {
                self.clean_up_stale_projections(sketch)?
            }
            SketchCommand::ProjectAgain {
                sketch,
                projection,
                successor,
            } => self.project_again(sketch, projection.as_ref(), successor.as_deref())?,
            SketchCommand::ConvertProjected {
                sketch,
                entities,
                profiles,
            } => {
                if profiles.is_empty() {
                    self.convert_projected(sketch, &entities)?
                } else {
                    self.convert_profiles(sketch, &entities, &profiles)?
                }
            }
            // Freeze Projection (mitcad#3496): one undo step.
            SketchCommand::FreezeProjection { sketch, entities } => {
                let (frozen, report) =
                    self.edit_sketch(sketch, "Freeze Projection in {sketch}", |edit| {
                        edit.freeze_projections(&entities)
                    })?;
                let mut value = report_json(&report, self.sketch_def(sketch));
                value["frozen"] = names(&frozen.frozen);
                value["linked"] = json!(frozen.linked);
                value["assembly"] = json!(frozen.assembly);
                value
            }
            SketchCommand::ImportSvg {
                sketch,
                path,
                scale,
                at,
                angle,
                flip_x,
                flip_y,
                stroke_outline,
            } => self.import_svg(
                sketch,
                &path,
                &mitcad_model::sketch::svg::SvgOptions {
                    scale,
                    at: at.unwrap_or_default(),
                    angle,
                    flip_x,
                    flip_y,
                    stroke_outline,
                },
            )?,
            SketchCommand::Axis { sketch, axis } => self.sketch_axis(sketch, &axis)?,
            SketchCommand::Paste {
                sketch,
                fragment,
                at,
            } => self.paste_fragment(sketch, fragment, at)?,
            SketchCommand::InsertBlock {
                sketch,
                block,
                at,
                angle,
            } => {
                let at = match at.as_ref().map(point).transpose().map_err(ApiError)? {
                    None => [0.0, 0.0],
                    Some(PointInput::At(at)) => at,
                    Some(PointInput::Existing(p)) => self
                        .sketch_def(sketch)
                        .and_then(|d| d.entity(p))
                        .and_then(|e| match e.kind {
                            mitcad_model::sketch::EntityKind::Point { at } => Some(at),
                            _ => None,
                        })
                        .ok_or_else(|| {
                            ApiError(format!("p{} is not a point of the sketch", p.0))
                        })?,
                };
                super::sketch_blocks::insert_block(self, sketch, &block, at, angle)?
            }
            SketchCommand::ExplodeBlock { sketch, instance } => {
                super::sketch_blocks::explode_block(self, sketch, instance)?
            }
            SketchCommand::ExplodeText { sketch, text } => explode_text(self, sketch, &text)?,
            SketchCommand::ImportPoints {
                sketch,
                path,
                text,
                shape,
                scale,
                at,
                closed,
                tolerance,
                airfoil,
                chord,
                angle,
                pivot,
                flip,
                close_trailing_edge,
            } => {
                let unit = self
                    .parameters()
                    .context()
                    .default_length_unit
                    .millimetres();
                let options = mitcad_model::sketch::point_file::PointOptions {
                    as_points: shape == PointsAs::Points,
                    scale: scale * unit,
                    at: at.unwrap_or_default(),
                    closed,
                    tolerance,
                    airfoil,
                    chord: chord.unwrap_or(100.0),
                    angle,
                    pivot,
                    flip,
                    close_trailing_edge,
                };
                self.import_points(sketch, path.as_deref(), text.as_deref(), &options)?
            }
            SketchCommand::RedefinePlane(command) => {
                super::sketch_plane::SketchPlaneOps::redefine_plane_command(self, command)?
            }
            SketchCommand::AutoConstrain {
                sketch,
                entities,
                relations,
                dimensions,
                length_tolerance,
                angle_tolerance,
            } => super::sketch_auto_constrain::auto_constrain(
                self,
                sketch,
                super::sketch_auto_constrain::options(
                    entities,
                    relations,
                    dimensions,
                    length_tolerance,
                    angle_tolerance,
                )?,
            )?,
            SketchCommand::ConvertToCurve {
                sketch,
                curves,
                tolerance,
                keep_originals,
                max_control_points,
                keep_corners,
                corner_angle,
                endpoint_conditions,
                linked,
            } => super::sketch_convert_curve::convert_to_curve(
                self,
                sketch,
                &curves,
                super::sketch_convert_curve::options(
                    tolerance,
                    keep_originals,
                    max_control_points,
                    keep_corners,
                    corner_angle,
                    &endpoint_conditions,
                    linked,
                )?,
            )?,
            // Projection Link (mitcad#3836): one undo step; turned on, a
            // source that is gone is refused and nothing changes.
            SketchCommand::SetProjectionLink {
                sketch,
                entities,
                linked,
            } => {
                let (change, report) = self.set_projection_link(sketch, &entities, linked)?;
                let mut value = report_json(&report, self.sketch_def(sketch));
                value["changed"] = names(&change.entities);
                value["projections"] = json!(change.projections);
                value["linked"] = json!(linked);
                value
            }
            // Project Sketch Again (mitcad#4678): what it added, updated
            // and took out, and the regions later features use whose names
            // change, before the user keeps it.
            SketchCommand::ProjectSketchAgain {
                sketch,
                source,
                replacement,
                occurrence,
            } => {
                let before: Vec<String> = self
                    .sketch_output(sketch)
                    .map(|o| o.regions.iter().map(|r| r.key.to_string()).collect())
                    .unwrap_or_default();
                let (done, report) = self.project_sketch_again(
                    sketch,
                    source,
                    replacement,
                    occurrence.as_ref().map(|p| p.0.as_slice()),
                )?;
                let mut value = report_json(&report, self.sketch_def(sketch));
                super::sketch_again::describe(&done, &mut value);
                let renamed = self.renamed_regions(sketch, &before);
                if let Some(list) = value["warnings"].as_array_mut() {
                    list.extend(renamed.into_iter().map(Value::String));
                }
                value
            }
            // Blend Curve from a model edge (mitcad#4138): the edge projected
            // into the sketch first, as Project makes it; the projection and
            // the blend one undo step, nothing kept when either is refused.
            command @ SketchCommand::BlendCurve { .. }
                if super::sketch_blend_edges::has_edge(&command) =>
            {
                let SketchCommand::BlendCurve { sketch, .. } = &command else {
                    return self.edit_command(command);
                };
                let sketch = *sketch;
                let depth = self.undo_depth();
                self.all_or_nothing(|doc| -> Result<Value, ApiError> {
                    let command = super::sketch_blend_edges::project_edges(doc, command)?;
                    let value = doc.edit_command(command)?;
                    let name = doc
                        .state()
                        .entry(sketch)
                        .map_or_else(|| sketch.to_string(), |e| e.name.clone());
                    doc.merge_undo(depth, &format!("Blend Curve in {name}"));
                    Ok(value)
                })?
            }
            // Edit Convert to Curve (mitcad#4153): one undo step.
            SketchCommand::EditConvertToCurve {
                sketch,
                fit,
                tolerance,
                max_control_points,
                keep_corners,
                corner_angle,
                start,
                end,
            } => super::sketch_convert_curve::edit_convert_to_curve(
                self,
                sketch,
                fit,
                &super::sketch_convert_curve::SettingsChange {
                    tolerance,
                    max_control_points,
                    keep_corners,
                    corner_angle,
                    start,
                    end,
                },
            )?,
            // Simplify Spline (mitcad#5550): one undo step, none when no
            // point goes.
            SketchCommand::SimplifySpline {
                sketch,
                curve,
                tolerance,
                keep_constrained,
                keep_end_directions,
            } => super::sketch_simplify_spline::simplify_spline(
                self,
                sketch,
                curve,
                super::sketch_simplify_spline::options(
                    tolerance,
                    keep_constrained,
                    keep_end_directions,
                )?,
            )?,
            // One sketch per layer (mitcad#5748): one undo step, nothing
            // left when a layer fails.
            SketchCommand::ImportDxfLayers {
                plane,
                occurrence,
                context,
                path,
                unit,
                at,
                layers,
            } => super::sketch_dxf_layers::import_dxf_layers(
                self,
                super::sketch_dxf_layers::LayerImport {
                    plane,
                    occurrence,
                    context,
                    path,
                    unit,
                    at: at.unwrap_or_default(),
                    layers,
                },
            )?,
            // Sketch repair for imported outlines (mitcad#5835).
            SketchCommand::JoinOpenEnds {
                sketch,
                curves,
                tolerance,
                bridge,
            } => super::sketch_repair::join_open_ends(self, sketch, curves, tolerance, bridge)?,
            SketchCommand::CloseWithLine { sketch, curve } => {
                super::sketch_repair::close_with_line(self, sketch, curve)?
            }
            SketchCommand::RemoveDuplicates { sketch, curves } => {
                super::sketch_repair::remove_duplicates(self, sketch, curves)?
            }
            SketchCommand::MergeRegions { sketch, curves } => {
                super::sketch_repair::merge_regions(self, sketch, curves)?
            }
            SketchCommand::FitLinesAndArcs {
                sketch,
                curves,
                tolerance,
                max_angle,
                keep_originals,
            } => super::sketch_repair::fit_lines_and_arcs(
                self,
                sketch,
                curves,
                tolerance,
                max_angle,
                keep_originals,
            )?,
            SketchCommand::CheckSketch {
                sketch,
                curves,
                v_carve,
                repair,
            } => super::sketch_repair::check(self, sketch, curves, v_carve, repair)?,
            SketchCommand::CleanUp {
                sketch,
                curves,
                tolerance,
                bridge,
                merge_regions,
                fit,
                fit_tolerance,
                max_angle,
                keep_originals,
                v_carve,
            } => super::sketch_repair::clean_up(
                self,
                sketch,
                curves,
                super::sketch_repair::CleanUpFields {
                    tolerance,
                    bridge,
                    merge_regions,
                    fit,
                    fit_tolerance,
                    max_angle,
                    keep_originals,
                    v_carve,
                },
            )?,
            command => self.edit_command(command)?,
        })
    }

    fn sketch_answer(&self, uid: FeatureUid) -> Result<String, ApiError> {
        if let Some(answer) = self.known_sketch_answer(uid) {
            return Ok(answer);
        }
        let answer = self.sketch_json(uid)?.to_string();
        self.keep_sketch_answer(uid, &answer);
        Ok(answer)
    }

    fn plane_geometry_json(
        &self,
        sketch: FeatureUid,
        out_of_plane: bool,
        section: bool,
    ) -> Result<Value, ApiError> {
        // Where the plane cuts the bodies (mitcad#2324), or their edges and
        // vertices.
        let items = if section {
            self.plane_section(sketch)?
        } else {
            self.sketch_body_geometry(sketch, out_of_plane)?
        };
        let items: Vec<Value> = items
            .into_iter()
            .map(|item| {
                let (kind, geometry) = match &item.shape {
                    mitcad_model::PlaneShape::Vertex(at) => ("vertex", json!({"at": at})),
                    mitcad_model::PlaneShape::Curve(curve) => {
                        (curve_type(curve), curve_json(curve))
                    }
                    // An edge seen end on: its projected point (mitcad#866).
                    mitcad_model::PlaneShape::Point(at) => ("point", json!({"at": at})),
                };
                let mut value = json!({
                    "source": item.source.to_string(),
                    "body": item.body,
                    "kind": kind,
                    "geometry": geometry,
                });
                if let Some(path) = item.occurrence {
                    value["occurrence"] = json!(OccurrencePath(path).to_string());
                }
                // Out of the plane (mitcad#866): where it is, above or below.
                if let Some(out) = item.out_of_plane {
                    value["in_plane"] = json!(false);
                    value["path"] = json!(out.path);
                    value["height"] = json!(out.height);
                }
                // A section curve: its source is the face it lies on.
                if section {
                    value["section"] = json!(true);
                }
                value
            })
            .collect();
        Ok(Value::Array(items))
    }

    fn plane_geometry_key_json(&self, sketch: FeatureUid) -> Result<Value, ApiError> {
        let key = self.plane_geometry_key(sketch)?;
        Ok(json!({"key": format!("{key:032x}")}))
    }
}

/// A document's sketches as the `sketch` query answers them. An extension
/// trait (mitcad#777), so that the api can live in a crate above the model.
pub trait SketchApi<K: Kernel> {
    /// The `sketch` query: definition, solved geometry, status and regions.
    fn sketch_json(&self, uid: FeatureUid) -> Result<Value, ApiError>;
}

impl<K: Kernel> SketchApi<K> for Document<K> {
    fn sketch_json(&self, uid: FeatureUid) -> Result<Value, ApiError> {
        let entry = self
            .feature(uid)
            .ok_or_else(|| ApiError(format!("feature {uid} does not exist")))?;
        let FeatureDef::Sketch(def) = &entry.def else {
            // mitcad#1522: a 3D sketch has its own query.
            if matches!(entry.def, FeatureDef::SpatialSketch(_)) {
                // The name for a person, the uid for agents (mitcad#1644).
                return Err(ApiError(notice::said(
                    format!("{} is a 3D sketch, which this does not take", entry.name),
                    format!(
                        "{} ({uid}) is a 3D sketch: the sketch3d query reads it",
                        entry.name
                    ),
                )));
            }
            return Err(ApiError(format!("{} ({uid}) is not a sketch", entry.name)));
        };
        let output: Option<&SketchOutput> = self.sketch_output(uid);
        // Linked projections where their sources are now.
        let followed = self.followed_sketch(uid, def);
        let def = followed.as_ref().unwrap_or(def);
        sketch_def_json(
            self,
            SketchSource {
                uid,
                name: &entry.name,
                def,
                params: self.parameters(),
                output,
                evaluated: self.evaluated_solve(uid),
                warnings: self.warnings(uid).to_vec(),
                acknowledged: self.warning_acknowledged(uid),
            },
        )
    }
}

/// What the `sketch` query answers about: a sketch feature, or a drawing
/// sketch the design sketch's commands edit (mitcad#5837,
/// `drawing_sketch_editor.rs`).
pub(super) struct SketchSource<'a> {
    pub(super) uid: FeatureUid,
    pub(super) name: &'a str,
    /// Its definition as the query answers it (linked projections where
    /// their sources are now).
    pub(super) def: &'a SketchDef,
    /// The parameters its dimensions' values are.
    pub(super) params: &'a mitcad_model::parameters::Parameters,
    /// What it evaluated to; None for a sketch that did not, or is no
    /// feature.
    pub(super) output: Option<&'a SketchOutput>,
    /// The evaluation's own solve while it is that of this definition.
    pub(super) evaluated: Option<std::sync::Arc<mitcad_model::sketch::solve::Solved>>,
    /// Its own warnings (the feature's, the timeline's).
    pub(super) warnings: Vec<String>,
    /// Whether the user acknowledged them.
    pub(super) acknowledged: bool,
}

/// `def` as the values of `params` draw it, to solve it where no evaluation
/// did (a suppressed sketch): its equation curves where their formulas put
/// them (mitcad#2237), its airfoils from their values (mitcad#6184).
pub(super) fn drawn_now<'a>(
    def: &'a SketchDef,
    params: &mitcad_model::parameters::Parameters,
) -> Result<std::borrow::Cow<'a, SketchDef>, String> {
    if def.equations.is_empty() && def.airfoils.is_empty() {
        return Ok(std::borrow::Cow::Borrowed(def));
    }
    let mut def = def.clone();
    let _ = mitcad_model::sketch::equation::follow_formulas(&mut def, params.table());
    mitcad_model::sketch::sketch_airfoil::follow(&mut def, &mut |id| {
        params
            .value(id)
            .ok_or_else(|| format!("parameter {} does not exist", params.name(id)))
    })?;
    Ok(std::borrow::Cow::Owned(def))
}

/// What kind of dimension a sketch dimension is written as: a radius, a
/// diameter, an angle or a length.
fn dimension_measure_kind(kind: &DimensionKind) -> MeasureKind {
    match kind {
        kind if kind.is_angular() => MeasureKind::Angle,
        DimensionKind::Radius { .. } => MeasureKind::Radius,
        DimensionKind::Diameter { .. } | DimensionKind::LinearDiameter { .. } => {
            MeasureKind::Diameter
        }
        _ => MeasureKind::Distance,
    }
}

/// The `sketch` query's answer for a sketch: definition, solved geometry,
/// status and regions.
pub(super) fn sketch_def_json<K: Kernel>(
    doc: &Document<K>,
    source: SketchSource<'_>,
) -> Result<Value, ApiError> {
    let SketchSource {
        uid,
        name,
        def,
        params,
        output,
        evaluated,
        warnings: own_warnings,
        acknowledged,
    } = source;
    {
        // The status of the definition with the current values, whether
        // or not the sketch evaluated: the evaluation's own solve while it
        // is that of this definition and these values (mitcad#679), else
        // solved here.
        // Airfoils drawn from their values now (mitcad#6184), as the
        // evaluation draws them; values that give none are the sketch's
        // error.
        let drawn;
        let mut drawing_error = None;
        let def = if def.airfoils.is_empty() {
            def
        } else {
            let mut copy = def.clone();
            drawing_error = mitcad_model::sketch::sketch_airfoil::follow(&mut copy, &mut |id| {
                params
                    .value(id)
                    .ok_or_else(|| format!("parameter {} does not exist", params.name(id)))
            })
            .err();
            drawn = copy;
            &drawn
        };
        // Equation curves where their formulas put them now (mitcad#2237).
        let placed;
        let solving = if def.equations.is_empty() {
            def
        } else {
            let mut copy = def.clone();
            let _ = mitcad_model::sketch::equation::follow_formulas(&mut copy, params.table());
            placed = copy;
            &placed
        };
        let solved = match (drawing_error, evaluated) {
            (Some(error), _) => Err(mitcad_model::sketch::solve::SolveError::new(error)),
            (None, Some(solved)) => Ok(solved),
            (None, None) => solving
                .solve_with(
                    &mut |id| {
                        params
                            .value(id)
                            .ok_or_else(|| format!("parameter {} does not exist", params.name(id)))
                    },
                    &|id| params.name(id),
                )
                .map(std::sync::Arc::new),
        };
        let (solved, error) = match solved {
            Ok(solved) => (Some(solved), None),
            Err(e) => (None, Some(e)),
        };
        let status = match (&solved, &error) {
            (Some(s), _) => s.status.clone(),
            (None, Some(e)) => (*e.status).clone(),
            _ => SketchStatus::default(),
        };
        // What derived offsets compute (P4): not solved (a drag or a move pulls
        // their source), their inner points not shown.
        let derived = derived_entities(&def.offsets, &EntityIndex::new(&def.entities));
        // What linked Convert to Curve records compute (mitcad#4153): their
        // splines and the splines' inner control points.
        let mut fitted = mitcad_model::sketch::curve_fits::fitted_entities(
            &def.curve_fits,
            &EntityIndex::new(&def.entities),
        );
        // And the inner control points of airfoils (mitcad#6184).
        fitted.extend(mitcad_model::sketch::sketch_airfoil::inner_control_points(
            &def.airfoils,
            &EntityIndex::new(&def.entities),
        ));
        let entities: Vec<Value> = def
            .entities
            .iter()
            .map(|e| {
                let mut value = serde_json::to_value(e).expect("serializes");
                if derived.contains(&e.id) {
                    value["derived"] = json!(true);
                }
                if fitted.contains(&e.id) {
                    value["fitted"] = json!(true);
                }
                // A conic (mitcad#2236) also as the spline it is, for a
                // reader that wants one, and the parameter of its Rho.
                if let EntityKind::Conic {
                    start,
                    end,
                    apex,
                    rho,
                } = &e.kind
                {
                    // A pattern's or a mirror's copy has its original's
                    // (mitcad#6468).
                    let original = def.conic_original(e.id);
                    let stored = match def.entity(original).map(|o| &o.kind) {
                        Some(EntityKind::Conic { rho, .. }) => *rho,
                        _ => *rho,
                    };
                    let rho = def
                        .conic_rho(original)
                        .and_then(|id| params.value(id))
                        .unwrap_or(stored);
                    value["rho"] = json!(rho);
                    value["degree"] = json!(2);
                    value["control"] = json!(
                        [start, apex, end]
                            .iter()
                            .map(|p| Ref::Point(**p).to_string())
                            .collect::<Vec<_>>()
                    );
                    value["weights"] = json!([1.0, mitcad_model::sketch::conic::weight(rho), 1.0]);
                    if let Some(param) = def.conic_rho(original).and_then(|id| params.get(id)) {
                        value["rho_parameter"] = json!(param.name());
                        value["rho_expression"] = json!(param.expression());
                    }
                }
                if let Some(solved) = &solved {
                    // A fit point spline's tangent handles (mitcad#2627).
                    if let EntityKind::FittedSpline { .. } = &e.kind {
                        let handles = mitcad_model::sketch::spline_tangents::tangent_handles(
                            def, solved, e.id,
                        );
                        if !handles.is_empty() {
                            value["handles"] = json!(handles);
                        }
                    }
                    match &e.kind {
                        EntityKind::Point { .. } => {
                            if let Some(at) = solved.points.get(&e.id) {
                                value["at"] = json!(at);
                            }
                        }
                        _ => {
                            if let Some(curve) = solved.curves.get(&e.id) {
                                value["geometry"] = curve_json(curve);
                            }
                        }
                    }
                }
                value["fully_constrained"] = json!(status.fully_constrained.contains(&e.id));
                value
            })
            .collect();
        let offset_labels = mitcad_model::sketch::offset_labels::offset_labels(def);
        // The parameters a dimension is linked to, not its own (mitcad#7410).
        let linked = mitcad_model::sketch::parameter_links::linked_parameters(
            def,
            params,
            uid,
            &offset_labels,
        );
        let dimensions: Vec<Value> = def
            .dimensions
            .iter()
            .map(|d| {
                let mut value = serde_json::to_value(
                    d.map_value(&mut |_, id| Ok::<_, ()>(params.name(*id)))
                        .expect("names never fail"),
                )
                .expect("serializes");
                let measured = match d.value {
                    Some(id) => params.value(id),
                    None => status.driven.get(&d.id).copied(),
                };
                value["measured"] = json!(measured);
                // Its tolerance in words, in the design's unit, by the
                // annotations' writer (mitcad#8219).
                if let (Some(tolerance), Some(measured)) = (&d.tolerance, measured) {
                    let kind = dimension_measure_kind(&d.kind);
                    let shown = if kind.is_angle() {
                        measured
                    } else {
                        measured.abs()
                    };
                    let unit = params.context().default_length_unit;
                    value["tolerance_text"] = json!(super::annotations::tolerance_text(
                        kind,
                        &AnnotationFormat::default(),
                        tolerance,
                        shown,
                        super::annotations::Units::new(unit.symbol(), unit.millimetres()),
                    ));
                }
                // The spacing dimension of an inactive equal spacing is not
                // applied: shown inactive, with its equal spacing's reason
                // (mitcad#723).
                if d.active && !def.dimension_applied(d) {
                    value["active"] = json!(false);
                    if let DimensionKind::Spacing { constraint } = d.kind
                        && let Some(why) = def
                            .constraints
                            .iter()
                            .find(|c| c.id == constraint)
                            .and_then(|c| c.inactive_reason.as_deref())
                    {
                        value["inactive_reason"] = json!(why);
                    }
                }
                if let Some(param) = d.value.or(d.reference).and_then(|id| params.get(id)) {
                    value["expression"] = json!(param.expression());
                    value["comment"] = json!(param.comment());
                    // A limit took effect (mitcad#665).
                    if let Some(limited) = param.limited() {
                        value["limited"] = json!(limited.as_str());
                        value["limit_message"] = json!(super::limits::message(param));
                    }
                }
                // Its value is a parameter's name alone (mitcad#7410): the
                // expression above is that parameter's, not typed here.
                if d.value.is_some_and(|id| linked.contains(&id)) {
                    value["parameter_link"] = json!(true);
                }
                // A distance dimension of an offset (mitcad#3468): the
                // offset whose distance it shows and its rank there; a view
                // draws one label per offset distance, the first of its
                // ranks it can draw.
                if let Some(label) = offset_labels.get(&d.id) {
                    value["offset_label"] = json!({
                        "offset": label.offset.to_string(),
                        "rank": label.rank,
                    });
                }
                value
            })
            .collect();
        let regions: Vec<Value> = output
            .map(|o| {
                // Letter material of texts, for picking a whole text.
                let letters: std::collections::BTreeSet<mitcad_model::topo::CurveId> = o
                    .texts
                    .iter()
                    .flat_map(mitcad_model::sketch::text::letter_contours)
                    .collect();
                // The projected curves (reference ones and those a
                // projection lists), gathered once (mitcad#4966: looked up
                // for each segment of each region, they took the square of
                // an inserted drawing's curves).
                let projected: BTreeSet<EntityUid> = def
                    .entities
                    .iter()
                    .filter(|e| e.reference)
                    .map(|e| e.id)
                    .chain(
                        def.projections
                            .iter()
                            .flat_map(|p| p.entities.iter().map(|e| e.uid())),
                    )
                    .collect();
                o.region_info
                    .iter()
                    .map(|r| {
                        let loops: Vec<Vec<String>> = r
                            .profile
                            .loops
                            .iter()
                            .map(|l| {
                                let mut keys: Vec<String> =
                                    l.segments.iter().map(|s| s.key.to_string()).collect();
                                keys.dedup();
                                keys
                            })
                            .collect();
                        let mut value = json!({"key": r.profile.key, "area": r.area,
                                               "centroid": r.centroid, "loops": loops});
                        // The length of its loops (mitcad#1741: the
                        // selection card), none with a spline.
                        if let Some(perimeter) = r.profile.perimeter() {
                            value["perimeter"] = json!(perimeter);
                        }
                        if r.profile.face_bounded() {
                            value["face_bounded"] = json!(true);
                        }
                        // Projected curves on its boundary, which Convert to
                        // Sketch Geometry takes (mitcad#2051).
                        if r.profile
                            .loops
                            .iter()
                            .flat_map(|l| &l.segments)
                            .filter_map(|s| s.key.curve.entity())
                            .any(|id| projected.contains(&id))
                        {
                            value["projected"] = json!(true);
                        }
                        // A region bounded by one glyph contour belongs to
                        // its text.
                        let outer: Vec<mitcad_model::topo::CurveId> =
                            r.profile.key.segments().map(|s| s.curve.clone()).collect();
                        if let [curve @ mitcad_model::topo::CurveId::Glyph { text, .. }] =
                            outer.as_slice()
                        {
                            value["text"] = json!(format!("t{}", text.0));
                            value["letter"] = json!(letters.contains(curve));
                        } else if let Some(text) = outer.first().and_then(|c| c.text())
                            && outer.iter().all(|c| c.text() == Some(text))
                        {
                            // Bounded by several contours of one text, which
                            // touch at corners (a QR code's modules,
                            // mitcad#473): material when a point inside lies
                            // within an odd number of its contours.
                            value["text"] = json!(format!("t{}", text.0));
                            let inside = mitcad_model::sketch::svg::interior_point(
                                &r.outline, &r.holes, r.centroid,
                            );
                            let material = inside.is_some_and(|p| {
                                o.texts
                                    .iter()
                                    .filter(|t| t.id == text)
                                    .flat_map(|t| t.contours.iter())
                                    .filter(|c| !c.stroke)
                                    .filter(|c| {
                                        mitcad_model::sketch::text::composite(&c.parts).is_some_and(
                                            |curve| {
                                                let (lo, hi) = curve.domain();
                                                mitcad_model::sketch::geometry::polygon_contains(
                                                    &curve.sample(lo, hi),
                                                    p,
                                                )
                                            },
                                        )
                                    })
                                    .count()
                                    % 2
                                    == 1
                            });
                            value["letter"] = json!(material);
                        }
                        value
                    })
                    .collect()
            })
            .unwrap_or_default();
        // The outline set (mitcad#2194): the regions at an even nesting
        // depth, a plate less its holes; none when two of the sketch's
        // closed curves cross, which `curves_cross` tells.
        let outlines = output.map(|o| (o, o.outline_set()));
        let outline_set: Vec<String> = outlines
            .as_ref()
            .map(|(o, set)| {
                set.regions
                    .iter()
                    .map(|&i| o.region_info[i].profile.key.to_string())
                    .collect()
            })
            .unwrap_or_default();
        let curves_cross = outlines.as_ref().is_some_and(|(_, set)| set.crossing);
        let frame = output.map(|o| {
            json!({"origin": o.frame.origin, "x_axis": o.frame.x_axis, "y_axis": o.frame.y_axis,
                   "normal": o.frame.normal()})
        });
        // Patterns and offsets with their parameters' names, values and
        // expressions.
        let valued = |id: &mitcad_model::parameters::ParamId| {
            json!({"parameter": params.name(*id), "value": params.value(*id),
                   "expression": params.get(*id).map(|p| p.expression().to_owned())})
        };
        let patterns: Vec<Value> = def
            .patterns
            .iter()
            .map(|p| {
                let mut value = serde_json::to_value(
                    p.map_value(&mut |_, id| Ok::<_, ()>(params.name(*id)))
                        .expect("names never fail"),
                )
                .expect("serializes");
                let values: Vec<Value> = p.values().into_iter().map(valued).collect();
                value["values"] = json!(values);
                value
            })
            .collect();
        // Texts with their glyph outlines (when the sketch evaluated and
        // the kernel has fonts) and the font they come from.
        let texts: Vec<Value> = def
            .texts
            .iter()
            .map(|t| {
                // Its numbers as their parameters put them now
                // (mitcad#4328).
                let mut value = if def.text_numbers.is_empty() {
                    serde_json::to_value(t).expect("serializes")
                } else {
                    serde_json::to_value(def.text_with_numbers(t, params)).expect("serializes")
                };
                // Which of them follow parameters: each one's name and
                // expression, and whether it is the sketch's own.
                let numbers: serde_json::Map<String, Value> = def
                    .text_numbers
                    .iter()
                    .filter(|n| n.text == t.id)
                    .filter_map(|n| {
                        let param = params.get(n.value)?;
                        Some((
                            n.of.field().to_owned(),
                            json!({
                                "parameter": param.name(),
                                "expression": param.expression(),
                                "own": params.owner(param.id()) == Some(uid),
                            }),
                        ))
                    })
                    .collect();
                if !numbers.is_empty() {
                    value["numbers"] = Value::Object(numbers);
                }
                // The stored outlines only as whether the text has them
                // (mitcad#416); `outline` gives the shapes in use.
                if let Some(map) = value.as_object_mut()
                    && map.remove("glyphs").is_some()
                {
                    map.insert("has_glyphs".into(), json!(true));
                }
                // The text parameter it follows (mitcad#664): its text, its
                // name and expression, and whether it is the sketch's own.
                if let Some(param) = def.text_value(t.id).and_then(|id| params.get(id)) {
                    if let Some(text) = param.text() {
                        value["text"] = json!(text);
                    }
                    value["value"] = json!({
                        "parameter": param.name(),
                        "expression": param.expression(),
                        "own": params.owner(param.id()) == Some(uid),
                    });
                }
                if let Some(o) = output.and_then(|o| o.texts.iter().find(|o| o.id == t.id)) {
                    value["family"] = json!(o.family);
                    value["fallback"] = json!(o.fallback);
                    // The lines it was laid out in, wrapped in its frame
                    // (mitcad#2029).
                    if o.lines > 0 {
                        value["lines"] = json!(o.lines);
                    }
                    // The height Fit to Frame laid it out at, smaller than
                    // its own (mitcad#5708).
                    if let Some(h) = o.fitted {
                        value["height_used"] = json!(h);
                    }
                    if o.stored {
                        value["stored_outlines"] = json!(true);
                    }
                    value["outline"] = json!(
                        o.contours
                            .iter()
                            .map(|c| json!({"id": c.id.to_string(),
                                            "curves": c.parts.iter().map(curve_json)
                                                .collect::<Vec<_>>()}))
                            .collect::<Vec<_>>()
                    );
                }
                value
            })
            .collect();
        let offsets: Vec<Value> = def
            .offsets
            .iter()
            .map(|o| {
                let mut value = serde_json::to_value(
                    o.map_value(&mut |_, id| Ok::<_, ()>(params.name(*id)))
                        .expect("names never fail"),
                )
                .expect("serializes");
                value["value"] = valued(&o.distance);
                value
            })
            .collect();
        // Linked projections with what of them did not follow (mitcad#232).
        let projections: Vec<Value> = def
            .projections
            .iter()
            .enumerate()
            .map(|(k, p)| {
                let mut value = serde_json::to_value(p).expect("serializes");
                if let Some(report) =
                    output.and_then(|o| o.follow.iter().find(|r| r.projection == k))
                {
                    if report.lost {
                        value["lost"] = json!(true);
                    }
                    if report.kept {
                        value["kept"] = json!(true);
                    }
                    if !report.unfollowed.is_empty() {
                        let ids: Vec<String> = report
                            .unfollowed
                            .iter()
                            .filter_map(|id| p.entities.iter().find(|r| r.uid() == *id))
                            .map(ToString::to_string)
                            .collect();
                        value["unfollowed"] = json!(ids);
                    }
                    if report.unmatched > 0 {
                        value["unmatched"] = json!(report.unmatched);
                    }
                    if !report.stale.is_empty() {
                        let ids: Vec<String> = report
                            .stale
                            .iter()
                            .map(|id| Ref::Curve(*id).to_string())
                            .collect();
                        value["stale"] = json!(ids);
                    }
                    // An edge followed in its source's place, or those that
                    // could have taken a lost source's place (mitcad#1784).
                    if let Some(successor) = &report.successor {
                        value["successor"] = json!(successor);
                    }
                    if !report.candidates.is_empty() {
                        let names: Vec<&str> = report
                            .candidates
                            .iter()
                            .map(|(name, _)| name.as_str())
                            .collect();
                        value["candidates"] = json!(names);
                        // Each one's kind and size, for a list a person
                        // reads (mitcad#1794).
                        let curves: Vec<Value> = report
                            .candidates
                            .iter()
                            .map(|(_, projected)| candidate_curve(projected))
                            .collect();
                        value["candidate_curves"] = json!(curves);
                    }
                }
                value
            })
            .collect();
        // What each warning is about (mitcad#264): a linked projection's
        // warning carries its entities, the others none.
        let mut warnings = own_warnings;
        // The sketch feature's own warnings come first (mitcad#3956): the
        // Sketch Palette acknowledges them together, as the timeline does;
        // what the query adds after them is the query's own.
        let feature_warnings = warnings.len();
        let collapsed = status.degenerate_warning();
        // Line distances between lines that are not parallel (mitcad#1774):
        // the warning, also where the query solved the sketch itself, about
        // their lines.
        let crooked = status.not_parallel_warning();
        if let Some(warning) = &crooked
            && !warnings.contains(warning)
        {
            warnings.push(warning.clone());
        }
        // Linked Convert to Curve records out of date (mitcad#4153): each
        // one's warning, also where the query solved the sketch itself,
        // about its splines.
        let out_of_date = status.out_of_date_warnings();
        for (_, warning) in &out_of_date {
            if !warnings.contains(warning) {
                warnings.push(warning.clone());
            }
        }
        let fit_splines = |id: ConstraintUid| -> Vec<String> {
            def.curve_fits
                .iter()
                .filter(|f| f.id == id)
                .flat_map(|f| f.splines())
                .map(|c| Ref::Curve(c).to_string())
                .collect()
        };
        let mut warning_entities: Vec<Vec<String>> = warnings
            .iter()
            .map(|warning| {
                if let Some((id, _)) = out_of_date.iter().find(|(_, w)| w == warning) {
                    return fit_splines(*id);
                }
                if collapsed.as_deref() == Some(warning.as_str()) {
                    return status
                        .degenerate
                        .iter()
                        .map(|id| Ref::Curve(*id).to_string())
                        .collect();
                }
                if crooked.as_deref() == Some(warning.as_str()) {
                    let mut lines: Vec<String> = Vec::new();
                    for d in def
                        .dimensions
                        .iter()
                        .filter(|d| status.not_parallel.contains(&d.id))
                    {
                        for r in d.kind.refs() {
                            let r = r.to_string();
                            if !lines.contains(&r) {
                                lines.push(r);
                            }
                        }
                    }
                    return lines;
                }
                output
                    .and_then(|o| {
                        o.follow.iter().find_map(|report| {
                            let p = def.projections.get(report.projection)?;
                            (report.warning(p).as_deref() == Some(warning.as_str()))
                                .then(|| projection_warning_entities(report, p))
                        })
                    })
                    .unwrap_or_default()
            })
            .collect();
        // The sketch's own redundant constraints that still take freedom
        // away (mitcad#1992): information that says so, not a warning that
        // they follow from the others; their ids stay in `redundant`.
        let partly: Vec<(ConstraintUid, usize)> = solved
            .as_deref()
            .map(|solved| {
                partly_redundant(
                    def,
                    solved,
                    &mut |id| {
                        params
                            .value(id)
                            .ok_or_else(|| format!("parameter {} does not exist", params.name(id)))
                    },
                    &|id| params.name(id),
                )
            })
            .unwrap_or_default();
        let mut warned = status.clone();
        warned.redundant.retain(|item| match item {
            SolverItem::Constraint(k) => !partly.iter().any(|(p, _)| p == k),
            SolverItem::Fixed(_) => true,
        });
        // The solve's redundant constraints as warnings, one per offset,
        // pattern or the sketch's own, each with the entities its
        // constraints name (mitcad#1171); their ids stay in `redundant`.
        let redundant = redundant_groups(&warned, Some(def));
        for (message, entities) in &redundant {
            warnings.push(message.clone());
            warning_entities.push(entities.clone());
        }
        // What a person reads of them (mitcad#1612): `warnings` keeps the
        // agents' texts with the sketch's ids and the sources' names.
        let warning_messages: Vec<String> =
            warnings.iter().map(|w| notice::user_message(w)).collect();
        let offset_point_aliases: serde_json::Map<String, Value> = output
            .into_iter()
            .flat_map(|o| o.offset_point_aliases.iter())
            .map(|(point, canonical)| {
                (
                    Ref::Point(*point).to_string(),
                    json!(Ref::Point(*canonical)),
                )
            })
            .collect();
        let mut result = json!({
            "uid": uid,
            "name": name,
            "plane": def.plane,
            "plane_link": def.plane_link,
            "frame": frame,
            // The face of a sketch on a cylindrical or conical face
            // (mitcad#1768); null on a plane.
            "surface": super::sketch_surface::sketch_surface_summary(output),
            "solved": solved.is_some(),
            "error": error.map(|e| e.message),
            "warnings": warnings,
            "warning_messages": warning_messages,
            "warning_entities": warning_entities,
            // How many of `warnings`, from the first, are the feature's own
            // (the timeline's), and whether the user acknowledged them
            // (mitcad#3956, Acknowledged warnings).
            "feature_warnings": feature_warnings,
            "warnings_acknowledged": acknowledged,
            "entities": entities,
            "offset_point_aliases": offset_point_aliases,
            "constraints": def.constraints,
            "dimensions": dimensions,
            "projections": projections,
            "texts": texts,
            "patterns": patterns,
            "offsets": offsets,
            "regions": regions,
            "outline_set": outline_set,
            "curves_cross": curves_cross,
        });
        let value = status_json(&status, def);
        for key in ["dof", "fully_constrained", "redundant", "conflicts"] {
            result[key] = value[key].clone();
        }
        result["degenerate"] = degenerate_ids(&status);
        // Projections of an assembly linked to its file (mitcad#3496):
        // sketch mode offers Freeze Projection and Update Assembly
        // Projections for their entities.
        if !def.assembly_projections.is_empty() {
            result["assembly_projections"] = json!(def.assembly_projections);
        }
        // Project results with Projection Link off whose sources are
        // remembered (mitcad#3836): sketch mode's Projection Link turns
        // them on again.
        if !def.unlinked_projections.is_empty() {
            result["unlinked_projections"] = json!(def.unlinked_projections);
        }
        // Linked Convert to Curve records (mitcad#4153) as stored, with the
        // state and reason of this evaluation: sketch mode draws their
        // splines stale while out of date, refuses edits of them, and Edit
        // Convert to Curve opens with their settings.
        if !def.curve_fits.is_empty() {
            let fits: Vec<Value> = def
                .curve_fits
                .iter()
                .map(|f| {
                    let mut value = json!(f);
                    match status.out_of_date_fits.get(&f.id) {
                        Some(reason) => {
                            value["state"] = json!("out_of_date");
                            value["reason"] = json!(reason);
                            value["reason_message"] = json!(notice::user_message(reason));
                        }
                        None => {
                            value["state"] = json!("current");
                            if let Some(map) = value.as_object_mut() {
                                map.remove("reason");
                            }
                        }
                    }
                    value
                })
                .collect();
            result["curve_fits"] = json!(fits);
        }
        // Airfoils (mitcad#6184): what each draws and its values.
        if !def.airfoils.is_empty() {
            result["airfoils"] = json!(sketch_airfoils::airfoils_json(def, params));
        }
        // Drawn as in conflict by the application (mitcad#1774).
        result["not_parallel"] = not_parallel_ids(&status);
        // The points where the ends of two or more curves meet that
        // `sketch.separate_point` separates (mitcad#5551): sketch mode marks
        // each with a Coincident symbol, whose Delete separates it.
        let joints: Vec<Value> = mitcad_model::sketch::separate::joints(def)
            .iter()
            .map(|j| {
                json!({
                    "point": Ref::Point(j.point),
                    "curves": j.curves.iter().map(|c| Ref::Curve(*c)).collect::<Vec<_>>(),
                })
            })
            .collect();
        result["joints"] = json!(joints);
        // The ends of the profile curves that meet nothing (mitcad#5753),
        // as the regions found them: sketch mode's Show Open Ends marks
        // each and counts them, without finding any intersection again.
        // With them the joins where a closed loop is lost to the regions
        // (mitcad#7298), so that a missing profile always has a mark.
        let open_ends: Vec<Value> = output
            .map(|o| {
                let ends = o
                    .layout
                    .open_ends()
                    .iter()
                    .map(|end| json!({"point": end.point, "curve": end.curve.to_string()}));
                let breaks = o.layout.loop_breaks().iter().map(|found| {
                    json!({"point": found.point, "curve": found.curves[0].to_string(),
                           "loop_break": true})
                });
                ends.chain(breaks).collect()
            })
            .unwrap_or_default();
        result["open_ends"] = json!(open_ends);
        // The ends the regions take as joined although nothing holds them
        // there (mitcad#7657), from the same evaluation: sketch mode's Open
        // Ends draws a circle round each and does not count them.
        let touching_ends: Vec<Value> = output
            .map(|o| {
                mitcad_model::sketch::touching_ends::touching_ends(
                    &def.entities,
                    &def.constraints,
                    &o.offset_point_aliases,
                    &o.layout,
                )
                .iter()
                .map(|end| {
                    json!({"point": end.point, "curve": Ref::Curve(end.curve),
                           "end": Ref::Point(end.end), "touches": end.touches.to_string()})
                })
                .collect()
            })
            .unwrap_or_default();
        result["touching_ends"] = json!(touching_ends);
        // The distance labels of derived offsets (mitcad#7206), which have
        // no dimension: where each stands across its gap. A view draws them
        // as the labels `offset_label` marks among the dimensions.
        if let Some(solved) = &solved {
            let labels: Vec<Value> =
                mitcad_model::sketch::offset_labels::derived_labels(def, solved, &|id| {
                    params.value(id)
                })
                .iter()
                .map(|l| {
                    let mut value = json!({
                        "offset": l.offset.to_string(),
                        "source": Ref::Curve(l.source),
                        "copy": Ref::Curve(l.copy),
                        "from": l.from,
                        "to": l.to,
                        "value": params.name(l.distance),
                        "measured": params.value(l.distance),
                    });
                    if let Some(param) = params.get(l.distance) {
                        value["expression"] = json!(param.expression());
                        value["comment"] = json!(param.comment());
                        // A limit took effect (mitcad#665).
                        if let Some(limited) = param.limited() {
                            value["limited"] = json!(limited.as_str());
                            value["limit_message"] = json!(super::limits::message(param));
                        }
                    }
                    // As on a dimension (mitcad#7410).
                    if linked.contains(&l.distance) {
                        value["parameter_link"] = json!(true);
                    }
                    value
                })
                .collect();
            if !labels.is_empty() {
                result["derived_offset_labels"] = json!(labels);
            }
        }
        // The points, curves, constraints and dimensions in the order they
        // were made (mitcad#1492): sketch mode's list of them.
        let order: Vec<String> = def
            .creation_order()
            .iter()
            .map(ToString::to_string)
            .collect();
        result["order"] = json!(order);
        // The work steps that made them (mitcad#1750): sketch mode lists
        // them, one cell each; an item no step holds (a design saved before
        // steps were recorded, an import) is a step of its own, without an
        // id or a kind.
        let steps: Vec<Value> = mitcad_model::sketch::steps::in_order(def)
            .into_iter()
            .map(|step| match (step.id, step.kind) {
                (Some(id), Some(kind)) => {
                    let mut value =
                        json!({"id": format!("s{id}"), "kind": kind, "items": step.items});
                    // What it changed that another step made (a trim, an
                    // extension).
                    if !step.changed.is_empty() {
                        value["changed"] = json!(step.changed);
                    }
                    value
                }
                _ => json!({"items": step.items}),
            })
            .collect();
        result["steps"] = json!(steps);
        // Its instances of the design's sketch blocks (mitcad#2110): every
        // point and curve of each, which the application picks as one.
        if !def.blocks.is_empty() {
            let index = EntityIndex::new(&def.entities);
            let blocks: Vec<Value> = def
                .blocks
                .iter()
                .map(|b| {
                    let members: Vec<String> = b
                        .members(&index)
                        .into_iter()
                        .filter_map(|m| def.entity(m).map(|e| e.as_ref().to_string()))
                        .collect();
                    let name = doc
                        .sketch_blocks()
                        .iter()
                        .find(|x| x.id == b.block)
                        .map(|x| x.name.clone());
                    json!({
                        "id": b.id,
                        "block": b.block,
                        "name": name,
                        "base": Ref::Point(b.base),
                        "direction": Ref::Curve(b.direction),
                        "entities": members,
                        "open": b.open.is_some(),
                        "temporary": b.open.as_ref().is_some_and(|o| o.temporary),
                        // Entities numbered from this on were made while it
                        // is open: they join the block, but for those of
                        // the sketch beside it (mitcad#6916).
                        "since": b.open.as_ref().map(|o| o.since),
                        "beside": b.open.as_ref().map(|_| {
                            def.left_beside_block()
                                .into_iter()
                                .filter_map(|m| def.entity(m).map(|e| e.as_ref().to_string()))
                                .collect::<Vec<String>>()
                        }),
                        "lost": b.lost.len(),
                    })
                })
                .collect();
            result["blocks"] = json!(blocks);
        }
        // Its equation curves' formulas (mitcad#2237), each with its curve
        // and the number of points it has: Edit Equation Curve opens with
        // them.
        if !def.equations.is_empty() {
            let equations: Vec<Value> = def
                .equations
                .iter()
                .map(|q| {
                    let mut value = json!(q);
                    let count = match def.entity(q.curve).map(|e| &e.kind) {
                        Some(EntityKind::FittedSpline { points, .. }) => points.len(),
                        _ => 0,
                    };
                    value["point_count"] = json!(count);
                    value["variable"] = json!(q.mode.variable());
                    value["variable_unit"] = json!(q.variable_unit.name());
                    value
                })
                .collect();
            result["equations"] = json!(equations);
        }
        // The inactive constraints and dimensions the geometry does not
        // meet (mitcad#721).
        if !status.unmet_inactive.is_empty() {
            let unmet: Vec<String> = status
                .unmet_inactive
                .iter()
                .map(ToString::to_string)
                .collect();
            result["unmet_inactive"] = json!(unmet);
        }
        // The solve's notices (mitcad#1040): a sketch that did not solve
        // (conflicting, not converged) an error, redundant constraints a
        // warning, unmet inactive ones information; its warnings are added
        // as warnings with the query's other results.
        // Those that still take freedom away (mitcad#1992): how many
        // degrees of freedom each, by its id, for agents and the
        // application's marks.
        if !partly.is_empty() {
            let taken: serde_json::Map<String, Value> = partly
                .iter()
                .map(|(k, n)| (k.to_string(), json!(n)))
                .collect();
            result["partly_redundant"] = Value::Object(taken);
        }
        let partly_words = partly_in_words(def, &partly);
        let notices = solve_notices(result["error"].as_str(), &status, &redundant, &partly_words);
        if !notices.is_empty() {
            result["notices"] = notice::to_json(&notices);
        }
        Ok(result)
    }
}

/// A sketch solve's notices (mitcad#1040, `docs/ui-conventions.md`): the
/// solve's error (conflicting constraints, a solve that did not converge),
/// redundant constraints as warnings, one per group of
/// [`redundant_groups`] (mitcad#1171), and the inactive constraints the
/// geometry does not meet as information. `partly` are the redundant
/// constraints that still take freedom away, each in words with its id
/// ([`partly_in_words`], mitcad#1992): information about that constraint
/// (its `target`), which the application paints on hover.
pub(crate) fn solve_notices(
    error: Option<&str>,
    status: &SketchStatus,
    redundant: &[(String, Vec<String>)],
    partly: &[(String, ConstraintUid)],
) -> Vec<Notice> {
    let mut notices = Vec::new();
    if let Some(error) = error {
        notices.push(Notice::error(error));
    }
    for (message, _) in redundant {
        notices.push(Notice::warning(message.as_str()));
    }
    for (message, k) in partly {
        notices.push(Notice::info(message.as_str()).with_target(k));
    }
    // A line distance between lines that are not parallel (mitcad#1774).
    if let Some(warning) = status.not_parallel_warning() {
        notices.push(Notice::warning(warning));
    }
    // Counted, not named (mitcad#1612); the status's `unmet_inactive` lists
    // their ids for agents.
    match status.unmet_inactive.len() {
        0 => {}
        1 => notices.push(Notice::info(
            "An inactive constraint the geometry does not meet",
        )),
        n => notices.push(Notice::info(format!(
            "{n} inactive constraints the geometry does not meet"
        ))),
    }
    notices
}

/// Who holds a redundant constraint or dimension that is not the
/// sketch's own (mitcad#1171).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RedundantHolder {
    Offset,
    Pattern,
}

/// The warning that counts the redundant items of one kind (0 dimensions,
/// 1 constraints, 2 fixed entities) of an offset, a pattern or the sketch
/// (None): one whole message for each holder and kind, for one and for
/// several, the count a plural template's (mitcad#3077).
fn redundant_message(holder: Option<RedundantHolder>, kind: usize, n: usize) -> String {
    use RedundantHolder as H;
    let plural_count = n;
    match (holder, kind, n == 1) {
        (Some(H::Offset), 0, true) => "An offset: 1 dimension follows from the others".to_owned(),
        (Some(H::Offset), 0, false) => {
            format!("An offset: {plural_count} dimensions follow from the others")
        }
        (Some(H::Offset), 1, true) => "An offset: 1 constraint follows from the others".to_owned(),
        (Some(H::Offset), 1, false) => {
            format!("An offset: {plural_count} constraints follow from the others")
        }
        (Some(H::Pattern), 0, true) => "A pattern: 1 dimension follows from the others".to_owned(),
        (Some(H::Pattern), 0, false) => {
            format!("A pattern: {plural_count} dimensions follow from the others")
        }
        (Some(H::Pattern), 1, true) => "A pattern: 1 constraint follows from the others".to_owned(),
        (Some(H::Pattern), 1, false) => {
            format!("A pattern: {plural_count} constraints follow from the others")
        }
        (_, 0, true) => "Redundant: 1 dimension follows from the others".to_owned(),
        (_, 0, false) => format!("Redundant: {plural_count} dimensions follow from the others"),
        (_, 1, true) => "Redundant: 1 constraint follows from the others".to_owned(),
        (_, 1, false) => format!("Redundant: {plural_count} constraints follow from the others"),
        (_, _, true) => "Redundant: 1 fixed entity follows from the others".to_owned(),
        (_, _, false) => {
            format!("Redundant: {plural_count} fixed entities follow from the others")
        }
    }
}

/// The solve's redundant constraints grouped by where they come from
/// (mitcad#1171): an offset's own (its lines' distances and parallels, its
/// helpers' lengths, its tangent corners), a pattern's, then the sketch's,
/// each group a message for each kind that counts them ("An offset: 2
/// dimensions follow from the others", "Redundant: 1 constraint follows
/// from the others"; mitcad#1612: no ids, the entities it names select and
/// paint it; mitcad#3077: one whole message per kind, no count of several
/// kinds joined into one value) with the entities they name (an offset's
/// results, a pattern's entities for what they hold themselves), for the
/// Sketch Palette to select. The ids themselves are the query's
/// `redundant`. Without the definition every item is the sketch's own and
/// a constraint.
pub(crate) fn redundant_groups(
    status: &SketchStatus,
    def: Option<&SketchDef>,
) -> Vec<(String, Vec<String>)> {
    use mitcad_model::sketch::offset::constraints_of;
    // Who holds what: (the name, its constraints and dimensions, what it
    // is about), offsets then patterns.
    let owners: Vec<(RedundantHolder, BTreeSet<ConstraintUid>, Vec<String>)> = def
        .map(|def| {
            let offsets = def.offsets.iter().map(|o| {
                let own = constraints_of(o, &def.entities, &def.constraints, &def.dimensions);
                let made = o.results.iter().map(|r| Ref::Curve(*r).to_string());
                (RedundantHolder::Offset, own, made.collect())
            });
            let patterns = def.patterns.iter().map(|p| {
                let made = p.entities.iter().map(ToString::to_string);
                (
                    RedundantHolder::Pattern,
                    BTreeSet::from([p.id]),
                    made.collect(),
                )
            });
            offsets.chain(patterns).collect()
        })
        .unwrap_or_default();
    // Per owner and the sketch's own (last): dimensions, constraints,
    // fixed entities, each with the entities they name.
    let mut groups: Vec<([usize; 3], [Vec<String>; 3])> =
        vec![([0; 3], Default::default()); owners.len() + 1];
    // The sketch's own, in words when they are few (mitcad#1774): what
    // follows from what.
    if let Some(words) = def.and_then(|def| own_in_words(status, def, &owners)) {
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        let mut without = status.clone();
        without.redundant.retain(|item| {
            let SolverItem::Constraint(k) = item else {
                return true;
            };
            owners.iter().any(|(_, own, _)| own.contains(k))
        });
        if !without.redundant.is_empty() {
            out = redundant_groups(&without, def);
        }
        out.extend(words);
        return out;
    }
    for redundant in &status.redundant {
        let (group, kind, about): (usize, usize, Vec<String>) = match redundant {
            SolverItem::Fixed(entity) => (owners.len(), 2, vec![entity.to_string()]),
            SolverItem::Constraint(id) => {
                let group = owners
                    .iter()
                    .position(|(_, own, _)| own.contains(id))
                    .unwrap_or(owners.len());
                let constraint = def.and_then(|d| d.constraints.iter().find(|c| c.id == *id));
                let dimension = def.and_then(|d| d.dimensions.iter().find(|d| d.id == *id));
                let refs = match (constraint, dimension) {
                    (Some(c), _) => c.kind.refs(),
                    (None, Some(d)) => d.kind.refs(),
                    (None, None) => Vec::new(),
                };
                let about = if refs.is_empty() {
                    owners.get(group).map(|o| o.2.clone()).unwrap_or_default()
                } else {
                    refs.iter().map(ToString::to_string).collect()
                };
                (group, usize::from(dimension.is_none()), about)
            }
        };
        let (counts, entities) = &mut groups[group];
        counts[kind] += 1;
        let entities = &mut entities[kind];
        for e in about {
            if !entities.contains(&e) {
                entities.push(e);
            }
        }
    }
    let mut out = Vec::new();
    for (i, (counts, entities)) in groups.into_iter().enumerate() {
        let holder = owners.get(i).map(|o| o.0);
        for (kind, (n, entities)) in counts.into_iter().zip(entities).enumerate() {
            if n > 0 {
                out.push((redundant_message(holder, kind, n), entities));
            }
        }
    }
    out
}

/// The most of the sketch's own redundant constraints and dimensions that
/// [`partly_redundant`] tries without (one solve each).
const MAX_PARTLY_TRIED: usize = 8;

/// The constraints and dimensions an offset or a pattern of `def` holds
/// (its own bindings), which are not the sketch's own.
fn held_by_offsets_and_patterns(def: &SketchDef) -> BTreeSet<ConstraintUid> {
    use mitcad_model::sketch::offset::constraints_of;
    let mut held = BTreeSet::new();
    for o in &def.offsets {
        held.extend(constraints_of(
            o,
            &def.entities,
            &def.constraints,
            &def.dimensions,
        ));
    }
    held.extend(def.patterns.iter().map(|p| p.id));
    held
}

/// The sketch's own redundant constraints and dimensions (of no offset or
/// pattern) that still take degrees of freedom away in `solved`, with how
/// many each (mitcad#1992, `SketchDef::freedom_taken`): the newest of a
/// dependent set that the others imply only in part, such as a Symmetry of
/// an arc's ends about an axis through its centre. None tried when there
/// are more than [`MAX_PARTLY_TRIED`] of them.
fn partly_redundant(
    def: &SketchDef,
    solved: &mitcad_model::sketch::solve::Solved,
    value: &mut dyn FnMut(mitcad_model::parameters::ParamId) -> Result<f64, String>,
    name: &dyn Fn(mitcad_model::parameters::ParamId) -> String,
) -> Vec<(ConstraintUid, usize)> {
    let held = held_by_offsets_and_patterns(def);
    let own: Vec<ConstraintUid> = solved
        .status
        .redundant
        .iter()
        .filter_map(|item| match item {
            SolverItem::Constraint(k) if !held.contains(k) => Some(*k),
            _ => None,
        })
        .collect();
    if own.is_empty() || own.len() > MAX_PARTLY_TRIED {
        return Vec::new();
    }
    def.freedom_taken(solved, &own, value, name)
}

/// [`partly_redundant`]'s constraints in words ([`conflict::partly`]),
/// each with its id: a person reads one whole message for its kind ("the
/// Symmetry partly repeats the others; it still removes one degree of
/// freedom", mitcad#3159; the notice's target paints it), agents the
/// detail ("the Symmetry between two points about an axis partly repeats
/// the others; …").
///
/// [`conflict::partly`]: mitcad_model::sketch::conflict::partly
fn partly_in_words(
    def: &SketchDef,
    partly: &[(ConstraintUid, usize)],
) -> Vec<(String, ConstraintUid)> {
    use mitcad_model::sketch::conflict;
    use mitcad_model::sketch::solve::DimensionInput;
    if partly.is_empty() {
        return Vec::new();
    }
    let dimensions: Vec<DimensionInput<'_>> = def
        .dimensions
        .iter()
        .map(|d| DimensionInput {
            id: d.id,
            kind: &d.kind,
            value: None,
        })
        .collect();
    let ctx = conflict::Context {
        entities: &def.entities,
        constraints: &def.constraints,
        dimensions: &dimensions,
        bindings: &[],
    };
    partly
        .iter()
        .filter_map(|(k, taken)| Some((conflict::partly(&ctx, *k, *taken)?, *k)))
        .collect()
}

/// The sketch's own redundant constraints and dimensions (those of no
/// offset or pattern), each a warning that a person reads as one whole
/// message for its kind (mitcad#3148, `conflict::redundant`: "Redundant:
/// the Coincident follows from the others") and agents in words with what
/// it follows from (mitcad#1774, `conflict::follows`: "Redundant: the
/// Coincident between two points follows from the Tangent between a line
/// and an arc and the projected geometry"), with the entities it names; None when
/// there is none, more than three, or a fixed entity among them, which
/// [`redundant_groups`] counts as before.
fn own_in_words(
    status: &SketchStatus,
    def: &SketchDef,
    owners: &[(RedundantHolder, BTreeSet<ConstraintUid>, Vec<String>)],
) -> Option<Vec<(String, Vec<String>)>> {
    use mitcad_model::sketch::conflict;
    use mitcad_model::sketch::solve::DimensionInput;
    let mut own: Vec<ConstraintUid> = Vec::new();
    for item in &status.redundant {
        match item {
            SolverItem::Fixed(_) => return None,
            SolverItem::Constraint(k) => {
                if !owners.iter().any(|(_, held, _)| held.contains(k)) {
                    own.push(*k);
                }
            }
        }
    }
    if own.is_empty() || own.len() > 3 {
        return None;
    }
    // Without their values: "the distance", "the radius".
    let dimensions: Vec<DimensionInput<'_>> = def
        .dimensions
        .iter()
        .map(|d| DimensionInput {
            id: d.id,
            kind: &d.kind,
            value: None,
        })
        .collect();
    let ctx = conflict::Context {
        entities: &def.entities,
        constraints: &def.constraints,
        dimensions: &dimensions,
        bindings: &[],
    };
    own.iter()
        .map(|k| {
            let set = status
                .redundant_sets
                .iter()
                .find(|set| set.contains(&SolverItem::Constraint(*k)))
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let words = conflict::follows(&ctx, *k, set)?;
            let said = conflict::redundant(&ctx, *k)?;
            let refs = match (
                def.constraints.iter().find(|c| c.id == *k),
                def.dimensions.iter().find(|d| d.id == *k),
            ) {
                (Some(c), _) => c.kind.refs(),
                (None, Some(d)) => d.kind.refs(),
                (None, None) => Vec::new(),
            };
            let about = refs.iter().map(ToString::to_string).collect();
            // A person reads one whole message for its kind, the entities
            // painted; agents what it follows from (mitcad#3148).
            Some((notice::said(said, format!("Redundant: {words}")), about))
        })
        .collect()
}

/// The document's methods used only in this module, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
trait SketchLocal<K: Kernel> {
    /// `sketch.import_svg` (mitcad#473): the drawing's curves and texts into
    /// the sketch where `options` place it, with the regions its fills cover
    /// (`filled`).
    fn import_svg(
        &mut self,
        sketch: FeatureUid,
        path: &str,
        options: &mitcad_model::sketch::svg::SvgOptions,
    ) -> Result<Value, ApiError>;

    /// `sketch.import_points` (mitcad#2232): the points of the file at
    /// `path` (or its `text`) as one spline or as points; one undo step
    /// named after the file (`Insert naca2412.dat`).
    fn import_points(
        &mut self,
        sketch: FeatureUid,
        path: Option<&str>,
        text: Option<&str>,
        options: &mitcad_model::sketch::point_file::PointOptions,
    ) -> Result<Value, ApiError>;

    /// The commands that edit a sketch through [`SketchEdit`].
    fn edit_command(&mut self, command: SketchCommand) -> Result<Value, ApiError>;

    /// `sketch.clean_up_projections` (mitcad#232): the clean-up, with what
    /// it removed and, in `warnings`, what the user is to know before
    /// keeping it (the Clean Up Projections panel shows them).
    fn clean_up_projections(&mut self, sketch: FeatureUid, merge: bool) -> Result<Value, ApiError>;

    /// `sketch.clean_up_stale_projections` (mitcad#252): the clean-up of
    /// the projected curves the last evaluation found stale, with what it
    /// removed, trimmed, unlinked and kept and, in `warnings`, the same in
    /// words and the regions later features use whose names change (the
    /// Clean Up Stale Projections panel shows them).
    fn clean_up_stale_projections(&mut self, sketch: FeatureUid) -> Result<Value, ApiError>;

    /// `sketch.project_again` (mitcad#1303): the linked projections that
    /// did not follow their sources at the last evaluation (`projection`:
    /// one of them, by its index, an entity of it or its source's name; all
    /// of them when None) projected anew, with what was carried over to
    /// the new entities, what stays on the old ones and, in `warnings`, the
    /// same in words and the regions later features use whose names change.
    /// `successor` (mitcad#1784): for one whose source edge is gone, the
    /// edge on its curve that took its place, one of its `candidates`; it
    /// becomes the projection's source.
    fn project_again(
        &mut self,
        sketch: FeatureUid,
        projection: Option<&Value>,
        successor: Option<&str>,
    ) -> Result<Value, ApiError>;

    /// `sketch.axis` (mitcad#500): the entity that stands for the sketch's
    /// origin or one of its axes, made when the sketch has none (one undo
    /// step `Axis in Sketch1`); the one there is changes nothing. The result
    /// has `entity` and `new`, and the editing commands' fields when it
    /// made one.
    fn sketch_axis(&mut self, sketch: FeatureUid, axis: &str) -> Result<Value, ApiError>;

    /// `sketch.convert_projected` (mitcad#257): projected entities into
    /// ordinary sketch geometry, with what was converted, the shared points
    /// that stay projected and, in `warnings`, what the user is to know.
    fn convert_projected(
        &mut self,
        sketch: FeatureUid,
        entities: &[Ref],
    ) -> Result<Value, ApiError>;

    /// The regions of an evaluated sketch that later features use: the
    /// profiles they sweep, as they find them, and the regions their
    /// definitions name (faces named by them).
    fn used_regions(&self, sketch: FeatureUid) -> Vec<Region>;

    /// Warnings about the regions named `before` an edit of a sketch that
    /// it renamed and later features use.
    fn renamed_regions(&self, sketch: FeatureUid, before: &[String]) -> Vec<String>;

    fn sketch_def(&self, uid: FeatureUid) -> Option<&SketchDef>;

    /// Gives a sketch just added (`def`, as added) the own frame that
    /// shows the design upright as it opens (mitcad#692,
    /// [`FrameDef::upright`]), when that differs from its plane's frame:
    /// one undo step with its adding, the steps after `depth` merged under
    /// the adding's label. The design's axes are taken where the sketch is
    /// shown: through the occurrence of the active component that `context`
    /// or `occurrence` name, else its first one.
    fn stand_upright(
        &mut self,
        uid: FeatureUid,
        def: SketchDef<ValueInput>,
        occurrence: &Option<OccurrencePath>,
        context: &Option<OccurrencePath>,
        depth: usize,
        name: &str,
    ) -> Result<(), ApiError>;

    // The face's outline in a sketch on a face (mitcad#2051).

    /// `sketch.create` with `project_face`: the outline of the planar face
    /// the sketch `uid` was just added on (`face` of `body`, picked where
    /// `occurrence` and `context` say) projected into it, linked, as
    /// `sketch.project` with the face as its source does; its entities go
    /// into `value` as `projected`. A projection that fails leaves the
    /// sketch as it is, the reason in `value`'s `warnings`. With
    /// `construction` the outline's curves are construction geometry
    /// (`project_face_construction`, mitcad#4700).
    #[allow(clippy::too_many_arguments)]
    fn project_plane_face(
        &mut self,
        uid: FeatureUid,
        face: &mitcad_model::topo::FaceName,
        body: Option<BodyUid>,
        occurrence: &Option<OccurrencePath>,
        context: &Option<OccurrencePath>,
        construction: bool,
        value: &mut Value,
    );

    /// `sketch.convert_projected` with `profiles`: the projected curves on
    /// the boundaries (outer and inner loops) of the profiles named by
    /// these region keys, with `entities`, converted as
    /// [`SketchLocal::convert_projected`] converts them; the supporting
    /// face's edges that bound a profile are projected first (linked, as
    /// Project does), and converted too. One undo step. Refused for a
    /// profile that is not found and for one bounded only by ordinary
    /// sketch geometry.
    fn convert_profiles(
        &mut self,
        sketch: FeatureUid,
        entities: &[Ref],
        profiles: &[RegionKey],
    ) -> Result<Value, ApiError>;
}

impl<K: Kernel> SketchLocal<K> for Document<K> {
    fn import_svg(
        &mut self,
        sketch: FeatureUid,
        path: &str,
        options: &mitcad_model::sketch::svg::SvgOptions,
    ) -> Result<Value, ApiError> {
        use mitcad_model::sketch::svg;
        let stroke_outline = options.stroke_outline;
        let drawing = read_svg(path, options)?;
        let (inserted, report) = self.edit_sketch(sketch, "Insert SVG into {sketch}", |edit| {
            svg::insert(edit, &drawing, stroke_outline)
        })?;
        let mut value = report_json(&report, self.sketch_def(sketch));
        // The regions the drawing paints, by a point inside each.
        let filled: Vec<String> = self
            .sketch_output(sketch)
            .map(|output| {
                output
                    .region_info
                    .iter()
                    .filter(|r| {
                        svg::interior_point(&r.outline, &r.holes, r.centroid).is_some_and(|p| {
                            drawing.shapes.iter().any(|s| s.covers(p, stroke_outline))
                        })
                    })
                    .map(|r| r.profile.key.to_string())
                    .collect()
            })
            .unwrap_or_default();
        value["curves"] = json!(inserted.curves);
        value["points"] = json!(inserted.points);
        value["text_count"] = json!(inserted.texts);
        value["bands"] = json!(inserted.bands);
        value["filled"] = json!(filled);
        value["size"] = json!(drawing.size);
        value["warnings"] = json!(inserted.skipped);
        // As Insert DXF's (mitcad#4966).
        value["region_count"] = json!(
            self.sketch_output(sketch)
                .map_or(0, |o| o.region_info.len())
        );
        // The open and closed outlines, for the offer of Clean Up
        // (mitcad#5835).
        value["outlines"] = super::sketch_repair::outlines_json(self.sketch_def(sketch));
        Ok(value)
    }

    fn import_points(
        &mut self,
        sketch: FeatureUid,
        path: Option<&str>,
        text: Option<&str>,
        options: &mitcad_model::sketch::point_file::PointOptions,
    ) -> Result<Value, ApiError> {
        use mitcad_model::sketch::point_file::{self, PlannedCurve};
        let (file, label) = read_point_file(path, text)?;
        let planned = point_file::plan(&file, options).map_err(|e| match path {
            Some(path) => ApiError(format!("{path}: {e}")),
            None => ApiError(e),
        })?;
        let depth = self.undo_depth();
        let (made, report) = self.edit_sketch(sketch, "Insert Points into {sketch}", |edit| {
            point_file::insert(edit, &planned)
        })?;
        // One step named after the file, as Insert SVG's in a new sketch.
        self.merge_undo(depth, &format!("Insert {label}"));
        let mut value = report_json(&report, self.sketch_def(sketch));
        let curve = |id: Option<EntityUid>| id.map(|c| Ref::Curve(c).to_string());
        value["curves"] = json!(made.curves);
        value["points"] = json!(made.points);
        value["spline"] = json!(curve(made.spline));
        value["closing_line"] = json!(curve(made.closing_line));
        value["leading_edge"] = json!(made.leading_edge.map(|p| Ref::Point(p).to_string()));
        value["fit"] = json!(match planned.curve {
            PlannedCurve::Points => None,
            PlannedCurve::Through => Some("through"),
            PlannedCurve::Fitted(_) => Some("least_squares"),
        });
        value["control_points"] = json!(match planned.curve {
            PlannedCurve::Fitted(_) => made.spline_points,
            _ => 0,
        });
        value["fit_points"] = json!(match planned.curve {
            PlannedCurve::Through => made.spline_points,
            _ => 0,
        });
        value["closed"] = json!(planned.closed);
        value["airfoil"] = json!(planned.airfoil);
        value["airfoil_name"] = json!(if planned.airfoil {
            file.name.clone()
        } else {
            None
        });
        value["tolerance"] = json!(planned.tolerance);
        value["deviation"] = json!(planned.deviation);
        let mut warnings = report.warnings.clone();
        warnings.extend(planned.warnings);
        value["warnings"] = json!(warnings);
        Ok(value)
    }

    fn edit_command(&mut self, command: SketchCommand) -> Result<Value, ApiError> {
        use SketchCommand as C;
        let mut made: Vec<String> = Vec::new();
        let made_ref = &mut made;
        // Points that became one (mitcad#259, mitcad#260): the result's
        // `joined` and `merged`.
        let mut joined: Option<Value> = None;
        let joined_ref = &mut joined;
        let (sketch, label): (FeatureUid, &str) = match &command {
            C::AddPoint { sketch, .. } => (*sketch, "Add Point to {sketch}"),
            C::AddLine { sketch, .. } => (*sketch, "Add Line to {sketch}"),
            C::Rectangle { sketch, .. } => (*sketch, "Add Rectangle to {sketch}"),
            C::Circle { sketch, .. } => (*sketch, "Add Circle to {sketch}"),
            C::Arc { sketch, .. } => (*sketch, "Add Arc to {sketch}"),
            C::Polygon { sketch, .. } => (*sketch, "Add Polygon to {sketch}"),
            C::Slot { sketch, .. } => (*sketch, "Add Slot to {sketch}"),
            C::Ellipse { sketch, .. } => (*sketch, "Add Ellipse to {sketch}"),
            C::Spline { sketch, .. } => (*sketch, "Add Spline to {sketch}"),
            C::AddText { sketch, .. } => (*sketch, "Add Text to {sketch}"),
            C::EditText { sketch, .. } => (*sketch, "Edit Text in {sketch}"),
            C::AddConstraint { sketch, .. } => (*sketch, "Add Constraint to {sketch}"),
            C::AddDimension { sketch, .. } => (*sketch, "Add Dimension to {sketch}"),
            // A tolerance alone (mitcad#8219).
            C::SetDimension {
                sketch,
                value: None,
                tolerance: Some(_),
                ..
            } => (*sketch, "Change Tolerance in {sketch}"),
            C::SetDimension { sketch, .. } => (*sketch, "Change Dimension in {sketch}"),
            // Named by the switch (mitcad#2055), as 3D sketches name it.
            C::SetDriven { sketch, driven, .. } => (
                *sketch,
                if *driven {
                    "Make Driven in {sketch}"
                } else {
                    "Make Driving in {sketch}"
                },
            ),
            C::SetSigned { sketch, .. } => (*sketch, "Change Dimension in {sketch}"),
            // Named by the switch (mitcad#3213), as Make Driven is.
            C::SetDiameter {
                sketch, diameter, ..
            } => (
                *sketch,
                if *diameter {
                    "Make Diameter in {sketch}"
                } else {
                    "Make Radius in {sketch}"
                },
            ),
            C::Remove { sketch, .. } => (*sketch, "Delete in {sketch}"),
            C::SetConstruction { sketch, .. } => (*sketch, "Construction in {sketch}"),
            C::SetCenterline { sketch, .. } => (*sketch, "Centerline in {sketch}"),
            C::SetFixed { sketch, .. } => (*sketch, "Fix in {sketch}"),
            C::Drag { sketch, .. } => (*sketch, "Drag in {sketch}"),
            C::Move { sketch, copy, .. } => (
                *sketch,
                if *copy {
                    "Copy in {sketch}"
                } else {
                    "Move in {sketch}"
                },
            ),
            C::Trim { sketch, .. } => (*sketch, "Trim in {sketch}"),
            C::Extend { sketch, .. } => (*sketch, "Extend in {sketch}"),
            C::Break { sketch, mode, .. } => (
                *sketch,
                if mode.as_deref() == Some("point") {
                    "Split at Point in {sketch}"
                } else {
                    "Break in {sketch}"
                },
            ),
            C::Fillet { sketch, .. } => (*sketch, "Fillet in {sketch}"),
            C::Chamfer { sketch, .. } => (*sketch, "Chamfer in {sketch}"),
            C::Offset { sketch, .. } => (*sketch, "Offset in {sketch}"),
            C::Mirror { sketch, .. } => (*sketch, "Mirror in {sketch}"),
            C::CircularPattern { sketch, .. } => (*sketch, "Circular Pattern in {sketch}"),
            C::RectangularPattern { sketch, .. } => (*sketch, "Rectangular Pattern in {sketch}"),
            C::EditPattern { sketch, .. } => (*sketch, "Edit Pattern in {sketch}"),
            C::EditOffset { sketch, .. } => (*sketch, "Edit Offset in {sketch}"),
            C::SetDimensionText { sketch, .. } => (*sketch, "Move Dimension in {sketch}"),
            C::AddEqualSpacing { sketch, .. } => (*sketch, "Equal Spacing in {sketch}"),
            C::EditEqualSpacing { sketch, .. } => (*sketch, "Edit Equal Spacing in {sketch}"),
            C::AddCode { sketch, .. } => (*sketch, "Add QR Code to {sketch}"),
            C::EditCode { sketch, .. } => (*sketch, "Edit QR Code in {sketch}"),
            C::SetActive { sketch, active, .. } => (
                *sketch,
                if *active {
                    "Activate in {sketch}"
                } else {
                    "Deactivate in {sketch}"
                },
            ),
            C::InsertSplinePoint { sketch, .. } => (*sketch, "Insert Spline Point in {sketch}"),
            C::RemoveSplinePoint { sketch, .. } => (*sketch, "Remove Spline Point in {sketch}"),
            C::Scale { sketch, .. } => (*sketch, "Scale {sketch}"),
            C::BlendCurve { sketch, .. } => (*sketch, "Blend Curve in {sketch}"),
            C::ExtendToMeet { sketch, .. } => (*sketch, "Extend to Meet in {sketch}"),
            C::Conic { sketch, .. } => (*sketch, "Add Conic to {sketch}"),
            C::SetRho { sketch, .. } => (*sketch, "Change Rho in {sketch}"),
            C::EquationCurve { sketch, .. } => (*sketch, "Add Equation Curve to {sketch}"),
            C::EditEquationCurve { sketch, .. } => (*sketch, "Edit Equation Curve in {sketch}"),
            C::Airfoil { sketch, .. } => (*sketch, "Add Airfoil to {sketch}"),
            C::EditAirfoil { sketch, .. } => (*sketch, "Edit Airfoil in {sketch}"),
            C::SetProfileBoundary { sketch, .. } => (*sketch, "Profile Boundary in {sketch}"),
            C::SetSplineTangent { sketch, .. } => (*sketch, "Change Spline Tangent in {sketch}"),
            C::PrintableCircle { sketch, .. } => (*sketch, "Add Printable Circle to {sketch}"),
            C::SeparatePoint { sketch, .. } => (*sketch, "Separate Joint in {sketch}"),
            C::Create { .. }
            | C::AddRectangle { .. }
            | C::AddCircle { .. }
            | C::Project { .. }
            | C::ImportDxf { .. }
            | C::CleanUpProjections { .. }
            | C::CleanUpStaleProjections { .. }
            | C::ProjectAgain { .. }
            | C::ConvertProjected { .. }
            | C::FreezeProjection { .. }
            | C::ImportSvg { .. }
            | C::Axis { .. }
            | C::Paste { .. }
            | C::InsertBlock { .. }
            | C::ExplodeBlock { .. }
            | C::AutoConstrain { .. }
            | C::RedefinePlane(_)
            | C::ExplodeText { .. }
            | C::ImportPoints { .. }
            | C::ConvertToCurve { .. }
            | C::SetProjectionLink { .. }
            | C::EditConvertToCurve { .. }
            | C::SimplifySpline { .. }
            | C::ProjectSketchAgain { .. }
            | C::ImportDxfLayers { .. }
            | C::JoinOpenEnds { .. }
            | C::CloseWithLine { .. }
            | C::RemoveDuplicates { .. }
            | C::MergeRegions { .. }
            | C::FitLinesAndArcs { .. }
            | C::CheckSketch { .. }
            | C::CleanUp { .. } => {
                unreachable!("handled above")
            }
        };
        let curve_list = |ids: Vec<EntityUid>| -> Vec<String> {
            ids.into_iter().map(|c| Ref::Curve(c).to_string()).collect()
        };
        // What a refusal for conflicting constraints names (mitcad#1566).
        let change = refused_change(&command);
        // A constraint only checked (mitcad#2184): the same edit on a copy
        // of the design, which is then dropped; refused as it would be.
        if let C::AddConstraint {
            constraint,
            auto,
            check: true,
            near,
            ..
        } = command
        {
            let mut joined = None;
            self.check_sketch_edit(sketch, label, |edit| {
                edit.change = change;
                add_constraint_edit(edit, constraint, auto, near, &mut joined)
            })?;
            let mut value = json!({"check": true});
            if let Some(Value::Object(fields)) = joined {
                for (key, field) in fields {
                    value[key] = field;
                }
            }
            return Ok(value);
        }
        // The drawing tools' point inputs as written: the points they
        // became, and coordinates written as expressions (mitcad#1897).
        let drawn = DrawnInputs::default();
        let drawn = &drawn;
        let mut inputs = InputPoints::default();
        let inputs_ref = &mut inputs;
        // Whether anything but the dimension uses the parameter of a radius
        // or diameter switched (mitcad#3213): it then keeps its value.
        let size_used = match &command {
            C::SetDiameter { dimension, .. } => {
                let state = self.state();
                let param = match state.entry(sketch).map(|e| &e.def) {
                    Some(FeatureDef::Sketch(def)) => def
                        .dimensions
                        .iter()
                        .find(|d| d.id == *dimension)
                        .and_then(|d| d.value.or(d.reference)),
                    _ => None,
                };
                param.is_some_and(|p| state.parameter_used_besides_slot(p, sketch))
            }
            _ => false,
        };
        let ((), report) = self.edit_sketch(sketch, label, |edit| {
            edit.change = change;
            match command {
                C::AddPoint { at, fixed, .. } => {
                    let PointInput::At(at) = drawn.read(edit, "at", &at)? else {
                        return Err("\"at\" is a position [x, y], not a point id".to_owned());
                    };
                    let p = edit.point(PointInput::At(at))?;
                    edit.def.entity_mut(p).expect("added").fixed = fixed;
                }
                C::AddLine {
                    mode,
                    start,
                    center,
                    end,
                    construction,
                    centerline,
                    ..
                } => {
                    let m = mode.as_deref().unwrap_or("two_point");
                    let l = match m {
                        "two_point" => {
                            let start = drawn.read(edit, "start", &need(start, "start", m)?)?;
                            let end = drawn.read(edit, "end", &end)?;
                            edit.add_line(start, end, construction, centerline)?
                        }
                        "midpoint" => {
                            let center = drawn.read(edit, "center", &need(center, "center", m)?)?;
                            let end = drawn.read(edit, "end", &end)?;
                            edit.midpoint_line(center, end, construction, centerline)?.0
                        }
                        other => {
                            return Err(format!(
                                "unknown line mode “{other}” (two_point, midpoint)"
                            ));
                        }
                    };
                    made_ref.push(Ref::Curve(l).to_string());
                }
                C::Rectangle {
                    mode,
                    a,
                    b,
                    c,
                    center,
                    corner,
                    construction,
                    radius,
                    ..
                } => {
                    let m = mode.as_str();
                    let mode = match m {
                        "two_point" => RectangleMode::TwoPoint {
                            a: drawn.read(edit, "a", &need(a, "a", m)?)?,
                            b: drawn.read(edit, "b", &need(b, "b", m)?)?,
                        },
                        "three_point" => RectangleMode::ThreePoint {
                            a: drawn.read(edit, "a", &need(a, "a", m)?)?,
                            b: drawn.read(edit, "b", &need(b, "b", m)?)?,
                            c: need(c, "c", m)?,
                        },
                        "center" => RectangleMode::Center {
                            center: drawn.read(edit, "center", &need(center, "center", m)?)?,
                            corner: drawn.read(edit, "corner", &need(corner, "corner", m)?)?,
                        },
                        other => {
                            return Err(format!(
                                "unknown rectangle mode “{other}” (two_point, three_point, center)"
                            ));
                        }
                    };
                    *made_ref = match radius {
                        Some(radius) => {
                            let (lines, arcs) =
                                edit.rounded_rectangle(mode, construction, &radius)?;
                            curve_list(lines.into_iter().chain(arcs).collect())
                        }
                        None => curve_list(edit.rectangle(mode, construction)?),
                    };
                }
                C::Circle {
                    mode,
                    center,
                    radius,
                    a,
                    b,
                    c,
                    lines,
                    near,
                    construction,
                    ..
                } => {
                    let m = mode.as_str();
                    let lines = lines.unwrap_or_default();
                    let line = |i: usize| {
                        lines
                            .get(i)
                            .copied()
                            .ok_or_else(|| format!("\"{m}\" needs {} \"lines\"", i + 1))
                    };
                    let mode = match m {
                        "center" => CircleMode::CenterRadius {
                            center: drawn.read(edit, "center", &need(center, "center", m)?)?,
                            radius: need(radius, "radius", m)?,
                        },
                        "two_point" => CircleMode::TwoPoint {
                            a: drawn.read(edit, "a", &need(a, "a", m)?)?,
                            b: drawn.read(edit, "b", &need(b, "b", m)?)?,
                        },
                        "three_point" => CircleMode::ThreePoint {
                            a: drawn.read(edit, "a", &need(a, "a", m)?)?,
                            b: drawn.read(edit, "b", &need(b, "b", m)?)?,
                            c: drawn.read(edit, "c", &need(c, "c", m)?)?,
                        },
                        "two_tangent" => CircleMode::TwoTangent {
                            a: line(0)?,
                            b: line(1)?,
                            radius: need(radius, "radius", m)?,
                            near: need(near, "near", m)?,
                        },
                        "three_tangent" => CircleMode::ThreeTangent {
                            a: line(0)?,
                            b: line(1)?,
                            c: line(2)?,
                        },
                        other => {
                            return Err(format!(
                                "unknown circle mode “{other}” (center, two_point, three_point, \
                                 two_tangent, three_tangent)"
                            ));
                        }
                    };
                    let id = edit.circle(mode, construction)?;
                    made_ref.push(Ref::Curve(id).to_string());
                }
                C::Arc {
                    mode,
                    start,
                    through,
                    end,
                    center,
                    clockwise,
                    from,
                    toward,
                    curve,
                    construction,
                    ..
                } => {
                    let m = mode.as_str();
                    let mode = match m {
                        "three_point" => ArcMode::ThreePoint {
                            start: drawn.read(edit, "start", &need(start, "start", m)?)?,
                            through: drawn.read(edit, "through", &need(through, "through", m)?)?,
                            end: drawn.read(edit, "end", &need(end, "end", m)?)?,
                        },
                        "center" => {
                            let end = need(end, "end", m)?;
                            let end: [f64; 2] = serde_json::from_value(end)
                                .map_err(|_| "\"end\" is a direction point [x, y]".to_owned())?;
                            ArcMode::Center {
                                center: drawn.read(edit, "center", &need(center, "center", m)?)?,
                                start: drawn.read(edit, "start", &need(start, "start", m)?)?,
                                end,
                                clockwise,
                            }
                        }
                        "tangent" => ArcMode::Tangent {
                            // A point id, or a position of numbers on
                            // `curve` (mitcad#6025).
                            from: point(&need(from, "from", m)?)?,
                            curve,
                            end: drawn.read(edit, "end", &need(end, "end", m)?)?,
                        },
                        "normal" => ArcMode::Normal {
                            from: mitcad_model::sketch::internal::point_serde::parse(
                                need(from, "from", m)?.as_str().ok_or(
                                    "a normal arc starts at an end point of a curve, given \
                                         as a point id (p<n>)",
                                )?,
                            )
                            .map_err(|e| e.to_string())?,
                            curve,
                            end: drawn.read(edit, "end", &need(end, "end", m)?)?,
                            toward,
                        },
                        other => {
                            return Err(format!(
                                "unknown arc mode “{other}” (three_point, center, tangent, normal)"
                            ));
                        }
                    };
                    let id = edit.arc(mode, construction)?;
                    // Centre mode's `end` is a direction: the arc's end
                    // point is its `inputs.end`, at the end as written
                    // also for a clockwise arc, stored from it (mitcad#3713).
                    if let ArcMode::Center { clockwise, .. } = mode
                        && let Some(EntityKind::Arc { start, end, .. }) =
                            edit.def.entity(id).map(|e| &e.kind)
                    {
                        drawn.made("end", if clockwise { *start } else { *end });
                    }
                    // A tangent arc from a position partway along a curve
                    // (mitcad#6025): its `inputs.from` is the point it
                    // starts at, the end nearer the position.
                    if let ArcMode::Tangent {
                        from: PointInput::At(given),
                        ..
                    } = mode
                        && let Some(EntityKind::Arc { start, end, .. }) =
                            edit.def.entity(id).map(|e| e.kind.clone())
                    {
                        let gap = |p: EntityUid| {
                            edit.at(p)
                                .map_or(f64::INFINITY, |q| (q[0] - given[0]).hypot(q[1] - given[1]))
                        };
                        drawn.made("from", if gap(start) <= gap(end) { start } else { end });
                    }
                    made_ref.push(Ref::Curve(id).to_string());
                }
                C::Polygon {
                    center,
                    vertex,
                    sides,
                    inscribed,
                    construction,
                    ..
                } => {
                    let center = drawn.read(edit, "center", &center)?;
                    let vertex = drawn.read(edit, "vertex", &vertex)?;
                    *made_ref =
                        curve_list(edit.polygon(center, vertex, sides, inscribed, construction)?);
                }
                C::Slot {
                    mode,
                    width,
                    a,
                    b,
                    center,
                    start,
                    end,
                    construction,
                    ..
                } => {
                    let m = mode.as_str();
                    let mode = match m {
                        "center_to_center" => SlotMode::CenterToCenter {
                            a: drawn.read(edit, "a", &need(a, "a", m)?)?,
                            b: drawn.read(edit, "b", &need(b, "b", m)?)?,
                        },
                        "center_point" => SlotMode::CenterPoint {
                            center: drawn.read(edit, "center", &need(center, "center", m)?)?,
                            end: drawn.read(edit, "end", &need(end, "end", m)?)?,
                        },
                        "arc" => SlotMode::Arc {
                            center: drawn.read(edit, "center", &need(center, "center", m)?)?,
                            start: drawn.read(edit, "start", &need(start, "start", m)?)?,
                            end: serde_json::from_value(need(end, "end", m)?).map_err(|_| {
                                "\"end\" of an arc slot is a direction point [x, y]".to_owned()
                            })?,
                        },
                        other => {
                            return Err(format!(
                                "unknown slot mode “{other}” (center_to_center, center_point, arc)"
                            ));
                        }
                    };
                    *made_ref = curve_list(edit.slot(mode, width, construction)?);
                }
                C::Ellipse {
                    center,
                    major,
                    minor_radius,
                    start,
                    end,
                    construction,
                    ..
                } => {
                    let center = drawn.read(edit, "center", &center)?;
                    let major = drawn.read(edit, "major", &major)?;
                    let arc = match (start, end) {
                        (Some(s), Some(e)) => {
                            Some((drawn.read(edit, "start", &s)?, drawn.read(edit, "end", &e)?))
                        }
                        (None, None) => None,
                        _ => return Err("an elliptical arc needs \"start\" and \"end\"".to_owned()),
                    };
                    let id = edit.ellipse(center, major, minor_radius, arc, construction)?;
                    made_ref.push(Ref::Curve(id).to_string());
                }
                C::Spline {
                    points,
                    degree,
                    closed,
                    construction,
                    tangents,
                    ..
                } => {
                    let mut read = Vec::with_capacity(points.len());
                    for (i, p) in points.iter().enumerate() {
                        read.push(drawn.read_at(edit, "points", Some(i), p)?);
                    }
                    let id = edit.spline(&read, degree, closed, construction)?;
                    // Fit points' own tangents (mitcad#2627).
                    if let Some(tangents) = tangents.filter(|t| t.iter().any(Option::is_some)) {
                        edit.set_spline_tangents(id, &tangents)?;
                    }
                    // An open spline's own two ends are its `inputs.start`
                    // and `inputs.end` (mitcad#4247), a control-point
                    // spline's too; a closed one has none.
                    if let Some((start, end)) = edit.def.entity(id).and_then(|e| e.kind.ends()) {
                        drawn.made("start", start);
                        drawn.made("end", end);
                    }
                    made_ref.push(Ref::Curve(id).to_string());
                }
                C::AddText {
                    text,
                    at,
                    height,
                    angle,
                    font,
                    bold,
                    italic,
                    align,
                    valign,
                    spacing,
                    frame,
                    path,
                    flip_x,
                    flip_y,
                    cap_height,
                    wrap,
                    line_spacing,
                    pen_align,
                    ink_top,
                    no_kerning,
                    glyphs,
                    font_file,
                    value,
                    width_scale,
                    frame_margin,
                    fit_frame,
                    ..
                } => {
                    // Numbers as they are given; a parameter or an expression
                    // sets its number below (mitcad#4328).
                    let given = |v: &Option<ValueInput>, default: f64| match v {
                        Some(ValueInput::Number(n)) => *n,
                        _ => default,
                    };
                    let numbers = [
                        (TextNumberKind::Height, Some(height.clone())),
                        (TextNumberKind::X, at.as_ref().map(|a| a[0].clone())),
                        (TextNumberKind::Y, at.as_ref().map(|a| a[1].clone())),
                        (TextNumberKind::Angle, angle.clone()),
                        (TextNumberKind::Spacing, spacing.clone()),
                        // mitcad#5708.
                        (TextNumberKind::LineSpacing, line_spacing.clone()),
                        (TextNumberKind::WidthScale, width_scale.clone()),
                        (TextNumberKind::FrameMargin, frame_margin.clone()),
                    ];
                    let at_given = at.is_some();
                    let mut t = SketchText {
                        glyphs,
                        angle: given(&angle, 0.0),
                        font,
                        bold,
                        italic,
                        align,
                        valign,
                        spacing: given(&spacing, 0.0),
                        path,
                        flip_x,
                        flip_y,
                        cap_height,
                        wrap,
                        line_spacing: given(&line_spacing, 0.0),
                        width_scale: given(&width_scale, 100.0),
                        frame_margin: given(&frame_margin, 0.0),
                        fit_frame,
                        pen_align,
                        ink_top,
                        no_kerning,
                        ..SketchText::new(
                            EntityUid(0),
                            &text,
                            [given(&numbers[1].1, 0.0), given(&numbers[2].1, 0.0)],
                            given(&numbers[0].1, 1.0),
                        )
                    };
                    // A text in a frame or on a path is placed by it.
                    let placed_by_itself = frame.is_none() && t.path.is_none();
                    // A text from a text parameter (mitcad#664) needs none of
                    // its own: the parameter's replaces it below.
                    let valued =
                        matches!(&value, Some(ValueInput::Name(v)) if !v.trim().is_empty());
                    if t.text.is_empty() && valued {
                        t.text = "?".to_owned();
                    }
                    if let Some(file) = font_file.as_deref().filter(|f| !f.is_empty()) {
                        mitcad_model::sketch::text::use_font_file(&mut t, file)?;
                    }
                    match (frame, at_given, t.path.is_some()) {
                        (Some(frame), _, _) => {
                            // The frame's turn as the angle is now.
                            let turn = match &angle {
                                Some(a) => edit.text_number_value(TextNumberKind::Angle, a)?,
                                None => 0.0,
                            };
                            t.angle = turn;
                            t.frame = edit.text_frame(&frame, turn)?;
                            if let Some((corner, _)) = edit.frame_corner(&t.frame) {
                                t.at = corner;
                            }
                        }
                        (None, false, false) => {
                            return Err("a text needs \"at\", a \"frame\" or a \"path\"".to_owned());
                        }
                        _ => {}
                    }
                    let id = edit.text(t)?;
                    // Its numbers that follow parameters (mitcad#4328); a
                    // number is set so too, checked.
                    for (of, v) in &numbers {
                        if let Some(v) = v
                            && (placed_by_itself || !of.placed())
                        {
                            edit.set_text_number(id, *of, v)?;
                        }
                    }
                    // Its text from a text parameter (mitcad#664).
                    edit.set_text_value(id, value.as_ref())?;
                    made_ref.push(format!("t{}", id.0));
                }
                C::EditText {
                    id,
                    text,
                    at,
                    height,
                    angle,
                    font,
                    bold,
                    italic,
                    align,
                    valign,
                    spacing,
                    path,
                    flip_x,
                    flip_y,
                    cap_height,
                    wrap,
                    line_spacing,
                    pen_align,
                    ink_top,
                    no_kerning,
                    font_file,
                    value,
                    width_scale,
                    frame_margin,
                    fit_frame,
                    ..
                } => {
                    let uid = mitcad_model::internal::ids::parse_number(&id, "t")
                        .map(EntityUid)
                        .ok_or_else(|| format!("{id} is not a text like \"t5\""))?;
                    let t = edit
                        .def
                        .texts
                        .iter_mut()
                        .find(|t| t.id == uid)
                        .ok_or_else(|| format!("text {id} does not exist"))?;
                    if let Some(v) = text {
                        t.text = v;
                    }
                    // The anchor, height, angle and spacing are set below,
                    // as numbers or parameters (mitcad#4328).
                    let font_changed = font.as_ref().is_some_and(|f| *f != t.font);
                    if let Some(v) = font {
                        t.font = v;
                    }
                    if let Some(v) = bold {
                        t.bold = v;
                    }
                    if let Some(v) = italic {
                        t.italic = v;
                    }
                    if let Some(v) = align {
                        t.align = v;
                    }
                    if let Some(v) = valign {
                        t.valign = v;
                    }
                    let put_on_path = path.is_some();
                    if let Some(v) = path {
                        t.path = Some(v);
                        t.frame.clear();
                    }
                    if let Some(v) = flip_x {
                        t.flip_x = v;
                    }
                    if let Some(v) = flip_y {
                        t.flip_y = v;
                    }
                    if let Some(v) = cap_height {
                        t.cap_height = v;
                    }
                    if let Some(v) = wrap {
                        t.wrap = v;
                    }
                    // The line spacing, the width scale and the frame margin
                    // are set below as numbers or parameters; Fit to Frame
                    // (mitcad#5708).
                    if let Some(v) = fit_frame {
                        t.fit_frame = v;
                    }
                    if let Some(v) = pen_align {
                        t.pen_align = v;
                    }
                    if let Some(v) = ink_top {
                        t.ink_top = v;
                    }
                    if let Some(v) = no_kerning {
                        t.no_kerning = v;
                    }
                    // A font file chosen, left for an installed font, or
                    // read again for a new string or style (mitcad#473).
                    match font_file.as_deref() {
                        Some("") => t.font_file = None,
                        Some(path) => mitcad_model::sketch::text::use_font_file(t, path)?,
                        None if font_changed => t.font_file = None,
                        None => {}
                    }
                    // Only a file chosen in this session is read again
                    // (mitcad#929).
                    if t.font_file.is_some() && !t.glyphs.as_ref().is_some_and(|g| g.fit(t)) {
                        mitcad_model::sketch::text::read_font_file_again(t).map_err(|e| {
                            format!(
                                "text {id}: {e}; choose the font file again for a new \
                                 string or style"
                            )
                        })?;
                    }
                    // Stored outlines of another string, font or style are
                    // dropped (mitcad#416).
                    if t.glyphs.as_ref().is_some_and(|g| !g.fit(t)) {
                        t.glyphs = None;
                    }
                    // Its numbers: a number its own, a parameter or an
                    // expression followed (mitcad#4328). A text put on a
                    // path is placed by it.
                    if put_on_path {
                        edit.drop_placed_text_numbers(uid);
                    }
                    let numbers = [
                        (TextNumberKind::Height, height),
                        (TextNumberKind::X, at.as_ref().map(|a| a[0].clone())),
                        (TextNumberKind::Y, at.as_ref().map(|a| a[1].clone())),
                        (TextNumberKind::Angle, angle),
                        (TextNumberKind::Spacing, spacing),
                        // mitcad#5708.
                        (TextNumberKind::LineSpacing, line_spacing),
                        (TextNumberKind::WidthScale, width_scale),
                        (TextNumberKind::FrameMargin, frame_margin),
                    ];
                    for (of, v) in &numbers {
                        if let Some(v) = v {
                            if *of == TextNumberKind::Angle && edit.text_in_frame(uid) {
                                // A text in a frame runs along it: its
                                // angle turns the frame (mitcad#6990).
                                edit.turn_text_frame(uid, v)?;
                            } else {
                                edit.set_text_number(uid, *of, v)?;
                            }
                        }
                    }
                    // Its text from a text parameter, or no longer
                    // (mitcad#664).
                    edit.set_text_value(uid, value.as_ref())?;
                    made_ref.push(id);
                }
                C::AddConstraint {
                    constraint,
                    auto,
                    near,
                    ..
                } => add_constraint_edit(edit, constraint, auto, near, joined_ref)?,
                C::AddDimension {
                    dimension,
                    value,
                    driven,
                    text,
                    scale_sketch,
                    tolerance,
                    ..
                } => {
                    // A driving angle on a side of a text's frame turns the
                    // frame and its text (mitcad#5708): the frame's
                    // Horizontal and Vertical become square corners first.
                    if let (DimensionKind::Angle { a, b, .. }, false) = (&dimension, driven) {
                        edit.free_text_frame_turn(&[*a, *b]);
                    }
                    let before = edit.redundancy().ok();
                    // The first driving dimension of a sketch drawn out of
                    // proportion scales it to itself (mitcad#860): measured
                    // before it is added.
                    let first = if scale_sketch && !driven {
                        edit.first_dimension_measure(&dimension)
                    } else {
                        None
                    };
                    let id = edit.add_dimension(dimension, value.as_ref(), driven, None)?;
                    if let (Some(before), false) = (before, driven) {
                        edit.require_needed(before)?;
                    }
                    let scaled = match first {
                        Some(measured) => edit.scale_to_dimension(id, measured)?,
                        None => None,
                    };
                    if let Some(factor) = scaled {
                        *joined_ref = Some(json!({"scaled": factor}));
                    }
                    if let Some(at) = text {
                        // Placed on the sketch as it was drawn: scaled with it.
                        let f = scaled.unwrap_or(1.0);
                        edit.set_text_position(id, [at[0] * f, at[1] * f])?;
                    }
                    if tolerance.is_some() {
                        edit.set_tolerance(id, tolerance)?;
                    }
                }
                C::SetDimension {
                    dimension,
                    value,
                    tolerance,
                    ..
                } => {
                    if value.is_none() && tolerance.is_none() {
                        Err("give the dimension a new value or a tolerance".to_owned())?;
                    }
                    if let Some(value) = &value {
                        // Not what blocks its own new value (mitcad#1566).
                        edit.changing.push(dimension);
                        edit.set_dimension(dimension, value)?;
                    }
                    if let Some(tolerance) = tolerance {
                        edit.set_tolerance(dimension, tolerance)?;
                    }
                }
                C::SetDriven {
                    dimension, driven, ..
                } => {
                    edit.changing.push(dimension);
                    let before = edit.redundancy().ok();
                    edit.set_driven(dimension, driven)?;
                    if let (Some(before), false) = (before, driven) {
                        edit.require_needed(before)?;
                    }
                }
                C::SetSigned {
                    dimension, signed, ..
                } => edit.set_signed(dimension, signed)?,
                C::SetDiameter {
                    dimension,
                    diameter,
                    ..
                } => edit.set_diameter(dimension, diameter, size_used)?,
                C::Remove { items, .. } => {
                    let items = items
                        .iter()
                        .map(|i| i.parse::<Item>())
                        .collect::<Result<Vec<_>, _>>()?;
                    edit.remove(&items)?;
                }
                C::SetConstruction {
                    curves,
                    construction,
                    ..
                } => edit.set_construction(&curves, construction)?,
                C::SetCenterline {
                    lines, centerline, ..
                } => edit.set_centerline(&lines, centerline)?,
                C::SetFixed {
                    entities, fixed, ..
                } => edit.set_fixed(&entities, fixed)?,
                C::Drag {
                    entity: None,
                    entities: Some(entities),
                    to: None,
                    by: Some(by),
                    radius: None,
                    ..
                } => {
                    // A selection dragged together (mitcad#837): every
                    // point of it pulled by the offset, a point shared by
                    // several of the entities once, in one solve.
                    if entities.is_empty() {
                        return Err("\"entities\" is empty".to_owned());
                    }
                    edit.drag_together(&entities, by)?;
                }
                C::Drag {
                    entity,
                    entities,
                    to,
                    by,
                    radius,
                    from,
                    ..
                } => {
                    let single = match (entity, entities) {
                        (Some(entity), None) => entity,
                        (Some(_), Some(_)) => {
                            return Err("give \"entity\" or \"entities\", not both".to_owned());
                        }
                        (None, Some(_)) => {
                            return Err("drag \"entities\" \"by\" an offset".to_owned());
                        }
                        (None, None) => {
                            return Err("give \"entity\" or \"entities\"".to_owned());
                        }
                    };
                    let target = match (single, to, by, radius, from) {
                        (Ref::Point(p), Some(to), None, None, None) => DragTarget::Point(p, to),
                        (Ref::Curve(c), None, Some(by), None, None) => DragTarget::By(c, by),
                        (Ref::Curve(c), None, None, Some(r), None) => DragTarget::Radius(c, r),
                        // A curve grabbed at a point of it (mitcad#3899).
                        (Ref::Curve(c), Some(to), None, None, Some(from)) => {
                            DragTarget::Grab(c, from, to)
                        }
                        _ => {
                            return Err(
                                "drag a point \"to\" a position, or a curve \"by\" an offset, \
                                 to a \"radius\" or \"from\" a point of it \"to\" a position"
                                    .to_owned(),
                            );
                        }
                    };
                    edit.drag(&[target])?;
                }
                C::Move {
                    entities,
                    texts,
                    by,
                    from,
                    to,
                    rotate,
                    copy,
                    hold,
                    ..
                } => {
                    // Texts (mitcad#1911): one in a frame moves its frame's
                    // rectangle with the entities; one on a path is refused.
                    let texts = texts
                        .iter()
                        .map(|t| {
                            mitcad_model::internal::ids::parse_number(t, "t")
                                .map(EntityUid)
                                .ok_or_else(|| format!("{t} is not a text like \"t5\""))
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    let mut moved = entities.clone();
                    for r in edit.text_carriers(&texts)? {
                        if !moved.contains(&r) {
                            moved.push(r);
                        }
                    }
                    if moved.is_empty() && texts.is_empty() {
                        return Err("give \"entities\" or \"texts\"".to_owned());
                    }
                    // A move is made once: coordinates written as
                    // expressions cannot follow parameters (mitcad#1912).
                    if by.as_ref().is_some_and(written_as_text) {
                        return Err(
                            "\"by\" of a move is read once, so it cannot follow parameters: \
                             give numbers"
                                .to_owned(),
                        );
                    }
                    let pivot = rotate.as_ref().and_then(|r| r.center.clone());
                    for (field, v) in [("from", &from), ("to", &to), ("rotate.center", &pivot)] {
                        if v.as_ref().is_some_and(written_as_text) {
                            return Err(format!(
                                "\"{field}\" of a move is read once, so it cannot follow \
                                 parameters: give numbers or an existing point"
                            ));
                        }
                    }
                    let by = by
                        .map(serde_json::from_value::<[f64; 2]>)
                        .transpose()
                        .map_err(|_| "\"by\" is an offset [dx, dy] of numbers".to_owned())?;
                    let map = match (by, from, to, rotate) {
                        (Some(by), None, None, None) => Map2::translation(by),
                        // Point to Point (mitcad#1563): both read where
                        // they are before the move.
                        (None, Some(from), Some(to), None) => {
                            let (a, b) = (place_of(edit, &from)?, place_of(edit, &to)?);
                            Map2::translation([b[0] - a[0], b[1] - a[1]])
                        }
                        (None, None, None, Some(r)) => {
                            // About the entities' middle when no pivot is
                            // given (mitcad#1563).
                            let center = match &r.center {
                                Some(center) => place_of(edit, center)?,
                                None => edit.middle_of_objects(&moved, &texts)?,
                            };
                            Map2::rotation(center, r.angle)
                        }
                        _ => {
                            return Err(
                                "give \"by\", \"from\" and \"to\", or \"rotate\"".to_owned()
                            );
                        }
                    };
                    let copies = if copy {
                        let copies = if moved.is_empty() {
                            std::collections::BTreeMap::new()
                        } else {
                            edit.copy_entities(&moved, &map, &Default::default(), true)?
                        };
                        for r in &entities {
                            if let Some(c) = copies.get(&r.uid()) {
                                made_ref.push(r.with_uid(*c).to_string());
                            }
                        }
                        for t in edit.copy_texts(&texts, &map, &copies)? {
                            made_ref.push(format!("t{}", t.0));
                        }
                        copies
                    } else {
                        if !moved.is_empty() {
                            edit.move_entities(&moved, &map)?;
                        }
                        edit.move_texts(&texts, &map)?;
                        std::collections::BTreeMap::new()
                    };
                    // Held where it was dropped (mitcad#1645), in this step.
                    if !hold.is_empty() {
                        edit.hold_moved(&hold, &copies);
                    }
                }
                C::Trim { curve, at, .. } => edit.trim(curve, at)?,
                C::Extend { curve, at, .. } => {
                    if let Some(p) = edit.extend(curve, at)? {
                        *joined_ref = Some(json!({"joined": Ref::Point(p)}));
                    }
                }
                C::Break {
                    curve, at, mode, ..
                } => {
                    use mitcad_model::sketch::modify::{BreakAt, BreakMode};
                    let mode = match mode.as_deref() {
                        None | Some("crossings") => BreakMode::Crossings,
                        Some("point") => BreakMode::Point,
                        Some(other) => {
                            return Err(format!(
                                "\"mode\" of a break is \"crossings\" or \"point\", not \"{other}\""
                            ));
                        }
                    };
                    let at = match &at {
                        Value::String(text) => match text.parse::<Ref>() {
                            Ok(Ref::Point(p)) => BreakAt::Point(p),
                            _ => {
                                return Err(format!(
                                    "\"at\" is a position [x, y] or a point id, not \"{text}\""
                                ));
                            }
                        },
                        other => {
                            BreakAt::At(serde_json::from_value::<[f64; 2]>(other.clone()).map_err(
                                |_| "\"at\" is a position [x, y] or a point id".to_owned(),
                            )?)
                        }
                    };
                    use mitcad_model::sketch::modify::BreakOutcome;
                    match edit.break_or_separate(curve, at, mode)? {
                        BreakOutcome::Pieces(pieces) => *made_ref = curve_list(pieces),
                        // Split at Point at a joint separates it
                        // (mitcad#5551): `made` the curve, `separated` what
                        // was done.
                        BreakOutcome::Separated(separated) => {
                            *made_ref = curve_list(vec![curve]);
                            *joined_ref = Some(json!({"separated": separation_json(&separated)}));
                        }
                    }
                }
                C::Fillet {
                    a,
                    b,
                    curves,
                    points,
                    radius,
                    ..
                } => match (a, b, curves, points) {
                    (Some(a), Some(b), None, None) => {
                        let arc = edit.fillet(a, b, &radius)?;
                        made_ref.push(Ref::Curve(arc).to_string());
                    }
                    (None, None, curves, points) if curves.is_some() || points.is_some() => {
                        let arcs = edit.fillet_corners(
                            &curves.unwrap_or_default(),
                            &points.unwrap_or_default(),
                            &radius,
                        )?;
                        *made_ref = curve_list(arcs);
                    }
                    _ => {
                        return Err(
                            "a fillet takes \"a\" and \"b\", or \"curves\" and/or \"points\""
                                .to_owned(),
                        );
                    }
                },
                C::Chamfer {
                    a,
                    b,
                    curves,
                    points,
                    flip,
                    distance,
                    distance2,
                    angle,
                    ..
                } => {
                    let some = |list: &Option<Vec<EntityUid>>| {
                        list.as_ref().is_some_and(|l| !l.is_empty())
                    };
                    let corners = some(&curves) || some(&points);
                    match (a, b, curves.is_some() || points.is_some()) {
                        (Some(a), Some(b), false) => {
                            if flip.is_some() {
                                return Err("\"flip\" goes with \"curves\" and \"points\": with \
                                            \"a\" and \"b\", their order decides which line \
                                            takes the distance"
                                    .to_owned());
                            }
                            let line =
                                edit.chamfer(a, b, &distance, distance2.as_ref(), angle.as_ref())?;
                            made_ref.push(Ref::Curve(line).to_string());
                        }
                        (None, None, true) if corners => {
                            let lines = edit.chamfer_corners(
                                &curves.unwrap_or_default(),
                                &points.unwrap_or_default(),
                                &flip.unwrap_or_default(),
                                &distance,
                                distance2.as_ref(),
                                angle.as_ref(),
                            )?;
                            *made_ref = curve_list(lines);
                        }
                        _ => {
                            return Err(
                                "a chamfer takes \"a\" and \"b\", or \"curves\" and/or \"points\" \
                                 (not empty)"
                                    .to_owned(),
                            );
                        }
                    }
                }
                C::Offset {
                    curves,
                    distance,
                    corners,
                    direction,
                    distance2,
                    keep_construction,
                    constrained,
                    construction,
                    ..
                } => {
                    // Both sides at once (mitcad#3215), the sources'
                    // construction mode kept when asked (mitcad#3835);
                    // construction geometry, and unlinked from the source
                    // in the same step (mitcad#3860).
                    let round = corners.round();
                    let keep = keep_construction;
                    let (ids, made) = match (direction, &distance2) {
                        (OffsetDirection::OneSide, None) => {
                            let (id, made) = edit.offset_cornered_as(
                                &curves,
                                &distance,
                                round,
                                keep,
                                construction,
                            )?;
                            (vec![id], made)
                        }
                        (OffsetDirection::TwoSides, Some(d2)) => {
                            let (ids, made) = edit.offset_both_sides_as(
                                &curves,
                                &distance,
                                Some(d2),
                                round,
                                keep,
                                construction,
                            )?;
                            (ids.to_vec(), made)
                        }
                        (OffsetDirection::Symmetric, None) => {
                            let (ids, made) = edit.offset_both_sides_as(
                                &curves,
                                &distance,
                                None,
                                round,
                                keep,
                                construction,
                            )?;
                            (ids.to_vec(), made)
                        }
                        (OffsetDirection::TwoSides, None) => {
                            return Err(
                                "two_sides needs distance2, the other side's distance".to_owned()
                            );
                        }
                        (_, Some(_)) => {
                            return Err("distance2 is the other side's distance of two_sides only"
                                .to_owned());
                        }
                    };
                    if !constrained {
                        edit.unlink_new_offsets(&ids)?;
                    }
                    *made_ref = curve_list(made);
                }
                C::Mirror { entities, axis, .. } => {
                    let axis = mirror_axis(edit, &axis)?;
                    *made_ref = edit
                        .mirror(&entities, axis)?
                        .iter()
                        .map(ToString::to_string)
                        .collect();
                }
                C::CircularPattern {
                    entities,
                    center,
                    count,
                    angle,
                    symmetric,
                    radial_count,
                    radial_spacing,
                    ..
                } => {
                    // A centre written as expressions is a new point held by
                    // dimensions instead of fixed (mitcad#1912).
                    let held = written_as_text(&center);
                    let center = if held {
                        drawn.read(edit, "center", &held_whole(&center))?
                    } else {
                        point(&center)?
                    };
                    let options = CircularOptions {
                        symmetric,
                        radial_count: radial_count.unwrap_or(1),
                        radial_spacing: radial_spacing.as_ref(),
                    };
                    let id =
                        edit.circular_pattern_with(&entities, center, count, &angle, options)?;
                    if held {
                        free_center(edit, id);
                    }
                    *made_ref = pattern_made(&edit.def, id);
                }
                C::RectangularPattern {
                    entities,
                    direction,
                    direction2,
                    count,
                    spacing,
                    symmetric,
                    guide,
                    size_increment,
                    distance_type,
                    gap,
                    ..
                } => {
                    let options = RectangularOptions {
                        guide,
                        size_increment: size_increment.as_ref().map(|s| (s.dimension, &s.step)),
                        distance_type,
                        gap: gap.as_ref().map(|[a, b]| [a, b]),
                    };
                    let id = edit.rectangular_pattern_with(
                        &entities,
                        direction,
                        direction2,
                        count,
                        [&spacing[0], &spacing[1]],
                        symmetric,
                        options,
                    )?;
                    *made_ref = pattern_made(&edit.def, id);
                }
                C::EditPattern {
                    pattern,
                    count,
                    angle,
                    spacing,
                    direction,
                    direction2,
                    center,
                    entities,
                    symmetric,
                    radial_count,
                    radial_spacing,
                    guide,
                    size_increment,
                    distance_type,
                    gap,
                    ..
                } => {
                    let held = center.as_ref().is_some_and(written_as_text);
                    let center = match &center {
                        Some(c) if held => Some(drawn.read(edit, "center", &held_whole(c))?),
                        Some(c) => Some(point(c)?),
                        None => None,
                    };
                    let change = PatternChange {
                        count: count.as_ref().map(pattern_count).transpose()?,
                        angle,
                        spacing,
                        direction,
                        direction2,
                        center,
                        entities,
                        symmetric: symmetric.as_ref().map(pattern_symmetric).transpose()?,
                        radial_count,
                        radial_spacing,
                        guide,
                        size_increment,
                        distance_type,
                        gap,
                    };
                    edit.edit_pattern(pattern, &change)?;
                    if held {
                        free_center(edit, pattern);
                    }
                    *made_ref = pattern_made(&edit.def, pattern);
                }
                C::EditOffset {
                    offset,
                    distance,
                    flip,
                    corners,
                    distance2,
                    direction,
                    ..
                } => {
                    // Both sides of a Two Sides or Symmetric offset
                    // (mitcad#3215); One Side and a pair turned into each
                    // other (mitcad#3374).
                    edit.edit_offset_sides(
                        offset,
                        distance.as_ref(),
                        distance2.as_ref(),
                        direction.map(OffsetDirection::sides),
                        flip,
                    )?;
                    if let Some(corners) = corners {
                        edit.set_offset_corners(offset, corners.round())?;
                    }
                    let mut made = Vec::new();
                    for k in std::iter::once(offset).chain(edit.other_side(offset)) {
                        if let Some(o) = edit.def.offsets.iter().find(|o| o.id == k) {
                            made.extend(o.made());
                        }
                    }
                    *made_ref = curve_list(made);
                }
                C::SetDimensionText {
                    dimension, text, ..
                } => edit.set_text_position(dimension, text)?,
                C::AddEqualSpacing {
                    anchors,
                    mode,
                    direction,
                    keep_order,
                    dimension,
                    spacing,
                    driven,
                    text,
                    ..
                } => {
                    let input = SpacingInput {
                        anchors,
                        mode,
                        direction,
                        keep_order,
                    };
                    let dimension = match (dimension || spacing.is_some() || driven, driven) {
                        (false, _) => SpacingDimension::None,
                        (true, true) => SpacingDimension::Driven,
                        (true, false) => SpacingDimension::Driving(spacing),
                    };
                    // Refused, not added in part, when it or its dimension
                    // is implied by the others or contradicts them.
                    let before = edit.redundancy().ok();
                    let (id, dim) = edit.add_equal_spacing(&input, &dimension)?;
                    if let Some(before) = before {
                        edit.require_spacing_needed(before.redundant, id)?;
                    }
                    if let (Some(dim), Some(at)) = (dim, text) {
                        edit.set_text_position(dim, at)?;
                    }
                    made_ref.push(id.to_string());
                }
                C::EditEqualSpacing {
                    constraint,
                    anchors,
                    mode,
                    direction,
                    keep_order,
                    ..
                } => {
                    let before = edit.redundancy().ok();
                    edit.edit_equal_spacing(constraint, anchors, mode, direction, keep_order)?;
                    if let Some(before) = before {
                        edit.require_spacing_needed(before.redundant, constraint)?;
                    }
                    made_ref.push(constraint.to_string());
                }
                C::AddCode {
                    text,
                    at,
                    module,
                    angle,
                    kind,
                    ecc,
                    ..
                } => {
                    // Its module size and corner (mitcad#4390): a number is
                    // the code's own, as before; a parameter or an
                    // expression gives its value now, and the code follows
                    // it (set below, as `sketch.edit_code` sets it).
                    let numbers = [
                        (TextNumberKind::Height, module),
                        (TextNumberKind::X, at.as_ref().map(|a| a[0].clone())),
                        (TextNumberKind::Y, at.as_ref().map(|a| a[1].clone())),
                    ];
                    let mut now = [1.0, 0.0, 0.0];
                    for (i, (of, v)) in numbers.iter().enumerate() {
                        match v {
                            None => {}
                            Some(ValueInput::Number(n)) => now[i] = *n,
                            Some(v) => now[i] = edit.text_number_value(*of, v)?,
                        }
                    }
                    let t = SketchText {
                        angle,
                        code: Some(mitcad_model::sketch::SketchCode { kind, ecc }),
                        ..SketchText::new(EntityUid(0), &text, [now[1], now[2]], now[0])
                    };
                    code_fits(&t)?;
                    let id = edit.text(t)?;
                    for (of, v) in &numbers {
                        if let Some(v @ ValueInput::Name(_)) = v {
                            edit.set_text_number(id, *of, v)?;
                        }
                    }
                    made_ref.push(format!("t{}", id.0));
                }
                C::EditCode {
                    id,
                    text,
                    at,
                    module,
                    angle,
                    ecc,
                    ..
                } => {
                    let uid = mitcad_model::internal::ids::parse_number(&id, "t")
                        .map(EntityUid)
                        .ok_or_else(|| format!("{id} is not a code like \"t5\""))?;
                    let t = edit
                        .def
                        .texts
                        .iter_mut()
                        .find(|t| t.id == uid && t.code.is_some())
                        .ok_or_else(|| format!("code {id} does not exist"))?;
                    if let Some(v) = text {
                        t.text = v;
                    }
                    if let Some(v) = angle {
                        t.angle = v;
                    }
                    if let (Some(v), Some(code)) = (ecc, t.code.as_mut()) {
                        code.ecc = v;
                    }
                    // Its module size and corner: numbers, or parameters or
                    // expressions it follows (mitcad#4328).
                    let numbers = [
                        (TextNumberKind::Height, module),
                        (TextNumberKind::X, at.as_ref().map(|a| a[0].clone())),
                        (TextNumberKind::Y, at.as_ref().map(|a| a[1].clone())),
                    ];
                    for (of, v) in &numbers {
                        if let Some(v) = v {
                            edit.set_text_number(uid, *of, v)?;
                        }
                    }
                    let t = edit
                        .def
                        .texts
                        .iter()
                        .find(|t| t.id == uid)
                        .ok_or_else(|| format!("code {id} does not exist"))?;
                    code_fits(t)?;
                    made_ref.push(id);
                }
                C::SetActive {
                    items,
                    active,
                    reason,
                    ..
                } => {
                    // Activated only where the sketch then solves without
                    // over-constraining it (mitcad#721).
                    let before = edit.redundancy().ok();
                    let changed = edit.set_active(&items, active, reason.as_deref())?;
                    if active && !changed.is_empty() {
                        // In words, without the ids (mitcad#1566): a
                        // conflict names what blocks the activation; the
                        // ids are the command's `items`.
                        edit.changing.extend(changed.iter().copied());
                        let refused = |e: String| format!("cannot be activated: {e}");
                        edit.check_solves().map_err(refused)?;
                        if let Some(before) = before {
                            edit.require_needed(before).map_err(refused)?;
                        }
                    }
                    made_ref.extend(changed.iter().map(ToString::to_string));
                }
                C::InsertSplinePoint { curve, at, .. } => {
                    let p = edit.insert_spline_point(curve, at)?;
                    made_ref.push(Ref::Point(p).to_string());
                }
                C::RemoveSplinePoint { curve, point, .. } => {
                    edit.remove_spline_point(curve, point)?;
                }
                C::Scale {
                    factor,
                    center,
                    entities,
                    dimensions,
                    copy,
                    angle,
                    ..
                } => {
                    // A scale is made once (mitcad#1912).
                    if center.as_ref().is_some_and(written_as_text) {
                        return Err("\"center\" of a scale is read once, so it cannot follow \
                             parameters: give numbers or an existing point"
                            .to_owned());
                    }
                    let center = match center.as_ref().map(point).transpose()? {
                        None => [0.0, 0.0],
                        Some(PointInput::At(at)) => at,
                        Some(PointInput::Existing(p)) => edit.at(p)?,
                    };
                    match entities {
                        None if dimensions == ScaleDimensions::Scale && !copy && angle == 0.0 => {
                            edit.scale(factor, center)?;
                        }
                        // Sketch Scale (mitcad#2109): the selection, or
                        // the whole sketch's own geometry and texts; turned
                        // by `angle` too (mitcad#2811).
                        entities => {
                            let (entities, texts) = scale_objects(edit, entities)?;
                            let by = ScaleMap {
                                factor,
                                center,
                                angle,
                            };
                            *made_ref =
                                edit.scale_selection(&entities, &texts, by, dimensions, copy)?;
                        }
                    }
                }
                C::BlendCurve {
                    curve1,
                    at1,
                    curve2,
                    at2,
                    continuity,
                    ..
                } => {
                    // Model edges were projected into the sketch before
                    // (mitcad#4138, `sketch_blend_edges.rs`): curves here.
                    let (curve1, at1) = super::sketch_blend_edges::sketch_end(&curve1, &at1, "1")?;
                    let (curve2, at2) = super::sketch_blend_edges::sketch_end(&curve2, &at2, "2")?;
                    let blend = edit.blend_curve(curve1, at1, curve2, at2, continuity)?;
                    made_ref.push(Ref::Curve(blend.spline).to_string());
                }
                C::ExtendToMeet {
                    a,
                    b,
                    at_a,
                    at_b,
                    result,
                    ..
                } => {
                    let met = edit.extend_to_meet(a, at_a, b, at_b, result)?;
                    *joined_ref = Some(json!({
                        "joined": Ref::Point(met.point),
                        "results": met.results,
                        "result": met.result,
                    }));
                }
                C::Conic {
                    start,
                    end,
                    apex,
                    rho,
                    construction,
                    ..
                } => {
                    let start = drawn.read(edit, "start", &start)?;
                    let end = drawn.read(edit, "end", &end)?;
                    let apex = drawn.read(edit, "apex", &apex)?;
                    let id = edit.conic(start, end, apex, rho.as_ref(), construction)?;
                    made_ref.push(Ref::Curve(id).to_string());
                }
                C::SetRho { curve, rho, .. } => {
                    edit.set_conic_rho(curve, &rho)?;
                }
                C::EquationCurve {
                    mode,
                    x,
                    y,
                    r,
                    start,
                    end,
                    tolerance,
                    construction,
                    variable_unit,
                    ..
                } => {
                    let input = EquationInput {
                        mode,
                        x,
                        y,
                        r,
                        start: Some(start),
                        end: Some(end),
                        tolerance,
                        construction: Some(construction),
                        variable_unit,
                    };
                    let curve = edit.equation_curve(&input)?;
                    made_ref.push(Ref::Curve(curve.curve).to_string());
                    *joined_ref = Some(equation_made_json(&curve));
                }
                C::EditEquationCurve {
                    curve,
                    mode,
                    x,
                    y,
                    r,
                    start,
                    end,
                    tolerance,
                    construction,
                    variable_unit,
                    ..
                } => {
                    let input = EquationInput {
                        mode,
                        x,
                        y,
                        r,
                        start,
                        end,
                        tolerance,
                        construction,
                        variable_unit,
                    };
                    let edited = edit.edit_equation_curve(curve, &input)?;
                    *joined_ref = Some(equation_made_json(&edited));
                }
                C::Airfoil {
                    profile,
                    designation,
                    trailing_edge,
                    chord,
                    incidence_angle,
                    pivot_ratio,
                    x,
                    y,
                    ..
                } => {
                    let fields = AirfoilFields {
                        profile,
                        designation,
                        replace_formulas: false,
                        trailing_edge,
                        chord,
                        incidence_angle,
                        pivot_ratio,
                        x,
                        y,
                    };
                    let (curves, answer) = sketch_airfoils::draw(edit, None, fields)?;
                    *made_ref = curves;
                    *joined_ref = Some(answer);
                }
                C::EditAirfoil {
                    airfoil,
                    profile,
                    designation,
                    replace_formulas,
                    trailing_edge,
                    chord,
                    incidence_angle,
                    pivot_ratio,
                    x,
                    y,
                    ..
                } => {
                    let fields = AirfoilFields {
                        profile,
                        designation,
                        replace_formulas,
                        trailing_edge,
                        chord,
                        incidence_angle,
                        pivot_ratio,
                        x,
                        y,
                    };
                    let (_, answer) = sketch_airfoils::draw(edit, Some(airfoil), fields)?;
                    *joined_ref = Some(answer);
                }
                C::SetProfileBoundary {
                    curves, boundary, ..
                } => edit.set_profile_boundary(&curves, boundary)?,
                C::SetSplineTangent {
                    curve,
                    point,
                    tangent,
                    to,
                    side,
                    automatic,
                    ..
                } => {
                    use mitcad_model::sketch::spline_tangents::TangentChange;
                    let change = match (tangent, to, automatic) {
                        (Some(d), None, false) => TangentChange::Set(d),
                        (None, Some(to), false) => TangentChange::Handle { side, to },
                        (None, None, true) => TangentChange::Automatic,
                        _ => {
                            return Err(
                                "give one of \"tangent\", \"to\" or \"automatic\"".to_owned()
                            );
                        }
                    };
                    edit.set_spline_tangent(curve, point, change)?;
                }
                C::PrintableCircle {
                    center,
                    diameter,
                    cap_angle,
                    construction,
                    rotation,
                    ..
                } => {
                    let center = drawn.read(edit, "center", &center)?;
                    let made = edit.printable_circle(
                        center,
                        &diameter,
                        cap_angle.as_ref(),
                        rotation.as_ref(),
                        construction,
                    )?;
                    *made_ref = curve_list(made.outline());
                }
                C::SeparatePoint { point, curves, .. } => {
                    let curves = curves
                        .unwrap_or_default()
                        .iter()
                        .map(|c| EntityUid::parse_curve(c).map_err(|e| e.to_string()))
                        .collect::<Result<Vec<_>, _>>()?;
                    let separated = edit.separate_point(point, &curves)?;
                    // `made` the new points; `separated` what was done.
                    *made_ref = separated
                        .freed
                        .iter()
                        .map(|(_, p)| Ref::Point(*p).to_string())
                        .collect();
                    *joined_ref = Some(json!({"separated": separation_json(&separated)}));
                }
                C::Create { .. }
                | C::AddRectangle { .. }
                | C::AddCircle { .. }
                | C::Project { .. }
                | C::ImportDxf { .. }
                | C::CleanUpProjections { .. }
                | C::CleanUpStaleProjections { .. }
                | C::ProjectAgain { .. }
                | C::ConvertProjected { .. }
                | C::FreezeProjection { .. }
                | C::ImportSvg { .. }
                | C::Axis { .. }
                | C::Paste { .. }
                | C::InsertBlock { .. }
                | C::ExplodeBlock { .. }
                | C::AutoConstrain { .. }
                | C::RedefinePlane(_)
                | C::ExplodeText { .. }
                | C::ImportPoints { .. }
                | C::ConvertToCurve { .. }
                | C::SetProjectionLink { .. }
                | C::EditConvertToCurve { .. }
                | C::SimplifySpline { .. }
                | C::ProjectSketchAgain { .. }
                | C::ImportDxfLayers { .. }
                | C::JoinOpenEnds { .. }
                | C::CloseWithLine { .. }
                | C::RemoveDuplicates { .. }
                | C::MergeRegions { .. }
                | C::FitLinesAndArcs { .. }
                | C::CheckSketch { .. }
                | C::CleanUp { .. } => {
                    unreachable!("handled above")
                }
            }
            *inputs_ref = drawn.finish(edit)?;
            Ok(())
        })?;
        let mut value = report_json(&report, self.sketch_def(sketch));
        if !made.is_empty() {
            value["made"] = json!(made);
        }
        // The point at each point input as written, and the dimensions
        // that hold coordinates written as expressions (mitcad#1897).
        if !inputs.points.is_empty() {
            value["inputs"] = input_points_json(&inputs);
        }
        if !inputs.coordinates.is_empty() {
            let coordinates: Vec<Value> = inputs
                .coordinates
                .iter()
                .map(|c| {
                    json!({"point": Ref::Point(c.point).to_string(), "axis": c.axis,
                           "dimension": c.dimension.to_string(), "expression": c.expression,
                           "parameter": c.parameter})
                })
                .collect();
            value["coordinates"] = json!(coordinates);
        }
        if let Some(Value::Object(fields)) = joined {
            for (key, field) in fields {
                value[key.as_str()] = field;
            }
        }
        Ok(value)
    }

    fn clean_up_projections(&mut self, sketch: FeatureUid, merge: bool) -> Result<Value, ApiError> {
        let before: Vec<String> = self
            .sketch_output(sketch)
            .map(|o| o.regions.iter().map(|r| r.key.to_string()).collect())
            .unwrap_or_default();
        let (removed, report) =
            self.edit_sketch(sketch, "Clean Up Projections in {sketch}", |edit| {
                edit.clean_up_projections(merge)
            })?;
        let curve = |id: EntityUid| Ref::Curve(id).to_string();
        let mut warnings = Vec::new();
        for (how, what, word) in [
            (Removal::Same, "the same as another", "as"),
            (Removal::On, "on a longer line", "on"),
            (Removal::Joined, "joined to a line it overlaps", "into"),
        ] {
            let list: Vec<String> = removed
                .iter()
                .filter(|r| r.how == how)
                .map(|r| format!("{} ({word} {})", curve(r.curve), curve(r.kept)))
                .collect();
            if !list.is_empty() {
                warnings.push(format!(
                    "{} {what} removed: {}",
                    if list.len() == 1 { "1 curve" } else { "curves" },
                    list.join(", ")
                ));
            }
        }
        for r in &removed {
            if let Some(source) = &r.link {
                warnings.push(format!(
                    "{} followed {source}; {} in its place does not (a merged curve follows \
                     one source and is not split again when the sources differ)",
                    curve(r.curve),
                    curve(r.kept)
                ));
            }
        }
        warnings.extend(self.renamed_regions(sketch, &before));
        let cleaned: Vec<Value> = removed
            .iter()
            .map(|r| {
                json!({"curve": curve(r.curve), "kept": curve(r.kept), "how": r.how.name(),
                       "link": r.link})
            })
            .collect();
        let mut value = report_json(&report, self.sketch_def(sketch));
        value["cleaned"] = json!(cleaned);
        value["warnings"] = json!(warnings);
        Ok(value)
    }

    fn clean_up_stale_projections(&mut self, sketch: FeatureUid) -> Result<Value, ApiError> {
        let output = self.sketch_output(sketch).ok_or_else(|| {
            ApiError(format!(
                "{sketch} has not evaluated: which of its projected curves are stale is not known"
            ))
        })?;
        let follow = output.follow.to_vec();
        let texts = output.texts.to_vec();
        let before: Vec<String> = output.regions.iter().map(|r| r.key.to_string()).collect();
        let used = self.used_regions(sketch);
        let (cleaned, report) =
            self.edit_sketch(sketch, "Clean Up Stale Projections in {sketch}", |edit| {
                edit.clean_up_stale_projections(&follow, &used, &texts)
            })?;
        let curves = |ids: &[EntityUid]| -> Vec<String> {
            ids.iter().map(|id| Ref::Curve(*id).to_string()).collect()
        };
        let counted = |n: usize, what: &str| {
            if n == 1 {
                format!("1 stale {what}")
            } else {
                format!("{n} stale {what}s")
            }
        };
        let mut warnings = Vec::new();
        if !cleaned.removed.is_empty() {
            warnings.push(format!(
                "{} removed: {}",
                counted(cleaned.removed.len(), "curve"),
                curves(&cleaned.removed).join(", ")
            ));
        }
        if !cleaned.trimmed.is_empty() {
            warnings.push(format!(
                "{} trimmed to the regions later features use: {}",
                counted(cleaned.trimmed.len(), "line"),
                curves(&cleaned.trimmed).join(", ")
            ));
        }
        if !cleaned.unlinked.is_empty() {
            // One and several as whole messages (mitcad#1284).
            warnings.push(if cleaned.unlinked.len() == 1 {
                format!(
                    "unlinked, its curves kept as fixed references: the projection of {}",
                    cleaned.unlinked.join(", ")
                )
            } else {
                format!(
                    "unlinked, their curves kept as fixed references: the projections of {}",
                    cleaned.unlinked.join(", ")
                )
            });
        }
        for why in [Keep::Region, Keep::UserCurve, Keep::Constrained, Keep::Used] {
            let ids: Vec<EntityUid> = cleaned
                .kept
                .iter()
                .filter(|(_, w)| *w == why)
                .map(|(id, _)| *id)
                .collect();
            if !ids.is_empty() {
                warnings.push(format!(
                    "{} kept, {}: {}",
                    counted(ids.len(), "curve"),
                    why.words(),
                    curves(&ids).join(", ")
                ));
            }
        }
        warnings.extend(self.renamed_regions(sketch, &before));
        let kept: Vec<Value> = cleaned
            .kept
            .iter()
            .map(|(id, why)| json!({"curve": Ref::Curve(*id).to_string(), "why": why.name()}))
            .collect();
        // What a preview shows: the removed curves as they were, and the
        // pieces trimmed off (mitcad#252).
        let removed_geometry: Vec<Value> = cleaned
            .removed_geometry
            .iter()
            .map(|(id, kind, curve)| {
                json!({"curve": Ref::Curve(*id).to_string(), "type": kind,
                       "geometry": curve_json(curve)})
            })
            .collect();
        let cut: Vec<Value> = cleaned
            .cut
            .iter()
            .map(|(id, from, to)| {
                json!({"line": Ref::Curve(*id).to_string(), "start": from, "end": to})
            })
            .collect();
        let mut value = report_json(&report, self.sketch_def(sketch));
        value["stale"] = json!({
            "removed": curves(&cleaned.removed),
            "trimmed": curves(&cleaned.trimmed),
            "unlinked": cleaned.unlinked,
            "kept": kept,
            "preview": {"removed": removed_geometry, "cut": cut},
        });
        value["warnings"] = json!(warnings);
        Ok(value)
    }

    fn project_again(
        &mut self,
        sketch: FeatureUid,
        projection: Option<&Value>,
        successor: Option<&str>,
    ) -> Result<Value, ApiError> {
        let output = self.sketch_output(sketch).ok_or_else(|| {
            ApiError(format!(
                "{sketch} has not evaluated: which of its projections do not follow their \
                 sources is not known"
            ))
        })?;
        let follow = output.follow.to_vec();
        let before: Vec<String> = output.regions.iter().map(|r| r.key.to_string()).collect();
        let def = self
            .sketch_def(sketch)
            .ok_or_else(|| ApiError(format!("{sketch} is not a sketch")))?;
        let which: Vec<usize> = match (projection, successor) {
            (Some(selector), _) => vec![projection_index(def, selector)?],
            // A successor without a projection: the one lost projection
            // that has it among its candidates (mitcad#1784).
            (None, Some(name)) => follow
                .iter()
                .filter(|r| r.candidates.iter().any(|(n, _)| n == name))
                .map(|r| r.projection)
                .take(1)
                .collect(),
            (None, None) => again_candidates(&follow),
        };
        if which.is_empty() {
            return Err(ApiError(
                "nothing to project again: every linked projection follows its source, or its \
                 source is gone"
                    .to_owned(),
            ));
        }
        let (again, report) =
            self.edit_sketch(
                sketch,
                "Project Again in {sketch}",
                |edit| match successor {
                    Some(name) => Ok(vec![edit.project_again_from(&follow, which[0], name)?]),
                    None => edit.project_again(&follow, &which),
                },
            )?;
        let mut warnings: Vec<String> = Vec::new();
        let mut done: Vec<Value> = Vec::new();
        for one in &again {
            let names = |refs: &[Ref]| -> String {
                refs.iter()
                    .map(ToString::to_string)
                    .collect::<Vec<String>>()
                    .join(", ")
            };
            if !one.kept.is_empty() {
                let kept: Vec<Ref> = one.kept.iter().map(|(r, _)| *r).collect();
                let mut by: Vec<String> = one.kept.iter().flat_map(|(_, h)| h.clone()).collect();
                by.sort();
                by.dedup();
                // In plain words for a person, the ids for agents
                // (mitcad#1612).
                let said = if kept.len() == 1 {
                    "a projection: a curve kept as a construction reference, held by \
                     constraints that could not be carried over"
                        .to_owned()
                } else {
                    format!(
                        "a projection: {} curves kept as construction references, held by \
                         constraints that could not be carried over",
                        kept.len()
                    )
                };
                warnings.push(
                    notice::FeatureError::new(said)
                        .with_detail(format!(
                            "the projection of {}: {} kept as construction references, held by {} \
                             that could not be carried over",
                            one.source,
                            names(&kept),
                            by.join(", ")
                        ))
                        .text(),
                );
            }
            for same in &one.same {
                warnings.push(
                    notice::FeatureError::new(
                        "a curve is in the sketch already: not projected again",
                    )
                    .with_detail(format!(
                        "c{} is in the sketch already: not projected again",
                        same.0
                    ))
                    .text(),
                );
            }
            let carried: Vec<Value> = one
                .carried
                .iter()
                .map(|(from, to)| json!({"from": from.to_string(), "to": to.to_string()}))
                .collect();
            let kept: Vec<Value> = one
                .kept
                .iter()
                .map(|(entity, by)| {
                    let mut by = by.clone();
                    by.sort();
                    by.dedup();
                    json!({"entity": entity.to_string(), "held_by": by})
                })
                .collect();
            let left: Vec<String> = one.left.iter().map(ToString::to_string).collect();
            done.push(json!({
                "source": one.source,
                "carried": carried,
                "kept": kept,
                "left": left,
            }));
        }
        warnings.extend(self.renamed_regions(sketch, &before));
        let mut value = report_json(&report, self.sketch_def(sketch));
        value["again"] = json!(done);
        value["warnings"] = json!(warnings);
        Ok(value)
    }

    fn sketch_axis(&mut self, sketch: FeatureUid, axis: &str) -> Result<Value, ApiError> {
        use mitcad_model::sketch::axes::{AxisPick, existing};
        let pick = AxisPick::parse(axis).map_err(ApiError)?;
        let def = self
            .sketch_def(sketch)
            .ok_or_else(|| ApiError(format!("{sketch} is not a sketch")))?;
        if let Some(id) = existing(def, pick) {
            let entity = def.entity(id).expect("found").as_ref();
            return Ok(json!({"entity": entity, "new": false}));
        }
        let (id, report) =
            self.edit_sketch(sketch, "Axis in {sketch}", |edit| Ok(edit.axis_pick(pick)))?;
        let entity = self
            .sketch_def(sketch)
            .and_then(|def| def.entity(id))
            .map(|e| e.as_ref().to_string())
            .unwrap_or_default();
        let mut value = report_json(&report, self.sketch_def(sketch));
        value["entity"] = json!(entity);
        value["new"] = json!(true);
        Ok(value)
    }

    fn convert_projected(
        &mut self,
        sketch: FeatureUid,
        entities: &[Ref],
    ) -> Result<Value, ApiError> {
        let (done, report) = self.edit_sketch(
            sketch,
            "Convert to Unlinked Sketch Geometry in {sketch}",
            |edit| edit.convert_projected(entities),
        )?;
        let points = |ids: &[EntityUid]| -> Vec<String> {
            ids.iter().map(|p| Ref::Point(*p).to_string()).collect()
        };
        let mut warnings = Vec::new();
        if !done.kept.is_empty() {
            warnings.push(format!(
                "projected curves that stay use {}: {} projected",
                points(&done.kept).join(", "),
                if done.kept.len() == 1 {
                    "it stays"
                } else {
                    "they stay"
                }
            ));
        }
        if !done.ignored.is_empty() {
            let names: Vec<String> = done.ignored.iter().map(ToString::to_string).collect();
            warnings.push(format!(
                "not projected geometry, left as it is: {}",
                names.join(", ")
            ));
        }
        for source in &done.unfollowing {
            warnings.push(format!(
                "the projection of {source} follows only a source like the one it was made from \
                 (an import's, or of a file of an earlier version): with some of its entities \
                 converted it keeps its geometry from now on"
            ));
        }
        let mut value = report_json(&report, self.sketch_def(sketch));
        value["converted"] = names(&done.converted);
        value["kept"] = json!(points(&done.kept));
        // The offsets freed with their curves (mitcad#1755).
        if !done.offsets.is_empty() {
            value["offsets"] = names(&done.offsets);
        }
        // The linked Convert to Curve records unlinked with their splines
        // (mitcad#4153).
        if !done.curve_fits.is_empty() {
            value["curve_fits"] = names(&done.curve_fits);
        }
        // The airfoils made ordinary geometry (mitcad#6184).
        if !done.airfoils.is_empty() {
            value["airfoils"] = names(&done.airfoils);
        }
        value["warnings"] = json!(warnings);
        Ok(value)
    }

    fn used_regions(&self, sketch: FeatureUid) -> Vec<Region> {
        let Some(output) = self.sketch_output(sketch) else {
            return Vec::new();
        };
        let mut keys: BTreeSet<RegionKey> = BTreeSet::new();
        for entry in self.features().skip_while(|e| e.uid != sketch).skip(1) {
            for p in entry.def.info().profiles() {
                if p.sketch == sketch
                    && let Some(found) = output.found(&p.region)
                {
                    keys.extend(found.regions.iter().map(|r| r.profile.key.clone()));
                }
            }
        }
        let named: Vec<(String, &RegionKey)> = output
            .regions
            .iter()
            .map(|r| (r.key.to_string(), &r.key))
            .collect();
        for (_, uses) in region_uses(self, sketch) {
            for (name, key) in &named {
                if uses.contains(name) {
                    keys.insert((*key).clone());
                }
            }
        }
        output
            .region_info
            .iter()
            .filter(|r| keys.contains(&r.profile.key))
            .cloned()
            .collect()
    }

    fn renamed_regions(&self, sketch: FeatureUid, before: &[String]) -> Vec<String> {
        let after: Vec<String> = self
            .sketch_output(sketch)
            .map(|o| o.regions.iter().map(|r| r.key.to_string()).collect())
            .unwrap_or_default();
        let changed: Vec<&String> = before.iter().filter(|k| !after.contains(k)).collect();
        let mut warnings = Vec::new();
        if changed.is_empty() {
            return warnings;
        }
        for (name, uses) in region_uses(self, sketch) {
            for key in changed.iter().filter(|k| uses.contains(k.as_str())) {
                warnings.push(format!(
                    "{name} uses the region {key}, whose name changes: check it"
                ));
            }
        }
        warnings
    }

    fn sketch_def(&self, uid: FeatureUid) -> Option<&SketchDef> {
        // A drawing sketch edited with the design sketch's commands
        // (mitcad#5837).
        if let Some(redirect) = self.sketch_redirect().filter(|r| r.uid == uid) {
            return Some(&redirect.def);
        }
        match &self.feature(uid)?.def {
            FeatureDef::Sketch(def) => Some(def),
            _ => None,
        }
    }

    fn stand_upright(
        &mut self,
        uid: FeatureUid,
        mut def: SketchDef<ValueInput>,
        occurrence: &Option<OccurrencePath>,
        context: &Option<OccurrencePath>,
        depth: usize,
        name: &str,
    ) -> Result<(), ApiError> {
        // A sketch whose plane is not found has no frame: its error says why.
        let Some(plane) = self.sketch_output(uid).map(|output| output.frame) else {
            return Ok(());
        };
        let shown = context.as_ref().or(occurrence.as_ref()).map(|p| &p.0[..]);
        let to_component = mitcad_model::internal::links::first_path(
            self.assembly(),
            self.active_component(),
            shown,
        )
        .map(|path| mitcad_model::assembly::inverse(&self.path_transform(&path)))
        .unwrap_or(mitcad_model::transform::Transform::IDENTITY);
        let axis = |v: [f64; 3]| to_component.apply_vector(v);
        let Some(own) = FrameDef::upright(
            &plane,
            axis([0.0, 0.0, 1.0]),
            axis([0.0, 1.0, 0.0]),
            seen_from(&def.plane, axis),
        ) else {
            return Ok(());
        };
        def.frame = Some(Box::new(own));
        self.edit_feature(uid, &FeatureDef::Sketch(def))?;
        self.merge_undo(depth, &format!("Add {name}"));
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn project_plane_face(
        &mut self,
        uid: FeatureUid,
        face: &mitcad_model::topo::FaceName,
        body: Option<BodyUid>,
        occurrence: &Option<OccurrencePath>,
        context: &Option<OccurrencePath>,
        construction: bool,
        value: &mut Value,
    ) {
        let occurrence = occurrence.as_ref().map(|o| &o.0[..]);
        let context = context.as_ref().map(|c| &c.0[..]);
        // Marked as the sketch's automatic outline (mitcad#2197); its
        // curves construction geometry when asked (mitcad#4700).
        match self.project_face_outline(uid, face, body, occurrence, context, construction) {
            Ok(report) => value["projected"] = names(&report.entities),
            Err(error) => {
                value["warnings"] =
                    json!([format!("the face's outline was not projected: {error}")]);
            }
        }
    }

    fn convert_profiles(
        &mut self,
        sketch: FeatureUid,
        entities: &[Ref],
        profiles: &[RegionKey],
    ) -> Result<Value, ApiError> {
        use mitcad_model::topo::{CurveId, FaceBoundaryRef};
        let entry = self
            .feature(sketch)
            .ok_or_else(|| ApiError(format!("feature {sketch} does not exist")))?;
        let name = entry.name.clone();
        let FeatureDef::Sketch(def) = &entry.def else {
            return Err(ApiError(format!("{name} ({sketch}) is not a sketch")));
        };
        let output = self
            .sketch_output(sketch)
            .ok_or_else(|| ApiError(format!("{name} does not evaluate, so it has no profiles")))?;
        let projected = |id: EntityUid| {
            def.entity(id).is_some_and(|e| e.reference)
                || def
                    .projections
                    .iter()
                    .any(|p| p.entities.iter().any(|r| r.uid() == id))
        };
        let mut refs: Vec<Ref> = entities.to_vec();
        // The face's edges to project first, in the order the profiles
        // name them; the whole face for an edge known only by the profile
        // that made it.
        let mut sources: Vec<TopoName> = Vec::new();
        for key in profiles {
            let region = output
                .resolved(key)
                .ok_or_else(|| ApiError(format!("a selected profile is no longer in {name}")))?;
            let mut any = false;
            for segment in region.loops.iter().flat_map(|l| &l.segments) {
                let source = match &segment.key.curve {
                    CurveId::Curve(uid) if projected(*uid) => {
                        let curve = Ref::Curve(*uid);
                        if !refs.contains(&curve) {
                            refs.push(curve);
                        }
                        any = true;
                        continue;
                    }
                    CurveId::FaceEdge(edge) => match (edge.as_ref(), &def.plane) {
                        (FaceBoundaryRef::Named(edge), _) => TopoName::Edge(edge.clone()),
                        (FaceBoundaryRef::Profile { .. }, SketchPlane::Face { face, .. }) => {
                            TopoName::Face((**face).clone())
                        }
                        (FaceBoundaryRef::Profile { .. }, _) => continue,
                    },
                    _ => continue,
                };
                any = true;
                if !sources.contains(&source) {
                    sources.push(source);
                }
            }
            if !any {
                return Err(ApiError(
                    "nothing to convert: a selected profile has neither projected curves nor \
                     edges of the sketch's face on its boundary"
                        .to_owned(),
                ));
            }
        }
        // As the sketch's plane was picked: its face's body, through the
        // link of another component's face.
        let body = match &def.plane {
            SketchPlane::Face { body, .. } => *body,
            _ => None,
        };
        let link = def.plane_link.clone();
        let occurrence = link.as_ref().map(|l| &l.source.0[..]);
        let context = link.as_ref().map(|l| &l.target.0[..]);
        // The saved Position the plane is seen in (mitcad#7094).
        let position = match link.as_ref().and_then(|l| l.position) {
            Some(id) => Some(
                self.assembly_positions()
                    .iter()
                    .find(|p| p.id == id)
                    .map(|p| p.name.clone())
                    .ok_or_else(|| {
                        ApiError(mitcad_model::assembly_positions::MISSING_POSITION.to_owned())
                    })?,
            ),
            None => None,
        };
        let depth = self.undo_depth();
        let label = format!("Convert to Unlinked Sketch Geometry in {name}");
        // The projections made for it go again when it fails (mitcad#6778).
        self.taken_back_if_failed(|doc| {
            for source in &sources {
                let report = match &position {
                    Some(position) => doc.project_in_position(
                        sketch,
                        Some(source),
                        body,
                        occurrence,
                        context,
                        false,
                        false,
                        position,
                    )?,
                    None => {
                        doc.project_from(sketch, source, body, true, occurrence, context, false)?
                    }
                };
                for r in report.entities {
                    if !refs.contains(&r) {
                        refs.push(r);
                    }
                }
            }
            let converted = doc.convert_projected(sketch, &refs)?;
            doc.merge_undo(depth, &label);
            Ok(converted)
        })
    }
}

/// The side an upright sketch on `plane` is seen from
/// ([`SketchPlane::design_side`]), `axis` taking a direction of the design
/// into the sketch's coordinates.
pub(crate) fn seen_from(
    plane: &SketchPlane,
    axis: impl Fn([f64; 3]) -> [f64; 3],
) -> Option<[f64; 3]> {
    plane.design_side().map(axis)
}

/// Whether `plane` is a datum whose frame says its own in-plane X and Y: a
/// coordinate system or a joint origin (mitcad#5469). A sketch on it keeps
/// the frame's X and Y as its x and y, and Create Sketch's `upright` turn
/// is not applied; the origin planes, construction planes and faces get
/// it as before (mitcad#692).
pub(crate) fn keeps_its_frame<K: Kernel>(doc: &Document<K>, plane: &SketchPlane) -> bool {
    let SketchPlane::Construction(uid) = plane else {
        return false;
    };
    doc.feature(*uid).is_some_and(|entry| {
        matches!(
            entry.def,
            FeatureDef::CoordinateSystem(_) | FeatureDef::JointOrigin(_)
        )
    })
}

/// An edge that could have taken a lost projection's source's place, as
/// the sketch query describes it (`candidate_curves`, mitcad#1794): the
/// kind of its first line, arc or circle as projected onto the sketch's
/// plane, its length and an arc's or circle's radius; `{}` when it has none.
fn candidate_curve(projected: &[mitcad_model::sketch::project::Projected]) -> Value {
    use mitcad_model::sketch::project::Projected;
    projected
        .iter()
        .find_map(|p| match p {
            Projected::Curve(Curve2::Line { a, b }) => Some(json!({
                "type": "line",
                "length": ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt(),
            })),
            Projected::Curve(Curve2::Arc {
                radius, start, end, ..
            }) => Some(json!({
                "type": "arc",
                "length": radius * (end - start).abs(),
                "radius": radius,
            })),
            Projected::Curve(Curve2::Circle { radius, .. }) => Some(json!({
                "type": "circle",
                "length": std::f64::consts::TAU * radius,
                "radius": radius,
            })),
            _ => None,
        })
        .unwrap_or_else(|| json!({}))
}

/// The linked projections Project Again repairs (mitcad#1303), by their
/// indices: those that did not follow their sources at the last evaluation
/// (kept their geometry, or have entities that found nothing like them or
/// that match nothing of the source) whose sources are there.
pub(crate) fn again_candidates(
    follow: &[mitcad_model::sketch::project::ProjectionFollow],
) -> Vec<usize> {
    let mut out: Vec<usize> = follow
        .iter()
        .filter(|r| {
            !r.lost
                && !r.current.is_empty()
                && (r.kept || !r.unfollowed.is_empty() || !r.stale.is_empty())
        })
        .map(|r| r.projection)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// A projection of a sketch picked for `sketch.project_again`: its index in
/// the definition's `projections`, an entity of it (`c4`, `p3`) or its
/// source's name.
fn projection_index(def: &SketchDef, selector: &Value) -> Result<usize, ApiError> {
    let found = match selector {
        Value::Number(n) => n
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|n| *n < def.projections.len()),
        Value::String(text) => match text.parse::<Ref>() {
            Ok(entity) => def
                .projections
                .iter()
                .position(|p| p.entities.iter().any(|r| r.uid() == entity.uid())),
            Err(_) => def
                .projections
                .iter()
                .position(|p| p.source.to_string() == *text),
        },
        _ => {
            return Err(ApiError(
                "projection: an index, an entity of the projection (\"c4\") or its source's \
                 name"
                    .to_owned(),
            ));
        }
    };
    found.ok_or_else(|| ApiError(format!("the sketch has no linked projection {selector}")))
}

/// The entities a linked projection's warning is about (mitcad#264): all
/// of its curves and points when it keeps its geometry as a whole (`kept`,
/// `lost`), else its stale curves when it has any, else those that found
/// nothing like them in the source (`unfollowed`).
fn projection_warning_entities(
    report: &mitcad_model::sketch::project::ProjectionFollow,
    projection: &mitcad_model::sketch::Projection,
) -> Vec<String> {
    if report.kept || report.lost {
        return projection
            .entities
            .iter()
            .map(ToString::to_string)
            .collect();
    }
    if !report.stale.is_empty() {
        return report
            .stale
            .iter()
            .map(|id| Ref::Curve(*id).to_string())
            .collect();
    }
    report
        .unfollowed
        .iter()
        .filter_map(|id| projection.entities.iter().find(|r| r.uid() == *id))
        .map(ToString::to_string)
        .collect()
}

fn shape_added(added: &mitcad_model::ShapeAdded, def: Option<&SketchDef>) -> Value {
    let curves: Vec<String> = added
        .curves
        .iter()
        .map(|c| Ref::Curve(*c).to_string())
        .collect();
    let mut value = report_json(&added.report, def);
    value["curves"] = json!(curves);
    value["region"] = json!(added.region);
    value
}

/// Parses a `sketch.*` command.
pub(super) fn parse_sketch_command(value: Value) -> Result<SketchCommand, ApiError> {
    parse(value, "sketch command")
}

// Body edges and vertices in a sketch's plane (mitcad#256, mitcad#258).

/// The type a curve gets as a sketch entity (the `sketch` query's `type`).
pub(super) fn curve_type(curve: &Curve2) -> &'static str {
    match curve {
        Curve2::Line { .. } => "line",
        Curve2::Circle { .. } => "circle",
        Curve2::Arc { .. } => "arc",
        Curve2::Ellipse { .. } => "ellipse",
        Curve2::EllipticalArc { .. } => "elliptical_arc",
        Curve2::Nurbs(_) => "spline",
    }
}

/// The curves a solve left collapsed, as ids (mitcad#365).
fn degenerate_ids(status: &SketchStatus) -> Value {
    json!(
        status
            .degenerate
            .iter()
            .map(|id| Ref::Curve(*id).to_string())
            .collect::<Vec<_>>()
    )
}

#[cfg(test)]
mod notice_tests {
    use super::*;

    #[test]
    fn a_solve_s_states_have_their_levels() {
        // (mitcad#1040) Did not solve: an error; redundant constraints: a
        // warning; unmet inactive ones: information.
        let status = SketchStatus {
            redundant: vec![SolverItem::Constraint(ConstraintUid(3))],
            unmet_inactive: vec![ConstraintUid(5)],
            ..SketchStatus::default()
        };
        let redundant = redundant_groups(&status, None);
        // A redundant constraint that still takes freedom away
        // (mitcad#1992): information about it, a person reading the whole
        // message for its kind (mitcad#3159).
        let partly = vec![(
            notice::said(
                "the Symmetry partly repeats the others; it still removes one degree of freedom",
                "the Symmetry between two points about an axis partly repeats the others; it \
                 still removes one degree of freedom",
            ),
            ConstraintUid(9),
        )];
        let notices = solve_notices(
            Some("the sketch cannot be solved"),
            &status,
            &redundant,
            &partly,
        );
        let levels: Vec<_> = notices.iter().map(|n| n.level).collect();
        assert_eq!(
            levels,
            [
                notice::NoticeLevel::Error,
                notice::NoticeLevel::Warning,
                notice::NoticeLevel::Info,
                notice::NoticeLevel::Info
            ]
        );
        assert_eq!(
            notices[2].message,
            "the Symmetry partly repeats the others; it still removes one degree of freedom",
            "{notices:?}"
        );
        assert_eq!(notices[2].target.as_deref(), Some("k9"), "{notices:?}");
        assert_eq!(
            notices[1].message, "Redundant: 1 constraint follows from the others",
            "{notices:?}"
        );
        // Counted, without ids (mitcad#1612).
        assert_eq!(
            notices[3].message, "An inactive constraint the geometry does not meet",
            "{notices:?}"
        );
        assert!(solve_notices(None, &SketchStatus::default(), &[], &[]).is_empty());
    }

    /// The redundant constraints by where they come from (mitcad#1171): an
    /// offset's own, counted and with its curves, then the sketch's with
    /// the entities they name.
    #[test]
    fn redundant_constraints_are_grouped_by_their_origin() {
        use mitcad_model::ParamId;
        use mitcad_model::sketch::offset::SketchOffset;
        use mitcad_model::sketch::{Constraint, Dimension};
        let c = |n: u32| EntityUid(n);
        let mut def = SketchDef::default();
        // Offset k2 of c1, c2 its result: parallel k3, distance k4.
        def.offsets.push(SketchOffset {
            id: ConstraintUid(2),
            curves: vec![c(1)],
            distance: ParamId::from_raw(0),
            left: false,
            results: vec![c(2)],
            dropped: Vec::new(),
            merged: Vec::new(),
            outlines: Vec::new(),
            ends: Vec::new(),
            corners: Vec::new(),
            helpers: Vec::new(),
            derived: false,
            round: false,
            sharp: false,
            shifts: Vec::new(),
            pair: None,
            symmetric: false,
            keep_construction: false,
            point_aliases: Default::default(),
        });
        def.constraints.push(Constraint::new(
            ConstraintUid(3),
            ConstraintKind::Parallel { a: c(1), b: c(2) },
        ));
        def.dimensions.push(Dimension::new(
            ConstraintUid(4),
            DimensionKind::LineDistance { a: c(1), b: c(2) },
            Some(ParamId::from_raw(0)),
        ));
        // The sketch's own parallel k9 of c5 and c6.
        def.constraints.push(Constraint::new(
            ConstraintUid(9),
            ConstraintKind::Parallel { a: c(5), b: c(6) },
        ));
        let status = SketchStatus {
            redundant: vec![
                SolverItem::Constraint(ConstraintUid(3)),
                SolverItem::Constraint(ConstraintUid(4)),
                SolverItem::Constraint(ConstraintUid(9)),
                SolverItem::Fixed(Ref::Point(c(7))),
            ],
            ..SketchStatus::default()
        };
        let strings = |v: &[&str]| v.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(
            redundant_groups(&status, Some(&def)),
            [
                (
                    "An offset: 1 dimension follows from the others".to_owned(),
                    strings(&["c1", "c2"])
                ),
                (
                    "An offset: 1 constraint follows from the others".to_owned(),
                    strings(&["c1", "c2"])
                ),
                (
                    "Redundant: 1 constraint follows from the others".to_owned(),
                    strings(&["c5", "c6"])
                ),
                (
                    "Redundant: 1 fixed entity follows from the others".to_owned(),
                    strings(&["p7"])
                ),
            ]
        );
    }

    /// A few of the sketch's own redundant items (mitcad#3148): a person
    /// reads one whole message for the item's kind, with no English words
    /// put in as a value; agents read what it follows from (mitcad#1774),
    /// and the entities it is on are painted.
    #[test]
    fn a_redundant_item_is_one_whole_message_for_its_kind() {
        use mitcad_model::sketch::{Constraint, Entity};
        let c = |n: u32| EntityUid(n);
        let mut def = SketchDef::default();
        for (line, start, end) in [(3, 1, 2), (6, 4, 5)] {
            def.entities
                .push(Entity::point(c(start), [0.0, f64::from(start)]));
            def.entities
                .push(Entity::point(c(end), [10.0, f64::from(start)]));
            def.entities.push(Entity::new(
                c(line),
                EntityKind::Line {
                    start: c(start),
                    end: c(end),
                    centerline: false,
                },
            ));
        }
        // Two parallels of the same lines: k8 follows from k7.
        for k in [7, 8] {
            def.constraints.push(Constraint::new(
                ConstraintUid(k),
                ConstraintKind::Parallel { a: c(3), b: c(6) },
            ));
        }
        let status = SketchStatus {
            redundant: vec![SolverItem::Constraint(ConstraintUid(8))],
            redundant_sets: vec![vec![
                SolverItem::Constraint(ConstraintUid(7)),
                SolverItem::Constraint(ConstraintUid(8)),
            ]],
            ..SketchStatus::default()
        };
        let groups = redundant_groups(&status, Some(&def));
        assert_eq!(groups.len(), 1, "{groups:?}");
        let (text, about) = &groups[0];
        let said = notice::FeatureError::from_text(text);
        assert_eq!(
            said.message,
            "Redundant: the Parallel follows from the others"
        );
        assert_eq!(
            said.agent_text(),
            "Redundant: the Parallel between two lines follows from the Parallel between two \
             lines"
        );
        assert_eq!(about, &["c3".to_owned(), "c6".to_owned()]);
    }
}
