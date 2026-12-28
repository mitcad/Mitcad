// SPDX-License-Identifier: MIT
//! The inputs of a feature: the expressions that carry a parameter name
//! (`param_names` of the feature, in this order). This follows the order
//! of SolidCraft's feature walk (`crates/doc/src/walk.rs` and the
//! `#[walk]` attributes of `crates/doc/src/document.rs`; its golden record
//! `feature_walk_tests/golden_exprs.txt`): each kind's input fields in
//! declaration order, an optional field only when present, a plane's
//! offsets and angles outermost first. Placement coordinates (a
//! primitive's corner, a hole's position) are not inputs.

use serde_json::Value;

/// What an expression measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Length,
    Angle,
    Unitless,
}

/// One input: its label in SolidCraft, where it is in the feature's JSON
/// (a JSON pointer) and its expression.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub label: &'static str,
    pub pointer: String,
    pub expr: String,
    pub kind: Kind,
}

struct Walk<'a> {
    root: &'a Value,
    out: Vec<Input>,
}

impl Walk<'_> {
    fn expr(&mut self, pointer: &str, label: &'static str, kind: Kind) {
        if let Some(e) = self.root.pointer(pointer).and_then(expr_text) {
            self.out.push(Input {
                label,
                pointer: pointer.to_owned(),
                expr: e,
                kind,
            });
        }
    }

    /// A plane reference at `pointer`: its offsets and angles, outermost
    /// first.
    fn plane(&mut self, pointer: &str) {
        let mut at = pointer.to_owned();
        for _ in 0..64 {
            let Some(p) = self.root.pointer(&at) else {
                return;
            };
            match p.get("type").and_then(Value::as_str) {
                Some("offset") => {
                    self.expr(&format!("{at}/distance"), "Offset", Kind::Length);
                    at = format!("{at}/base");
                }
                Some("at_angle") => {
                    self.expr(&format!("{at}/angle"), "Angle", Kind::Angle);
                    at = format!("{at}/base");
                }
                Some("along_path") => {
                    return self.expr(&format!("{at}/t"), "Distance (0 to 1)", Kind::Unitless);
                }
                // A tangent plane's turn from its reference (format 48).
                Some("tangent") => return self.expr(&format!("{at}/angle"), "Angle", Kind::Angle),
                // A plane seen from behind, or moved through a point, keeps
                // its base's expressions.
                Some("flipped" | "through_point") => at = format!("{at}/base"),
                _ => return,
            }
        }
    }

    /// A construction reference: a plane reference inside it.
    fn geo(&mut self, pointer: &str) {
        if self
            .root
            .pointer(pointer)
            .and_then(|g| g.get("type"))
            .and_then(Value::as_str)
            == Some("plane")
        {
            self.plane(&format!("{pointer}/plane"));
        }
    }

    fn extent(&mut self, p: &str) {
        self.expr(&format!("{p}/distance"), "Distance", Kind::Length);
        self.expr(&format!("{p}/distance2"), "Distance 2", Kind::Length);
        self.expr(&format!("{p}/start_offset"), "Start offset", Kind::Length);
        self.expr(&format!("{p}/taper"), "Taper angle", Kind::Angle);
        // The second side's own taper (format 75) and end (format 70).
        self.expr(&format!("{p}/taper2"), "Taper angle 2", Kind::Angle);
        self.expr(&format!("{p}/to_offset"), "To offset", Kind::Length);
        self.expr(&format!("{p}/to_offset2"), "To offset 2", Kind::Length);
    }

    /// A thread's runout given as a length (`{"length": {"length": …}}`).
    fn runout(&mut self, pointer: &str) {
        self.expr(&format!("{pointer}/length/length"), "Runout", Kind::Length);
    }

    /// Distances from reference edges (a hole's, a cylinder's).
    fn references(&mut self, pointer: &str) {
        for k in 0..self.count(pointer) {
            self.expr(
                &format!("{pointer}/{k}/distance"),
                "Reference distance",
                Kind::Length,
            );
            // From a circle's centre (format 77).
            let circle = format!("{pointer}/{k}/circle");
            self.expr(&format!("{circle}/x"), "Offset X", Kind::Length);
            self.expr(&format!("{circle}/y"), "Offset Y", Kind::Length);
        }
    }

    /// The same expression of each entry of a list.
    fn each(&mut self, pointer: &str, label: &'static str, kind: Kind) {
        for k in 0..self.count(pointer) {
            self.expr(&format!("{pointer}/{k}"), label, kind);
        }
    }

    /// Expressions of `at`, each a field with its label and kind.
    fn fields(&mut self, at: &str, fields: &[(&str, &'static str, Kind)]) {
        for (field, label, kind) in fields {
            self.expr(&format!("{at}/{field}"), label, *kind);
        }
    }

    /// A corner join's overlap (a partial one's only) and gap (format 72).
    fn corner_join(&mut self, at: &str) {
        let kind = self.root.pointer(&format!("{at}/kind"));
        if kind.and_then(Value::as_str) == Some("partial_overlap") {
            self.expr(&format!("{at}/overlap"), "Overlap", Kind::Length);
        }
        self.expr(&format!("{at}/gap"), "Corner Gap", Kind::Length);
    }

    fn count(&self, pointer: &str) -> usize {
        self.root
            .pointer(pointer)
            .and_then(Value::as_array)
            .map_or(0, Vec::len)
    }
}

/// An expression as SolidCraft stores it: a string, or a plain number.
pub fn expr_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// The inputs of a feature (its JSON, with `type`), in the order of its
/// `param_names`.
pub fn inputs(feature: &Value) -> Vec<Input> {
    use Kind::{Angle, Length, Unitless};
    let mut w = Walk {
        root: feature,
        out: Vec::new(),
    };
    let kind = feature.get("type").and_then(Value::as_str).unwrap_or("");
    match kind {
        "sketch" | "construction_plane" | "split" | "split_face" | "surface_trim" => {
            w.plane("/plane")
        }
        "mirror" => w.plane("/plane"),
        "replace_face" => w.plane("/target"),
        "extrude" => {
            w.extent("/extent");
            w.expr("/thin/thickness", "Thickness", Length);
            w.expr("/thin/thickness2", "Thickness 2", Length);
        }
        "surface_extrude" => w.extent("/extent"),
        "revolve" | "surface_revolve" => {
            // An axis on the model (format 39) walks its reference first.
            w.geo("/axis/geo");
            w.expr("/angle", "Angle", Angle);
            w.expr("/angle2", "Angle 2", Angle);
        }
        "fillet" => {
            w.expr("/radius", "Radius", Length);
            match feature.pointer("/style/type").and_then(Value::as_str) {
                Some("variable") => {
                    w.expr("/style/radius2", "End radius", Length);
                    for k in 0..w.count("/style/mid") {
                        w.expr(&format!("/style/mid/{k}/1"), "Mid radius", Length);
                    }
                }
                Some("spline") => {
                    let n = w.count("/style/radii");
                    for k in 0..n {
                        let label = if k + 1 == n {
                            "End radius"
                        } else {
                            "Control radius"
                        };
                        w.expr(&format!("/style/radii/{k}"), label, Length);
                    }
                }
                _ => {}
            }
            // The second distance of a two-distance fillet (format 78).
            if feature.pointer("/style/type").and_then(Value::as_str) == Some("two_distance") {
                w.expr("/style/distance2", "Distance 2", Length);
            }
            for k in 0..w.count("/setbacks") {
                w.expr(&format!("/setbacks/{k}/distance"), "Setback", Length);
            }
            // Each picked edge's own radius (format 60).
            for k in 0..w.count("/edge_radii") {
                w.expr(&format!("/edge_radii/{k}"), "Edge radius", Length);
            }
        }
        "chamfer" => {
            w.expr("/distance", "Distance", Length);
            w.expr("/distance2", "Distance 2", Length);
            w.expr("/angle", "Angle", Angle);
        }
        "box" => {
            w.expr("/length", "Length", Length);
            w.expr("/width", "Width", Length);
            w.expr("/height", "Height", Length);
        }
        "cylinder" => {
            w.expr("/radius", "Radius", Length);
            w.expr("/height", "Height", Length);
            w.references("/references");
        }
        "cone" => {
            w.expr("/radius", "Radius", Length);
            w.expr("/top_radius", "Top radius", Length);
            w.expr("/height", "Height", Length);
            // Placed from edges as a cylinder (format 78).
            w.references("/references");
        }
        "sphere" => w.expr("/radius", "Radius", Length),
        "torus" => {
            w.expr("/major", "Major radius", Length);
            w.expr("/minor", "Minor radius", Length);
        }
        "pattern" => match feature.pointer("/pattern/type").and_then(Value::as_str) {
            Some("rectangular") => {
                w.expr("/pattern/count1", "Quantity", Unitless);
                w.expr("/pattern/spacing1", "Spacing", Length);
                w.expr("/pattern/count2", "Quantity 2", Unitless);
                w.expr("/pattern/spacing2", "Spacing 2", Length);
                // Up to a reference (format 78), extents (format 66) and
                // spacing lists (format 70).
                for end in ["/pattern/reference1", "/pattern/reference2"] {
                    w.geo(&format!("{end}/target"));
                    w.expr(&format!("{end}/offset"), "Offset from", Length);
                }
                w.expr("/pattern/extent1", "Extent", Length);
                w.expr("/pattern/extent2", "Extent 2", Length);
                w.each("/pattern/spacing_list1", "Spacing list", Length);
                w.each("/pattern/spacing_list2", "Spacing list 2", Length);
            }
            Some("circular") => {
                w.expr("/pattern/count", "Quantity", Unitless);
                w.expr("/pattern/angle", "Total angle", Angle);
                w.geo("/pattern/axis_ref");
            }
            Some("path") => {
                w.expr("/pattern/count", "Quantity", Unitless);
                w.expr("/pattern/spacing", "Distance", Length);
                // Its start point (format 66).
                w.expr("/pattern/start", "Start point", Length);
                w.expr("/pattern/start_fraction", "Start point (0 to 1)", Unitless);
            }
            _ => {}
        },
        "hole" => {
            w.expr("/diameter", "Diameter", Length);
            w.expr("/depth", "Depth", Length);
            match feature.pointer("/hole/type").and_then(Value::as_str) {
                Some("drilled") => w.expr("/hole/tip_angle", "Tip angle", Angle),
                Some("counterbore") => {
                    w.expr("/hole/cb_diameter", "Counterbore diameter", Length);
                    w.expr("/hole/cb_depth", "Counterbore depth", Length);
                    w.expr("/hole/tip_angle", "Tip angle", Angle);
                    // Its printing bridge layers (format 51).
                    w.expr("/hole/bridge", "Bridge layer", Length);
                }
                Some("countersink") => {
                    w.expr("/hole/cs_diameter", "Countersink diameter", Length);
                    w.expr("/hole/cs_angle", "Countersink angle", Angle);
                    w.expr("/hole/tip_angle", "Tip angle", Angle);
                    w.expr("/hole/head_clearance", "Head clearance", Length);
                }
                _ => {}
            }
            w.expr("/thread_depth", "Thread depth", Length);
            w.runout("/ease_out");
            // A construction plane it runs to (format 85).
            w.geo("/to_ref");
            w.references("/references");
            // Press-in hardware (format 70) and a seat on the far side
            // (format 77).
            w.expr("/hardware/length", "Hardware length", Length);
            w.fields(
                "/far",
                &[
                    ("cb_diameter", "Far counterbore diameter", Length),
                    ("cb_depth", "Far counterbore depth", Length),
                    ("cs_diameter", "Far countersink diameter", Length),
                    ("cs_angle", "Far countersink angle", Angle),
                ],
            );
        }
        "thread" => {
            w.expr("/length", "Length", Length);
            // How far in it starts (format 75).
            w.expr("/offset", "Offset", Length);
            w.plane("/up_to/plane");
            w.runout("/ease_out");
            w.expr("/chamfer_angle", "Chamfer angle", Angle);
            w.expr("/chamfer_depth", "Chamfer depth", Length);
            w.expr("/clearance", "Clearance", Length);
        }
        "sweep" | "surface_sweep" => {
            w.expr("/twist", "Twist", Angle);
            w.expr("/scale", "Scale", Unitless);
        }
        "shell" => w.expr("/thickness", "Thickness", Length),
        "draft" => {
            w.expr("/angle", "Angle", Angle);
            w.plane("/neutral");
        }
        "construction_axis" => {
            for key in ["face", "point", "a", "b", "edge"] {
                w.geo(&format!("/def/{key}"));
            }
        }
        "construction_point" => {
            for key in ["point", "a", "b", "c", "of", "edge", "plane", "path"] {
                w.geo(&format!("/def/{key}"));
            }
            w.expr("/def/t", "Distance (0 to 1)", Unitless);
        }
        "scale" => {
            w.expr("/factor", "Scale factor", Unitless);
            w.expr("/factors/0", "X scale", Unitless);
            w.expr("/factors/1", "Y scale", Unitless);
            w.expr("/factors/2", "Z scale", Unitless);
        }
        "offset_face" => w.expr("/distance", "Distance", Length),
        "bounding_solid" => {
            if feature.get("margin").is_some() {
                w.expr("/margin", "Margin", Length);
            } else {
                // `margin` defaults to "0", which the walk visits.
                w.out.push(Input {
                    label: "Margin",
                    pointer: "/margin".to_owned(),
                    expr: "0".to_owned(),
                    kind: Length,
                });
            }
            // A margin for each side (format 58).
            for (k, label) in [
                "-X margin",
                "+X margin",
                "-Y margin",
                "+Y margin",
                "-Z margin",
                "+Z margin",
            ]
            .into_iter()
            .enumerate()
            {
                w.expr(&format!("/margins/{k}"), label, Length);
            }
        }
        "pipe" => {
            w.expr("/diameter", "Diameter", Length);
            w.expr("/wall", "Wall", Length);
        }
        "frame_member" => {
            // A library profile's dimensions in the order of their names
            // (`kind` is none).
            if let Some(dims) = feature
                .pointer("/profile/profile")
                .and_then(Value::as_object)
            {
                // `size` names a standard size (format 56), not a dimension.
                let mut names: Vec<&String> = dims
                    .keys()
                    .filter(|k| !matches!(k.as_str(), "kind" | "size"))
                    .collect();
                names.sort();
                for name in names {
                    w.expr(&format!("/profile/profile/{name}"), "Dimension", Length);
                }
            }
            w.expr("/angle", "Rotation", Angle);
        }
        // Its profiles shifted and turned (format 69).
        "emboss" => w.fields(
            "",
            &[
                ("depth", "Depth", Length),
                ("offset_x", "Offset X", Length),
                ("offset_y", "Offset Y", Length),
                ("angle", "Angle", Angle),
            ],
        ),
        "rib" => {
            w.expr("/thickness", "Thickness", Length);
            w.expr("/depth", "Depth", Length);
            w.expr("/draft", "Draft angle", Angle);
        }
        "coil" => {
            w.expr("/diameter", "Diameter", Length);
            w.expr("/pitch", "Pitch", Length);
            w.expr("/turns", "Revolutions", Unitless);
            w.expr("/section_size", "Section size", Length);
            w.expr("/start_angle", "Start angle", Angle);
        }
        "sheet_contour" => {
            w.expr("/distance", "Distance", Length);
            w.expr("/radius", "Bend radius", Length);
        }
        "sheet_flange" => {
            w.expr("/height", "Height", Length);
            w.expr("/angle", "Angle", Angle);
            w.expr("/radius", "Bend radius", Length);
            for k in 0..w.count("/edges") {
                w.expr(&format!("/edges/{k}/angle"), "Edge angle", Angle);
                w.expr(&format!("/edges/{k}/height"), "Edge height", Length);
                // The edge's stretches (format 52).
                for s in 0..w.count(&format!("/edges/{k}/segments")) {
                    let at = format!("/edges/{k}/segments/{s}");
                    w.expr(&format!("{at}/angle"), "Segment angle", Angle);
                    w.expr(&format!("{at}/height"), "Segment height", Length);
                    let relief = format!("{at}/relief");
                    w.expr(&format!("{relief}/width"), "Segment relief width", Length);
                    w.expr(&format!("{relief}/depth"), "Segment relief depth", Length);
                }
            }
            w.expr("/corner_relief", "Corner relief", Length);
            for k in 0..w.count("/corners") {
                w.corner_join(&format!("/corners/{k}"));
            }
            w.fields(
                "",
                &[
                    ("offset", "Offset", Length),
                    ("start_setback", "Start set-back", Length),
                    ("end_setback", "End set-back", Length),
                    ("start_extension", "Start extension", Length),
                    ("end_extension", "End extension", Length),
                    ("k_factor", "K-factor", Unitless),
                    ("bend_allowance", "Bend allowance", Length),
                ],
            );
        }
        "sheet_hem" => {
            w.expr("/length", "Length", Length);
            w.expr("/gap", "Gap", Length);
        }
        "sheet_perforate" => {
            w.expr("/diameter", "Diameter", Length);
            w.expr("/pitch", "Pitch", Length);
            w.expr("/margin", "Margin", Length);
        }
        "sheet_fold" => {
            w.expr("/angle", "Angle", Angle);
            w.expr("/radius", "Bend radius", Length);
        }
        "sheet_path" => w.expr("/radius", "Bend radius", Length),
        "boss" => {
            w.expr("/diameter", "Diameter", Length);
            w.expr("/height", "Height", Length);
            w.expr("/hole_diameter", "Hole diameter", Length);
            w.expr("/hole_depth", "Hole depth", Length);
            w.expr("/draft", "Draft angle", Angle);
            w.expr("/fillet", "Root fillet", Length);
            w.expr("/ribs", "Ribs", Unitless);
            w.expr("/rib_thickness", "Rib thickness", Length);
            w.expr("/rib_length", "Rib length", Length);
            w.expr("/rib_offset", "Rib offset", Length);
        }
        "lip" => {
            w.expr("/width", "Width", Length);
            w.expr("/height", "Height", Length);
            w.expr("/gap", "Gap", Length);
        }
        "snap_fit" => {
            w.expr("/length", "Length", Length);
            w.expr("/thickness", "Thickness", Length);
            w.expr("/width", "Width", Length);
            w.expr("/catch_depth", "Catch depth", Length);
            w.expr("/catch_length", "Catch length", Length);
            w.expr("/base_height", "Base height", Length);
        }
        "rest" => {
            w.expr("/width", "Width", Length);
            w.expr("/height", "Height", Length);
            w.expr("/length", "Length", Length);
            w.expr("/draft", "Draft angle", Angle);
            w.expr("/thickness", "Wall thickness", Length);
        }
        "stitch" => w.expr("/tolerance", "Tolerance", Length),
        "thicken" => w.expr("/thickness", "Thickness", Length),
        "surface_offset" => {
            w.expr("/distance", "Distance", Length);
            w.expr("/tolerance", "Tolerance", Length);
        }
        "surface_fair" => w.expr("/tolerance", "Tolerance", Length),
        "surface_extend" => {
            w.expr("/distance", "Distance", Length);
            w.expr("/angle", "Angle", Angle);
            w.plane("/up_to/plane");
        }
        "surface_ruled" => {
            w.expr("/distance", "Distance", Length);
            w.expr("/angle", "Angle", Angle);
        }
        "move" => {
            w.expr("/translate/0", "X distance", Length);
            w.expr("/translate/1", "Y distance", Length);
            w.expr("/translate/2", "Z distance", Length);
            // The edge or round face the turn was picked on (format 58).
            w.geo("/rotate_about");
            w.expr("/angle", "Angle", Angle);
        }
        "mesh_convert" => w.expr("/tolerance", "Tolerance", Length),
        // Planes the bodies move with or onto (format 29), and a turn after
        // the move (format 50).
        "align" => {
            w.plane("/from_plane");
            w.plane("/to_plane");
            w.expr("/angle", "Angle", Angle);
        }
        "repair" => w.expr("/gap", "Gap", Length),
        // End caps of frame members (format 52): each end's plane, then
        // the cap's own inputs.
        "frame_end_cap" => {
            for k in 0..w.count("/ends") {
                w.plane(&format!("/ends/{k}/plane"));
            }
            w.expr("/thickness", "Thickness", Length);
            w.expr("/offset", "Inset", Length);
            w.expr("/ratio", "Inset Ratio", Unitless);
            w.expr("/chamfer", "Corner Chamfer", Length);
        }
        // A cell grid (formats 56 and 57), its anchor a placement.
        "cell_grid" => {
            w.fields(
                "",
                &[
                    ("sides", "Sides", Unitless),
                    ("size", "Cell size", Length),
                    // A sketched cell (format 70) and irregular cells
                    // (format 77).
                    ("pitch_x", "Pitch X", Length),
                    ("pitch_y", "Pitch Y", Length),
                    ("stagger", "Stagger", Unitless),
                    ("cell_angle", "Cell angle", Angle),
                    ("cell_origin_x", "Cell origin X", Length),
                    ("cell_origin_y", "Cell origin Y", Length),
                    ("web", "Web", Length),
                    ("angle", "Angle", Angle),
                    ("snap_inset", "SnapInset", Unitless),
                    ("seed", "Seed", Unitless),
                    ("irregularity", "Irregularity", Unitless),
                    ("corner_radius", "Corner radius", Length),
                    ("margin", "Margin", Length),
                    ("depth", "Depth", Length),
                ],
            );
        }
        // A living hinge (format 93), its anchor a placement.
        "living_hinge" => {
            w.expr("/slot_length", "Slot length", Length);
            w.expr("/bridge", "Bridge", Length);
            w.expr("/row_spacing", "Row spacing", Length);
            w.expr("/slot_width", "Slot width", Length);
            w.expr("/angle", "Angle", Angle);
            w.expr("/margin", "Margin", Length);
        }
        // A captured position's moves (format 69): each move's distances
        // and its turn; its origin is a placement (mitcad#5520).
        "capture_position" => {
            for k in 0..w.count("/moves") {
                w.expr(&format!("/moves/{k}/translate/0"), "X distance", Length);
                w.expr(&format!("/moves/{k}/translate/1"), "Y distance", Length);
                w.expr(&format!("/moves/{k}/translate/2"), "Z distance", Length);
                w.expr(&format!("/moves/{k}/angle"), "Angle", Angle);
            }
        }
        // Kinds and inputs of formats 64 to 102 (mitcad#7141).
        "combine" => w.fields(
            "",
            &[
                ("offset", "Offset", Length),
                ("offset_radius", "Offset radius", Length),
            ],
        ),
        "wedge" => w.fields(
            "",
            &[
                ("length", "Length", Length),
                ("width", "Width", Length),
                ("height", "Height", Length),
                ("top_x_min", "Top x min", Length),
                ("top_x_max", "Top x max", Length),
                ("top_z_min", "Top z min", Length),
                ("top_z_max", "Top z max", Length),
            ],
        ),
        "dogbone" => w.fields(
            "",
            &[
                ("diameter", "Bit Diameter", Length),
                ("gap", "Gap", Length),
                ("max_angle", "Largest Angle", Angle),
            ],
        ),
        "finger_joint" => w.fields(
            "",
            &[
                ("clearance", "Clearance", Length),
                ("edge_offset", "Edge offset", Length),
            ],
        ),
        "vertex_chamfer" => w.fields(
            "",
            &[
                ("distance", "Distance", Length),
                ("distance2", "Distance 2", Length),
                ("distance3", "Distance 3", Length),
            ],
        ),
        "transform_face" => {
            w.expr("/translate/0", "X distance", Length);
            w.expr("/translate/1", "Y distance", Length);
            w.expr("/translate/2", "Z distance", Length);
            w.expr("/angle", "Angle", Angle);
        }
        "dome" => w.expr("/height", "Height", Length),
        "form" => w.expr("/tolerance", "Fit tolerance", Length),
        "sheet_bead" => w.fields(
            "",
            &[
                ("depth", "Depth", Length),
                ("width", "Width", Length),
                ("angle", "Angle", Angle),
                ("crown_width", "Crown width", Length),
                ("base_radius", "Base radius", Length),
                ("crown_radius", "Crown radius", Length),
                ("end_length", "End length", Length),
                ("margin", "Margin", Length),
            ],
        ),
        "sheet_jog" => w.fields(
            "",
            &[
                ("offset", "Offset", Length),
                ("angle", "Angle", Angle),
                ("radius", "Bend radius", Length),
            ],
        ),
        "sheet_corner_join" => w.corner_join(""),
        "parting_draft" => {
            w.plane("/plane");
            w.expr("/angle", "Angle", Angle);
        }
        "solid_sweep" => w.fields(
            "",
            &[
                ("distance", "Distance", Length),
                ("angle", "Angle", Angle),
                ("pitch", "Pitch", Length),
            ],
        ),
        "shaft_spline" => w.fields("", &SHAFT_SPLINE),
        "surface_midsurface" => w.fields(
            "",
            &[
                ("max_thickness", "Max thickness", Length),
                ("min_thickness", "Min thickness", Length),
                ("suppress_holes_below", "Fill holes below", Length),
                ("tolerance", "Tolerance", Length),
            ],
        ),
        "surface_fillet" => w.expr("/radius", "Radius", Length),
        "surface_chamfer" => w.fields(
            "",
            &[
                ("distance", "Distance", Length),
                ("distance2", "Distance 2", Length),
                ("angle", "Angle", Angle),
            ],
        ),
        "surface_rebuild" => w.expr("/tolerance", "Tolerance", Length),
        "surface_inset" => w.expr("/distance", "Distance", Length),
        "surface_morph" => w.fields(
            "",
            &[
                ("scale", "Scale factor", Unitless),
                ("tolerance", "Tolerance", Length),
            ],
        ),
        "edit_face" => {
            for k in 0..w.count("/driven") {
                w.expr(&format!("/driven/{k}/by/0"), "X offset", Length);
                w.expr(&format!("/driven/{k}/by/1"), "Y offset", Length);
                w.expr(&format!("/driven/{k}/by/2"), "Z offset", Length);
            }
        }
        "tab_slot" => w.fields(
            "",
            &[
                ("count", "Tabs Per Stretch", Unitless),
                ("spacing", "Spacing", Length),
                ("tab_width", "Tab Width", Length),
                ("end_distance", "End Distance", Length),
                ("clearance", "Clearance", Length),
                ("thickness_clearance", "Thickness Clearance", Length),
                ("protrusion", "Protrusion", Length),
                ("seed", "Seed", Unitless),
                ("width_jitter", "Width Jitter", Length),
                ("tip_chamfer", "Tip Chamfer", Length),
                ("bit_diameter", "Bit Diameter", Length),
            ],
        ),
        "frame_member_turn" => w.expr("/angle", "Angle", Angle),
        _ => {}
    }
    w.out
}

/// A shaft spline's inputs (format 70), in the walk's order.
const SHAFT_SPLINE: [(&str, &str, Kind); 32] = [
    ("teeth", "Teeth", Kind::Unitless),
    ("length", "Length", Kind::Length),
    ("module", "Module", Kind::Length),
    ("pressure_angle", "Pressure angle", Kind::Angle),
    ("addendum", "Addendum", Kind::Unitless),
    ("dedendum", "Dedendum", Kind::Unitless),
    ("root_fillet", "Root fillet", Kind::Unitless),
    ("profile_shift", "Profile shift", Kind::Unitless),
    ("thinning", "Thinning", Kind::Length),
    ("hub_addendum", "Hub addendum", Kind::Unitless),
    ("tip_clearance", "Tip clearance", Kind::Length),
    ("form_clearance", "Form clearance", Kind::Length),
    ("major_diameter", "Major diameter", Kind::Length),
    ("minor_diameter", "Minor diameter", Kind::Length),
    ("tooth_width", "Tooth width", Kind::Length),
    ("flank_angle", "Flank angle", Kind::Angle),
    ("root_round", "Root round", Kind::Length),
    ("tip_size", "Tip size", Kind::Length),
    ("major_clearance", "Major clearance", Kind::Length),
    ("minor_clearance", "Minor clearance", Kind::Length),
    ("hub_tip_round", "Hub tip round", Kind::Length),
    ("side_clearance", "Side clearance", Kind::Length),
    ("hub_root_round", "Hub root round", Kind::Length),
    ("hub_diameter", "Hub diameter", Kind::Length),
    ("master_angle", "Master angle", Kind::Angle),
    ("cutter_diameter", "Cutter diameter", Kind::Length),
    ("end_chamfer", "End chamfer", Kind::Length),
    ("entry_chamfer", "Entry chamfer", Kind::Length),
    (
        "end_chamfer_distance2",
        "End chamfer distance 2",
        Kind::Length,
    ),
    ("end_chamfer_angle", "End chamfer angle", Kind::Angle),
    (
        "entry_chamfer_distance2",
        "Entry chamfer distance 2",
        Kind::Length,
    ),
    ("entry_chamfer_angle", "Entry chamfer angle", Kind::Angle),
];

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn labels(v: Value) -> Vec<&'static str> {
        inputs(&v).into_iter().map(|i| i.label).collect()
    }

    /// The orders of SolidCraft's golden record for a few kinds.
    #[test]
    fn inputs_follow_the_feature_walk() {
        let plane = json!({"type": "at_angle", "angle": "a", "axis_origin": [0, 0, 0], "axis_dir": [1, 0, 0],
            "base": {"type": "offset", "distance": "o", "base": {"type": "construction", "name": "CP"}}});
        assert_eq!(
            labels(json!({"type": "sketch", "plane": plane})),
            ["Angle", "Offset"]
        );
        assert_eq!(
            labels(
                json!({"type": "extrude", "extent": {"distance": "1", "taper": "2", "direction": "positive"},
                "thin": {"curves": [], "thickness": "3"}})
            ),
            ["Distance", "Taper angle", "Thickness"]
        );
        assert_eq!(
            labels(
                json!({"type": "sheet_flange", "height": "h", "angle": "a", "radius": "r",
                "edges": [{"point": [0, 0, 0], "angle": "e"}, {"point": [0, 0, 0], "height": "f"}, [0, 0, 0]],
                "corner_relief": "c"})
            ),
            [
                "Height",
                "Angle",
                "Bend radius",
                "Edge angle",
                "Edge height",
                "Corner relief"
            ]
        );
        assert_eq!(
            labels(
                json!({"type": "hole", "diameter": 5, "depth": "d", "hole": {"type": "countersink", "cs_diameter": "x", "cs_angle": "y"}})
            ),
            [
                "Diameter",
                "Depth",
                "Countersink diameter",
                "Countersink angle"
            ]
        );
        assert_eq!(
            labels(json!({"type": "bounding_solid", "bodies": []})),
            ["Margin"]
        );
        assert_eq!(labels(json!({"type": "combine"})), Vec::<&str>::new());
    }

    /// The kinds and inputs of the later formats, in the golden record's
    /// order (mitcad#1331).
    #[test]
    fn later_formats_inputs_follow_the_feature_walk() {
        let o = [0, 0, 0];
        assert_eq!(
            labels(
                json!({"type": "cylinder", "base": o, "radius": "r", "height": "h",
                "references": [{"edge": o, "distance": "a"}, {"edge": o, "distance": "b"}]})
            ),
            [
                "Radius",
                "Height",
                "Reference distance",
                "Reference distance"
            ]
        );
        assert_eq!(
            labels(
                json!({"type": "cone", "base": ["x", "y", "z"], "radius": "r", "top_radius": "t", "height": "h"})
            ),
            ["Radius", "Top radius", "Height"]
        );
        assert_eq!(
            labels(
                json!({"type": "hole", "position": o, "direction": [0, 0, 1], "diameter": "d", "depth": "e",
                "hole": {"type": "counterbore", "cb_diameter": "c", "cb_depth": "f", "tip_angle": "t"},
                "thread": "M6x1", "thread_depth": "g", "modeled": true, "ease_out": {"length": {"length": "q"}},
                "references": [{"edge": o, "distance": "a"}]})
            ),
            [
                "Diameter",
                "Depth",
                "Counterbore diameter",
                "Counterbore depth",
                "Tip angle",
                "Thread depth",
                "Runout",
                "Reference distance"
            ]
        );
        assert_eq!(
            labels(
                json!({"type": "thread", "face": o, "length": "l", "ease_out": "standard",
                "tip": "both", "chamfer_angle": "a", "chamfer_depth": "d"})
            ),
            ["Length", "Chamfer angle", "Chamfer depth"]
        );
        assert_eq!(
            labels(
                json!({"type": "frame_member", "path_sketch": 1, "lines": ["l1"],
                "profile": {"source": "library", "profile": {"kind": "rect_tube", "width": 40, "height": 40, "wall": 3}},
                "angle": "r"})
            ),
            ["Dimension", "Dimension", "Dimension", "Rotation"]
        );
        let walked = inputs(&json!({"type": "frame_member", "path_sketch": 1,
            "profile": {"source": "library", "profile": {"kind": "rect_tube", "width": 40, "height": 41, "wall": 3}}}));
        let exprs: Vec<&str> = walked.iter().map(|i| i.expr.as_str()).collect();
        assert_eq!(exprs, ["41", "3", "40"], "height, wall, width");
        assert_eq!(
            labels(json!({"type": "coil", "base": ["x", "y", "z"], "sketch": 1,
                "profiles": {"type": "indices", "indices": [0]}, "pitch": "p", "turns": "t"})),
            ["Pitch", "Revolutions"]
        );
        assert_eq!(
            labels(
                json!({"type": "sheet_path", "edge": o, "sketch": 1, "curves": ["l1"], "radius": "r"})
            ),
            ["Bend radius"]
        );
        assert_eq!(
            labels(json!({"type": "repair", "body": "B", "gap": "g"})),
            ["Gap"]
        );
        assert_eq!(
            labels(json!({"type": "fillet", "edges": [o], "radius": "r",
                "setbacks": [{"vertex": o, "distance": "s"}]})),
            ["Radius", "Setback"]
        );
        // A plane seen from behind keeps its base's offset; a tangent
        // plane's angle.
        let flipped = json!({"type": "flipped", "base": {"type": "offset", "distance": "o",
            "base": {"type": "origin", "name": "XY"}}});
        assert_eq!(
            labels(json!({"type": "sketch", "plane": flipped})),
            ["Offset"]
        );
        let tangent =
            json!({"type": "tangent", "face": {"type": "face", "at": o}, "at": o, "angle": "a"});
        assert_eq!(
            labels(json!({"type": "construction_plane", "plane": tangent})),
            ["Angle"]
        );
        assert_eq!(
            labels(json!({"type": "align", "bodies": ["B"], "from": o, "to": o,
                "to_plane": {"type": "offset", "distance": "d", "base": {"type": "origin", "name": "XY"}},
                "angle": "a"})),
            ["Offset", "Angle"]
        );
    }

    /// The inputs formats 51 to 57 add, in the golden record's order of
    /// SolidCraft 0.43.0 (mitcad#1994).
    #[test]
    fn formats_51_to_57_inputs_follow_the_feature_walk() {
        let o = [0, 0, 0];
        // A counterbore's bridge layers after its tip angle (format 51).
        assert_eq!(
            labels(
                json!({"type": "hole", "position": o, "direction": [0, 0, 1], "diameter": "d",
                "hole": {"type": "counterbore", "cb_diameter": "c", "cb_depth": "f", "bridge": "b"}})
            ),
            [
                "Diameter",
                "Counterbore diameter",
                "Counterbore depth",
                "Bridge layer"
            ]
        );
        // An edge's stretches after its own angle and height (format 52).
        assert_eq!(
            labels(json!({"type": "sheet_flange", "height": "h",
                "edges": [{"point": o, "angle": "e", "segments": [
                    {"from": 0.0, "to": 0.5, "height": "s"}, {"from": 0.5, "to": 1.0, "angle": "t"}]}]})),
            ["Height", "Edge angle", "Segment height", "Segment angle"]
        );
        // A corner's overlap counts only where it is a partial one: the
        // names go by place, so one too many would shift the gap's.
        assert_eq!(
            labels(json!({"type": "sheet_corner_join", "kind": "full_overlap",
                "overlap": "o", "gap": "g"})),
            ["Corner Gap"]
        );
        // An end cap: its end's plane, then its own (golden record).
        let plane = json!({"type": "at_angle", "angle": "cap1.angle", "axis_origin": o, "axis_dir": [1, 0, 0],
            "base": {"type": "offset", "distance": "cap1.offset", "base": {"type": "origin", "name": "XY"}}});
        let walked = inputs(&json!({"type": "frame_end_cap",
            "ends": [{"plane": plane, "member": {"feature": 7, "line": "l1"}}],
            "thickness": "cap.thickness", "ratio": "cap.ratio", "chamfer": "cap.chamfer", "direction": "inward"}));
        let exprs: Vec<&str> = walked.iter().map(|i| i.expr.as_str()).collect();
        assert_eq!(
            exprs,
            [
                "cap1.angle",
                "cap1.offset",
                "cap.thickness",
                "cap.ratio",
                "cap.chamfer"
            ]
        );
        // A cell grid (golden record): its anchor is a placement.
        assert_eq!(
            labels(
                json!({"type": "cell_grid", "sketch": 1, "profiles": {"type": "indices", "indices": [0]},
                "sides": "n", "size": "s", "web": "w", "angle": "a", "margin": "m",
                "anchor": ["x", "y", "z"], "depth": "d"})
            ),
            ["Sides", "Cell size", "Web", "Angle", "Margin", "Depth"]
        );
        // A frame member's standard size is no dimension (format 56): its
        // dimensions come from SolidCraft's table of sizes, which this
        // reader does not have (a frame member is a placeholder). A move's
        // origin and a revolve axis's origin are placements.
        assert_eq!(
            labels(json!({"type": "frame_member", "path_sketch": 1,
                "profile": {"source": "library", "profile": {"kind": "channel", "size": "RSC 203x89"}}})),
            Vec::<&str>::new()
        );
        assert_eq!(
            labels(
                json!({"type": "move", "bodies": ["B"], "translate": ["x", 0, 0],
                "origin": ["a", "b", 0], "rotate_axis": [0, 0, 1], "angle": "t"})
            ),
            ["X distance", "Y distance", "Z distance", "Angle"]
        );
        assert_eq!(
            labels(json!({"type": "revolve", "sketch": 1,
                "axis": {"type": "line", "origin": ["w / 2", 0, "g"], "dir": [0, 0, 1]}, "angle": "a"})),
            ["Angle"]
        );
    }

    /// The inputs formats 58 to 63 add, in the golden record's order of
    /// SolidCraft 0.45.0 (mitcad#2153): a fillet's edge radii after its
    /// setbacks, a bounding solid's side margins after its margin, a plane
    /// at an angle's axis origin a placement (no input), a move's edge it
    /// turns about before its angle.
    #[test]
    fn formats_58_to_63_inputs_follow_the_feature_walk() {
        let o = [0, 0, 0];
        assert_eq!(
            labels(json!({"type": "fillet", "edges": [o, o], "radius": "r",
                "edge_radii": ["r", "s"], "tangent_chain": false})),
            ["Radius", "Edge radius", "Edge radius"]
        );
        assert_eq!(
            labels(json!({"type": "bounding_solid", "bodies": [],
                "margins": ["a", "b", "c", "d", "e", "f"]})),
            [
                "Margin",
                "-X margin",
                "+X margin",
                "-Y margin",
                "+Y margin",
                "-Z margin",
                "+Z margin"
            ]
        );
        let plane = json!({"type": "at_angle", "angle": "a", "axis_origin": ["w", 0, 0],
            "axis_dir": [1, 0, 0], "base": {"type": "origin", "name": "XY"}});
        assert_eq!(
            labels(json!({"type": "construction_plane", "plane": plane})),
            ["Angle"]
        );
        assert_eq!(
            labels(
                json!({"type": "move", "bodies": ["B"], "translate": [0, 0, 0],
                "rotate_axis": [0, 0, 1], "rotate_about": {"type": "edge", "at": o}, "angle": "t"})
            ),
            ["X distance", "Y distance", "Z distance", "Angle"]
        );
    }
}
