// SPDX-License-Identifier: MIT
//! A drawing view of an exploded view (mitcad#2113), and of one step of it
//! alone (mitcad#7285; reference/drawing-views.md, "One step of an explode
//! view").
//!
//! The design is put together in the opposite order to its exploded view,
//! so a step's number is counted from the view's last step
//! (`ExplodeView::instruction_number`); a view keeps the step's identity,
//! so that it follows the step when others are added, moved or removed.
//! A view of one step shows what is in place before it, shaded light in
//! thin lines, and what the step adds at the step's exploded place in its
//! display colour and wide lines, its trail lines ending in an arrowhead
//! where it goes. `DrawingsOps::evaluate_views` asks here what a view's
//! bodies become, and gives it to the projection, the shading and the
//! lines' pens.

use serde_json::{Value, json};

use super::ApiError;
use super::drawing_hidden_bodies::hides_part;
use super::drawings::Shown;
use mitcad_model::datum::Vec3;
use mitcad_model::drawing::{ViewCurve, ViewEdge, ViewEdgeKind, ViewProjection, ViewSpec};
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, ExplodeState};
use mitcad_model_drawing::compose::{LineChoice, LinePens};
use mitcad_model_drawing::def::{DrawingSheet, DrawingView, ViewKind, ViewStyle};
use mitcad_model_drawing::sheet::Pen;

/// The style a view of one step starts with: shaded under its edges.
pub(super) const STYLE: ViewStyle = ViewStyle {
    hidden_lines: false,
    tangent_edges: false,
    shaded: true,
    polygonal: false,
    edges: true,
};
/// A trail line's arrowhead: its length and half its width on the sheet, mm.
const ARROW: [f64; 2] = [3.5, 0.9];
/// The most of a short trail its arrowhead takes.
const ARROW_SHARE: f64 = 0.6;
/// How much of a shaded tone is left in what is in place already.
const LIGHT: f64 = 0.18;

/// A shaded tone (`shade::lit`) as what is in place already has it: near
/// white, so that it is told from what the step adds on a black and white
/// print too. Linear, so that a gradient's ends give all of it.
pub(super) fn light(color: [f64; 3]) -> [f64; 3] {
    // Its grey first: a dark colour and a bright one come out alike.
    let grey = 0.299 * color[0] + 0.587 * color[1] + 0.114 * color[2];
    let floor = 0.5 + 0.5 * grey;
    color.map(|v| 1.0 - LIGHT + LIGHT * (0.5 * v + 0.5 * floor))
}

/// The one step a view shows.
struct Step {
    explode: ExplodeState,
    /// Its index in the explode view.
    index: usize,
}

/// What an explode view does in a drawing view besides placing its bodies.
#[derive(Default)]
pub(super) struct Exploded {
    trails: Vec<(Vec3, Vec3)>,
    step: Option<Step>,
}

/// The bodies of a view at the places its explode view gives them
/// (mitcad#2113), those that come after its one step taken out
/// (mitcad#7285), and what else it draws: its trail lines but those of a
/// part the view alone hides (mitcad#6258). Why it shows the design
/// assembled, in words, when the explode view or the step is gone.
pub(super) fn exploded<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    sheet: &DrawingSheet,
    view: &DrawingView,
    shown: &mut Vec<Shown>,
) -> Result<Exploded, String> {
    let Some(name) = sheet.explode(view.id) else {
        return Ok(Exploded::default());
    };
    let explode = doc
        .explode_state(&name, None)
        .ok()
        .filter(|explode| explode.component == component)
        .ok_or_else(|| {
            format!("the explode view {name} is gone: the view shows the design assembled")
        })?;
    let Some(id) = sheet.explode_step(view.id) else {
        for s in shown.iter_mut() {
            let offset = explode.offset(&s.path, Some(s.body));
            if !offset.is_identity() {
                s.transform = offset.after(&s.transform);
            }
        }
        return Ok(Exploded {
            trails: trails(view, &explode, None, shown),
            step: None,
        });
    };
    let index = explode
        .steps
        .iter()
        .position(|s| s.id == id)
        .ok_or_else(|| {
            format!(
                "the step is gone from the explode view {name}: the view shows the design \
                 assembled"
            )
        })?;
    shown.retain_mut(|s| match explode.while_placing(index, &s.path, s.body) {
        None => false,
        Some(offset) => {
            if !offset.is_identity() {
                s.transform = offset.after(&s.transform);
            }
            true
        }
    });
    Ok(Exploded {
        trails: trails(view, &explode, Some(index), shown),
        step: Some(Step { explode, index }),
    })
}

/// An explode view's trail lines (of one step) that a view draws: not
/// those of a part it alone hides.
fn trails(
    view: &DrawingView,
    explode: &ExplodeState,
    step: Option<usize>,
    shown: &[Shown],
) -> Vec<(Vec3, Vec3)> {
    explode
        .trails
        .iter()
        .filter(|t| step.is_none_or(|step| t.step == step))
        .filter(|t| !hides_part(view, &t.part, shown))
        .map(|t| (t.from, t.to))
        .collect()
}

impl Exploded {
    /// Its trail lines: from where a part goes to, to where it is shown.
    pub(super) fn trails(&self) -> &[(Vec3, Vec3)] {
        &self.trails
    }

    pub(super) fn has_trails(&self) -> bool {
        !self.trails.is_empty()
    }

    /// In the coordinates `back` turns to, as the view's bodies are
    /// (mitcad#3661).
    pub(super) fn turn(&mut self, back: &Transform) {
        for (from, to) in &mut self.trails {
            *from = back.apply_point(*from);
            *to = back.apply_point(*to);
        }
    }

    /// Whether the view's one step adds a body; true for every body where
    /// every step is shown.
    pub(super) fn adds(&self, s: &Shown) -> bool {
        self.step
            .as_ref()
            .is_none_or(|step| step.explode.step_moves(step.index, &s.path, s.body))
    }

    /// Which bodies are in place before the view's one step; none told
    /// where every step is shown.
    pub(super) fn in_place(&self, shown: &[Shown]) -> Vec<bool> {
        if self.step.is_none() {
            return Vec::new();
        }
        shown.iter().map(|s| !self.adds(s)).collect()
    }

    /// The bodies in place before the view's one step in thin lines, but
    /// those whose lines were chosen in the view.
    pub(super) fn thin(&self, shown: &[Shown], pens: &mut LinePens) {
        for (i, in_place) in self.in_place(shown).into_iter().enumerate() {
            if in_place && !pens.bodies.iter().any(|(k, _)| *k == i) {
                pens.bodies.push((i, LineChoice::from(Pen::Thin)));
            }
        }
    }

    /// A projection with the trail lines (mitcad#2113): each a line from
    /// where a part was to where a step took it, in view coordinates, drawn
    /// as a thin phantom line. In a view of one step (at `scale` on its
    /// sheet) each ends in an arrowhead where the part goes.
    pub(super) fn with_trails(
        &self,
        projection: &ViewProjection,
        spec: &ViewSpec,
        scale: f64,
    ) -> ViewProjection {
        let mut out = projection.clone();
        let mut line = |kind, a, b| {
            out.edges.push(ViewEdge {
                visible: true,
                kind,
                curve: ViewCurve::Line(a, b),
                source: None,
            });
        };
        for (from, to) in &self.trails {
            let (a, b) = (spec.project(*from), spec.project(*to));
            let run = [b[0] - a[0], b[1] - a[1]];
            let length = run[0].hypot(run[1]);
            if length < 1e-9 {
                continue;
            }
            line(ViewEdgeKind::Trail, a, b);
            if self.step.is_none() || !(scale.is_finite() && scale > 0.0) {
                continue;
            }
            // Its tip where the part goes, `a`; its sides back along the
            // trail, closed, so that it reads as a head in thin lines.
            let along = [run[0] / length, run[1] / length];
            let reach = (ARROW[0] / scale).min(ARROW_SHARE * length);
            let half = reach * ARROW[1] / ARROW[0];
            let base = [a[0] + along[0] * reach, a[1] + along[1] * reach];
            let side = |sign: f64| {
                [
                    base[0] - sign * along[1] * half,
                    base[1] + sign * along[0] * half,
                ]
            };
            let (left, right) = (side(1.0), side(-1.0));
            line(ViewEdgeKind::TrailArrow, a, left);
            line(ViewEdgeKind::TrailArrow, left, right);
            line(ViewEdgeKind::TrailArrow, right, a);
        }
        out
    }
}

/// Refuses a step given to a view that shows its base view's.
pub(super) fn check_kind(kind: &ViewKind, number: Option<usize>) -> Result<(), ApiError> {
    if number.is_some() && !matches!(kind, ViewKind::Base { .. }) {
        return Err(ApiError(
            "only a base view shows one step of an explode view; the others show their base view's"
                .to_owned(),
        ));
    }
    Ok(())
}

/// The identity of the step with a number of the assembly instructions, 0
/// for every step.
pub(super) fn step_id<K: Kernel>(
    doc: &Document<K>,
    explode: Option<&str>,
    number: usize,
) -> Result<Option<u32>, ApiError> {
    if number == 0 {
        return Ok(None);
    }
    let name = explode.ok_or_else(|| {
        ApiError("a step is one of an explode view: give the view's `explode` too".to_owned())
    })?;
    let view = doc.explode_view(name)?;
    let step = view.instruction_step(number).ok_or_else(|| {
        ApiError(match view.steps.len() {
            0 => format!("{name} has no steps yet"),
            n => format!("{name} has no step {number}: its steps are 1 to {n}"),
        })
    })?;
    Ok(Some(step.id))
}

/// Adds to the views the `drawing` query lists the number of the one step
/// they show (`explode_step`), null for every step and for a step that is
/// gone.
pub(super) fn add_numbers<K: Kernel>(doc: &Document<K>, views: &mut [Value]) {
    for view in views {
        let number = view["explode"].as_str().and_then(|name| {
            let id = view["explode_step_id"].as_u64()?;
            doc.explode_view(name)
                .ok()?
                .instruction_number(u32::try_from(id).ok()?)
        });
        view["explode_step"] = json!(number);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_model_drawing::shade::lit;

    #[test]
    fn what_is_in_place_is_light_whatever_its_colour() {
        for color in [[0.0; 3], [1.0; 3], [0.9, 0.1, 0.1], [0.1, 0.2, 0.7]] {
            // Edge on, aslant as an isometric view sees a box, and square
            // to the eye.
            for facing in [0.0, 0.577, 1.0] {
                let shaded = light(lit(color, facing));
                assert!(
                    shaded.iter().all(|v| (0.8..=1.0).contains(v)),
                    "{color:?} at {facing}: {shaded:?}"
                );
            }
        }
    }

    #[test]
    fn an_arrowhead_points_where_the_part_goes() {
        let explode = ExplodeState {
            name: "Explode1".to_owned(),
            component: ComponentUid::ROOT,
            seconds: 1.0,
            time: None,
            steps: Vec::new(),
            trails: Vec::new(),
            warnings: Vec::new(),
        };
        let mut shown = Exploded {
            trails: vec![([0.0; 3], [0.0, 0.0, 70.0])],
            step: Some(Step { explode, index: 0 }),
        };
        let spec = ViewSpec {
            toward_eye: [0.0, -1.0, 0.0],
            x_axis: [1.0, 0.0, 0.0],
            hidden: false,
            smooth: false,
            exact: true,
            quick: false,
            section: None,
            deflection: 0.01,
            scale: None,
            uncut: Vec::new(),
            local: Vec::new(),
            section_path: None,
        };
        // At 1:2 its 3.5 mm on the sheet are 7 mm of the model.
        let drawn = shown.with_trails(&ViewProjection::default(), &spec, 0.5);
        let kinds: Vec<_> = drawn.edges.iter().map(|e| e.kind).collect();
        assert_eq!(kinds[0], ViewEdgeKind::Trail);
        assert_eq!(kinds[1..], [ViewEdgeKind::TrailArrow; 3]);
        let ViewCurve::Line(tip, side) = &drawn.edges[1].curve else {
            panic!("a straight side");
        };
        assert_eq!(*tip, [0.0, 0.0]);
        assert!(
            (side[1] - 7.0).abs() < 1e-9 && side[0].abs() < 2.0,
            "{side:?}"
        );
        // Every step shown: the trail alone.
        shown.step = None;
        let drawn = shown.with_trails(&ViewProjection::default(), &spec, 0.5);
        assert_eq!(drawn.edges.len(), 1);
    }
}
