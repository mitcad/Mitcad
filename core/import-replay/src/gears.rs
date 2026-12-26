// SPDX-License-Identifier: MIT
//! The teeth of a generated spur gear (mitcad#6220): a `SpurGearFeature`
//! the `.ipt` decoder read (`core/ipt/src/gear.rs`) as a sketch of the gap
//! between two teeth, its cut and the cut's circular pattern.
//!
//! The detail: `numberOfTeeth`, `tipDiameter`, `rootDiameter` and `width`
//! (parameters), `startPlane` (the plane the teeth start on), `frame` (that
//! plane's axes, its origin on the gear's axis, centimetres), `axis` and
//! `participantBodies`; what the decoder could not read is
//! `_ipt_gear_error`.
//!
//! The file stores no outline of a gap, but its gears follow one rule from
//! their numbers. The gap is bounded by the root circle, the tip circle and
//! two flanks, each one arc through three points. In angles about the
//! gear's axis from the gap's middle, with a pitch of a full turn over the
//! number of teeth:
//!
//! | Where the flank is | Half the gap |
//! |---|---|
//! | on the root circle | 1/8 of the pitch |
//! | 5/9 of the way from the root circle to the tip circle | 1/4 of the pitch |
//! | on the tip circle | 3/8 of the pitch |
//!
//! A tooth's middle lies on the y axis of the plane the teeth start on, so
//! the first gap's lies half a pitch from it. Checked on two gears of the
//! test files, 32 teeth of diameters 34 and 29.5 mm and 18 teeth of 11 and
//! 10 mm (not a standard height, and the pitch circle outside the teeth):
//! the arcs' radii and centres are the stored faces' within 1e-12 mm.
//!
//! The sketch is held by dimensions written with the gear's parameters, so
//! that the teeth follow them.

use mitcad_dump::Reference;
use mitcad_model::SketchFrame;
use mitcad_model::features::SketchPlane;
use serde_json::{Map, Value, json};

use crate::geom::{self, mm, mm3};
use crate::scaffold::CandidateCore;
use crate::{Candidate, Importer, InputProvenance};

fn reference(v: &Value) -> Option<Reference> {
    Some(Reference::from_map(v.as_object()?.clone()))
}

/// A size of the gear: its value (mm, or a count) and its text in an
/// expression (the parameter's name where it is imported).
#[derive(Clone, Debug)]
struct Size {
    value: f64,
    text: String,
}

/// The numbers a gap's outline follows from.
#[derive(Clone, Debug)]
struct Gear {
    teeth: Size,
    tip: Size,
    root: Size,
}

/// A point of the outline in the gap's sketch: where it is, and its
/// coordinates as expressions.
struct OutlinePoint {
    at: [f64; 2],
    x: String,
    y: String,
}

impl Gear {
    /// The point at `radius` (its value and text), turned clockwise from
    /// the sketch's y axis by `eighths` of the pitch.
    fn point(&self, radius: (f64, &str), eighths: u32) -> OutlinePoint {
        let angle = f64::from(eighths) * std::f64::consts::FRAC_PI_4 / self.teeth.value;
        let turn = format!("{} deg / {}", eighths * 45, self.teeth.text);
        OutlinePoint {
            at: [radius.0 * angle.sin(), radius.0 * angle.cos()],
            x: format!("{} * sin({turn})", radius.1),
            y: format!("{} * cos({turn})", radius.1),
        }
    }

    /// The two flanks' points, from the root circle to the tip circle: the
    /// flank farther from the sketch's y axis, then the nearer one (the
    /// gap's middle lies half a pitch, four eighths, from that axis).
    fn flanks(&self) -> [[OutlinePoint; 3]; 2] {
        let (tip, root) = (&self.tip, &self.root);
        let on_root = format!("{} / 2", root.text);
        let between = format!("(4 * {} + 5 * {}) / 18", root.text, tip.text);
        let on_tip = format!("{} / 2", tip.text);
        let radii = [
            (root.value / 2.0, on_root.as_str()),
            (
                (4.0 * root.value + 5.0 * tip.value) / 18.0,
                between.as_str(),
            ),
            (tip.value / 2.0, on_tip.as_str()),
        ];
        [[5, 6, 7], [3, 2, 1]]
            .map(|eighths| std::array::from_fn::<_, 3, _>(|i| self.point(radii[i], eighths[i])))
    }
}

/// The centre of the circle through three points.
fn centre([a, b, c]: [[f64; 2]; 3]) -> Option<[f64; 2]> {
    // (From `a`, so that small arcs far from the origin keep their digits.)
    let (p, q) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
    let d = 2.0 * (p[0] * q[1] - p[1] * q[0]);
    let (pp, qq) = (p[0] * p[0] + p[1] * p[1], q[0] * q[0] + q[1] * q[1]);
    let at = [
        a[0] + (q[1] * pp - p[1] * qq) / d,
        a[1] + (p[0] * qq - q[0] * pp) / d,
    ];
    at.iter().all(|v| v.is_finite()).then_some(at)
}

/// The sketch of one gap on `plane`, in its own `frame` there.
fn gap_sketch(gear: &Gear, plane: &Value, frame: Option<Value>) -> Option<Value> {
    let [far, near] = gear.flanks();
    let point = |id: &str, at: [f64; 2]| json!({"id": id, "type": "point", "at": at});
    let mut points = vec![json!({"id": "p5", "type": "point", "at": [0.0, 0.0], "fixed": true})];
    let mut dimensions = Vec::new();
    let mut hold = |id: &str, kind: &str, value: &str| {
        dimensions.push(
            json!({"id": format!("k{}", dimensions.len() + 1), "type": kind,
            "a": "p5", "b": id, "value": value, "signed": true}),
        );
    };
    // The flanks' points from the root to the tip; both ends of the root
    // and the tip arc lie at one distance from the centre, so the second
    // takes one dimension.
    let flanks = [(&far, ["p6", "p7", "p8"]), (&near, ["p9", "p10", "p11"])];
    for (flank, ids) in flanks {
        for (i, (p, id)) in flank.iter().zip(ids).enumerate() {
            points.push(point(id, p.at));
            hold(id, "horizontal_distance", &p.x);
            if ids[0] == "p6" || i == 1 {
                hold(id, "vertical_distance", &p.y);
            }
        }
    }
    let mut curves = vec![
        // The far flank's ends are clockwise of the near one's.
        json!({"id": "c1", "type": "arc", "center": "p5", "start": "p6", "end": "p9"}),
        json!({"id": "c3", "type": "arc", "center": "p5", "start": "p8", "end": "p11"}),
    ];
    let mut constraints = Vec::new();
    for ((flank, [a, middle, b]), (curve, about)) in
        flanks.into_iter().zip([("c2", "p12"), ("c4", "p13")])
    {
        let at = [flank[0].at, flank[1].at, flank[2].at];
        points.push(point(about, centre(at)?));
        // An arc runs counter-clockwise from its start.
        let turn = (at[1][0] - at[0][0]) * (at[2][1] - at[1][1])
            - (at[1][1] - at[0][1]) * (at[2][0] - at[1][0]);
        let (start, end) = if turn > 0.0 { (a, b) } else { (b, a) };
        curves
            .push(json!({"id": curve, "type": "arc", "center": about, "start": start, "end": end}));
        constraints.push(
            json!({"id": format!("k{}", dimensions.len() + constraints.len() + 1),
            "type": "coincident", "point": middle, "entity": curve}),
        );
    }
    curves.extend(points);
    let mut def = json!({"type": "sketch", "plane": plane, "entities": curves,
        "constraints": constraints, "dimensions": dimensions});
    if let Some(frame) = frame {
        def["frame"] = frame;
    }
    Some(def)
}

impl<K: crate::ImportKernel> Importer<'_, K> {
    pub(crate) fn spur_gear(&mut self, m: &Map<String, Value>) -> Result<Vec<Candidate>, String> {
        if let Some(e) = m.get("_ipt_gear_error").and_then(Value::as_str) {
            return Err(format!("a gear's teeth: {e}"));
        }
        let get = |key: &str| m.get(key).and_then(reference);
        let not_read = |what: &str| format!("a gear's teeth: {what} was not decoded");
        // A size as the definitions take it, and for the sketch.
        let size = |key: &str, count: bool| -> Option<(Value, Size)> {
            let r = get(key);
            let raw = r.as_ref()?.parameter()?.value?;
            let value = self.value(&r)?;
            let number = if count { raw } else { mm(raw) };
            let text = match &value {
                Value::String(name) => format!("({name})"),
                _ if count => format!("{number}"),
                _ => format!("({number} mm)"),
            };
            Some((
                value,
                Size {
                    value: number,
                    text,
                },
            ))
        };
        let (quantity, teeth) =
            size("numberOfTeeth", true).ok_or_else(|| not_read("their number"))?;
        let (_, tip) = size("tipDiameter", false).ok_or_else(|| not_read("their tip diameter"))?;
        let (_, root) =
            size("rootDiameter", false).ok_or_else(|| not_read("their root diameter"))?;
        let (width, _) = size("width", false).ok_or_else(|| not_read("their width"))?;
        let axis = get("axis")
            .and_then(|r| self.pattern_axis(&r))
            .ok_or_else(|| not_read("their axis"))?;
        let frame = m
            .get("frame")
            .and_then(|f| {
                let v = |key: &str| serde_json::from_value::<[f64; 3]>(f.get(key)?.clone()).ok();
                Some(SketchFrame {
                    origin: mm3(v("origin")?),
                    x_axis: v("x_axis")?,
                    y_axis: v("y_axis")?,
                })
            })
            .ok_or_else(|| not_read("the plane they start on"))?;

        // The plane the teeth start on: an origin plane or a plane of the
        // timeline, else the sketch's own frame puts it there.
        let start = get("startPlane").and_then(|r| self.plane_ref(&r));
        let origin_plane = match start.as_ref().and_then(Value::as_str) {
            Some("xy") => SketchPlane::Xy.origin_frame(),
            Some("xz") => SketchPlane::Xz.origin_frame(),
            Some("yz") => SketchPlane::Yz.origin_frame(),
            Some(uid) => uid
                .parse::<mitcad_model::FeatureUid>()
                .ok()
                .and_then(|uid| match self.doc.datum(uid) {
                    Some(mitcad_model::datum::Datum::Plane(p)) => Some(p.frame()),
                    _ => None,
                }),
            None => None,
        };
        let (plane, on) = match (start, origin_plane) {
            (Some(plane), Some(on)) => (plane, on),
            _ => (
                json!("xy"),
                SketchPlane::Xy.origin_frame().expect("an origin plane"),
            ),
        };
        let own =
            geom::relative_frame(&on, &frame).map(|f| serde_json::to_value(f).expect("serializes"));
        let sketch = gap_sketch(&Gear { teeth, tip, root }, &plane, own)
            .ok_or_else(|| not_read("the gap between them"))?;

        // The gap's region by its key, from the sketch made for a moment.
        let depth = self.doc.undo_depth();
        let made = self.add(&sketch, None);
        let regions: Option<Vec<String>> = made.as_ref().ok().and_then(|uid| {
            let output = self.doc.sketch_output(*uid)?;
            Some(
                output
                    .region_info
                    .iter()
                    .map(|r| r.profile.key.to_string())
                    .collect(),
            )
        });
        self.undo_to(depth);
        made.map_err(|e| format!("a gear's teeth: the sketch of a gap: {e}"))?;
        let region = match regions.as_deref() {
            Some([region]) => region.clone(),
            _ => return Err("a gear's teeth: the sketch of a gap is not one region".to_owned()),
        };

        let bodies: Option<Vec<Reference>> = m
            .get("participantBodies")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(reference).collect());
        let participants = self.participants(&bodies);
        // The plane faces out of the blank, so the cut goes against it.
        let mut cut = json!({"type": "extrude",
            "profiles": [{"sketch": "$0", "region": region}],
            "extent": {"type": "distance", "distance": width},
            "flip": true, "operation": "cut"});
        if !participants.is_empty() {
            cut["participants"] = json!(participants);
        }
        let copies = json!({"type": "circular_pattern",
            "objects": {"type": "features", "features": ["$1"]},
            "axis": axis, "quantity": quantity, "angle": std::f64::consts::TAU,
            "compute": "identical"});
        let mut c = Candidate::new(Value::Null);
        c.core = CandidateCore::of(vec![sketch, cut, copies]);
        // Every input is a field of the feature; none is taken from the
        // stored bodies.
        c.input_provenance = InputProvenance::Read;
        Ok(vec![c])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gear(teeth: f64, tip: f64, root: f64) -> Gear {
        let size = |value: f64, name: &str| Size {
            value,
            text: format!("({name})"),
        };
        Gear {
            teeth: size(teeth, "da_z"),
            tip: size(tip, "da_da"),
            root: size(root, "da_df"),
        }
    }

    /// The flank arcs of the two gears of the test files, as their stored
    /// bodies have them: the radius and the centre's distance from the
    /// axis (mm).
    #[test]
    fn the_flanks_are_the_stored_gears_arcs() {
        for (g, radius, from_axis) in [
            (
                gear(32.0, 34.0, 29.5),
                10.270_939_152_792_733,
                15.826_622_043_889_003,
            ),
            (
                gear(18.0, 11.0, 10.0),
                1.912_352_271_914_937,
                4.211_897_648_944_595,
            ),
        ] {
            for flank in g.flanks() {
                let at = [flank[0].at, flank[1].at, flank[2].at];
                let c = centre(at).unwrap();
                assert!((c[0].hypot(c[1]) - from_axis).abs() < 1e-10, "{c:?}");
                for p in at {
                    let r = (p[0] - c[0]).hypot(p[1] - c[1]);
                    assert!((r - radius).abs() < 1e-10, "{r} is not {radius}");
                }
            }
        }
    }

    /// The first gap's middle lies half a pitch from the y axis, and the
    /// points' coordinates are written with the gear's parameters.
    #[test]
    fn the_gaps_points_follow_the_parameters() {
        let [far, near] = gear(32.0, 34.0, 29.5).flanks();
        let from_y = |p: [f64; 2]| p[0].atan2(p[1]).to_degrees();
        for (a, b) in far.iter().zip(&near) {
            let middle = f64::midpoint(from_y(a.at), from_y(b.at));
            assert!((middle - 360.0 / 64.0).abs() < 1e-9, "{middle}");
        }
        assert_eq!(far[0].x, "(da_df) / 2 * sin(225 deg / (da_z))");
        assert_eq!(near[0].y, "(da_df) / 2 * cos(135 deg / (da_z))");
        assert_eq!(
            near[1].x,
            "(4 * (da_df) + 5 * (da_da)) / 18 * sin(90 deg / (da_z))"
        );
        assert_eq!(far[2].y, "(da_da) / 2 * cos(315 deg / (da_z))");
    }

    /// The sketch: a closed outline of four arcs, each id once, held by as
    /// many dimensions as its points are free.
    #[test]
    fn the_gap_is_a_closed_outline_of_four_arcs() {
        let def = gap_sketch(&gear(32.0, 34.0, 29.5), &json!("xy"), None).unwrap();
        let entities = def["entities"].as_array().unwrap();
        let arcs: Vec<&Value> = entities.iter().filter(|e| e["type"] == "arc").collect();
        assert_eq!(arcs.len(), 4, "{def}");
        let mut ends: Vec<&str> = arcs
            .iter()
            .flat_map(|a| [a["start"].as_str().unwrap(), a["end"].as_str().unwrap()])
            .collect();
        ends.sort_unstable();
        assert_eq!(
            ends,
            ["p11", "p11", "p6", "p6", "p8", "p8", "p9", "p9"],
            "{def}"
        );
        let mut ids: Vec<&str> = ["entities", "constraints", "dimensions"]
            .iter()
            .flat_map(|k| def[*k].as_array().unwrap())
            .map(|v| v["id"].as_str().unwrap())
            .collect();
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count, "{def}");
        assert_eq!(def["dimensions"].as_array().unwrap().len(), 10, "{def}");
        assert_eq!(def["constraints"].as_array().unwrap().len(), 2, "{def}");
    }
}
