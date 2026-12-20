// SPDX-License-Identifier: MIT
//! UCS and UCS Icon (mitcad#4902): the commands that set the user
//! coordinate system of the place a command runs in (the model space, a
//! sheet's paper space or a model space viewport, [`UcsPlace`]) and how
//! its icon is shown.
//!
//! UCS asks for the new origin, or one of its options:
//!
//! - a point: the new origin; then a point on the new x axis (two
//!   points), or Enter (Accept) to keep the axes' direction (by origin);
//! - Entity: a point on an entity, whose UCS it takes ([`ucs_of_entity`]);
//! - Previous: the UCS before the last change of this place;
//! - View: the origin kept, the x axis along the view's (the drafting
//!   views are not turned: the world's direction);
//! - World (Enter): the world's coordinates;
//! - Named: Restore, Save or Delete a named UCS by its name;
//! - Rotate: the axes turned about the origin by an angle typed in the
//!   drawing's angle format.
//!
//! Its values are read in the UCS current when it started, and it sets
//! the new one only when it ends, so that it follows from its start and
//! its values alone (Back and the replay of the command line). A change is
//! the command's undo step; Previous keeps the earlier ones of each place.

use mitcad_geom2d::geometry::P2;

use super::{Ask, Command, Context, Request, Step, Ucs, Value};
use crate::space::{Drafting, SpaceId};
use crate::ucs::{UcsPlace, UcsSet, check_ucs_name, nearest_entity, ucs_of_entity};

/// How many named UCSs a Restore or Delete prompt offers as options (the
/// others are typed by name).
const NAMES_OFFERED: usize = 20;

/// The step UCS is at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    /// The origin, or an option.
    #[default]
    Start,
    /// A point on the x axis from this origin, or Accept.
    XAxis(P2),
    /// A point on the entity to align with.
    Entity,
    /// The angle to turn the axes by.
    Rotate,
    /// Restore, Save or Delete.
    Named,
    Save,
    Restore,
    Delete,
}

/// The command `ucs`.
#[derive(Default)]
pub struct UcsCommand {
    stage: Stage,
}

/// A new run of UCS.
pub fn make_ucs() -> Box<dyn Command> {
    Box::<UcsCommand>::default()
}

/// Makes a UCS the place's current one: the command's end.
fn set_ucs(cx: &mut Context<'_>, place: &UcsPlace, ucs: UcsSet) -> Result<Step, String> {
    cx.drafting.header_mut().ucs.set(place, ucs);
    Ok(Step::Done)
}

/// A named-UCS prompt offering the drawing's names as options.
fn names_request(prompt: &str, drafting: &Drafting) -> Request {
    let mut request = Request::new(Ask::Text, prompt);
    for named in drafting.tables.ucss.iter().take(NAMES_OFFERED) {
        request = request.option(&named.name, &named.name);
    }
    request
}

impl Command for UcsCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.stage {
            Stage::Start => Request::new(Ask::Point, "Origin of the new UCS")
                .option("entity", "Entity")
                .option("previous", "Previous")
                .option("view", "View")
                .option("world", "World")
                .option("named", "Named")
                .option("rotate", "Rotate")
                .default(Value::Option("world".to_string())),
            Stage::XAxis(origin) => Request::new(Ask::Point, "Point on the x axis")
                .base(Some(origin))
                .option("accept", "Accept")
                .default(Value::Option("accept".to_string())),
            Stage::Entity => Request::new(Ask::Point, "Point on the entity to align with"),
            Stage::Rotate => Request::new(Ask::Angle, "Angle to turn the axes by"),
            Stage::Named => Request::new(Ask::Choice, "Named UCS")
                .option("restore", "Restore")
                .option("save", "Save")
                .option("delete", "Delete")
                .default(Value::Option("restore".to_string())),
            Stage::Save => Request::new(Ask::Text, "Name to save the current UCS as"),
            Stage::Restore => names_request("Name of the UCS to restore", drafting),
            Stage::Delete => names_request("Name of the UCS to delete", drafting),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let place = UcsPlace::of(cx.space, cx.viewport);
        let current = cx.drafting.header.ucs.current_set(&place);
        match (self.stage, value) {
            (Stage::Start, Value::Point(p)) => {
                self.stage = Stage::XAxis(p);
                Ok(Step::Next)
            }
            (Stage::Start, Value::Option(id)) => match id.as_str() {
                "world" | "" => set_ucs(cx, &place, UcsSet::world()),
                "previous" => {
                    if cx.drafting.header.ucs.previous_count(&place) == 0 {
                        return Err("There is no earlier UCS to go back to.".to_string());
                    }
                    cx.drafting.header_mut().ucs.go_previous(&place);
                    Ok(Step::Done)
                }
                // The drafting views are not turned: the view's x axis is
                // the world's.
                "view" => set_ucs(
                    cx,
                    &place,
                    UcsSet::unnamed(Ucs::new(current.ucs.origin, 0.0)),
                ),
                "entity" => {
                    self.stage = Stage::Entity;
                    Ok(Step::Next)
                }
                "rotate" => {
                    self.stage = Stage::Rotate;
                    Ok(Step::Next)
                }
                "named" => {
                    self.stage = Stage::Named;
                    Ok(Step::Next)
                }
                _ => Err("Give the new origin or choose an option.".to_string()),
            },
            (Stage::XAxis(origin), Value::Point(p)) => {
                let Some(ucs) = Ucs::through(origin, p) else {
                    return Err(
                        "The point is the origin: give a point along the new x axis.".to_string(),
                    );
                };
                set_ucs(cx, &place, UcsSet::unnamed(ucs))
            }
            (Stage::XAxis(origin), Value::Option(_) | Value::Enter) => {
                set_ucs(cx, &place, UcsSet::unnamed(current.ucs.moved_to(origin)))
            }
            (Stage::Entity, Value::Point(p)) => {
                let space = cx.space.clone();
                let Some(handle) = nearest_entity(cx.drafting, &space, p) else {
                    return Err("There is no entity here to align the UCS with.".to_string());
                };
                let Some(entity) = cx.drafting.space(&space).and_then(|s| s.get(handle)) else {
                    return Err("There is no entity here to align the UCS with.".to_string());
                };
                let ucs = ucs_of_entity(entity, p, current.ucs)?;
                set_ucs(cx, &place, UcsSet::unnamed(ucs))
            }
            (Stage::Rotate, Value::Angle(a)) => {
                // A typed angle comes counter-clockwise from the current
                // x axis turned by the drawing's base angle (and the other
                // way when its angles go clockwise): what is left is the
                // turn in the drawing's own direction.
                let by = a - current.ucs.angle - cx.drafting.units().angle_base;
                set_ucs(cx, &place, UcsSet::unnamed(current.ucs.turned(by)))
            }
            (Stage::Named, Value::Option(id)) => {
                self.stage = match id.as_str() {
                    "save" => Stage::Save,
                    "delete" => Stage::Delete,
                    _ => Stage::Restore,
                };
                Ok(Step::Next)
            }
            (Stage::Save, Value::Text(name) | Value::Option(name)) => {
                let name = check_ucs_name(&name)?.to_string();
                cx.drafting.save_named_ucs(&name, current.ucs)?;
                let saved = cx
                    .drafting
                    .named_ucs(&name)
                    .map_or(name, |n| n.name.clone());
                cx.drafting.header_mut().ucs.name_current(&place, &saved);
                Ok(Step::Done)
            }
            (Stage::Restore, Value::Text(name) | Value::Option(name)) => {
                let Some(named) = cx.drafting.named_ucs(name.trim()) else {
                    return Err(format!("There is no UCS named “{}”.", name.trim()));
                };
                let restored = UcsSet {
                    ucs: named.ucs,
                    name: named.name.clone(),
                };
                set_ucs(cx, &place, restored)
            }
            (Stage::Delete, Value::Text(name) | Value::Option(name)) => {
                cx.drafting.delete_named_ucs(&name)?;
                Ok(Step::Done)
            }
            // Enter at a name: nothing is changed.
            (Stage::Save | Stage::Restore | Stage::Delete, Value::Enter) => Ok(Step::Done),
            (Stage::Rotate, _) => Err("Type the angle to turn the axes by.".to_string()),
            (Stage::Entity, _) => Err("Click a point on the entity to align with.".to_string()),
            (Stage::Named, _) => Err("Choose Restore, Save or Delete.".to_string()),
            _ => Err("Give a point or choose an option.".to_string()),
        }
    }
}

/// The command `ucs_icon`: whether the UCS icon is shown, and at the UCS's
/// origin or in the view's corner. Transparent: a setting.
#[derive(Default)]
pub struct UcsIconCommand;

/// A new run of UCS Icon.
pub fn make_ucs_icon() -> Box<dyn Command> {
    Box::new(UcsIconCommand)
}

impl Command for UcsIconCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        let icon = drafting.header.ucs.icon;
        let shown = if icon.shown { "off" } else { "on" };
        Request::new(Ask::Choice, "UCS icon")
            .option("on", "On")
            .option("off", "Off")
            .option("origin", "Origin")
            .option("corner", "Corner")
            .default(Value::Option(shown.to_string()))
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let Value::Option(id) = value else {
            return Err("Choose On, Off, Origin or Corner.".to_string());
        };
        let mut icon = cx.drafting.header.ucs.icon;
        match id.as_str() {
            "on" => icon.shown = true,
            "off" => icon.shown = false,
            "origin" => icon.at_origin = true,
            "corner" => icon.at_origin = false,
            _ => return Err("Choose On, Off, Origin or Corner.".to_string()),
        }
        if icon != cx.drafting.header.ucs.icon {
            cx.drafting.header_mut().ucs.icon = icon;
        }
        Ok(Step::Done)
    }
}
