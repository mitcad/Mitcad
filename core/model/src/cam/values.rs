// SPDX-License-Identifier: MIT
//! The values the user typed in a setup and in an operation, each with what
//! it measures (mitcad#6617): what an operation's fingerprint evaluates, a
//! parameter's rename rewrites, its delete asks for and the checks of a
//! command evaluate.
//!
//! Each part is written once (`value_lists!`) and gives the list to read
//! and the one to change. It takes the part apart field by field, with no
//! `..` and no catch-all arm, so that a new field or a new kind of operation
//! does not compile until it is said here whether it is a value.
//!
//! The order counts: the fingerprint takes the values in it, so a new one
//! goes where an operation without it keeps its list as it was (a value
//! that is not set adds nothing).

use super::nest::{CamNest, NestStock};
use super::pattern::{CamPattern, CamPatternKind, CopyCount};
use super::{
    AdaptiveSettings, BoreFinish, CamInput, CamOperation, CamSetup, CamText, CamValue, ContourRamp,
    CutSize, CuttingInput, DepthsInput, Entry, FinishingPasses, FinishingStepdowns, HandOverSetup,
    HeightsInput, HoleSelection, HoleSizes, LatheSetup, Lead, LivePlaneAngles, OperationKind,
    PointsProfile, PointsRow, Stock, Tabs, TurningInput, ValueKind,
};
use crate::drawing::cut_sheet_def::CutSheet;
use crate::drawing::saw_plan_def::{SawPlan, SawStock};
use ValueKind::{Angle, Length, Number};

/// The values found so far: `V` is `&CamValue` or `&mut CamValue`.
struct Values<V>(Vec<(V, ValueKind)>);

impl<V> Values<V> {
    /// The values of `part` and of what is in it.
    fn of(part: impl ListValues<V>) -> Vec<(V, ValueKind)> {
        let mut out = Values(Vec::new());
        out.list(part);
        out.0
    }

    /// Values that measure `kind`: one in brackets, or an optional field
    /// (nothing when it is not set).
    fn add(&mut self, kind: ValueKind, values: impl IntoIterator<Item = V>) {
        self.0.extend(values.into_iter().map(|v| (v, kind)));
    }

    /// The values of a part.
    fn list(&mut self, part: impl ListValues<V>) {
        part.list_into(self);
    }
}

/// A part with values in it, borrowed to read or to change them.
trait ListValues<V> {
    fn list_into(self, out: &mut Values<V>);
}

impl<'a, V, T> ListValues<V> for &'a Option<T>
where
    &'a T: ListValues<V>,
{
    fn list_into(self, out: &mut Values<V>) {
        if let Some(part) = self {
            out.list(part);
        }
    }
}

impl<'a, V, T> ListValues<V> for &'a mut Option<T>
where
    &'a mut T: ListValues<V>,
{
    fn list_into(self, out: &mut Values<V>) {
        if let Some(part) = self {
            out.list(part);
        }
    }
}

impl<'a, V, T> ListValues<V> for &'a Vec<T>
where
    &'a T: ListValues<V>,
{
    fn list_into(self, out: &mut Values<V>) {
        for part in self {
            out.list(part);
        }
    }
}

impl<'a, V, T> ListValues<V> for &'a mut Vec<T>
where
    &'a mut T: ListValues<V>,
{
    fn list_into(self, out: &mut Values<V>) {
        for part in self {
            out.list(part);
        }
    }
}

impl<'a, V, T> ListValues<V> for &'a Box<T>
where
    &'a T: ListValues<V>,
{
    fn list_into(self, out: &mut Values<V>) {
        out.list(&**self);
    }
}

impl<'a, V, T> ListValues<V> for &'a mut Box<T>
where
    &'a mut T: ListValues<V>,
{
    fn list_into(self, out: &mut Values<V>) {
        out.list(&mut **self);
    }
}

/// A type's values from one body, for the list to read and the one to
/// change: the fields of the borrowed part are borrowed as it is.
macro_rules! value_lists {
    ($part_type:ty, |$part:ident, $out:ident| $body:block) => {
        impl<'a> ListValues<&'a CamValue> for &'a $part_type {
            fn list_into(self, $out: &mut Values<&'a CamValue>) {
                let $part = self;
                $body
            }
        }

        impl<'a> ListValues<&'a mut CamValue> for &'a mut $part_type {
            fn list_into(self, $out: &mut Values<&'a mut CamValue>) {
                let $part = self;
                $body
            }
        }
    };
}

// An operation.

value_lists!(CamOperation, |operation, out| {
    let CamOperation {
        id: _,
        name: _,
        kind,
        tool: _,
        inputs,
        depths,
        auto_bottom_from_selection: _,
        heights,
        cutting,
        stepover,
        stock_to_leave,
        axial_stock_to_leave,
        direction: _,
        spindle: _,
        coolant: _,
        entry,
        tabs,
        lead,
        lead_out,
        entry_positions,
        predrill_positions,
        tangential_extension,
        notes: _,
        background: _,
        finishing_passes,
        finish_feedrate,
        slot_feedrate,
        feed_reduction: _,
        repeat_finishing_pass: _,
        finishing_overlap,
        contour_ramp,
        finishing_stepdowns,
        finish_only_at_final_depth: _,
        order_by_depth: _,
        order_by_step: _,
        stock_contours: _,
        extension_method: _,
        stock_offset,
        tool_containment: _,
        boundary_offset,
        flipped_outlines: _,
        suppressed: _,
        visible: _,
        generated: _,
        threads_told: _,
        turning,
        live: _,
        plane,
        sub_spindle: _,
    } = operation;
    out.list(depths);
    out.list(heights);
    out.list(cutting);
    out.add(Length, stepover);
    out.add(Length, stock_to_leave);
    out.add(Length, axial_stock_to_leave);
    out.add(Length, stock_offset);
    out.add(Length, boundary_offset);
    out.list(entry);
    out.list(tabs);
    out.list(lead);
    out.list(lead_out);
    out.add(Length, tangential_extension);
    out.list(finishing_passes);
    // A feed: millimetres per minute.
    out.add(Length, finish_feedrate);
    out.add(Length, slot_feedrate);
    out.add(Length, finishing_overlap);
    out.list(contour_ramp);
    out.list(finishing_stepdowns);
    out.list(kind);
    out.list(turning);
    out.list(plane);
    out.list(inputs);
    out.list(entry_positions);
    out.list(predrill_positions);
});

value_lists!(DepthsInput, |depths, out| {
    let DepthsInput {
        top,
        bottom,
        step_down,
    } = depths;
    out.add(Length, top);
    out.add(Length, bottom);
    out.add(Length, step_down);
});

value_lists!(HeightsInput, |heights, out| {
    let HeightsInput {
        clearance,
        retract,
        feed,
    } = heights;
    out.add(Length, clearance);
    out.add(Length, retract);
    // Feed Height: a height, not a feed.
    out.add(Length, feed);
});

value_lists!(CuttingInput, |cutting, out| {
    let CuttingInput {
        spindle_rpm,
        feed,
        plunge_feed,
        ramp_feed,
        ramp_from_feed: _,
    } = cutting;
    out.add(Number, spindle_rpm);
    out.add(Length, feed);
    out.add(Length, plunge_feed);
    out.add(Length, ramp_feed);
});

value_lists!(Entry, |entry, out| {
    match entry {
        Entry::Plunge => {}
        Entry::Ramp { angle } => out.add(Angle, [angle]),
        Entry::Helix {
            radius,
            angle,
            diameter,
        } => {
            out.add(Length, radius);
            out.add(Length, diameter);
            out.add(Angle, [angle]);
        }
    }
});

value_lists!(Tabs, |tabs, out| {
    let Tabs {
        count: _,
        spacing,
        positions,
        width,
        height,
        shape: _,
    } = tabs;
    out.add(Length, [width]);
    out.add(Length, [height]);
    out.add(Length, spacing);
    out.list(positions);
});

value_lists!(Lead, |lead, out| {
    let Lead {
        radius,
        linear,
        kind: _,
    } = lead;
    out.add(Length, [radius]);
    out.add(Length, linear);
});

value_lists!(FinishingPasses, |passes, out| {
    let FinishingPasses { count: _, stepover } = passes;
    out.add(Length, [stepover]);
});

value_lists!(ContourRamp, |ramp, out| {
    let ContourRamp {
        angle,
        max_stepdown,
        feed,
    } = ramp;
    out.add(Angle, [angle]);
    out.add(Length, max_stepdown);
    out.add(Length, feed);
});

value_lists!(FinishingStepdowns, |stepdowns, out| {
    let FinishingStepdowns { count: _, stepdown } = stepdowns;
    out.add(Length, [stepdown]);
});

value_lists!(TurningInput, |turning, out| {
    let TurningInput {
        surface_speed,
        max_rpm,
        constant_rpm: _,
        feed_per_rev,
        depth_of_cut,
        peck,
        stock_to_leave_z,
        limit_from,
        limit_to,
        limit_x,
        profile: _,
    } = turning;
    out.add(Number, surface_speed);
    out.add(Number, max_rpm);
    out.add(Length, feed_per_rev);
    out.add(Length, depth_of_cut);
    out.add(Length, peck);
    out.add(Length, stock_to_leave_z);
    out.add(Length, limit_from);
    out.add(Length, limit_to);
    out.add(Length, limit_x);
});

value_lists!(LivePlaneAngles, |plane, out| {
    let LivePlaneAngles { c, b } = plane;
    out.add(Angle, c);
    out.add(Angle, b);
});

// What an operation reads: only a typed text has values.

value_lists!(CamInput, |input, out| {
    match input {
        CamInput::Text {
            text,
            at: _,
            occurrence: _,
            copies_of: _,
        } => out.list(text),
        CamInput::Stock
        | CamInput::Face {
            body: _,
            face: _,
            occurrence: _,
        }
        | CamInput::Avoid {
            body: _,
            face: _,
            occurrence: _,
        }
        | CamInput::Region {
            sketch: _,
            region: _,
            occurrence: _,
        }
        | CamInput::Edges {
            body: _,
            edges: _,
            occurrence: _,
        }
        | CamInput::Curves {
            sketch: _,
            curves: _,
            occurrence: _,
        }
        | CamInput::Point {
            at: _,
            occurrence: _,
            copies_of: _,
        }
        | CamInput::Body {
            body: _,
            occurrence: _,
        }
        | CamInput::Sketch {
            sketch: _,
            occurrence: _,
        } => {}
    }
});

value_lists!(CamText, |text, out| {
    let CamText {
        words: _,
        font: _,
        height,
        angle,
        align: _,
        valign: _,
        bold: _,
        italic: _,
        font_file: _,
        glyphs: _,
    } = text;
    out.add(Length, [height]);
    out.add(Angle, angle);
});

// The kinds of operations.

value_lists!(OperationKind, |kind, out| {
    match kind {
        OperationKind::Facing {
            rows: _,
            one_way: _,
        }
        | OperationKind::Pocket
        | OperationKind::Rest {
            from_tool: _,
            source: _,
        }
        | OperationKind::HorizontalFinish
        | OperationKind::TurnFace
        | OperationKind::TurnRough { side: _, plunge: _ }
        | OperationKind::TurnFinish { side: _, plunge: _ }
        | OperationKind::RouterEdge {
            feature: _,
            occurrence: _,
        }
        | OperationKind::VCarveClearance { v_carve: _ } => {}
        // The Width and Height of Cut as lengths (calculator).
        OperationKind::Contour {
            side: _,
            width_of_cut,
            height_of_cut,
        } => {
            out.list(width_of_cut);
            out.list(height_of_cut);
        }
        OperationKind::Chamfer2d {
            side: _,
            width,
            tip_offset,
            clearance,
        } => {
            out.add(Length, width);
            out.add(Length, tip_offset);
            out.add(Length, clearance);
        }
        OperationKind::Drill {
            peck: _,
            chip_break: _,
            canned_cycle: _,
            cycle: _,
            dwell,
            peck_reduction,
            min_peck,
            tip_through: _,
            break_through,
            holes,
            order: _,
            oversize_ok: _,
            rigid_tapping: _,
            already_drilled: _,
        } => {
            // Seconds.
            out.add(Number, dwell);
            out.add(Length, peck_reduction);
            out.add(Length, min_peck);
            out.add(Length, break_through);
            out.list(holes);
        }
        OperationKind::Adaptive {
            max_engagement,
            optimal_load,
            transition_type: _,
            min_cutting_radius,
            no_engagement_feed,
            lift_height,
            both_ways: _,
            min_ramp_diameter,
            max_ramp_stepdown,
            ramp_clearance,
            rest: _,
        } => {
            out.add(Length, lift_height);
            out.add(Length, min_ramp_diameter);
            out.add(Length, max_ramp_stepdown);
            out.add(Length, ramp_clearance);
            out.add(Angle, max_engagement);
            out.add(Length, optimal_load);
            out.add(Length, min_cutting_radius);
            out.add(Length, no_engagement_feed);
        }
        OperationKind::Roughing3d {
            adaptive: _,
            settings,
            fine_steps: _,
            fine_step_down,
            deep_first: _,
            wide_where_shallow: _,
            rest: _,
        } => {
            out.list(settings);
            out.add(Length, fine_step_down);
        }
        OperationKind::Texture {
            min_depth,
            max_depth,
            min_length,
            max_length,
            max_overlap,
            variation,
            angle,
            boundary_offset,
            seed: _,
            picked_curves: _,
            follow_surface: _,
            skip_air: _,
        } => {
            out.add(Length, min_depth);
            out.add(Length, max_depth);
            out.add(Length, min_length);
            out.add(Length, max_length);
            out.add(Number, max_overlap);
            out.add(Number, variation);
            out.add(Angle, angle);
            out.add(Length, boundary_offset);
        }
        OperationKind::RasterFinish { angle, slope } => {
            out.add(Angle, angle);
            out.add(Angle, slope);
        }
        OperationKind::WaterlineFinish { slope, ramp } => {
            out.add(Angle, slope);
            out.list(ramp);
        }
        OperationKind::TurnGroove {
            side: _,
            z_from,
            z_to,
        } => {
            out.add(Length, z_from);
            out.add(Length, z_to);
        }
        OperationKind::TurnPartOff { z } => out.add(Length, z),
        OperationKind::TurnDrill {
            cycle: _,
            depth,
            tip: _,
            peck: _,
        } => out.add(Length, depth),
        OperationKind::TurnThread {
            side: _,
            pitch,
            diameter,
            diameter_end,
            thread: _,
            z_start,
            z_end,
            depth,
            tip_radius,
            tip_corrected: _,
        } => {
            out.add(Length, [pitch]);
            out.add(Length, diameter);
            out.add(Length, diameter_end);
            out.add(Length, z_start);
            out.add(Length, z_end);
            out.add(Length, depth);
            out.add(Length, tip_radius);
        }
        OperationKind::VCarve {
            start_depth,
            flat_depth,
            sharp_corner_angle,
            tolerance,
            flat_stepover,
            preserve_order: _,
            corner_sharpen: _,
        } => {
            out.add(Length, start_depth);
            out.add(Length, flat_depth);
            out.add(Length, tolerance);
            out.add(Length, flat_stepover);
            out.add(Angle, sharp_corner_angle);
        }
        OperationKind::Inlay {
            half: _,
            pocket_depth,
            bottom_gap,
            surface_gap,
            border_width,
            walls: _,
            side_clearance,
            sharp_corner_angle,
            tolerance,
            flat_stepover,
            preserve_order: _,
        } => {
            out.add(Length, pocket_depth);
            out.add(Length, bottom_gap);
            out.add(Length, surface_gap);
            out.add(Length, border_width);
            out.add(Length, side_clearance);
            out.add(Length, tolerance);
            out.add(Length, flat_stepover);
            out.add(Angle, sharp_corner_angle);
        }
        OperationKind::HelicalBore {
            pitch,
            angle,
            finish,
            holes,
        } => {
            out.add(Length, pitch);
            out.add(Angle, angle);
            out.list(finish);
            out.list(holes);
        }
        OperationKind::Deburr {
            edges: _,
            width,
            tip_offset,
            min_angle,
            passes: _,
            exclude_holes,
            only: _,
            clearance,
        } => {
            out.add(Length, width);
            out.add(Length, tip_offset);
            out.add(Length, clearance);
            out.add(Angle, min_angle);
            out.list(exclude_holes);
        }
        OperationKind::ThreadMill {
            side: _,
            thread: _,
            diameter,
            pitch,
            starts: _,
            left_hand: _,
            depth,
            tip_radius,
            passes: _,
            constant_area: _,
            spring_passes: _,
            break_through,
            holes,
            already_drilled: _,
        } => {
            out.add(Length, diameter);
            out.add(Length, pitch);
            out.add(Length, depth);
            out.add(Length, tip_radius);
            out.add(Length, break_through);
            out.list(holes);
        }
        OperationKind::Trace {
            sideways: _,
            axial_offset,
            line_width,
            one_way: _,
            repeat: _,
            preserve_order: _,
            fade_in,
            fade_out,
            fade_shape: _,
        } => {
            out.add(Length, axial_offset);
            out.add(Length, line_width);
            out.add(Length, fade_in);
            out.add(Length, fade_out);
        }
        OperationKind::RoundFinish {
            pattern: _,
            center,
            outside_in: _,
            stepover_radius,
            slope,
        } => {
            out.add(Length, stepover_radius);
            out.add(Angle, slope);
            out.list(center);
        }
        OperationKind::SlopeFinish {
            avoid_clearance,
            shallow: _,
            areas: _,
            slope_from,
            slope_to,
            order: _,
            by_depth: _,
            spiral_steep: _,
            spiral_shallow: _,
            angle,
            slope,
            cusp,
            overlap,
            exclude_flats: _,
            contact_only: _,
            both_ways: _,
            no_engagement_feed,
        } => {
            out.add(Angle, angle);
            out.add(Angle, slope);
            out.add(Angle, slope_from);
            out.add(Angle, slope_to);
            out.add(Length, cusp);
            out.add(Length, overlap);
            // A feed: millimetres per minute.
            out.add(Length, no_engagement_feed);
            out.add(Length, avoid_clearance);
        }
    }
});

value_lists!(CutSize, |size, out| {
    match size {
        CutSize::Percent(_) => {}
        CutSize::Length(length) => out.add(Length, [length]),
    }
});

value_lists!(AdaptiveSettings, |settings, out| {
    let AdaptiveSettings {
        max_engagement,
        optimal_load,
        transition_type: _,
        min_cutting_radius,
        no_engagement_feed,
        lift_height,
        both_ways: _,
        min_ramp_diameter,
        max_ramp_stepdown,
        ramp_clearance,
    } = settings;
    out.add(Angle, max_engagement);
    out.add(Length, lift_height);
    out.add(Length, min_ramp_diameter);
    out.add(Length, max_ramp_stepdown);
    out.add(Length, ramp_clearance);
    out.add(Length, optimal_load);
    out.add(Length, min_cutting_radius);
    out.add(Length, no_engagement_feed);
});

value_lists!(BoreFinish, |finish, out| {
    let BoreFinish { stock, feed } = finish;
    out.add(Length, stock);
    out.add(Length, feed);
});

value_lists!(HoleSizes, |sizes, out| {
    let HoleSizes { min, max } = sizes;
    out.add(Length, min);
    out.add(Length, max);
});

value_lists!(HoleSelection, |holes, out| {
    let HoleSelection {
        mode: _,
        min,
        max,
        same_depth: _,
        same_top: _,
        partial: _,
    } = holes;
    out.add(Length, min);
    out.add(Length, max);
});

// A setup, without its operations.

value_lists!(CamSetup, |setup, out| {
    let CamSetup {
        id: _,
        name: _,
        bodies: _,
        fixtures: _,
        stock,
        stock_material: _,
        cut_as: _,
        wcs: _,
        work_offset: _,
        safe_height,
        clamp_height,
        machine: _,
        dialect: _,
        post: _,
        probe_work_zero: _,
        notes: _,
        placement: _,
        visible: _,
        // Each lists its own.
        operations: _,
        lathe,
        manual_code: _,
        patterns,
        nest: _,
    } = setup;
    out.add(Length, [safe_height]);
    out.add(Length, clamp_height);
    out.list(stock);
    out.list(lathe);
    out.list(patterns);
});

value_lists!(Stock, |stock, out| {
    match stock {
        Stock::AroundBodies { side, top, bottom } => {
            out.add(Length, [side]);
            out.add(Length, [top]);
            out.add(Length, [bottom]);
        }
        Stock::Body {
            body: _,
            occurrence: _,
        } => {}
        Stock::Fixed {
            x,
            y,
            z,
            top,
            x_offset,
            y_offset,
        } => {
            out.add(Length, [x]);
            out.add(Length, [y]);
            out.add(Length, [z]);
            out.add(Length, [top]);
            out.add(Length, [x_offset]);
            out.add(Length, [y_offset]);
        }
        Stock::Round {
            diameter,
            length,
            axis: _,
            top,
        } => {
            out.add(Length, [diameter]);
            out.add(Length, [length]);
            out.add(Length, [top]);
        }
    }
});

value_lists!(LatheSetup, |lathe, out| {
    let LatheSetup {
        stock_bore,
        stock_diameter,
        stock_length,
        change_diameter,
        change_z,
        origin_z,
        program_number: _,
        chuck_gap,
        hand_over,
        manual_code: _,
        spun_target: _,
        reverse_z: _,
        profiles,
    } = lathe;
    out.add(Length, stock_bore);
    out.add(Length, stock_diameter);
    out.add(Length, stock_length);
    out.add(Length, change_diameter);
    out.add(Length, change_z);
    out.add(Length, chuck_gap);
    out.add(Length, origin_z);
    out.list(hand_over);
    out.list(profiles);
});

value_lists!(HandOverSetup, |hand_over, out| {
    let HandOverSetup {
        grip_z,
        withdraw,
        rpm,
        feed,
        work_offset: _,
    } = hand_over;
    out.add(Length, grip_z);
    out.add(Length, withdraw);
    out.add(Number, rpm);
    out.add(Length, feed);
});

value_lists!(PointsProfile, |profile, out| {
    let PointsProfile {
        id: _,
        name: _,
        points,
        visible: _,
    } = profile;
    out.list(points);
});

value_lists!(PointsRow, |row, out| {
    let PointsRow {
        x,
        z,
        angle,
        corner,
        chamfer: _,
    } = row;
    out.add(Length, x);
    out.add(Length, z);
    out.add(Angle, angle);
    out.add(Length, corner);
});

value_lists!(CamPattern, |pattern, out| {
    let CamPattern {
        name: _,
        operations: _,
        kind,
        order: _,
        skipped: _,
        suppressed: _,
        work_offsets: _,
    } = pattern;
    out.list(kind);
});

value_lists!(CamPatternKind, |kind, out| {
    match kind {
        CamPatternKind::Linear {
            direction: _,
            count,
            spacing,
        } => {
            out.add(Length, spacing);
            out.list(count);
        }
        CamPatternKind::Grid {
            direction: _,
            count,
            spacing,
            direction2: _,
            count2,
            spacing2,
        } => {
            out.add(Length, spacing);
            out.add(Length, spacing2);
            out.list(count);
            out.list(count2);
        }
        CamPatternKind::Circular {
            axis: _,
            count,
            angle,
            rotate_copies: _,
        } => {
            out.list(count);
            out.add(Angle, angle);
        }
    }
});

value_lists!(CopyCount, |count, out| {
    match count {
        // As patterns kept it before it took expressions: no value, so that
        // the fingerprints of those designs hold.
        CopyCount::Number(_) => {}
        CopyCount::Value(value) => out.add(Number, [value]),
    }
});

// Sheet cutting (mitcad#7222): a nest and a cut sheet, whose layouts are
// out of date when one of these changed.

value_lists!(CamNest, |nest, out| {
    let CamNest {
        id: _,
        name: _,
        parts: _,
        stocks,
        spacing,
        edge,
        thickness,
        layout: _,
        places: _,
    } = nest;
    out.list(stocks);
    out.add(Length, [spacing]);
    out.add(Length, [edge]);
    out.add(Length, thickness);
});

value_lists!(NestStock, |stock, out| {
    match stock {
        NestStock::Rectangle {
            width,
            height,
            count: _,
            grain: _,
        } => {
            out.add(Length, [width]);
            out.add(Length, [height]);
        }
        NestStock::Offcut {
            sketch: _,
            region: _,
            grain: _,
        } => {}
    }
});

value_lists!(CutSheet, |sheet, out| {
    let CutSheet {
        width,
        height,
        parts: _,
        kerf,
        // The torch's settings are numbers.
        cutting: _,
        kerf_from_rules: _,
        spacing,
        edge,
        grain: _,
        offcut: _,
        nested: _,
        saw,
    } = sheet;
    out.add(Length, [width]);
    out.add(Length, [height]);
    out.add(Length, kerf);
    out.add(Length, spacing);
    out.add(Length, edge);
    out.list(saw);
});

value_lists!(SawPlan, |plan, out| {
    let SawPlan {
        stocks,
        kerf,
        trim,
        narrow,
        parts: _,
        // Measures it was worked out from.
        sawn: _,
    } = plan;
    out.list(stocks);
    out.add(Length, [kerf]);
    out.add(Length, [trim]);
    out.add(Length, [narrow]);
});

value_lists!(SawStock, |stock, out| {
    let SawStock {
        width,
        height,
        count: _,
        thickness,
    } = stock;
    out.add(Length, [width]);
    out.add(Length, [height]);
    out.add(Length, thickness);
});

impl CamNest {
    /// Every length it has.
    pub fn values(&self) -> Vec<(&CamValue, ValueKind)> {
        Values::of(self)
    }

    /// Every length it has, as [`CamNest::values`] lists them, to be
    /// changed.
    pub fn values_mut(&mut self) -> Vec<(&mut CamValue, ValueKind)> {
        Values::of(self)
    }
}

impl CutSheet {
    /// Every length it has.
    pub fn values(&self) -> Vec<(&CamValue, ValueKind)> {
        Values::of(self)
    }

    /// Every length it has, as [`CutSheet::values`] lists them, to be
    /// changed.
    pub fn values_mut(&mut self) -> Vec<(&mut CamValue, ValueKind)> {
        Values::of(self)
    }
}

impl CamOperation {
    /// Every value it has, with what it measures, for the fingerprint.
    pub fn values(&self) -> Vec<(&CamValue, ValueKind)> {
        Values::of(self)
    }

    /// Every value it has, as [`CamOperation::values`] lists them (the
    /// same values in the same order), to be changed: a parameter's rename
    /// rewrites the expressions (mitcad#1830).
    pub fn values_mut(&mut self) -> Vec<(&mut CamValue, ValueKind)> {
        Values::of(self)
    }
}

impl CamSetup {
    /// Every value of the setup itself (not its operations').
    pub fn values(&self) -> Vec<(&CamValue, ValueKind)> {
        Values::of(self)
    }

    /// Every value of the setup itself, as [`CamSetup::values`] lists
    /// them, to be changed.
    pub fn values_mut(&mut self) -> Vec<(&mut CamValue, ValueKind)> {
        Values::of(self)
    }
}
