// SPDX-License-Identifier: MIT
//! Fillets and chamfers on named edges, in edge sets
//! (`geometry/include/mitcad/geometry/dressup.hpp`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum FilletKind {
        Constant,
        ChordLength,
        Variable,
        Asymmetric,
        Spline,
        /// The radius worked out from the faces (mitcad#2279): no values.
        FullRound,
    }

    /// Which edges of a set's faces it rounds (mitcad#8064).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum FilletTopology {
        Both,
        Rounded,
        Fillet,
    }

    /// One edge set: `value` is the radius, the chord length, the start
    /// radius or the first distance, `value2` the end radius or the second
    /// distance; `start_vertex` empty for none; `mid` the mid radii of a
    /// variable set as (position, radius) pairs one after the other;
    /// `reference_face` (empty for none) and `flip` place an asymmetric
    /// set's distances; `curvature` asks for G2 with the tangency `weight`;
    /// `knots` and `radii` a spline radius's knot vector and control radii
    /// (mitcad#464).
    struct FilletSet {
        edges: Vec<String>,
        faces: Vec<String>,
        topology: FilletTopology,
        kind: FilletKind,
        value: f64,
        value2: f64,
        start_vertex: String,
        mid: Vec<f64>,
        /// A variable set's natural law (mitcad#3687).
        natural: bool,
        reference_face: String,
        flip: bool,
        curvature: bool,
        weight: f64,
        /// G2 cross-sections of two quartic spans (mitcad#3878).
        two_span: bool,
        tangent_chain: bool,
        knots: Vec<f64>,
        radii: Vec<f64>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum ChamferKind {
        EqualDistance,
        TwoDistances,
        DistanceAngle,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum ChamferCornerKind {
        Chamfer,
        Miter,
        Blend,
    }

    /// One edge set: `value2` is the second distance or the angle;
    /// `reference_face` empty for the first face of each edge's name.
    struct ChamferSet {
        edges: Vec<String>,
        faces: Vec<String>,
        kind: ChamferKind,
        distance: f64,
        value2: f64,
        reference_face: String,
        flip: bool,
        tangent_chain: bool,
    }

    /// A corner's setback (mitcad#3952): the vertex by name and the
    /// distance from it, asked for or worked out.
    struct CornerSetback {
        vertex: String,
        distance: f64,
    }

    unsafe extern "C++" {
        include!("bridge/dressup.hpp");
        include!("bridge/trycatch.hpp");

        #[namespace = "mitcad::geometry"]
        type Shape = crate::kernel::shape::ffi::Shape;

        /// `setbacks`: the setbacks asked for at listed corners
        /// (mitcad#3952); empty for the worked-out ones everywhere.
        /// `contact_line_rides` (mitcad#5622): two roundings wider than a
        /// strip between parallel faces keep the older section, the later
        /// rolling on the earlier one's contact line, instead of meeting on
        /// the strip's middle line (`geometry::ContactLineRidesScope`).
        /// `imported` (mitcad#5974): an importer's fillet, a result whose
        /// edges end off their vertices kept with an info instead of
        /// refused (`geometry::ImporterFilletScope`).
        fn fillet(
            feature: &str,
            body: &Shape,
            sets: &[FilletSet],
            rolling_ball_corners: bool,
            setbacks: &[CornerSetback],
            contact_line_rides: bool,
            imported: bool,
        ) -> Result<SharedPtr<Shape>>;
        fn chamfer(
            feature: &str,
            body: &Shape,
            sets: &[ChamferSet],
            corner: ChamferCornerKind,
            setbacks: &[CornerSetback],
        ) -> Result<SharedPtr<Shape>>;
        /// The corners the fillet or chamfer sets back, each with its
        /// worked-out setback (mitcad#3952).
        fn fillet_setback_corners(
            body: &Shape,
            sets: &[FilletSet],
            rolling_ball_corners: bool,
        ) -> Result<Vec<CornerSetback>>;
        fn chamfer_setback_corners(
            body: &Shape,
            sets: &[ChamferSet],
            corner: ChamferCornerKind,
        ) -> Result<Vec<CornerSetback>>;

        /// What is wrong with a shape the operation kept (P9: a fillet's
        /// corner that folds back on itself), for the feature's warnings.
        fn shape_notes(shape: &Shape) -> Vec<String>;
        /// What is worth knowing of how it was made (mitcad#1106: a fillet
        /// or chamfer built 0.1 % smaller), for the feature's information.
        fn shape_infos(shape: &Shape) -> Vec<String>;
        /// The places of each of its notes, in their order (mitcad#1327):
        /// a JSON array of places as the model's notices give them
        /// (`{"kind": "face", "name": …}`, `{"kind": "point", "at": […]}`).
        fn shape_note_places(shape: &Shape) -> Vec<String>;
        /// What the panel points out while it is open but the user
        /// accepts with the result (mitcad#1914: a tangent chain that
        /// stops short), for the feature's remarks.
        fn shape_remarks(shape: &Shape) -> Vec<String>;
        /// The places of each of its remarks, in their order, as
        /// `shape_note_places` gives a note's.
        fn shape_remark_places(shape: &Shape) -> Vec<String>;

        /// `chamfer`, keeping the strips at least `kept_strip` mm wide that
        /// its bevels at their exact size leave of the narrow faces they go
        /// past (an importer's replay, mitcad#5849).
        fn chamfer_keeping_strips(
            feature: &str,
            body: &Shape,
            sets: &[ChamferSet],
            corner: ChamferCornerKind,
            setbacks: &[CornerSetback],
            kept_strip: f64,
        ) -> Result<SharedPtr<Shape>>;
    }
}

/// A shape's remarks with their places (mitcad#1914), from their JSON; a
/// remark whose places cannot be read has none.
pub(crate) fn remarks(
    shape: &crate::kernel::shape::ffi::Shape,
) -> Vec<(String, Vec<mitcad_model::notice::NoticePlace>)> {
    let mut places = ffi::shape_remark_places(shape).into_iter();
    ffi::shape_remarks(shape)
        .into_iter()
        .map(|remark| {
            let at = places
                .next()
                .and_then(|json| serde_json::from_str(&json).ok())
                .unwrap_or_default();
            (remark, at)
        })
        .collect()
}

/// The places of a shape's notes (mitcad#1327), from their JSON; a note
/// whose places cannot be read has none.
pub(crate) fn note_places(
    shape: &crate::kernel::shape::ffi::Shape,
) -> Vec<Vec<mitcad_model::notice::NoticePlace>> {
    ffi::shape_note_places(shape)
        .iter()
        .map(|json| serde_json::from_str(json).unwrap_or_default())
        .collect()
}
