// SPDX-License-Identifier: MIT
//! The modify commands of the transform group (mitcad#4741): Erase, Move,
//! Copy (as many copies as points given), Rotate and Scale (with Copy and
//! Reference), Mirror (the source kept or erased), Stretch (by a crossing
//! window), Align (one or two pairs of points, scaled or not) and Draw
//! Order. Each selects its entities first ([`Selecting`]), asks the
//! established points and values, and changes the drawing through
//! [`crate::modify`]; the command line makes each one undo step. Array is
//! in `array_cmd.rs`.

use mitcad_geom2d::geometry::{P2, dist, sub};

use super::pick::picked;
use super::select::Selecting;
use super::{Ask, Command, Context, Request, Step, Value};
use crate::entity::EntityKind;
use crate::modify::{self, Order};
use crate::rect::Rect;
use crate::space::{Drafting, SpaceId};
use crate::transform::Similarity;

/// What a move asks the selection to take, for the selection's check.
pub(super) fn probe_move() -> Similarity {
    Similarity::translation([1.0, 0.0])
}

pub(super) fn probe_turn() -> Similarity {
    Similarity::rotation([0.0, 0.0], 1.0)
}

fn probe_scale() -> Similarity {
    Similarity::scaling([0.0, 0.0], 2.0)
}

fn probe_mirror() -> Similarity {
    Similarity::mirror([0.0, 0.0], [0.0, 1.0]).unwrap_or(Similarity::IDENTITY)
}

/// The selection's check for a map like `m` (`copy`: as copies).
pub(super) fn check_for(m: Similarity, copy: bool) -> impl Fn(&EntityKind) -> Option<&'static str> {
    move |kind| modify::refuses(kind, &m, copy)
}

fn give_point() -> String {
    "Give a point.".to_string()
}

fn yes_no(prompt: &str, default_yes: bool) -> Request {
    let default = if default_yes { "yes" } else { "no" };
    Request::new(Ask::Choice, prompt)
        .option("yes", "Yes")
        .option("no", "No")
        .default(Value::Option(default.to_string()))
}

fn angle_of(from: P2, to: P2) -> f64 {
    (to[1] - from[1]).atan2(to[0] - from[0])
}

// --- Erase --------------------------------------------------------------------

/// The command `erase`: the selection erased on Enter.
#[derive(Default)]
pub struct EraseCommand {
    sel: Selecting,
}

pub fn make_erase() -> Box<dyn Command> {
    Box::<EraseCommand>::default()
}

impl Command for EraseCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        self.sel.request("Select entities to erase")
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        self.sel.take(value, cx.drafting, cx.space, |_| None)?;
        modify::erase(cx.drafting, cx.space, &self.sel.handles);
        Ok(Step::Done)
    }
}

// --- Move and Copy ------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Place {
    #[default]
    Select,
    Base,
    Displacement,
    Second,
}

/// The commands `move` and `copy`: a base point and a second point (or a
/// displacement typed); Copy makes a copy at each second point until
/// Enter.
#[derive(Default)]
pub struct MoveCommand {
    copy: bool,
    sel: Selecting,
    stage: Place,
    base: P2,
    copies: usize,
}

pub fn make_move() -> Box<dyn Command> {
    Box::<MoveCommand>::default()
}

pub fn make_copy() -> Box<dyn Command> {
    Box::new(MoveCommand {
        copy: true,
        ..MoveCommand::default()
    })
}

impl MoveCommand {
    fn apply(&mut self, by: P2, cx: &mut Context<'_>) -> Result<(), String> {
        let m = Similarity::translation(by);
        modify::transform(cx.drafting, cx.space, &self.sel.handles, &m, self.copy)?;
        self.copies += 1;
        Ok(())
    }
}

impl Command for MoveCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.stage {
            Place::Select => self.sel.request(if self.copy {
                "Select entities to copy"
            } else {
                "Select entities to move"
            }),
            Place::Base => {
                Request::new(Ask::Point, "Base point").option("displacement", "Displacement")
            }
            Place::Displacement => Request::new(Ask::Point, "Displacement"),
            Place::Second if self.copies > 0 => {
                Request::new(Ask::Point, "Second point of the next copy").base(Some(self.base))
            }
            Place::Second => Request::new(Ask::Point, "Second point").base(Some(self.base)),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.stage, value) {
            (Place::Select, value) => {
                let check = check_for(probe_move(), self.copy);
                self.sel.take(value, cx.drafting, cx.space, check)?;
                self.stage = Place::Base;
                Ok(Step::Next)
            }
            (Place::Base, Value::Point(p)) => {
                self.base = p;
                self.stage = Place::Second;
                Ok(Step::Next)
            }
            (Place::Base, Value::Option(_) | Value::Enter) => {
                self.stage = Place::Displacement;
                Ok(Step::Next)
            }
            (Place::Displacement, Value::Point(by)) => {
                self.apply(by, cx)?;
                Ok(Step::Done)
            }
            (Place::Second, Value::Point(p)) => {
                self.apply(sub(p, self.base), cx)?;
                Ok(if self.copy { Step::Next } else { Step::Done })
            }
            // Enter at the first second point: the base point is the
            // displacement; after a copy it ends Copy.
            (Place::Second, Value::Enter) => {
                if self.copies == 0 {
                    self.apply(self.base, cx)?;
                }
                Ok(Step::Done)
            }
            _ => Err(give_point()),
        }
    }
}

// --- Rotate -------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Turn {
    #[default]
    Select,
    Base,
    Angle,
    Reference,
    RefFirst,
    RefSecond,
    NewAngle,
}

/// The command `rotate`: a base point and an angle; Copy keeps the
/// selection and turns a copy, Reference turns from a reference angle
/// (typed or by two points) to a new one.
#[derive(Default)]
pub struct RotateCommand {
    sel: Selecting,
    stage: Turn,
    base: P2,
    copy: bool,
    reference: f64,
    ref_first: P2,
}

pub fn make_rotate() -> Box<dyn Command> {
    Box::<RotateCommand>::default()
}

impl RotateCommand {
    fn turn(&self, angle: f64, cx: &mut Context<'_>) -> Result<Step, String> {
        let m = Similarity::rotation(self.base, angle);
        modify::transform(cx.drafting, cx.space, &self.sel.handles, &m, self.copy)?;
        Ok(Step::Done)
    }
}

impl Command for RotateCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.stage {
            Turn::Select => self.sel.request("Select entities to rotate"),
            Turn::Base => Request::new(Ask::Point, "Base point"),
            Turn::Angle => {
                let r = Request::new(Ask::Angle, "Rotation angle").base(Some(self.base));
                let r = if self.copy {
                    r
                } else {
                    r.option("copy", "Copy")
                };
                r.option("reference", "Reference")
            }
            Turn::Reference => Request::new(Ask::Angle, "Reference angle")
                .base(Some(self.base))
                .option("points", "Points"),
            Turn::RefFirst => Request::new(Ask::Point, "First point of the reference"),
            Turn::RefSecond => {
                Request::new(Ask::Point, "Second point of the reference").base(Some(self.ref_first))
            }
            Turn::NewAngle => Request::new(Ask::Angle, "New angle").base(Some(self.base)),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.stage, value) {
            (Turn::Select, value) => {
                self.sel
                    .take(value, cx.drafting, cx.space, check_for(probe_turn(), false))?;
                self.stage = Turn::Base;
                Ok(Step::Next)
            }
            (Turn::Base, Value::Point(p)) => {
                self.base = p;
                self.stage = Turn::Angle;
                Ok(Step::Next)
            }
            (Turn::Angle, Value::Angle(a)) => self.turn(a, cx),
            (Turn::Angle, Value::Option(id)) if id == "copy" => {
                // A copy is turned: the selection must be one that copies.
                let check = check_for(probe_turn(), true);
                let store = cx.drafting.space(cx.space);
                if let Some(why) = store.and_then(|s| {
                    self.sel
                        .handles
                        .iter()
                        .filter_map(|h| s.get(*h))
                        .find_map(|e| check(&e.kind))
                }) {
                    return Err(format!("{why}: rotate it without Copy."));
                }
                self.copy = true;
                Ok(Step::Next)
            }
            (Turn::Angle, Value::Option(_)) => {
                self.stage = Turn::Reference;
                Ok(Step::Next)
            }
            (Turn::Reference, Value::Angle(a)) => {
                self.reference = a;
                self.stage = Turn::NewAngle;
                Ok(Step::Next)
            }
            (Turn::Reference, Value::Option(_)) => {
                self.stage = Turn::RefFirst;
                Ok(Step::Next)
            }
            (Turn::RefFirst, Value::Point(p)) => {
                self.ref_first = p;
                self.stage = Turn::RefSecond;
                Ok(Step::Next)
            }
            (Turn::RefSecond, Value::Point(p)) => {
                if p == self.ref_first {
                    return Err(
                        "The reference needs two different points: give another point.".to_string(),
                    );
                }
                self.reference = angle_of(self.ref_first, p);
                self.stage = Turn::NewAngle;
                Ok(Step::Next)
            }
            (Turn::NewAngle, Value::Angle(a)) => self.turn(a - self.reference, cx),
            (Turn::Angle | Turn::Reference | Turn::NewAngle, _) => {
                Err("Give an angle: type it or click its direction.".to_string())
            }
            _ => Err(give_point()),
        }
    }
}

// --- Scale --------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Grow {
    #[default]
    Select,
    Base,
    Factor,
    Reference,
    RefFirst,
    RefSecond,
    NewLength,
}

/// The command `scale`: a base point and a factor (typed, or the distance
/// of a point from the base point); Copy keeps the selection and scales a
/// copy, Reference scales a reference length (typed or by two points) to a
/// new one.
#[derive(Default)]
pub struct ScaleCommand {
    sel: Selecting,
    stage: Grow,
    base: P2,
    copy: bool,
    reference: f64,
    ref_first: P2,
}

pub fn make_scale() -> Box<dyn Command> {
    Box::<ScaleCommand>::default()
}

fn positive(value: f64, what: &str) -> Result<f64, String> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(format!("{what} is more than 0: give another."))
    }
}

impl ScaleCommand {
    fn scale(&self, factor: f64, cx: &mut Context<'_>) -> Result<Step, String> {
        let factor = positive(factor, "A scale factor")?;
        let m = Similarity::scaling(self.base, factor);
        modify::transform(cx.drafting, cx.space, &self.sel.handles, &m, self.copy)?;
        Ok(Step::Done)
    }
}

impl Command for ScaleCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.stage {
            Grow::Select => self.sel.request("Select entities to scale"),
            Grow::Base => Request::new(Ask::Point, "Base point"),
            Grow::Factor => {
                let r = Request::new(Ask::Distance, "Scale factor").base(Some(self.base));
                let r = if self.copy {
                    r
                } else {
                    r.option("copy", "Copy")
                };
                r.option("reference", "Reference")
            }
            Grow::Reference => Request::new(Ask::Distance, "Reference length")
                .base(Some(self.base))
                .option("points", "Points"),
            Grow::RefFirst => Request::new(Ask::Point, "First point of the reference"),
            Grow::RefSecond => {
                Request::new(Ask::Point, "Second point of the reference").base(Some(self.ref_first))
            }
            Grow::NewLength => Request::new(Ask::Distance, "New length").base(Some(self.base)),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.stage, value) {
            (Grow::Select, value) => {
                self.sel.take(
                    value,
                    cx.drafting,
                    cx.space,
                    check_for(probe_scale(), false),
                )?;
                self.stage = Grow::Base;
                Ok(Step::Next)
            }
            (Grow::Base, Value::Point(p)) => {
                self.base = p;
                self.stage = Grow::Factor;
                Ok(Step::Next)
            }
            (Grow::Factor, Value::Distance(f) | Value::Number(f)) => self.scale(f, cx),
            (Grow::Factor, Value::Option(id)) if id == "copy" => {
                let check = check_for(probe_scale(), true);
                let store = cx.drafting.space(cx.space);
                if let Some(why) = store.and_then(|s| {
                    self.sel
                        .handles
                        .iter()
                        .filter_map(|h| s.get(*h))
                        .find_map(|e| check(&e.kind))
                }) {
                    return Err(format!("{why}: scale it without Copy."));
                }
                self.copy = true;
                Ok(Step::Next)
            }
            (Grow::Factor, Value::Option(_)) => {
                self.stage = Grow::Reference;
                Ok(Step::Next)
            }
            (Grow::Reference, Value::Distance(l) | Value::Number(l)) => {
                self.reference = positive(l, "A reference length")?;
                self.stage = Grow::NewLength;
                Ok(Step::Next)
            }
            (Grow::Reference, Value::Option(_)) => {
                self.stage = Grow::RefFirst;
                Ok(Step::Next)
            }
            (Grow::RefFirst, Value::Point(p)) => {
                self.ref_first = p;
                self.stage = Grow::RefSecond;
                Ok(Step::Next)
            }
            (Grow::RefSecond, Value::Point(p)) => {
                self.reference = positive(dist(self.ref_first, p), "A reference length")?;
                self.stage = Grow::NewLength;
                Ok(Step::Next)
            }
            (Grow::NewLength, Value::Distance(l) | Value::Number(l)) => {
                let length = positive(l, "A new length")?;
                self.scale(length / self.reference, cx)
            }
            (Grow::Factor | Grow::Reference | Grow::NewLength, _) => {
                Err("Give a number, or click a point at that distance.".to_string())
            }
            _ => Err(give_point()),
        }
    }
}

// --- Mirror -------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Reflect {
    #[default]
    Select,
    First,
    Second,
    Erase,
}

/// The command `mirror`: two points of the mirror line, then whether the
/// source is erased (No: a mirrored copy is added). Text follows the
/// drawing's `$MIRRTEXT`.
#[derive(Default)]
pub struct MirrorCommand {
    sel: Selecting,
    stage: Reflect,
    first: P2,
    second: P2,
}

pub fn make_mirror() -> Box<dyn Command> {
    Box::<MirrorCommand>::default()
}

impl Command for MirrorCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.stage {
            Reflect::Select => self.sel.request("Select entities to mirror"),
            Reflect::First => Request::new(Ask::Point, "First point of the mirror line"),
            Reflect::Second => {
                Request::new(Ask::Point, "Second point of the mirror line").base(Some(self.first))
            }
            Reflect::Erase => yes_no("Erase the source entities?", false),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.stage, value) {
            (Reflect::Select, value) => {
                let check = check_for(probe_mirror(), true);
                self.sel.take(value, cx.drafting, cx.space, check)?;
                self.stage = Reflect::First;
                Ok(Step::Next)
            }
            (Reflect::First, Value::Point(p)) => {
                self.first = p;
                self.stage = Reflect::Second;
                Ok(Step::Next)
            }
            (Reflect::Second, Value::Point(p)) => {
                if Similarity::mirror(self.first, p).is_none() {
                    return Err(
                        "The mirror line needs two different points: give another point."
                            .to_string(),
                    );
                }
                self.second = p;
                self.stage = Reflect::Erase;
                Ok(Step::Next)
            }
            (Reflect::Erase, Value::Option(id)) => {
                let m = Similarity::mirror(self.first, self.second)
                    .ok_or_else(|| "The mirror line needs two different points.".to_string())?;
                // Erasing the source is mirroring it in place.
                let copy = id != "yes";
                modify::transform(cx.drafting, cx.space, &self.sel.handles, &m, copy)?;
                Ok(Step::Done)
            }
            (Reflect::Erase, _) => Err("Choose Yes or No.".to_string()),
            _ => Err(give_point()),
        }
    }
}

// --- Stretch ------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Pull {
    #[default]
    First,
    Opposite,
    Base,
    Displacement,
    Second,
}

/// The command `stretch`: a crossing window, then a base point and a
/// second point (or a displacement typed). What the window holds wholly
/// moves; of what it crosses, the points inside move
/// ([`crate::EntityKind::stretch`]).
#[derive(Default)]
pub struct StretchCommand {
    stage: Pull,
    corner: P2,
    window: Option<Rect>,
    base: P2,
}

pub fn make_stretch() -> Box<dyn Command> {
    Box::<StretchCommand>::default()
}

impl StretchCommand {
    fn apply(&self, by: P2, cx: &mut Context<'_>) -> Result<Step, String> {
        let window = self
            .window
            .ok_or_else(|| "Give the crossing window first.".to_string())?;
        modify::stretch(cx.drafting, cx.space, &window, by)?;
        Ok(Step::Done)
    }
}

impl Command for StretchCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.stage {
            Pull::First => Request::new(Ask::Point, "First corner of the crossing window"),
            Pull::Opposite => Request::new(Ask::Point, "Opposite corner").base(Some(self.corner)),
            Pull::Base => {
                Request::new(Ask::Point, "Base point").option("displacement", "Displacement")
            }
            Pull::Displacement => Request::new(Ask::Point, "Displacement"),
            Pull::Second => Request::new(Ask::Point, "Second point").base(Some(self.base)),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.stage, value) {
            (Pull::First, Value::Point(p)) => {
                self.corner = p;
                self.stage = Pull::Opposite;
                Ok(Step::Next)
            }
            (Pull::Opposite, Value::Point(p)) => {
                let window = Rect::new(self.corner, p);
                let crosses = cx
                    .drafting
                    .space(cx.space)
                    .is_some_and(|s| !s.crossing(&window).is_empty());
                if !crosses {
                    return Err("The window crosses no entity: give another corner.".to_string());
                }
                self.window = Some(window);
                self.stage = Pull::Base;
                Ok(Step::Next)
            }
            (Pull::Base, Value::Point(p)) => {
                self.base = p;
                self.stage = Pull::Second;
                Ok(Step::Next)
            }
            (Pull::Base, Value::Option(_) | Value::Enter) => {
                self.stage = Pull::Displacement;
                Ok(Step::Next)
            }
            (Pull::Displacement, Value::Point(by)) => self.apply(by, cx),
            (Pull::Second, Value::Point(p)) => self.apply(sub(p, self.base), cx),
            (Pull::Second, Value::Enter) => self.apply(self.base, cx),
            _ => Err(give_point()),
        }
    }
}

// --- Align --------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Pair {
    #[default]
    Select,
    Source1,
    Dest1,
    Source2,
    Dest2,
    Scale,
}

/// The command `align`: a source point onto a destination point, and with
/// a second pair turned so that the source line lies along the
/// destination line, scaled to it when asked. Enter at the second source
/// point moves only.
#[derive(Default)]
pub struct AlignCommand {
    sel: Selecting,
    stage: Pair,
    s1: P2,
    d1: P2,
    s2: P2,
    d2: P2,
}

pub fn make_align() -> Box<dyn Command> {
    Box::<AlignCommand>::default()
}

impl AlignCommand {
    fn align(&self, two: bool, scale: bool, cx: &mut Context<'_>) -> Result<Step, String> {
        let mut m = Similarity::translation(sub(self.d1, self.s1));
        if two {
            let turn = angle_of(self.d1, self.d2) - angle_of(self.s1, self.s2);
            m = m.then(&Similarity::rotation(self.d1, turn));
            if scale {
                let factor = dist(self.d1, self.d2) / dist(self.s1, self.s2);
                m = m.then(&Similarity::scaling(self.d1, factor));
            }
        }
        modify::transform(cx.drafting, cx.space, &self.sel.handles, &m, false)?;
        Ok(Step::Done)
    }
}

impl Command for AlignCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.stage {
            Pair::Select => self.sel.request("Select entities to align"),
            Pair::Source1 => Request::new(Ask::Point, "First source point"),
            Pair::Dest1 => Request::new(Ask::Point, "First destination point").base(Some(self.s1)),
            Pair::Source2 => Request::new(Ask::Point, "Second source point"),
            Pair::Dest2 => Request::new(Ask::Point, "Second destination point").base(Some(self.s2)),
            Pair::Scale => yes_no("Scale the entities to the alignment points?", false),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.stage, value) {
            (Pair::Select, value) => {
                self.sel
                    .take(value, cx.drafting, cx.space, check_for(probe_turn(), false))?;
                self.stage = Pair::Source1;
                Ok(Step::Next)
            }
            (Pair::Source1, Value::Point(p)) => {
                self.s1 = p;
                self.stage = Pair::Dest1;
                Ok(Step::Next)
            }
            (Pair::Dest1, Value::Point(p)) => {
                self.d1 = p;
                self.stage = Pair::Source2;
                Ok(Step::Next)
            }
            (Pair::Source2, Value::Enter) => self.align(false, false, cx),
            (Pair::Source2, Value::Point(p)) => {
                if p == self.s1 {
                    return Err(
                        "The second source point is the first: give another point.".to_string()
                    );
                }
                self.s2 = p;
                self.stage = Pair::Dest2;
                Ok(Step::Next)
            }
            (Pair::Dest2, Value::Point(p)) => {
                if p == self.d1 {
                    return Err(
                        "The second destination point is the first: give another point."
                            .to_string(),
                    );
                }
                self.d2 = p;
                self.stage = Pair::Scale;
                Ok(Step::Next)
            }
            (Pair::Scale, Value::Option(id)) => self.align(true, id == "yes", cx),
            (Pair::Scale, _) => Err("Choose Yes or No.".to_string()),
            _ => Err(give_point()),
        }
    }
}

// --- Draw Order ---------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stack {
    #[default]
    Select,
    Where,
    Anchor,
}

/// The command `draw_order`: the selection brought to the front, sent to
/// the back, or put directly above or under another entity, keeping its
/// own order.
#[derive(Default)]
pub struct DrawOrderCommand {
    sel: Selecting,
    stage: Stack,
    above: bool,
}

pub fn make_draw_order() -> Box<dyn Command> {
    Box::<DrawOrderCommand>::default()
}

impl Command for DrawOrderCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.stage {
            Stack::Select => self.sel.request("Select entities to order"),
            Stack::Where => Request::new(Ask::Choice, "Where in the draw order")
                .option("front", "Bring to front")
                .option("back", "Send to back")
                .option("above", "Above an entity")
                .option("under", "Under an entity"),
            Stack::Anchor if self.above => Request::new(Ask::Entity, "Entity to go above"),
            Stack::Anchor => Request::new(Ask::Entity, "Entity to go under"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.stage, value) {
            (Stack::Select, value) => {
                self.sel.take(value, cx.drafting, cx.space, |_| None)?;
                self.stage = Stack::Where;
                Ok(Step::Next)
            }
            (Stack::Where, Value::Option(id)) => match id.as_str() {
                "front" => self.order(Order::Front, cx),
                "back" => self.order(Order::Back, cx),
                where_to => {
                    self.above = where_to == "above";
                    self.stage = Stack::Anchor;
                    Ok(Step::Next)
                }
            },
            (Stack::Where, _) => Err(
                "Choose Bring to front, Send to back, Above an entity or Under an entity."
                    .to_string(),
            ),
            (Stack::Anchor, value) => {
                let Some(anchor) = picked(&value, cx.drafting, cx.space)? else {
                    return Err("Pick the entity in the view.".to_string());
                };
                if self.above {
                    self.order(Order::Above(anchor.handle), cx)
                } else {
                    self.order(Order::Under(anchor.handle), cx)
                }
            }
        }
    }
}

impl DrawOrderCommand {
    fn order(&self, order: Order, cx: &mut Context<'_>) -> Result<Step, String> {
        modify::draw_order(cx.drafting, cx.space, &self.sel.handles, order)?;
        Ok(Step::Done)
    }
}
