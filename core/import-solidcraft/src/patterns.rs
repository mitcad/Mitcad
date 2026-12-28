// SPDX-License-Identifier: MIT
//! Patterns and mirrors: SolidCraft's rectangular, circular and path
//! patterns as MitCad's, with what the formats up to 102 add to them
//! (mitcad#7141):
//!
//! - what sets a rectangular direction's copies (`distance1`,
//!   `distance2`): count and spacing, count and extent, spacing and extent
//!   (as many copies as fit, MitCad's quantity a formula of the two), a
//!   list of spacings (copies placed by hand off the first spacing); a
//!   length that counts the originals' own width in and a direction that
//!   runs to an object are measured from the middle of the originals,
//!   which MitCad's patterns are not given: placeholders;
//! - copies left out (`skip`) as MitCad's suppressed elements;
//! - copied faces (`faces`), copies joined with their originals (`join`);
//! - a path on a body's edges, its start point, copies spaced evenly over
//!   it, and copies measured from where the bodies sit on it.
//!
//! A centred direction lays its copies 0, +1, −1, +2 … steps from the
//! original, MitCad's symmetric one 0, 1, …, then −1, −2, …, with the odd
//! copy of an even quantity on the negative side: the import turns the
//! direction over then, so the same places are filled.

use mitcad_model::datum::PathParameter;
use mitcad_model::{ComponentUid, Kernel, PathRef};
use mitcad_solidcraft::Feature;
use mitcad_solidcraft::inputs::Kind;
use mitcad_solidcraft::kinds as k;
use serde_json::{Value, json};

use super::features::faces_on_one_body;
use super::later_formats as later;
use super::params::Reads;
use super::{Importer, MapResult, Mapped, NotMapped};
use mitcad_import_base::geom::{cross, distance, dot, sub, unit};

type Vec3 = [f64; 3];

/// Path ends closer than this meet (mm).
const MEET: f64 = 1e-6;

/// One direction of a pattern: its MitCad definition, and what it takes to
/// find the element of one of the file's copies in it.
struct Row {
    def: Value,
    /// How many copies there are now, the original included.
    count: u32,
    centred: bool,
    /// The file's direction is turned over (`reversed`, or `left`).
    back: bool,
    /// MitCad's distance runs against the file's direction.
    against: bool,
    /// Whether another count renumbers the elements.
    count_moves: bool,
    /// Copies placed by hand: the steps MitCad counts them by, and how far
    /// off their even place they are along MitCad's direction.
    by_hand: Vec<(i32, String)>,
}

/// The steps of the file's copy `slot` (0 the original) from the original:
/// 0, 1, −1, 2, −2, … when centred.
fn steps_of(slot: u32, centred: bool) -> i32 {
    let slot = i32::try_from(slot).unwrap_or(i32::MAX - 1);
    match (centred, slot % 2) {
        (false, _) => slot,
        (true, 0) => -(slot / 2),
        (true, _) => (slot + 1) / 2,
    }
}

/// MitCad's element number of the copy `steps` steps from the original of a
/// direction with `count` elements.
fn element_at(steps: i32, count: u32, symmetric: bool) -> u32 {
    let after = if symmetric {
        count.saturating_sub(1 + count / 2)
    } else {
        0
    };
    if steps < 0 {
        after + steps.unsigned_abs()
    } else {
        steps.unsigned_abs()
    }
}

impl Row {
    /// The steps MitCad counts the file's copy `slot` by.
    fn mitcad_steps(&self, slot: u32) -> i32 {
        let steps = steps_of(slot, self.centred);
        if self.centred && self.back != self.against {
            -steps
        } else {
            steps
        }
    }

    /// MitCad's element number along this direction of the file's copy.
    fn element(&self, slot: u32) -> Option<u32> {
        (slot < self.count).then(|| element_at(self.mitcad_steps(slot), self.count, self.centred))
    }
}

/// Whether an expression is a plain number.
fn plain(expr: &str) -> bool {
    expr.trim().parse::<f64>().is_ok()
}

/// The copies a pattern leaves out, each by its two zero-based places.
fn skipped(f: &Feature) -> Result<Vec<[u32; 2]>, NotMapped> {
    if later::has(f, "/pattern/skip_members") {
        return Err(NotMapped::Unmapped(
            "it leaves out single features or bodies of some copies, where MitCad leaves out whole copies"
                .to_owned(),
        ));
    }
    let mut out = Vec::new();
    for address in later::set(f, "/pattern/skip")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let steps: Vec<(u64, u32, u32)> = serde_json::from_value(address.clone())
            .map_err(|e| format!("a copy it leaves out does not read: {e}"))?;
        match steps.as_slice() {
            [(_, i, j)] => out.push([*i, *j]),
            _ => {
                return Err(NotMapped::Unmapped(
                    "it leaves out some of the copies of a pattern it repeats, where MitCad leaves out the whole repeat"
                        .to_owned(),
                ));
            }
        }
    }
    Ok(out)
}

impl<K: Kernel> Importer<'_, '_, K> {
    /// The value at `pointer` to use in a formula: the name of the file's
    /// named value, made first, else its expression in brackets.
    pub(super) fn term(&mut self, f: &Feature, pointer: &str) -> Result<String, String> {
        let (name, expr) = self.input(f, pointer);
        let expr = expr.ok_or_else(|| format!("{} has no {pointer}", f.name))?;
        match name {
            Some(name) => {
                self.params.ensure(self.doc, &name)?;
                Ok(self.params.mitcad_name(&name))
            }
            None => {
                let reads = Reads::Feature(self.input_kind(f, pointer));
                let e = self.params.expression(self.doc, &expr, &reads)?;
                Ok(format!("({e})"))
            }
        }
    }

    /// Whether the value at `pointer` names a parameter of the design.
    pub(super) fn follows_a_parameter(&self, f: &Feature, pointer: &str) -> bool {
        let (_, expr) = self.input(f, pointer);
        expr.is_some_and(|e| !mitcad_solidcraft::expr::references(&e).is_empty())
    }

    /// The value at `pointer` now, in mm, radians or plain.
    pub(super) fn value_at(
        &mut self,
        f: &Feature,
        pointer: &str,
        kind: Kind,
    ) -> Result<f64, String> {
        let (_, expr) = self.input(f, pointer);
        let expr = expr.ok_or_else(|| format!("{} has no {pointer}", f.name))?;
        self.eval(&expr, kind)
    }

    /// A count of the file now: a whole number of at least 1.
    fn count_at(&mut self, f: &Feature, pointer: &str) -> Result<u32, String> {
        let n = self.value_at(f, pointer, Kind::Unitless)?;
        if (1.0..=100_000.0).contains(&n) {
            Ok(n.round() as u32)
        } else {
            Err("the number of its copies is not a whole number of at least 1".to_owned())
        }
    }

    /// Direction `n` (1 or 2) of a rectangular pattern; `extents`: every
    /// direction of the pattern is set by its count and extent.
    fn row(
        &mut self,
        f: &Feature,
        n: u8,
        axis: Vec3,
        extents: bool,
        notes: &mut Vec<String>,
    ) -> Result<Row, NotMapped> {
        let suffix = if n == 1 { "" } else { "2" };
        let at = |field: &str| format!("/pattern/{field}{n}");
        let alignment = later::text(f, &format!("/pattern/alignment{suffix}")).unwrap_or("right");
        let centred = alignment == "center";
        let back = later::has(f, &format!("/pattern/reversed{suffix}")) != (alignment == "left");
        if later::has(f, &at("reference")) {
            return Err(NotMapped::Unmapped(
                "its copies run to an object, measured from the middle of what it copies, where MitCad measures from a picked face, edge or point"
                    .to_owned(),
            ));
        }
        let (count_at, spacing_at, extent_at) = (at("count"), at("spacing"), at("extent"));
        let mut by_hand = Vec::new();
        let count_moves;
        let count;
        let quantity;
        // What the spacing (or the extent, `extents`) is a value of, and a
        // formula of it.
        let mut from = spacing_at.clone();
        let mut formula: Option<String> = None;
        match later::text(f, &at("distance")).unwrap_or("count_spacing") {
            "count_spacing" => {
                count = self.count_at(f, &count_at)?;
                count_moves = !plain(&self.input(f, &count_at).1.unwrap_or_default());
                quantity = self.slot(f, &count_at)?;
            }
            "count_extent" => {
                count = self.count_at(f, &count_at)?;
                count_moves = !plain(&self.input(f, &count_at).1.unwrap_or_default());
                from = extent_at;
                if !extents {
                    let (reach, copies) = (self.term(f, &from)?, self.term(f, &count_at)?);
                    formula = Some(format!("{reach} / max({copies} - 1; 1)"));
                }
                quantity = self.slot(f, &count_at)?;
            }
            "spacing_extent" => {
                // As many copies as fit, on both sides when centred
                // (`pattern_row`, `crates/doc/src/eval.rs`).
                let step = self.value_at(f, &spacing_at, Kind::Length)?;
                let extent = self.value_at(f, &extent_at, Kind::Length)?;
                let (sides, half) = if centred { (2, " / 2") } else { (1, "") };
                let reach = extent / f64::from(sides);
                let tol = 1e-9 * extent.max(1.0);
                if !(step > 0.0 && step <= reach + tol) {
                    return Err("its spacing is longer than its extent".into());
                }
                let fit = ((reach + tol) / step).floor();
                if fit * f64::from(sides) >= 100_000.0 {
                    return Err("it has too many copies".into());
                }
                let gaps = fit as u32 * sides;
                let (e, s) = (self.term(f, &extent_at)?, self.term(f, &spacing_at)?);
                count_moves = true;
                if later::has(f, &at("copy_at_end")) && reach - fit * step > tol {
                    // One more copy at the end itself, placed by hand: the
                    // number of the copies stays.
                    let last = fit as i32 + 1;
                    count = gaps + 1 + sides;
                    quantity = self.params.unnamed(self.doc, &count.to_string());
                    let off = format!("{e}{half} - {last} * {s}");
                    by_hand.push((last, off.clone()));
                    if centred {
                        by_hand.push((-last, off));
                    }
                    notes.push(
                        "the number of its copies stays as it is now when its length or spacing changes: the last one lies at the end of the length"
                            .to_owned(),
                    );
                } else {
                    count = gaps + 1;
                    let times = if centred { "2 * " } else { "" };
                    quantity = self.params.unnamed(
                        self.doc,
                        &format!("{times}floor(({e}{half} + 0.000001 mm) / {s}) + 1"),
                    );
                    if later::has(f, &at("copy_at_end")) {
                        notes.push(
                            "it gets no copy at the end of its length when its spacing no longer divides it"
                                .to_owned(),
                        );
                    }
                }
            }
            "count_list" => {
                count = self.count_at(f, &count_at)?;
                count_moves = !plain(&self.input(f, &count_at).1.unwrap_or_default());
                let list = at("spacing_list");
                let gaps = f
                    .def
                    .pointer(&list)
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                if gaps == 0 {
                    return Err("its list of spacings is empty".into());
                }
                from = format!("{list}/0");
                if gaps > 1 {
                    let mut terms = Vec::new();
                    for g in 0..gaps {
                        terms.push(self.term(f, &format!("{list}/{g}"))?);
                    }
                    let first = terms[0].clone();
                    // How far each copy is off the first spacing's place.
                    let reach = if centred { count / 2 } else { count - 1 };
                    let uneven = terms.iter().any(|t| *t != first);
                    let round = terms.join(" + ");
                    for step in 1..=reach {
                        // The list so many times over, and its start.
                        let (rounds, more) = (step as usize / gaps, step as usize % gaps);
                        if !uneven || (rounds == 0 && terms[..more].iter().all(|t| *t == first)) {
                            continue;
                        }
                        let mut sum = terms[..more].to_vec();
                        if rounds > 0 {
                            sum.insert(0, format!("{rounds} * ({round})"));
                        }
                        let off = format!("{} - {step} * {first}", sum.join(" + "));
                        let step = i32::try_from(step).map_err(|e| e.to_string())?;
                        by_hand.push((step, off.clone()));
                        if centred {
                            by_hand.push((-step, off));
                        }
                    }
                    if uneven {
                        notes.push(
                            "copies added to it later go on by the first of its spacings"
                                .to_owned(),
                        );
                    }
                }
                quantity = self.slot(f, &count_at)?;
            }
            "count_total" => {
                return Err(NotMapped::Unmapped(
                    "its length counts the width of what it copies in, which MitCad's pattern does not measure"
                        .to_owned(),
                ));
            }
            other => {
                return Err(NotMapped::Failed(format!(
                    "its copies are set by `{other}`, which the import does not know"
                )));
            }
        }
        // The odd copy of an even count lies on the positive side; MitCad
        // puts it on the negative one.
        let against = if centred {
            !back && (count_moves || count % 2 == 0)
        } else {
            back
        };
        let distance = match (formula, against) {
            (Some(g), false) => self.params.unnamed(self.doc, &g),
            (Some(g), true) => self.params.unnamed(self.doc, &format!("-({g})")),
            (None, false) => self.slot(f, &from)?,
            (None, true) => self.slot_of(f, &from, |n| format!("-{n}"))?,
        };
        let row = Row {
            def: json!({"axis": {"origin": [0, 0, 0], "direction": axis}, "quantity": quantity,
                "distance": distance, "symmetric": centred}),
            count,
            centred,
            back,
            against,
            count_moves,
            by_hand: Vec::new(),
        };
        // MitCad adds a copy's own offset along its direction, whichever
        // way the distance runs. The steps written above run away from the
        // original on the side their sign says, in MitCad's count.
        let by_hand = by_hand
            .into_iter()
            .map(|(steps, off)| {
                let ahead = (steps > 0) != against;
                (steps, if ahead { off } else { format!("-({off})") })
            })
            .collect();
        Ok(Row { by_hand, ..row })
    }

    /// Where on its path the original of a path pattern sits, and which way
    /// its copies go: `start` or `start_point`, `flip`.
    fn path_start(
        &mut self,
        f: &Feature,
        p: &k::Pattern,
        way: &PathWay,
        flip: bool,
        notes: &mut Vec<String>,
    ) -> Result<(Value, f64), NotMapped> {
        // From where the file's path starts, in MitCad's own measure: from
        // one of its ends, a closed chain of edges from its point nearest
        // the first pick.
        let base = match way.closed_from {
            Some(first) => {
                let near = self
                    .doc
                    .resolve_path_point(&way.path, PathParameter::Near(first))?;
                Some(self.length_to(way, near.point, false)?)
            }
            None => None,
        };
        let place = |s: f64| match base {
            Some(base) if flip => (base - s).rem_euclid(way.length),
            Some(base) => (base + s).rem_euclid(way.length),
            None if flip => way.length - s,
            None => s,
        };
        if later::has(f, "/pattern/start_fraction")
            || f.def
                .pointer("/pattern/start_fraction")
                .is_some_and(Value::is_number)
        {
            let share = self.value_at(f, "/pattern/start_fraction", Kind::Unitless)?;
            if !(0.0..=1.0).contains(&share) {
                return Err("its start point is not on its path".into());
            }
            if !plain(
                &self
                    .input(f, "/pattern/start_fraction")
                    .1
                    .unwrap_or_default(),
            ) {
                notes.push("its start point keeps the share of the path it has now".to_owned());
            }
            let start = place(share * way.length) / way.length;
            return Ok((json!({"start": start}), share * way.length));
        }
        if f.def
            .pointer("/pattern/start")
            .is_some_and(|v| !v.is_null())
        {
            let s = self.value_at(f, "/pattern/start", Kind::Length)?;
            if s < -MEET || s > way.length * (1.0 + 1e-5) + MEET {
                return Err("its start point is not on its path".into());
            }
            let s = s.clamp(0.0, way.length);
            if s < MEET && base.is_none() {
                return Ok((json!({"start": if flip { 1 } else { 0 }}), 0.0));
            }
            let at = self
                .doc
                .resolve_path_point(&way.path, PathParameter::Length(place(s)))?;
            notes.push("its start point stays where it is now on the path".to_owned());
            return Ok((json!({"start_point": at.point}), s));
        }
        // From where the copied bodies sit on the path (format 77): the
        // middle of the middles of their boxes (`path_pattern_seed`).
        if !p.bodies.is_empty() && later::has(f, "/pattern/from_seed") {
            let mut sum = [0.0; 3];
            for name in &p.bodies {
                let body = self.body(name)?;
                let shape = self
                    .doc
                    .body_shape(body)
                    .ok_or("a body it copies is gone")?;
                let bounds = self
                    .doc
                    .kernel()
                    .bounding_box(shape)
                    .map_err(|e| e.to_string())?
                    .ok_or("a body it copies is empty")?;
                for (s, (a, b)) in sum.iter_mut().zip(bounds.min.iter().zip(bounds.max)) {
                    *s += (a + b) / 2.0 / p.bodies.len() as f64;
                }
            }
            if !way.straight {
                notes.push("its copies are measured from where its bodies are now".to_owned());
            }
            let near = self
                .doc
                .resolve_path_point(&way.path, PathParameter::Near(sum))?;
            // How much of the path is left matters only to copies spread
            // over the rest of it.
            let gone = if later::has(f, "/pattern/even_spacing") && !way.closed {
                self.length_to(way, near.point, flip)?
            } else {
                0.0
            };
            return Ok((json!({"start_point": sum}), gone));
        }
        if !p.features.is_empty() && !way.straight {
            notes.push(
                "its copies are measured from the start of the path, where the file measures them from where the copied features sit on it"
                    .to_owned(),
            );
        }
        if base.is_some() {
            return Ok((json!({"start": place(0.0) / way.length}), 0.0));
        }
        // Flipped, the file runs the path from its end: the original sits
        // there and the copies go back along it.
        Ok((json!({"start": if flip { 1 } else { 0 }}), 0.0))
    }

    /// How far along an open path, from the end the copies start at, a
    /// point on it lies: halved in until the path's point there is it.
    fn length_to(&self, way: &PathWay, at: Vec3, flip: bool) -> Result<f64, String> {
        let point = |s: f64| {
            self.doc
                .resolve_path_point(&way.path, PathParameter::Length(s))
                .map(|p| p.point)
        };
        // The nearest of evenly spread places, then closer in around it.
        let (mut best, mut near) = (0.0, f64::INFINITY);
        let mut width = way.length / 64.0;
        for i in 0..=64 {
            let s = width * f64::from(i);
            let d = distance(point(s)?, at);
            if d < near {
                (best, near) = (s, d);
            }
        }
        while width > 1e-9 {
            width /= 2.0;
            for s in [best - width, best + width] {
                if (0.0..=way.length).contains(&s) {
                    let d = distance(point(s)?, at);
                    if d < near {
                        (best, near) = (s, d);
                    }
                }
            }
        }
        Ok(if flip { way.length - best } else { best })
    }

    /// The path of a path pattern, and whether MitCad runs it the other way
    /// from the file.
    fn pattern_way(
        &mut self,
        f: &Feature,
        component: ComponentUid,
        path_sketch: u64,
        path: &[String],
    ) -> Result<(Value, PathWay, bool), NotMapped> {
        let edges = later::points(f, "/pattern/path_edges");
        let mut first = None;
        let reference = match later::text(f, "/pattern/path_body") {
            Some(name) if !edges.is_empty() => {
                let mut body = None;
                let mut names = Vec::new();
                for p in &edges {
                    let (b, edge) = self.edge_named(component, Some(name), *p, None)?;
                    if body.is_some_and(|first| first != b) {
                        return Err("the path's edges lie on more than one body".into());
                    }
                    body = Some(b);
                    if !names.contains(&edge) {
                        names.push(edge);
                    }
                }
                let body = body.ok_or("the path has no edges")?;
                first = edges.first().copied();
                json!({"body": body.to_string(), "edges": names})
            }
            _ => {
                let s = self
                    .sketches
                    .get(&path_sketch)
                    .cloned()
                    .ok_or("the path's sketch did not come in")?;
                let spatial =
                    |id: &String| s.spatial.as_ref().is_some_and(|sp| sp.wire(id).is_some());
                match path {
                    [curve] if spatial(curve) => s.path(path)?,
                    // One curve, or a chain of them (mitcad#464), from the
                    // free end of the first towards the second, as the file
                    // runs it.
                    [curve] => s.curve_ref(curve)?,
                    _ => s.path(path)?,
                }
            }
        };
        let path: PathRef = serde_json::from_value(reference.clone()).map_err(|e| e.to_string())?;
        let at = |share: f64| {
            self.doc
                .resolve_path_point(&path, PathParameter::Fraction(share))
        };
        let (a, b) = (at(0.0)?, at(1.0)?);
        let closed = distance(a.point, b.point) < MEET;
        // Straight: the places between lie on the line of its ends.
        let straight = !closed
            && unit(sub(b.point, a.point)).is_some_and(|d| {
                [0.25, 0.5, 0.75].iter().all(|share| {
                    at(*share).is_ok_and(|p| {
                        let off = cross(sub(p.point, a.point), d);
                        dot(off, off) < MEET * MEET
                    })
                })
            });
        // Along edges the file starts at the end nearest the first pick.
        let turned =
            !closed && first.is_some_and(|p| distance(b.point, p) + MEET < distance(a.point, p));
        let length = self.doc.resolve_path_length(&path)?;
        let way = PathWay {
            path,
            length,
            closed,
            closed_from: first.filter(|_| closed),
            straight,
        };
        Ok((reference, way, turned))
    }

    /// Whether any of the file's features `ids` made a body of its own.
    fn makes_bodies(&self, ids: &[u64]) -> bool {
        ids.iter().any(|id| {
            let made = self.made.get(id);
            self.feature_bodies.get(id).is_some_and(|bodies| {
                bodies
                    .iter()
                    .any(|b| made.is_some_and(|m| m.features.contains(&b.feature)))
            })
        })
    }
}

/// A path pattern's path as it is now.
struct PathWay {
    path: PathRef,
    length: f64,
    closed: bool,
    /// Where a closed chain of edges starts: at its point nearest here.
    closed_from: Option<Vec3>,
    /// Whether it is one straight line.
    straight: bool,
}

/// Whether a pattern copies components (format 66), or the copies of a
/// pattern that does.
fn copies_components(design: &mitcad_solidcraft::Design, f: &Feature, depth: usize) -> bool {
    if f.kind != "pattern" || depth > 32 {
        return false;
    }
    if later::has(f, "/components") {
        return true;
    }
    later::set(f, "/features")
        .and_then(Value::as_array)
        .is_some_and(|ids| {
            ids.iter().filter_map(Value::as_u64).all(|id| {
                design
                    .feature(id)
                    .is_some_and(|of| copies_components(design, of, depth + 1))
            })
        })
}

/// The objects of a pattern or mirror: its features' MitCad features, or
/// its bodies.
fn objects<K: Kernel>(
    im: &Importer<'_, '_, K>,
    features: &[u64],
    bodies: &[String],
) -> Result<Value, String> {
    if !bodies.is_empty() {
        Ok(json!({"type": "bodies", "bodies": im.body_ids(bodies)?}))
    } else {
        Ok(json!({"type": "features", "features": im.features_of(features)?}))
    }
}

pub(super) fn pattern<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let p: k::Pattern = f.typed()?;
    // Copies of components are placements of their own in the file, which
    // the assembly brings in with the others.
    if copies_components(im.design, f, 0) {
        return Ok(Mapped::partial(vec![
            "its copies come in as the components the file placed, each on its own: another number of copies does not add or move any"
                .to_owned(),
        ]));
    }
    // Bodies copied where a placement of their component shows them
    // (format 58): MitCad patterns a body in its own component.
    if p.placements.iter().any(|path| !path.is_empty()) {
        return Err(NotMapped::Unmapped(
            "it copies bodies where a placement of their component shows them, which MitCad's pattern does not take"
                .to_owned(),
        ));
    }
    let mut notes = Vec::new();
    let objects = if later::has(f, "/faces") {
        // A pocket, hole or boss by its faces (format 99).
        let picks = later::points(f, "/faces");
        let (body, faces) = faces_on_one_body(
            im,
            component,
            later::text(f, "/faces_body"),
            &picks,
            &f.face_names,
        )?;
        json!({"type": "faces", "body": body.ok_or("no faces to copy")?.to_string(), "faces": faces})
    } else {
        objects(im, &p.features, &p.bodies)?
    };
    let skip = skipped(f)?;
    let mut left_out: Vec<u32> = Vec::new();
    let mut def = match &p.pattern {
        k::PatternKind::Rectangular { dir1, dir2, .. } => {
            let second = dir2.filter(|_| f.def.pointer("/pattern/count2").is_some());
            let extent =
                |n: u8| later::text(f, &format!("/pattern/distance{n}")) == Some("count_extent");
            let extents = extent(1) && (second.is_none() || extent(2));
            let one = im.row(f, 1, *dir1, extents, &mut notes)?;
            let two = match second {
                Some(dir) => Some(im.row(f, 2, dir, extents, &mut notes)?),
                None => None,
            };
            for [i, j] in &skip {
                let across = match &two {
                    Some(two) => two.element(*j),
                    None => (*j == 0).then_some(0),
                };
                // One past the count now is left out by the count.
                if let (Some(i), Some(j)) = (one.element(*i), across) {
                    left_out.push(i + one.count * j);
                }
            }
            if !left_out.is_empty() && (one.count_moves || (one.centred && two.is_some())) {
                notes.push(
                    "the copies it leaves out are those numbered so now: another number of copies in a row renumbers them"
                        .to_owned(),
                );
            }
            // Copies placed by hand, in every row and column.
            let mut overrides = Vec::new();
            let hand = |row: &Row| !row.by_hand.is_empty();
            if hand(&one) || two.as_ref().is_some_and(hand) {
                let steps = |row: &Row| -> Vec<i32> {
                    (0..row.count).map(|slot| row.mitcad_steps(slot)).collect()
                };
                let off = |row: &Row, at: i32| {
                    row.by_hand
                        .iter()
                        .find(|(steps, _)| *steps == at)
                        .map_or("0 mm".to_owned(), |(_, off)| off.clone())
                };
                let across = two.as_ref().map_or(vec![0], &steps);
                for j in across {
                    for i in steps(&one) {
                        let mut offs = vec![off(&one, i)];
                        let mut cell = vec![i];
                        if let Some(two) = &two {
                            offs.push(off(two, j));
                            cell.push(j);
                        }
                        if offs.iter().all(|o| o == "0 mm") {
                            continue;
                        }
                        let offsets: Vec<String> =
                            offs.iter().map(|o| im.params.unnamed(im.doc, o)).collect();
                        overrides.push(json!({"cell": cell, "offsets": offsets}));
                    }
                }
            }
            let mut def = json!({"type": "rectangular_pattern", "objects": objects,
                "direction1": one.def,
                "distance_type": if extents { "extent" } else { "spacing" }});
            if let Some(two) = two {
                def["direction2"] = two.def;
            }
            if !overrides.is_empty() {
                def["overrides"] = json!(overrides);
            }
            def
        }
        k::PatternKind::Circular {
            origin,
            axis,
            alignment,
            reversed,
            axis_ref,
            axis_feature,
            ..
        } => {
            // The axis: a construction axis (format 31) or an edge or round
            // face of the model (format 39) it follows, else the line
            // through the origin, whose expressions (format 48) move it
            // (mitcad#7141).
            let along = *axis;
            let geo = match (axis_ref, axis_feature) {
                (Some(g), _) => Some(g.clone()),
                (None, Some(feature)) => Some(k::GeoRef::Axis { feature: *feature }),
                (None, None) => None,
            };
            let (axis, turned) = match geo {
                Some(g) => {
                    let reference = im.geo(&g, component, &mut notes)?;
                    let r: mitcad_model::GeomRef =
                        serde_json::from_value(reference.clone()).map_err(|e| e.to_string())?;
                    // MitCad's axis may run the other way from the file's.
                    let line = im.doc.resolve_axis(&r)?;
                    (reference, dot(line.direction, along) < 0.0)
                }
                None => {
                    let o = im.position(origin)?;
                    (im.axis_reference(&o, along, component)?, false)
                }
            };
            let centred = alignment.as_deref() == Some("center");
            let back = *reversed != (alignment.as_deref() == Some("left"));
            let count = im.count_at(f, "/pattern/count")?;
            let moves = !plain(&im.input(f, "/pattern/count").1.unwrap_or_default());
            let total = im.value_at(f, "/pattern/angle", Kind::Angle)?;
            let full = (total.abs() - std::f64::consts::TAU).abs() < 1e-9;
            // As a rectangular direction's: the odd copy of an even count.
            let against = if centred {
                !back && !full && (moves || count % 2 == 0)
            } else {
                back
            };
            let angle = if against != turned {
                im.slot_of(f, "/pattern/angle", |n| format!("-{n}"))?
            } else {
                im.slot(f, "/pattern/angle")?
            };
            for [i, _] in &skip {
                if *i >= count {
                    continue;
                }
                let steps = steps_of(*i, centred);
                let steps = if centred && back != against {
                    -steps
                } else {
                    steps
                };
                left_out.push(if full {
                    // All the way round, MitCad counts on from the original.
                    steps
                        .rem_euclid(i32::try_from(count).unwrap_or(1))
                        .unsigned_abs()
                } else {
                    element_at(steps, count, centred)
                });
            }
            if !left_out.is_empty() && centred && moves {
                notes.push(
                    "the copies it leaves out are those numbered so now: another number of copies renumbers them"
                        .to_owned(),
                );
            }
            json!({"type": "circular_pattern", "objects": objects,
                "axis": axis, "quantity": im.slot(f, "/pattern/count")?,
                "angle": angle, "symmetric": centred})
        }
        k::PatternKind::Path {
            path_sketch,
            path,
            extent,
            flip,
            orient,
            ..
        } => {
            let (reference, way, turned) = im.pattern_way(f, component, *path_sketch, path)?;
            if later::has(f, "/pattern/straight_spacing") && !way.straight {
                return Err(NotMapped::Unmapped(
                    "its spacing is the straight distance from copy to copy, where MitCad's is measured along the path"
                        .to_owned(),
                ));
            }
            let flip = *flip != turned;
            let count = im.count_at(f, "/pattern/count")?;
            let (start, gone) = im.path_start(f, &p, &way, flip, &mut notes)?;
            let copies = im.term(f, "/pattern/count")?;
            let (distance, extent) = if later::has(f, "/pattern/even_spacing") {
                // Over the whole of a closed path, over the rest of an open
                // one, as long as it is now.
                notes.push("its copies are spread over the path as long as it is now".to_owned());
                if way.closed {
                    let step = format!("{} mm / {copies}", way.length);
                    (im.params.unnamed(im.doc, &step), false)
                } else {
                    let rest = way.length - gone;
                    if rest <= 1e-9 {
                        return Err("no path remains after its start point".into());
                    }
                    (im.params.unnamed(im.doc, &format!("{rest} mm")), true)
                }
            } else {
                (im.slot(f, "/pattern/spacing")?, *extent)
            };
            left_out.extend(skip.iter().map(|[i, _]| *i).filter(|i| *i < count));
            let mut def = json!({"type": "path_pattern", "objects": objects, "path": reference,
                "quantity": im.slot(f, "/pattern/count")?, "distance": distance,
                "distance_type": if extent { "extent" } else { "spacing" },
                "flip": flip, "along_path": orient});
            if later::has(f, "/pattern/path_body") {
                // Its edges are listed, every one of them.
                def["tangent_chain"] = json!(false);
            }
            for (key, value) in start.as_object().into_iter().flatten() {
                def[key.as_str()] = value.clone();
            }
            def
        }
    };
    left_out.retain(|e| *e != 0);
    left_out.sort_unstable();
    left_out.dedup();
    if !left_out.is_empty() {
        def["suppressed_elements"] = json!(left_out);
    }
    // The bodies it copies from and their copies joined where they touch
    // (format 70). Copies of a feature that joins or cuts do so already.
    if later::has(f, "/join") && !later::has(f, "/faces") {
        if !p.bodies.is_empty() {
            def["combine"] = json!(true);
            def["combine_any"] = json!(true);
        } else if im.makes_bodies(&p.features) {
            if matches!(p.pattern, k::PatternKind::Rectangular { .. }) {
                return Err(NotMapped::Unmapped(
                    "it joins the bodies its copied features make, which MitCad's rectangular pattern does for copied bodies only"
                        .to_owned(),
                ));
            }
            def["combine"] = json!(true);
        }
    }
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::partial(notes))
}

pub(super) fn mirror<K: Kernel>(
    im: &mut Importer<'_, '_, K>,
    f: &Feature,
    component: ComponentUid,
) -> MapResult {
    let m: k::Mirror = f.typed()?;
    // Bodies mirrored where a placement of their component shows them.
    if f.def
        .pointer("/placements")
        .and_then(Value::as_array)
        .is_some_and(|all| {
            all.iter()
                .any(|p| p.as_array().is_some_and(|p| !p.is_empty()))
        })
    {
        return Err(NotMapped::Unmapped(
            "it mirrors bodies where a placement of their component shows them, which MitCad's mirror does not take"
                .to_owned(),
        ));
    }
    let mut notes = Vec::new();
    let objects = objects(im, &m.features, &m.bodies)?;
    let plane = im.feature_plane(f, &m.plane, "/plane", component, &mut notes)?;
    let def = json!({"type": "mirror", "objects": objects, "plane": plane, "combine": m.combine});
    im.add(&def, Some(&f.name), component)?;
    Ok(Mapped::partial(notes))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The places the file's copies take are the places of MitCad's
    /// elements, whichever way the direction and the count go.
    #[test]
    fn a_centred_row_fills_the_files_places() {
        for count in 1..=7_u32 {
            for back in [false, true] {
                for moves in [false, true] {
                    let row = Row {
                        def: Value::Null,
                        count,
                        centred: true,
                        back,
                        against: !back && (moves || count % 2 == 0),
                        count_moves: moves,
                        by_hand: Vec::new(),
                    };
                    // MitCad's elements: 0, 1, …, then −1, −2, ….
                    let before = (count / 2) as i32;
                    let after = count as i32 - 1 - before;
                    let along: Vec<i32> = (0..=after).chain((1..=before).map(|s| -s)).collect();
                    let sign = if row.against { -1 } else { 1 };
                    for slot in 0..count {
                        let file = steps_of(slot, true) * if back { -1 } else { 1 };
                        let element = row.element(slot).unwrap() as usize;
                        assert_eq!(along[element] * sign, file, "{count} {back} {moves} {slot}");
                        assert_eq!(along[element], row.mitcad_steps(slot));
                    }
                    assert_eq!(row.element(count), None);
                }
            }
        }
    }
}
