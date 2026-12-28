// SPDX-License-Identifier: MIT
//! Threads: SolidCraft's thread feature, and the size of a tapped hole's
//! thread, as MitCad's.
//!
//! - The size is a series and a designation (format 77); MitCad's standard
//!   follows from the series, or from the designation's letters for a
//!   tapped hole, which names no series. A custom V thread of 60 degrees
//!   is MitCad's custom thread; other angles and the acme, buttress,
//!   square and knuckle forms have no counterpart.
//! - The runout past the thread's inner end is MitCad's fade; the
//!   chamfered ends take the file's angle and depth; the start offset, the
//!   clearance and the class come over.
//! - A thread that runs up to a face or a plane, or starts at an offset
//!   and runs to the end of its face, gets the length it has now.

use mitcad_model::features::ThreadStandard;
use mitcad_model::features::thread_table::{ThreadData, check_class, lookup};
use mitcad_model::{ComponentUid, FaceName, Kernel};
use mitcad_solidcraft::Feature;
use mitcad_solidcraft::inputs::Kind;
use mitcad_solidcraft::kinds as k;
use serde_json::{Value, json};

use super::later_formats as later;
use super::{Importer, MapResult, Mapped, NotMapped};
use mitcad_import_base::geom::{dot, sub};

/// The size of a thread in MitCad's words.
pub(super) struct Size {
    /// The definition's `thread` (a thread feature's), or what a hole's
    /// `thread` starts with.
    pub thread: Value,
    /// A custom thread's major diameter and pitch.
    pub custom: Option<Value>,
    pub standard: ThreadStandard,
    /// The table's sizes; none for a custom thread, or a size MitCad does
    /// not have (its feature says so).
    pub data: Option<ThreadData>,
}

impl Size {
    /// The pitch (mm), when known.
    pub fn pitch(&self) -> Option<f64> {
        self.data
            .as_ref()
            .map(|d| d.pitch)
            .or_else(|| self.custom.as_ref()?.get("now")?.as_array()?[1].as_f64())
    }
}

/// `Custom 10x1.5x60`: the major diameter, the pitch and the angle between
/// the flanks; none for a custom thread of a named profile.
fn custom_v(designation: &str) -> Option<[f64; 3]> {
    let rest = designation.trim();
    let rest = rest
        .get(..6)
        .filter(|word| word.eq_ignore_ascii_case("custom"))
        .map(|_| &rest[6..])?;
    let numbers: Vec<f64> = rest
        .split(['x', 'X', '×'])
        .map(|n| n.trim().parse().ok())
        .collect::<Option<_>>()?;
    numbers.try_into().ok()
}

/// The thread of a series (none: a tapped hole's, read from its
/// designation) and a designation.
pub(super) fn size(series: Option<&str>, designation: &str) -> Result<Size, NotMapped> {
    let d = designation.trim();
    if d.contains('\'') || d.contains('"') || d.contains(" + ") {
        return Err(NotMapped::Unmapped(
            "its size is put together by a formula of texts, where MitCad's thread takes a size"
                .to_owned(),
        ));
    }
    let upper = d.to_ascii_uppercase();
    if series == Some("custom") || (series.is_none() && upper.starts_with("CUSTOM")) {
        let Some([major, pitch, angle]) = custom_v(d) else {
            return Err(NotMapped::Unmapped(
                "a custom thread of a trapezoidal, acme, buttress or square profile, where MitCad's custom threads have a V profile"
                    .to_owned(),
            ));
        };
        if (angle - 60.0).abs() > 1e-9 {
            return Err(NotMapped::Unmapped(format!(
                "a custom thread with {angle} degrees between its flanks, where MitCad's have 60"
            )));
        }
        return Ok(Size {
            thread: json!({"standard": "custom"}),
            custom: Some(json!({"now": [major, pitch]})),
            standard: ThreadStandard::Custom,
            data: None,
        });
    }
    let standard = match series {
        None => hole_standard(&upper),
        Some(s) if s.starts_with("iso_metric") => Some(ThreadStandard::IsoMetric),
        Some("unc" | "unf" | "unef" | "uns" | "un" | "un_constant_pitch") => {
            Some(ThreadStandard::Unified)
        }
        Some("trapezoidal") => Some(ThreadStandard::Trapezoidal),
        Some("bspp_g") => Some(ThreadStandard::Whitworth),
        Some("bspt_r") if upper.starts_with("RP") => Some(ThreadStandard::IsoParallel),
        Some("bspt_r") => Some(ThreadStandard::IsoTaper),
        Some("npt") => Some(ThreadStandard::Npt),
        Some(_) => None,
    };
    let Some(standard) = standard else {
        return Err(NotMapped::Unmapped(match series {
            Some(s) => format!(
                "its thread form, {}, is not one of MitCad's",
                s.replace('_', " ")
            ),
            None => format!("its thread {d} is of a form that is not one of MitCad's"),
        }));
    };
    let mut thread = json!({"designation": d});
    if standard != ThreadStandard::IsoMetric {
        thread["standard"] = json!(standard);
    }
    Ok(Size {
        thread,
        custom: None,
        standard,
        data: lookup(standard, d).ok(),
    })
}

/// MitCad's standard of a tapped hole's designation in capitals
/// (SolidCraft's: ISO metric, Unified, G, Rc, Rp and NPT).
fn hole_standard(upper: &str) -> Option<ThreadStandard> {
    if upper.starts_with('M') {
        Some(ThreadStandard::IsoMetric)
    } else if upper.starts_with("TR") {
        Some(ThreadStandard::Trapezoidal)
    } else if upper.contains("NPT") {
        Some(ThreadStandard::Npt)
    } else if upper.starts_with("RC") {
        Some(ThreadStandard::IsoTaper)
    } else if upper.starts_with("RP") {
        Some(ThreadStandard::IsoParallel)
    } else if upper.starts_with('G') {
        Some(ThreadStandard::Whitworth)
    } else if upper.contains("UN") {
        Some(ThreadStandard::Unified)
    } else {
        None
    }
}

/// Whether a standard's threads taper.
fn tapers(standard: ThreadStandard) -> bool {
    matches!(standard, ThreadStandard::Npt | ThreadStandard::IsoTaper)
}

impl<K: Kernel> Importer<'_, '_, K> {
    /// A custom thread's size as a definition's `custom`.
    pub(super) fn custom_size(&mut self, size: &Size) -> Option<Value> {
        let now = size.custom.as_ref()?.get("now")?.clone();
        let mut slot = |i: usize| {
            self.params
                .unnamed(self.doc, &format!("{} mm", now[i].as_f64().unwrap_or(0.0)))
        };
        let major = slot(0);
        let pitch = slot(1);
        Some(json!({"major": major, "pitch": pitch}))
    }

    /// The length of the runout at `/ease_out` now (mm), and the slot of
    /// MitCad's fade: none in the slot for the standard one, which follows
    /// the size as MitCad's default does.
    pub(super) fn runout(
        &mut self,
        f: &Feature,
        runout: &k::ThreadRunout,
        size: &Size,
    ) -> Result<Option<(f64, Option<Fade>)>, String> {
        let pitch = size.pitch();
        Ok(match runout {
            k::ThreadRunout::Standard => pitch.map(|p| (2.5 * p, None)),
            k::ThreadRunout::Short => pitch.map(|p| (1.25 * p, Some(Fade::Number(1.25 * p)))),
            k::ThreadRunout::Length { .. } => {
                let now = self.value_at(f, "/ease_out/length/length", Kind::Length)?;
                Some((now, Some(Fade::Input)))
            }
        })
    }

    /// The `fade` of a definition for a runout.
    pub(super) fn fade(&mut self, f: &Feature, length: Option<Fade>) -> Result<Value, String> {
        Ok(match length {
            None => json!({}),
            Some(Fade::Number(mm)) => {
                json!({"length": self.params.unnamed(self.doc, &format!("{mm} mm"))})
            }
            Some(Fade::Input) => json!({"length": self.slot(f, "/ease_out/length/length")?}),
        })
    }

    /// Where along the axis from the end it starts at a thread's limit
    /// (`up_to`) lies: a point of a face, or a plane the axis crosses.
    fn limit_along(
        &mut self,
        limit: &Value,
        origin: [f64; 3],
        away: [f64; 3],
        component: ComponentUid,
        f: &Feature,
    ) -> Result<f64, NotMapped> {
        if let Some(p) = limit
            .get("face")
            .and_then(|v| serde_json::from_value::<[f64; 3]>(v.clone()).ok())
        {
            return Ok(dot(sub(p, origin), away));
        }
        let plane: k::PlaneRef = limit
            .get("plane")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .ok_or("what it runs up to does not read")?;
        let mut notes = Vec::new();
        let reference = self.feature_plane(f, &plane, "/up_to/plane", component, &mut notes)?;
        let frame = self.mitcad_frame(&reference)?;
        let normal = frame.normal();
        let across = dot(normal, away);
        if across.abs() < 1e-9 {
            return Err("the plane it runs up to is parallel to its axis".into());
        }
        Ok(dot(normal, sub(frame.o, origin)) / across)
    }
}

/// A fade's length: a number of millimetres, or the file's own value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Fade {
    Number(f64),
    Input,
}

/// How deep a chamfered end goes when the file gives no depth
/// (SolidCraft's `tip_ends`, `crates/doc/src/eval_thread.rs`): on an ISO
/// metric shaft ISO 4753's bound, 17H/24 of the profile's height H =
/// √3/2 P; else as far past the root in proportion to the thread's depth.
/// None for a profile whose root MitCad's table does not give the same.
fn tip_depth(data: &ThreadData, internal: bool) -> Option<f64> {
    match data.standard {
        ThreadStandard::IsoMetric if !internal => {
            Some(17.0 / 24.0 * data.pitch * 3f64.sqrt() / 2.0)
        }
        ThreadStandard::IsoMetric
        | ThreadStandard::Unified
        | ThreadStandard::Whitworth
        | ThreadStandard::IsoParallel => Some(data.depth * 17.0 / 15.0),
        _ => None,
    }
}

pub(super) fn thread<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let t: k::Thread = f.typed()?;
    let mut notes = Vec::new();
    let right_handed = match t.hand.as_deref() {
        None | Some("right") => true,
        Some("left") => false,
        Some(other) => {
            return Err(NotMapped::Unmapped(format!(
                "its hand `{other}` (a right- and a left-hand groove crossing) is not one of MitCad's"
            )));
        }
    };
    let series = t.series.as_deref().unwrap_or("iso_metric_coarse");
    // Its face, and the other faces it threads with the same options
    // (format 57), each on its body when the file names them: a MitCad
    // thread each, the first named as the file's.
    let faces: Vec<[f64; 3]> = std::iter::once(t.face)
        .chain(t.additional_faces.iter().copied())
        .collect();
    let designation = t.designation.clone().unwrap_or_default();
    let mut given = match designation.trim() {
        "" => None,
        d => Some(size(Some(series), d)?),
    };
    let mut narrowed = false;
    let mut runout_left = false;
    for (n, pick) in faces.iter().enumerate() {
        let (body, face) = im.face_named(
            component,
            t.target_bodies.get(n).map(String::as_str),
            *pick,
            f.face_names.get(n).map(String::as_str),
        )?;
        let cylinder = im.doc.body_shape(body).and_then(|s| {
            let name: FaceName = face.parse().ok()?;
            im.doc.kernel().face_cylinder(s, &name).ok()
        });
        // Without a designation the thread is the size of its series that
        // fits the face: sure for a shaft exactly an ISO size wide.
        if given.is_none() {
            let fits = cylinder
                .as_ref()
                .filter(|c| !c.internal && series == "iso_metric_coarse" && !t.old_auto_size)
                .and_then(|c| {
                    let d = (c.radius * 2e6).round() / 1e6;
                    lookup(ThreadStandard::IsoMetric, &format!("M{d}")).ok()
                });
            let Some(fits) = fits else {
                return Err(NotMapped::Failed(if t.old_auto_size {
                    "a thread without a designation (sized by the tap drill its hole matches)"
                        .to_owned()
                } else {
                    "a thread without a designation (sized by its face's diameter)".to_owned()
                }));
            };
            given = Some(size(Some(series), &fits.designation)?);
        }
        let size = given.as_ref().ok_or("a thread without a size")?;
        // The length is measured from the end of the face it starts at: the
        // one near `from` (format 49), else the one nearest the pick.
        let start = match t.from {
            Some(from) if n == 0 => from,
            _ => *pick,
        };
        // The end it starts at, and the way along the axis from there.
        let high = cylinder
            .as_ref()
            .is_none_or(|c| dot(sub(start, c.axis.origin), c.axis.direction) >= c.length / 2.0);
        let location = if high { "high_end" } else { "low_end" };
        // What the definition takes from hidden planes comes before its own
        // values.
        let mut length_now = None;
        let mut length_text = None;
        if let Some(limit) = t.up_to.as_ref().filter(|_| t.length.is_none()) {
            let c = cylinder
                .as_ref()
                .ok_or("the face it threads is not a cylinder")?;
            let d = c.axis.direction;
            let (origin, away) = if high {
                (
                    std::array::from_fn(|i| c.axis.origin[i] + d[i] * c.length),
                    d.map(|v| -v),
                )
            } else {
                (c.axis.origin, d)
            };
            let along = im.limit_along(limit, origin, away, component, f)?;
            let offset = match &t.offset {
                Some(_) => im.value_at(f, "/offset", Kind::Length)?,
                None => 0.0,
            };
            let length = along.min(c.length) - offset;
            if length <= 1e-6 {
                return Err("what it runs up to is not along its face".into());
            }
            length_now = Some(length);
            length_text = Some(if t.offset.is_some() {
                format!("{along} mm - {}", im.term(f, "/offset")?)
            } else {
                format!("{along} mm")
            });
            if n == 0 {
                notes.push("its length is measured to what it runs up to now".to_owned());
            }
        }
        let mut def = thread_def(&body.to_string(), &face, &designation, t.modeled, location);
        def["thread"] = size.thread.clone();
        if !right_handed {
            def["thread"]["right_handed"] = json!(false);
        }
        let internal = cylinder.as_ref().map(|c| c.internal);
        if let Some(class) = later::text(f, "/class") {
            // A drawing's callout, which changes no geometry.
            if check_class(size.standard, class, internal).is_ok() {
                def["thread"]["class"] = json!(class);
            } else if n == 0 {
                notes.push(format!(
                    "its tolerance class {class} is not one MitCad knows for it"
                ));
            }
        }
        if t.modeled && tapers(size.standard) {
            def["taper"] = json!(true);
        }
        // The runout: past the thread's inner end, inside the face, or over
        // its last stretch where it runs to the face's end.
        let offset_now = match &t.offset {
            Some(_) => im.value_at(f, "/offset", Kind::Length)?,
            None => 0.0,
        };
        if t.length.is_some() {
            length_now = Some(im.value_at(f, "/length", Kind::Length)?);
        }
        let mut fade = None;
        if let Some(runout) = t.ease_out.as_ref().filter(|_| t.modeled) {
            let room = cylinder.as_ref().map(|c| c.length - offset_now);
            let span = im.runout(f, runout, size)?;
            match (room, span) {
                (Some(room), Some((e, slot))) if !tapers(size.standard) => {
                    let length = length_now.unwrap_or(room);
                    if length + e <= room + 1e-9 {
                        fade = Some(slot);
                    } else if length >= room - 1e-9 && room > e {
                        length_text = Some(match (&slot, &t.offset) {
                            (Some(Fade::Input), _) => {
                                format!("{room} mm - {}", im.term(f, "/ease_out/length/length")?)
                            }
                            _ => format!("{} mm", room - e),
                        });
                        fade = Some(slot);
                        if n == 0 {
                            notes.push(
                                "its length is measured to the end of its face now".to_owned(),
                            );
                        }
                    } else {
                        runout_left = true;
                    }
                }
                _ => runout_left = true,
            }
        }
        // From here on the definition's own values: nothing is added to the
        // design before it.
        if let Some(custom) = im.custom_size(size) {
            def["custom"] = custom;
        }
        if t.starts > 1 {
            def["starts"] = json!(im.params.unnamed(im.doc, &t.starts.to_string()));
        }
        if let Some(text) = &length_text {
            def["length"] = json!(im.params.unnamed(im.doc, text));
        } else if t.length.is_some() {
            def["length"] = json!(im.slot(f, "/length")?);
        } else if t.offset.is_some() {
            let c = cylinder
                .as_ref()
                .ok_or("the face it threads is not a cylinder")?;
            let text = format!("{} mm - {}", c.length, im.term(f, "/offset")?);
            def["length"] = json!(im.params.unnamed(im.doc, &text));
            if n == 0 {
                notes.push("its length is measured to the end of its face now".to_owned());
            }
        }
        if t.offset.is_some() {
            def["offset"] = json!(im.slot(f, "/offset")?);
        }
        if let Some(slot) = fade {
            def["fade"] = im.fade(f, slot)?;
        }
        // Its chamfered ends (format 49; the other end alone, and those of
        // cosmetic threads, format 99).
        let tip = t.tip.as_deref().filter(|tip| *tip != "none");
        // The clearance moves the chamfer's edge with the thread: named
        // before the thread takes it.
        let mut moved = None;
        if t.modeled && t.clearance.is_some() {
            if tip.is_some() {
                moved = Some(im.term(f, "/clearance")?);
            }
            def["radial_clearance"] = json!(im.slot(f, "/clearance")?);
        }
        if let Some(tip) = tip.filter(|_| !(t.modeled && tapers(size.standard))) {
            def["chamfer"] = json!(tip);
            if t.chamfer_angle.is_some() {
                def["chamfer_angle"] = json!(im.slot(f, "/chamfer_angle")?);
            }
            let cone = later::has(f, "/cone_tip");
            if t.chamfer_depth.is_some() || cone {
                let depth = match (&t.chamfer_depth, &size.data, internal) {
                    (Some(_), ..) => Some(im.term(f, "/chamfer_depth")?),
                    (None, Some(data), Some(internal)) => {
                        tip_depth(data, internal).map(|mm| format!("{mm} mm"))
                    }
                    _ => None,
                };
                let sizes = size.data.as_ref().map(|d| (d.major, d.minor)).or_else(|| {
                    let now = size.custom.as_ref()?.get("now")?;
                    let (major, pitch) = (now[0].as_f64()?, now[1].as_f64()?);
                    // The basic minor diameter of a 60-degree V.
                    Some((major, major - 1.25 * 3f64.sqrt() / 2.0 * pitch))
                });
                match (depth, sizes, internal) {
                    (Some(depth), Some((major, minor)), Some(internal)) => {
                        let (from, sign) = if internal { (minor, "+") } else { (major, "-") };
                        let mut text = format!("{from} mm {sign} 2 * {depth}");
                        if let Some(moved) = &moved {
                            text = format!("{text} {sign} 2 * {moved}");
                        }
                        def["chamfer_diameter"] = json!(im.params.unnamed(im.doc, &text));
                    }
                    _ if n == 0 => {
                        notes.push("the end chamfers take MitCad's default size".to_owned());
                    }
                    _ => {}
                }
            }
        }
        // A modelled thread sets its face to its size first (format 77),
        // where MitCad cuts the grooves into the face as it is.
        if t.modeled
            && !later::has(f, "/face_as_drawn")
            && let (Some(c), Some(data)) = (&cylinder, &size.data)
        {
            let own = if c.internal { data.minor } else { data.major };
            narrowed |= !tapers(size.standard) && (own - 2.0 * c.radius).abs() > 1e-3;
        }
        let name = if n == 0 {
            f.name.clone()
        } else {
            format!("{} ({})", f.name, n + 1)
        };
        im.add(&def, Some(&name), component)?;
    }
    if t.modeled {
        notes.push(
            "the modeled thread's profile is ISO 68-1's at the size's basic diameters".to_owned(),
        );
        if runout_left {
            notes.push("its runout at the inner end is left out".to_owned());
        }
        if narrowed {
            notes.push(
                "the grooves are cut into the face as it is, where the file first brings the face to the thread's diameter"
                    .to_owned(),
            );
        }
    }
    if !t.additional_faces.is_empty() && t.from.is_some() {
        notes.push("its other faces' threads start at the end nearest their picks".to_owned());
    }
    Ok(Mapped::partial(notes))
}

/// A thread on the face `face` of `body`. A modelled one runs its grooves
/// out (`ends` `run_out`, mitcad#1302): SolidCraft runs its groove a pitch
/// past each end of the threaded length that is an end of the face,
/// through whatever lies there (a cone or a countersink too), so it leaves
/// no flat lip; an end inside the face stops square in both, and a
/// SolidCraft thread without a `tip` (format 49) has no end chamfers.
pub(crate) fn thread_def(
    body: &str,
    face: &str,
    designation: &str,
    modeled: bool,
    location: &str,
) -> Value {
    let mut def = json!({"type": "thread", "faces": [{"body": body, "face": face}],
        "thread": {"designation": designation}, "modeled": modeled, "location": location});
    if modeled {
        def["ends"] = json!("run_out");
    }
    def
}

impl<K: Kernel> Importer<'_, '_, K> {
    /// The cosmetic thread `thread` on the walls the hole feature `hole`
    /// drilled `diameter` wide along `into`: a thread feature after it, so
    /// that the hole keeps the file's diameter. `length`: the thread's
    /// depth from the walls' entry, a formula.
    pub(super) fn thread_on_walls(
        &mut self,
        f: &Feature,
        hole: mitcad_model::FeatureUid,
        (diameter, into): (f64, [f64; 3]),
        thread: &Value,
        length: Option<&str>,
        component: ComponentUid,
    ) -> Result<(), String> {
        let own = format!("{hole}:");
        let mut walls: Vec<(Value, bool)> = Vec::new();
        let drilled = self.feature_bodies.get(&f.id).cloned().unwrap_or_default();
        for body in drilled {
            let Some(shape) = self.doc.body_shape(body) else {
                continue;
            };
            let kernel = self.doc.kernel();
            for face in kernel.faces(shape).map_err(|e| e.to_string())? {
                let Some(name) = face.names.iter().find(|n| n.starts_with(&own)) else {
                    continue;
                };
                let Ok(parsed) = name.parse::<FaceName>() else {
                    continue;
                };
                let Ok(c) = kernel.face_cylinder(shape, &parsed) else {
                    continue;
                };
                let along = dot(c.axis.direction, into);
                if c.internal
                    && (2.0 * c.radius - diameter).abs() < 1e-6
                    && along.abs() > 1.0 - 1e-6
                {
                    walls.push((
                        json!({"body": body.to_string(), "face": name}),
                        // It starts at the wall's entry.
                        along < 0.0,
                    ));
                }
            }
        }
        if walls.is_empty() {
            return Err("the hole has no wall to thread".to_owned());
        }
        for high in [true, false] {
            let faces: Vec<&Value> = walls.iter().filter(|w| w.1 == high).map(|w| &w.0).collect();
            if faces.is_empty() {
                continue;
            }
            let mut def = json!({"type": "thread", "faces": faces, "thread": thread,
                "modeled": false, "location": if high { "high_end" } else { "low_end" }});
            if let Some(length) = length {
                def["length"] = json!(self.params.unnamed(self.doc, length));
            }
            self.add(&def, Some(&format!("{} (thread)", f.name)), component)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn standard(series: Option<&str>, designation: &str) -> Option<ThreadStandard> {
        size(series, designation).ok().map(|s| s.standard)
    }

    #[test]
    fn a_series_names_mitcads_standard() {
        use ThreadStandard as S;
        assert_eq!(
            standard(Some("iso_metric_coarse"), "M8"),
            Some(S::IsoMetric)
        );
        assert_eq!(
            standard(Some("iso_metric_fine"), "M8x1"),
            Some(S::IsoMetric)
        );
        assert_eq!(standard(Some("unc"), "1/4-20 UNC"), Some(S::Unified));
        assert_eq!(
            standard(Some("trapezoidal"), "Tr10x2"),
            Some(S::Trapezoidal)
        );
        assert_eq!(standard(Some("bspp_g"), "G 1/2"), Some(S::Whitworth));
        assert_eq!(standard(Some("bspt_r"), "Rp 1/2"), Some(S::IsoParallel));
        assert_eq!(standard(Some("bspt_r"), "R 1/2"), Some(S::IsoTaper));
        assert_eq!(standard(Some("npt"), "1/2-14 NPT"), Some(S::Npt));
        assert_eq!(standard(Some("acme"), "1/2-10 ACME"), None);
        assert_eq!(standard(None, "M6"), Some(S::IsoMetric));
        assert_eq!(standard(None, "1/4-20 UNC"), Some(S::Unified));
    }

    #[test]
    fn a_custom_v_of_60_degrees_is_a_custom_thread() {
        assert_eq!(custom_v("Custom 10x1.5x60"), Some([10.0, 1.5, 60.0]));
        assert_eq!(custom_v("Custom Tr20x2.5"), None);
        let made = size(Some("custom"), "Custom 10x1.5x60").ok().unwrap();
        assert_eq!(made.standard, ThreadStandard::Custom);
        assert_eq!(made.pitch(), Some(1.5));
        assert!(size(Some("custom"), "Custom 10x1.5x90").is_err());
        assert!(size(None, "Custom Acme25.4x5.08").is_err());
    }
}
