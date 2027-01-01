// SPDX-License-Identifier: MIT
//! The words of a CAM comparison (mitcad#7223): what the application calls
//! each field of a setup, an operation and the rest, and their values in
//! the design's units.

use serde_json::Value;

use mitcad_model::DocState;
use mitcad_model::cam::ValueKind;
use mitcad_model::expr::{AngleUnit, DEFAULT_DECIMALS, LengthUnit, Unit, format_value};

use crate::number;

/// The longest value shown in a line.
const LONGEST: usize = 80;

/// A path without the indices of its lists: `inputs[0].text.words` ->
/// `inputs.text.words`.
pub(super) fn clean_path(path: &str) -> String {
    let mut depth = 0;
    path.chars()
        .filter(|c| match c {
            '[' => {
                depth += 1;
                false
            }
            ']' => {
                depth -= 1;
                false
            }
            _ => depth == 0,
        })
        .collect()
}

fn last(path: &str) -> &str {
    path.rsplit('.').next().unwrap_or(path)
}

/// A text in one line, shortened when it is long (notes, G-code).
pub(super) fn one_line(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let line = words.join(" ");
    if line.chars().count() <= LONGEST {
        line
    } else {
        let mut short: String = line.chars().take(LONGEST).collect();
        short.push_str("...");
        short
    }
}

/// Whether the field at a path without indices is a pick of the model, a
/// list of bodies, or what goes with one (its occurrence, the letters of a
/// font file): told as a whole.
pub(super) fn is_reference(path: &str) -> bool {
    matches!(path, "wcs.x" | "wcs.y" | "wcs.z")
        || matches!(
            last(path),
            "entry_positions"
                | "predrill_positions"
                | "positions"
                | "center"
                | "at"
                | "occurrence"
                | "x_occurrence"
                | "y_occurrence"
                | "z_occurrence"
                | "bodies"
                | "fixtures"
                | "body"
                | "face"
                | "places"
                | "contour"
                | "region"
                | "font_file"
                | "glyphs"
        )
}

/// Whether the field is a toolpath pattern's direction or the axis it goes
/// round: numbers in the work X and Y, or a pick, told as a whole.
pub(super) fn is_pattern_pick(path: &str) -> bool {
    matches!(path, "kind.direction" | "kind.direction2" | "kind.axis")
}

/// The units a comparison shows values in.
#[derive(Clone, Copy)]
pub(super) struct Units {
    length: LengthUnit,
    angle: AngleUnit,
}

impl Units {
    pub(super) fn of(state: &DocState) -> Self {
        let context = state.parameters.context();
        Units {
            length: context.default_length_unit,
            angle: context.default_angle_unit,
        }
    }

    fn length(&self, mm: f64) -> String {
        format_value(mm, Unit::of_length(self.length), DEFAULT_DECIMALS)
    }

    fn angle(&self, degrees: f64) -> String {
        format_value(
            degrees.to_radians(),
            Unit::of_angle(self.angle),
            DEFAULT_DECIMALS,
        )
    }

    /// A value the user typed: millimetres (a feed a minute or a
    /// revolution), degrees or a plain number.
    pub(super) fn typed(&self, value: f64, kind: ValueKind, path: &str) -> String {
        match kind {
            ValueKind::Length => match rate(path) {
                Some(per) => format!("{}/{per}", self.length(value)),
                None => self.length(value),
            },
            ValueKind::Angle => self.angle(value),
            ValueKind::Number => plain_number(value, path),
        }
    }

    /// A value of the file that is not an expression of the user's: a
    /// choice, a switch, a count, or a tool's, machine's or nest's size in
    /// millimetres or degrees.
    pub(super) fn plain(&self, value: &Value, path: &str) -> String {
        match value {
            Value::Null => "(none)".to_owned(),
            Value::Bool(on) => if *on { "on" } else { "off" }.to_owned(),
            Value::Number(n) => {
                let n = n.as_f64().unwrap_or_default();
                if let Some(per) = rate(path) {
                    format!("{}/{per}", self.length(n))
                } else if last(path).ends_with("angle") {
                    self.angle(n)
                } else if is_length(path) {
                    self.length(n)
                } else {
                    plain_number(n, path)
                }
            }
            Value::String(text) => one_line(&if is_choice(text) {
                text.replace('_', " ")
            } else {
                text.clone()
            }),
            Value::Array(items) => {
                let items: Vec<String> = items.iter().map(|v| self.plain(v, path)).collect();
                one_line(&format!("[{}]", items.join(", ")))
            }
            Value::Object(_) => one_line(&value.to_string()),
        }
    }
}

/// What a feed is counted by: the minute, or a turn of the spindle. A
/// Feed Height is a height.
fn rate(path: &str) -> Option<&'static str> {
    let name = last(path);
    if name == "feed_per_rev" {
        Some("rev")
    } else if path != "heights.feed"
        && (matches!(name, "feed" | "max_feed_z")
            || name.ends_with("_feed")
            || name.ends_with("feedrate"))
    {
        Some("min")
    } else {
        None
    }
}

/// A plain number with what it counts, where its name says so.
fn plain_number(value: f64, path: &str) -> String {
    let name = last(path);
    let text = number(value);
    if name == "rpm" || name.ends_with("_rpm") {
        format!("{text} rpm")
    } else if name == "surface_speed" {
        format!("{text} m/min")
    } else if name == "dwell" || name.ends_with("_seconds") {
        format!("{text} s")
    } else {
        text
    }
}

/// Whether a stored number (a tool's, a machine's, a nest's) is a length:
/// those of the user's expressions say so themselves.
fn is_length(path: &str) -> bool {
    let name = last(path);
    ["diameter", "radius", "length", "width", "height", "size"]
        .iter()
        .any(|end| name.ends_with(end))
        || matches!(
            name,
            "pitch"
                | "min_bore"
                | "tap_drill"
                | "quirk"
                | "spacing"
                | "edge"
                | "thickness"
                | "arc_tolerance"
                | "corner_tolerance"
                | "tool_change_z"
                | "park"
                | "placement"
        )
        || matches!(path, "machine.travel.min" | "machine.travel.max")
        || path == "machine.table.position"
}

/// Whether a text is a choice's word in the file (`along_x`), not one the
/// user wrote.
fn is_choice(text: &str) -> bool {
    text.contains('_')
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// What the application calls the field at a path without indices: its
/// panels' own names.
pub(super) fn label(path: &str) -> String {
    let known = whole(path).or_else(|| by_name(last(path)));
    if let Some(label) = known {
        return label.to_owned();
    }
    // A field this list does not have yet: its name in words.
    let mut words = last(path).replace('_', " ");
    if let Some(first) = words.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    words
}

/// The fields an operation's panel names by the kind of operation (`kind`,
/// its id).
pub(super) fn kind_label(kind: &str, path: &str) -> Option<&'static str> {
    Some(match (kind, path) {
        ("raster_finish" | "round_finish", "kind.slope") => "Steepest Slope",
        ("waterline_finish", "kind.slope") => "Shallowest Slope",
        ("slope_finish", "kind.slope") => "Split Angle",
        ("raster_finish" | "slope_finish", "kind.angle") => "Pass Angle",
        ("slope_finish", "kind.order") => "Priority",
        // A toolpath pattern round an axis.
        ("circular", "kind.angle") => "Total Angle",
        _ => return None,
    })
}

/// Whether a switch the file leaves out is on (the eye, Slope Finishing's
/// spiral down the walls, a pattern's turned copies); any other one is off.
pub(super) fn on_when_left_out(path: &str) -> bool {
    matches!(path, "visible" | "kind.spiral_steep" | "kind.rotate_copies")
}

/// Fields named by where they are.
fn whole(path: &str) -> Option<&'static str> {
    Some(match path {
        // A setup.
        "stock.kind" => "Stock",
        "stock.body" | "stock.occurrence" => "Stock Body",
        "stock.side" => "Side Margin",
        "stock.top" => "Top Margin",
        "stock.bottom" => "Bottom Margin",
        "stock.x" => "Size X",
        "stock.y" => "Size Y",
        "stock.z" => "Size Z",
        "stock.x_offset" => "X Offset",
        "stock.y_offset" => "Y Offset",
        "wcs.origin.kind" => "Work Zero",
        "wcs.origin.corner" => "Box Point",
        "wcs.origin.at" | "wcs.origin.occurrence" => "Zero Point",
        "wcs.x" | "wcs.x_occurrence" => "X Axis",
        "wcs.y" | "wcs.y_occurrence" => "Y Axis",
        "wcs.z" | "wcs.z_occurrence" => "Z Axis",
        "post.units" => "Program Units",
        "nest.nest" => "Nest",
        "nest.sheet" => "Sheet",
        "placement" => "Work Zero on the Machine",
        "lathe.change_diameter" => "Tool Change Diameter",
        "lathe.change_z" => "Tool Change Z",
        "lathe.chuck_gap" => "Chuck Gap",
        "manual_code" | "lathe.manual_code" => "Manual G-code",
        "manual_code.after" | "lathe.manual_code.after" => "Manual G-code After",
        "manual_code.text" | "lathe.manual_code.text" => "Manual G-code",
        "lathe.profiles" => "Points Profiles",
        "lathe.profiles.points" => "Points",
        "lathe.hand_over.feed" => "Hand-Over Feed",
        "lathe.hand_over.rpm" => "Hand-Over Spindle Speed",
        "lathe.hand_over.grip_z" => "Grip Z",
        // An operation.
        "inputs" => "Geometry",
        "inputs.text.words" => "Text",
        "inputs.text.height" => "Text Height",
        "inputs.text.angle" => "Text Angle",
        "inputs.text.align" => "Alignment",
        "inputs.text.valign" => "Vertical Alignment",
        "depths.top" => "Top",
        "depths.bottom" => "Bottom",
        "heights.clearance" => "Clearance Height",
        "heights.retract" => "Retract Height",
        "heights.feed" => "Feed Height",
        "cutting.feed" => "Feed",
        "cutting.plunge_feed" => "Plunge Feed",
        "cutting.ramp_feed" => "Ramp Feed",
        "entry.kind" => "Entry",
        "entry.angle" | "contour_ramp.angle" | "kind.ramp.angle" => "Ramping Angle",
        "entry.radius" => "Helix Radius",
        "entry.diameter" => "Helical Ramp Diameter",
        "tabs.count" => "Tab Count",
        "tabs.spacing" => "Tab Spacing",
        "tabs.positions" => "Tab Positions",
        "tabs.width" => "Tab Width",
        "tabs.height" => "Tab Height",
        "tabs.shape" => "Tab Shape",
        "lead.radius" => "Lead Radius",
        "lead.linear" => "Linear Lead-In Distance",
        "lead.kind" => "Lead-In",
        "lead_out.radius" => "Lead-Out Radius",
        "lead_out.linear" => "Linear Lead-Out Distance",
        "lead_out.kind" => "Lead-Out",
        "finishing_passes.count" => "Number of Finishing Passes",
        "finishing_passes.stepover" => "Finishing Stepover",
        "finishing_stepdowns.count" => "Finishing Stepdowns",
        "finishing_stepdowns.stepdown" => "Finishing Stepdown",
        "contour_ramp.max_stepdown" | "kind.ramp.max_stepdown" => "Maximum Ramp Stepdown",
        "contour_ramp.feed" | "kind.ramp.feed" => "Ramp Feedrate",
        "plane.b" => "B Angle",
        "plane.c" => "C Angle",
        "turning.peck" => "Peck Depth",
        "kind.type" => "Type",
        "kind.feature" | "kind.occurrence" => "Router Edge",
        "kind.source.kind" | "kind.rest.kind" => "Rest From",
        "kind.source.operation" | "kind.rest.operation" => "Operation",
        "kind.finish.stock" => "Finishing Stock",
        "kind.finish.feed" => "Finish Feedrate",
        "kind.holes.mode" => "Selection Mode",
        "kind.holes.min" => "Minimum Diameter",
        "kind.holes.max" => "Maximum Diameter",
        "kind.exclude_holes.min" => "Smallest Hole Diameter",
        "kind.exclude_holes.max" => "Largest Hole Diameter",
        "kind.thread.standard" => "Thread",
        "kind.thread.designation" => "Size",
        "kind.areas" => "Machine",
        "kind.shallow" => "Shallow Passes",
        "kind.spiral_steep" => "Steep: Spiral",
        "kind.spiral_shallow" => "Shallow: Spiral",
        // A toolpath pattern.
        "kind.count" => "Quantity",
        "kind.count2" => "Quantity 2",
        "kind.direction" => "Direction 1",
        "kind.axis" => "Axis",
        "kind.rotate_copies" => "Rotate Copies",
        // A machine, its origin and a tool.
        "origin.id" => "Library Machine",
        "origin.library" => "Library",
        "origin.version" => "Library Version",
        "machine.travel.min" => "Travel Start",
        "machine.travel.max" => "Travel End",
        "shape.kind" => "Tool Type",
        _ => return None,
    })
}

/// Fields that have one name wherever they are.
fn by_name(name: &str) -> Option<&'static str> {
    Some(match name {
        "acceleration_z" => "Z Acceleration",
        "already_drilled" => "Already Drilled",
        "auto_bottom_from_selection" => "Use Picks to Resolve Bottom",
        "avoid_clearance" => "Avoid Clearance",
        "axial_offset" => "Axial Offset",
        "axial_stock_to_leave" => "Axial (floor) Stock to Leave",
        "background" => "Generate in Background",
        "bodies" => "Bodies",
        "border_width" => "Border Width",
        "bottom_gap" => "Bottom Gap",
        "boundary_offset" => "Additional Offset",
        "break_through" => "Break-Through Depth",
        "by_depth" => "Order by Depth",
        "canned_cycle" => "Canned Cycle",
        "center" => "Center",
        "clamp_height" => "Clamp Height",
        "constant_rpm" => "Constant Spindle Speed",
        "coolant" => "Coolant",
        "corner_sharpen" => "Corner Sharpen",
        "contact_only" => "Contact Only",
        "cusp" => "Cusp Height",
        "cycle" => "Cycle Type",
        "depth_of_cut" => "Depth of Cut",
        "dialect" | "controller" => "Controller",
        "diameter_end" => "X2 End Diameter",
        "direction2" => "Direction 2",
        "entry_positions" => "Entry Positions",
        "exclude_flats" => "Exclude Flat Areas",
        "extension_method" => "Extension Method",
        "fade_in" => "Fade In",
        "fade_out" => "Fade Out",
        "fade_shape" => "Fade Shape",
        "feed_per_rev" => "Feed per Revolution",
        "feed_reduction" => "Feed Reduction",
        "fine_step_down" | "fine_steps" => "Fine Stepdown",
        "finish_feedrate" => "Finish Feedrate",
        "finish_only_at_final_depth" => "Finish Only at Final Depth",
        "finishing_overlap" => "Finishing Overlap",
        "fixtures" => "Fixtures",
        "flat_depth" => "Flat Depth",
        "flat_stepover" => "Flat Stepover",
        "flip_x" => "Flip X",
        "flip_y" => "Flip Y",
        "flip_z" => "Flip Z",
        "flipped_outlines" => "Flipped Outlines",
        "flute_length" => "Flute Length",
        "from_tool" => "Bigger Tool",
        "half" => "Half",
        "height_of_cut" => "Height of Cut",
        "lift_height" => "Lift Height",
        "limit_from" => "Limit Z+",
        "limit_to" => "Limit Z-",
        "limit_x" => "Limit X",
        "line_width" => "Line Width",
        "live" => "Live Tool",
        "max_engagement" => "Maximum Engagement",
        "max_feed" => "Maximum Feed",
        "max_feed_z" => "Maximum Z Feed",
        "max_ramp_stepdown" => "Maximum Ramp Stepdown",
        "max_rpm" => "Spindle Limit",
        "min_angle" => "Minimum Edge Angle",
        "min_bore" => "Smallest Bore",
        "min_cutting_radius" => "Minimum Cutting Radius",
        "min_peck" => "Minimum Pecking Depth",
        "min_ramp_diameter" => "Minimum Ramp Diameter",
        "no_engagement_feed" => "No-Engagement Feedrate",
        "one_way" => "One Way",
        "operations" => "Operations",
        "optimal_load" => "Optimal Load",
        "order_by_depth" => "Order by Depth",
        "order_by_step" => "Order by Step",
        "origin_z" => "Origin Z",
        "oversize_ok" => "Accept Oversize",
        "partial" => "Include Partial Holes",
        "peck_reduction" => "Pecking Depth Reduction",
        "pocket_depth" => "Pocket Depth",
        "point_angle" => "Point Angle",
        "predrill_positions" => "Predrill Positions",
        "preserve_order" => "Preserve Order",
        "probe_work_zero" => "Probe the Work Zero First",
        "program_number" => "Program Number",
        "ramp_clearance" => "Ramp Clearance Height",
        "rapid_feed" => "Rapid Feed",
        "repeat" => "Repeat Passes",
        "repeat_finishing_pass" => "Repeat Finishing Pass",
        "reverse_z" => "Reverse Z",
        "rigid_tapping" => "Rigid Tapping",
        "safe_height" => "Safe Height",
        "same_depth" => "Only Same Hole Depth",
        "same_top" => "Only Same Z Top Height",
        "shank_diameter" => "Shank Diameter",
        "sharp_corner_angle" => "Sharp Corner Angle",
        "side_clearance" => "Side Clearance",
        "sideways" => "Sideways Compensation",
        "skipped" => "Skipped Copies",
        "slope_from" => "Slope From",
        "slope_to" => "Slope To",
        "slot_feedrate" => "Slot Feedrate",
        "spacing2" => "Spacing 2",
        "spindle_rpm" => "Spindle Speed",
        "spring_passes" => "Spring Passes",
        "spun_target" => "Spun Target",
        "start_depth" => "Start Depth",
        "step_down" => "Step Down",
        "stepover_radius" => "Stepover Radius",
        "stock_bore" => "Stock Bore",
        "stock_contours" => "Stock Contours",
        "stock_diameter" => "Bar Diameter",
        "stock_length" => "Bar Length",
        "stock_material" => "Stock Material",
        "stock_offset" => "Stock Offset",
        "stock_to_leave" => "Stock to Leave",
        "stock_to_leave_z" => "Stock to Leave along Z",
        "sub_spindle" => "On the Sub-Spindle",
        "surface_gap" => "Surface Gap",
        "surface_speed" => "Surface Speed",
        "tangential_extension" => "Tangential Extension",
        "tip_offset" => "Tip Offset",
        "tip_radius" => "Insert Tip Radius",
        "tip_through" => "Drill Tip Through Bottom",
        "tool_containment" => "Tool Containment",
        "transition_type" => "Transition Type",
        "v_carve" => "V-Carve",
        "walls" => "Walls",
        "wide_where_shallow" => "Wide Where Shallow",
        "width_of_cut" => "Width of Cut",
        "work_offset" => "Work Offset",
        "work_offsets" => "Work Offset per Copy",
        "z_end" => "Z End",
        "z_from" => "Z From",
        "z_start" => "Z Start",
        "z_to" => "Z To",
        _ => return None,
    })
}
