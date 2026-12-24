// SPDX-License-Identifier: MIT
//! The drafting commands the command line knows (mitcad#4735), by id,
//! name and alias: the classic one- and two-letter aliases, and the
//! user's own from an alias file.

use std::collections::BTreeMap;

use super::Command;

/// A drafting command the command line can start.
#[derive(Clone, Copy)]
pub struct CommandDef {
    /// What MCP and the CLI name it by (`line`).
    pub id: &'static str,
    /// Its name as the UI shows it.
    pub name: &'static str,
    /// A new run of it.
    pub make: fn() -> Box<dyn Command>,
    /// Whether it runs during another command (zoom, pan, settings),
    /// typed by its name or with `'` before it; that command goes on
    /// after it.
    pub transparent: bool,
}

impl std::fmt::Debug for CommandDef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandDef")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("transparent", &self.transparent)
            .finish()
    }
}

/// The drafting commands. Each ticket that adds commands (draw, modify,
/// text, dimensions, …) appends its block at the end.
pub const COMMANDS: &[CommandDef] = &[
    // Line (mitcad#4735, the first of mitcad#4740's draw commands).
    CommandDef {
        id: "line",
        name: "Line",
        make: super::draw_line::make_line,
        transparent: false,
    },
    // Zoom and Pan (mitcad#4737): transparent view commands.
    CommandDef {
        id: "zoom",
        name: "Zoom",
        make: super::view_cmds::make_zoom,
        transparent: true,
    },
    CommandDef {
        id: "pan",
        name: "Pan",
        make: super::view_cmds::make_pan,
        transparent: true,
    },
    // Grip Edit (mitcad#4739): what a click on a grip of the selection
    // starts.
    CommandDef {
        id: "grip_edit",
        name: "Grip Edit",
        make: super::grip::make_grip_edit,
        transparent: false,
    },
    // The draw commands (mitcad#4740) after Line.
    CommandDef {
        id: "polyline",
        name: "Polyline",
        make: super::draw_polyline::make_polyline,
        transparent: false,
    },
    CommandDef {
        id: "circle",
        name: "Circle",
        make: super::draw_circle::make_circle,
        transparent: false,
    },
    CommandDef {
        id: "arc",
        name: "Arc",
        make: super::draw_arc::make_arc,
        transparent: false,
    },
    CommandDef {
        id: "rectangle",
        name: "Rectangle",
        make: super::draw_shapes::make_rectangle,
        transparent: false,
    },
    CommandDef {
        id: "polygon",
        name: "Polygon",
        make: super::draw_shapes::make_polygon,
        transparent: false,
    },
    CommandDef {
        id: "ellipse",
        name: "Ellipse",
        make: super::draw_ellipse::make_ellipse,
        transparent: false,
    },
    CommandDef {
        id: "spline",
        name: "Spline",
        make: super::draw_spline::make_spline,
        transparent: false,
    },
    CommandDef {
        id: "point",
        name: "Point",
        make: super::draw_construct::make_point,
        transparent: false,
    },
    CommandDef {
        id: "xline",
        name: "Construction Line",
        make: super::draw_construct::make_xline,
        transparent: false,
    },
    CommandDef {
        id: "ray",
        name: "Ray",
        make: super::draw_construct::make_ray,
        transparent: false,
    },
    CommandDef {
        id: "donut",
        name: "Donut",
        make: super::draw_circle::make_donut,
        transparent: false,
    },
    CommandDef {
        id: "revcloud",
        name: "Revision Cloud",
        make: super::draw_shapes::make_revision_cloud,
        transparent: false,
    },
    CommandDef {
        id: "wipeout",
        name: "Wipeout",
        make: super::draw_shapes::make_wipeout,
        transparent: false,
    },
    // The modify commands of the transform group (mitcad#4741).
    CommandDef {
        id: "erase",
        name: "Erase",
        make: super::modify_cmds::make_erase,
        transparent: false,
    },
    CommandDef {
        id: "move",
        name: "Move",
        make: super::modify_cmds::make_move,
        transparent: false,
    },
    CommandDef {
        id: "copy",
        name: "Copy",
        make: super::modify_cmds::make_copy,
        transparent: false,
    },
    CommandDef {
        id: "rotate",
        name: "Rotate",
        make: super::modify_cmds::make_rotate,
        transparent: false,
    },
    CommandDef {
        id: "scale",
        name: "Scale",
        make: super::modify_cmds::make_scale,
        transparent: false,
    },
    CommandDef {
        id: "mirror",
        name: "Mirror",
        make: super::modify_cmds::make_mirror,
        transparent: false,
    },
    CommandDef {
        id: "stretch",
        name: "Stretch",
        make: super::modify_cmds::make_stretch,
        transparent: false,
    },
    CommandDef {
        id: "align",
        name: "Align",
        make: super::modify_cmds::make_align,
        transparent: false,
    },
    CommandDef {
        id: "array",
        name: "Array",
        make: super::array_cmd::make_array,
        transparent: false,
    },
    CommandDef {
        id: "draw_order",
        name: "Draw Order",
        make: super::modify_cmds::make_draw_order,
        transparent: false,
    },
    // The modify commands of the geometry group (mitcad#4742).
    CommandDef {
        id: "offset",
        name: "Offset",
        make: super::modify::make_offset,
        transparent: false,
    },
    CommandDef {
        id: "trim",
        name: "Trim",
        make: super::modify::make_trim,
        transparent: false,
    },
    CommandDef {
        id: "extend",
        name: "Extend",
        make: super::modify::make_extend,
        transparent: false,
    },
    CommandDef {
        id: "fillet",
        name: "Fillet",
        make: super::modify::make_fillet,
        transparent: false,
    },
    CommandDef {
        id: "chamfer",
        name: "Chamfer",
        make: super::modify::make_chamfer,
        transparent: false,
    },
    CommandDef {
        id: "break",
        name: "Break",
        make: super::modify::make_break,
        transparent: false,
    },
    CommandDef {
        id: "break_at_point",
        name: "Break at Point",
        make: super::modify::make_break_at_point,
        transparent: false,
    },
    CommandDef {
        id: "join",
        name: "Join",
        make: super::modify::make_join,
        transparent: false,
    },
    // Blocks (mitcad#4747).
    CommandDef {
        id: "block",
        name: "Block",
        make: super::block_cmds::make_block,
        transparent: false,
    },
    CommandDef {
        id: "insert",
        name: "Insert",
        make: super::block_cmds::make_insert,
        transparent: false,
    },
    CommandDef {
        id: "minsert",
        name: "Insert Array",
        make: super::block_cmds::make_insert_array,
        transparent: false,
    },
    CommandDef {
        id: "attdef",
        name: "Attribute Definition",
        make: super::block_cmds::make_attdef,
        transparent: false,
    },
    CommandDef {
        id: "attribute_edit",
        name: "Edit Attributes",
        make: super::block_cmds::make_attribute_edit,
        transparent: false,
    },
    CommandDef {
        id: "explode",
        name: "Explode",
        make: super::modify::make_explode,
        transparent: false,
    },
    CommandDef {
        id: "lengthen",
        name: "Lengthen",
        make: super::modify::make_lengthen,
        transparent: false,
    },
    // Texts, leaders and tables (mitcad#4744).
    CommandDef {
        id: "text",
        name: "Text",
        make: super::draw_text::make_text,
        transparent: false,
    },
    CommandDef {
        id: "mtext",
        name: "Multiline Text",
        make: super::draw_text::make_mtext,
        transparent: false,
    },
    CommandDef {
        id: "leader",
        name: "Leader",
        make: super::annotate::make_leader,
        transparent: false,
    },
    CommandDef {
        id: "mleader",
        name: "Multileader",
        make: super::annotate::make_mleader,
        transparent: false,
    },
    CommandDef {
        id: "table",
        name: "Table",
        make: super::annotate::make_table,
        transparent: false,
    },
    CommandDef {
        id: "text_style",
        name: "Text Style",
        make: super::text_tools::make_text_style,
        transparent: false,
    },
    CommandDef {
        id: "text_edit",
        name: "Edit Text",
        make: super::text_tools::make_text_edit,
        transparent: false,
    },
    // Hatch and Gradient (mitcad#4746).
    CommandDef {
        id: "hatch",
        name: "Hatch",
        make: super::hatch_cmd::make_hatch,
        transparent: false,
    },
    CommandDef {
        id: "gradient",
        name: "Gradient",
        make: super::hatch_cmd::make_gradient,
        transparent: false,
    },
    CommandDef {
        id: "block_edit",
        name: "Edit Block",
        make: super::block_cmds::make_block_edit,
        transparent: false,
    },
    CommandDef {
        id: "block_close",
        name: "Close Block",
        make: super::block_cmds::make_block_close,
        transparent: false,
    },
    // Measure, inquiry and the clipboard (mitcad#4750).
    CommandDef {
        id: "measure",
        name: "Measure",
        make: super::inquiry_cmds::make_measure,
        transparent: false,
    },
    CommandDef {
        id: "distance",
        name: "Distance",
        make: super::inquiry_cmds::make_distance,
        transparent: false,
    },
    CommandDef {
        id: "area",
        name: "Area",
        make: super::inquiry_cmds::make_area,
        transparent: false,
    },
    CommandDef {
        id: "list",
        name: "List",
        make: super::inquiry_cmds::make_list,
        transparent: false,
    },
    CommandDef {
        id: "copy_clip",
        name: "CopyClip",
        make: super::clip_cmds::make_copy_clip,
        transparent: false,
    },
    CommandDef {
        id: "copy_base",
        name: "CopyBase",
        make: super::clip_cmds::make_copy_base,
        transparent: false,
    },
    CommandDef {
        id: "paste_clip",
        name: "PasteClip",
        make: super::clip_cmds::make_paste_clip,
        transparent: false,
    },
    // Annotation scaling (mitcad#4901), by the commands' established
    // names: the current annotation scale (transparent, as a setting is),
    // an object's scales, its representations' places and the scale list.
    CommandDef {
        id: "cannoscale",
        name: "Annotation Scale",
        make: super::annotation_cmds::make_annotation_scale,
        transparent: true,
    },
    CommandDef {
        id: "objectscale",
        name: "Object Scale",
        make: super::annotation_cmds::make_object_scale,
        transparent: false,
    },
    CommandDef {
        id: "aiobjectscaleadd",
        name: "Add Current Scale",
        make: super::annotation_cmds::make_add_current_scale,
        transparent: false,
    },
    CommandDef {
        id: "aiobjectscaleremove",
        name: "Remove Current Scale",
        make: super::annotation_cmds::make_remove_current_scale,
        transparent: false,
    },
    CommandDef {
        id: "annoreset",
        name: "Reset Annotation Positions",
        make: super::annotation_cmds::make_annotation_reset,
        transparent: false,
    },
    CommandDef {
        id: "scalelistedit",
        name: "Scale List",
        make: super::annotation_cmds::make_scale_list,
        transparent: false,
    },
    // UCS and UCS Icon (mitcad#4902): the user coordinate system of the
    // place a command runs in, and its icon (a setting: transparent).
    CommandDef {
        id: "ucs",
        name: "UCS",
        make: super::ucs_cmd::make_ucs,
        transparent: false,
    },
    CommandDef {
        id: "ucs_icon",
        name: "UCS Icon",
        make: super::ucs_cmd::make_ucs_icon,
        transparent: true,
    },
    // Dimensions and dimension styles (mitcad#4745).
    CommandDef {
        id: "dim_linear",
        name: "Linear",
        make: super::dim_cmds::make_dim_linear,
        transparent: false,
    },
    CommandDef {
        id: "dim_aligned",
        name: "Aligned",
        make: super::dim_cmds::make_dim_aligned,
        transparent: false,
    },
    CommandDef {
        id: "dim_angular",
        name: "Angular",
        make: super::dim_cmds::make_dim_angular,
        transparent: false,
    },
    CommandDef {
        id: "dim_radius",
        name: "Radius",
        make: super::dim_cmds::make_dim_radius,
        transparent: false,
    },
    CommandDef {
        id: "dim_diameter",
        name: "Diameter",
        make: super::dim_cmds::make_dim_diameter,
        transparent: false,
    },
    CommandDef {
        id: "dim_ordinate",
        name: "Ordinate",
        make: super::dim_cmds::make_dim_ordinate,
        transparent: false,
    },
    CommandDef {
        id: "dim_baseline",
        name: "Baseline",
        make: super::dim_cmds::make_dim_baseline,
        transparent: false,
    },
    CommandDef {
        id: "dim_continue",
        name: "Continue",
        make: super::dim_cmds::make_dim_continue,
        transparent: false,
    },
    CommandDef {
        id: "dim_arc",
        name: "Arc Length",
        make: super::dim_cmds::make_dim_arc,
        transparent: false,
    },
    CommandDef {
        id: "dim_style",
        name: "Dimension Style",
        make: super::dim_cmds::make_dim_style,
        transparent: false,
    },
    CommandDef {
        id: "dim_override",
        name: "Dimension Override",
        make: super::dim_cmds::make_dim_override,
        transparent: false,
    },
    // Constraints (mitcad#4753).
    CommandDef {
        id: "geometric_constraint",
        name: "Geometric Constraint",
        make: super::constraint_cmds::make_geometric_constraint,
        transparent: false,
    },
    CommandDef {
        id: "dimensional_constraint",
        name: "Dimensional Constraint",
        make: super::constraint_cmds::make_dimensional_constraint,
        transparent: false,
    },
    CommandDef {
        id: "delete_constraints",
        name: "Delete Constraints",
        make: super::constraint_cmds::make_delete_constraints,
        transparent: false,
    },
    // Constraint display (mitcad#4753, its drawing on the canvas).
    CommandDef {
        id: "constraint_bar",
        name: "Constraint Bar",
        make: super::constraint_cmds::make_constraint_bar,
        transparent: true,
    },
    CommandDef {
        id: "dynamic_constraint_display",
        name: "Dynamic Constraint Display",
        make: super::constraint_cmds::make_dynamic_constraint_display,
        transparent: true,
    },
    // External references and dynamic blocks' visibility states
    // (mitcad#4755).
    CommandDef {
        id: "xattach",
        name: "Attach External Reference",
        make: super::xref_cmds::make_attach_xref,
        transparent: false,
    },
    CommandDef {
        id: "xref",
        name: "External References",
        make: super::xref_cmds::make_xref,
        transparent: false,
    },
    CommandDef {
        id: "visibility_state",
        name: "Visibility State",
        make: super::xref_cmds::make_visibility_state,
        transparent: false,
    },
    // Plot (mitcad#4756): the sheets for the system's printer.
    CommandDef {
        id: "plot",
        name: "Plot",
        make: super::plot_cmd::make_plot,
        transparent: false,
    },
    // Purge, Audit and Overkill (mitcad#4757).
    CommandDef {
        id: "purge",
        name: "Purge",
        make: super::cleanup_cmds::make_purge,
        transparent: false,
    },
    CommandDef {
        id: "audit",
        name: "Audit",
        make: super::cleanup_cmds::make_audit,
        transparent: false,
    },
    CommandDef {
        id: "overkill",
        name: "Overkill",
        make: super::cleanup_cmds::make_overkill,
        transparent: false,
    },
    // A dynamic block reference's values (mitcad#5191).
    CommandDef {
        id: "dynamic_value",
        name: "Dynamic Value",
        make: super::dynamic_cmd::make_dynamic_value,
        transparent: false,
    },
    // Line Type, Match Properties, Units, Variable, U, Undo and Redo
    // (mitcad#5228).
    CommandDef {
        id: "linetype",
        name: "Line Type",
        make: super::settings_cmds::make_linetype,
        transparent: true,
    },
    CommandDef {
        id: "match_properties",
        name: "Match Properties",
        make: super::settings_cmds::make_match_properties,
        transparent: false,
    },
    CommandDef {
        id: "units",
        name: "Units",
        make: super::settings_cmds::make_units,
        transparent: true,
    },
    CommandDef {
        id: "setvar",
        name: "Variable",
        make: super::settings_cmds::make_setvar,
        transparent: true,
    },
    CommandDef {
        id: "u",
        name: "U",
        make: super::settings_cmds::make_u,
        transparent: false,
    },
    CommandDef {
        id: "undo",
        name: "Undo",
        make: super::settings_cmds::make_undo,
        transparent: false,
    },
    CommandDef {
        id: "redo",
        name: "Redo",
        make: super::settings_cmds::make_redo,
        transparent: false,
    },
    // Quick Select and Select Similar (mitcad#5216): transparent, so that
    // they keep the selection they start with and run at another
    // command's selection prompt (and only there,
    // `select_cmds::runs_at_selection_only`).
    CommandDef {
        id: "qselect",
        name: "Quick Select",
        make: super::select_cmds::make_quick_select,
        transparent: true,
    },
    CommandDef {
        id: "selectsimilar",
        name: "Select Similar",
        make: super::select_cmds::make_select_similar,
        transparent: true,
    },
    // Select (mitcad#5543): the drawing panel's Select Objects.
    CommandDef {
        id: "select",
        name: "Select",
        make: super::select_cmds::make_select,
        transparent: false,
    },
    // The Layer command and the layer tools (mitcad#5224).
    CommandDef {
        id: "layer",
        name: "Layer",
        make: super::layer_cmds::make_layer,
        transparent: false,
    },
    CommandDef {
        id: "laythw",
        name: "Thaw All Layers",
        make: super::layer_cmds::make_laythw,
        transparent: false,
    },
    CommandDef {
        id: "layon",
        name: "Turn All Layers On",
        make: super::layer_cmds::make_layon,
        transparent: false,
    },
    CommandDef {
        id: "layoff",
        name: "Layer Off",
        make: super::layer_cmds::make_layoff,
        transparent: false,
    },
    CommandDef {
        id: "layfrz",
        name: "Layer Freeze",
        make: super::layer_cmds::make_layfrz,
        transparent: false,
    },
    CommandDef {
        id: "laylck",
        name: "Layer Lock",
        make: super::layer_cmds::make_laylck,
        transparent: false,
    },
    CommandDef {
        id: "layulk",
        name: "Layer Unlock",
        make: super::layer_cmds::make_layulk,
        transparent: false,
    },
    CommandDef {
        id: "laydel",
        name: "Layer Delete",
        make: super::layer_cmds::make_laydel,
        transparent: false,
    },
    CommandDef {
        id: "laymrg",
        name: "Layer Merge",
        make: super::layer_cmds::make_laymrg,
        transparent: false,
    },
    CommandDef {
        id: "laycur",
        name: "Change to Current Layer",
        make: super::layer_cmds::make_laycur,
        transparent: false,
    },
    // Boundary, Region and the region booleans (mitcad#5218).
    CommandDef {
        id: "boundary",
        name: "Boundary",
        make: super::region_cmds::make_boundary,
        transparent: false,
    },
    CommandDef {
        id: "region",
        name: "Region",
        make: super::region_cmds::make_region,
        transparent: false,
    },
    CommandDef {
        id: "union",
        name: "Union",
        make: super::region_cmds::make_union,
        transparent: false,
    },
    CommandDef {
        id: "subtract",
        name: "Subtract",
        make: super::region_cmds::make_subtract,
        transparent: false,
    },
    CommandDef {
        id: "intersect",
        name: "Intersect",
        make: super::region_cmds::make_intersect,
        transparent: false,
    },
    // Raster images and PDF underlays (mitcad#5219).
    CommandDef {
        id: "imageattach",
        name: "Attach Image",
        make: super::image_cmds::make_attach_image,
        transparent: false,
    },
    CommandDef {
        id: "imageclip",
        name: "Image Clip",
        make: super::image_cmds::make_image_clip,
        transparent: false,
    },
    CommandDef {
        id: "imageadjust",
        name: "Image Adjust",
        make: super::image_cmds::make_image_adjust,
        transparent: false,
    },
    CommandDef {
        id: "imageframe",
        name: "Image Frame",
        make: super::image_cmds::make_image_frame,
        transparent: true,
    },
    CommandDef {
        id: "transparency",
        name: "Transparency",
        make: super::image_cmds::make_transparency,
        transparent: false,
    },
    CommandDef {
        id: "pdfattach",
        name: "Attach PDF",
        make: super::image_cmds::make_attach_pdf,
        transparent: false,
    },
    CommandDef {
        id: "pdfclip",
        name: "PDF Clip",
        make: super::image_cmds::make_pdf_clip,
        transparent: false,
    },
    CommandDef {
        id: "pdfadjust",
        name: "PDF Adjust",
        make: super::image_cmds::make_pdf_adjust,
        transparent: false,
    },
    CommandDef {
        id: "ulayers",
        name: "Underlay Layers",
        make: super::image_cmds::make_underlay_layers,
        transparent: false,
    },
    CommandDef {
        id: "pdfosnap",
        name: "PDF Object Snap",
        make: super::image_cmds::make_pdf_osnap,
        transparent: true,
    },
    // A spline's fit and control data (mitcad#5220).
    CommandDef {
        id: "splinedit",
        name: "Edit Spline",
        make: super::spline_edit_cmd::make_spline_edit,
        transparent: false,
    },
    // Edit Polyline (mitcad#5221).
    CommandDef {
        id: "pedit",
        name: "Edit Polyline",
        make: super::pedit_cmd::make_pedit,
        transparent: false,
    },
    // Write Block (mitcad#5223).
    CommandDef {
        id: "wblock",
        name: "Write Block",
        make: super::wblock_cmd::make_wblock,
        transparent: false,
    },
    // A drawing's plot style mode (mitcad#5225).
    CommandDef {
        id: "convertpstyles",
        name: "Convert Plot Styles",
        make: super::plot_style_cmds::make_convert_plot_styles,
        transparent: false,
    },
    // Recover (mitcad#5229): a damaged drawing file for the app to read
    // into a new design.
    CommandDef {
        id: "recover",
        name: "Recover",
        make: super::recover_cmd::make_recover,
        transparent: false,
    },
    // External references clipped, opened and edited in place
    // (mitcad#5215); the clip frame is a setting (transparent).
    CommandDef {
        id: "xclip",
        name: "Clip External Reference",
        make: super::xref_edit_cmds::make_clip_xref,
        transparent: false,
    },
    CommandDef {
        id: "xclipframe",
        name: "Clip Frame",
        make: super::xref_edit_cmds::make_clip_frame,
        transparent: true,
    },
    CommandDef {
        id: "xopen",
        name: "Open Reference",
        make: super::xref_edit_cmds::make_open_xref,
        transparent: false,
    },
    CommandDef {
        id: "refedit",
        name: "Edit Reference",
        make: super::xref_edit_cmds::make_edit_xref,
        transparent: false,
    },
    CommandDef {
        id: "refclose",
        name: "Close Reference",
        make: super::xref_edit_cmds::make_close_xref,
        transparent: false,
    },
    // Named views (mitcad#5226).
    CommandDef {
        id: "view",
        name: "View",
        make: super::named_view_cmd::make_view,
        transparent: false,
    },
    // Sketch Mode on the Model tab (mitcad#5926): the Design sketch's
    // Dimension on the drawing's entities, an annotational constraint.
    CommandDef {
        id: "sketch_dimension",
        name: "Sketch Dimension",
        make: super::sketch_dim_cmd::make_sketch_dimension,
        transparent: false,
    },
    // Add Symbol (mitcad#6225).
    CommandDef {
        id: "symbol",
        name: "Add Symbol",
        make: super::symbol_cmd::make_symbol,
        transparent: false,
    },
];

/// The classic aliases (mitcad#4735) as (alias, id), by the ids the
/// commands of the 2D drafting tickets take (draw mitcad#4740, modify
/// mitcad#4741 and mitcad#4742, …); an alias
/// starts its command once that command is in [`COMMANDS`]. A ticket
/// whose command takes another id changes its line here. The user's alias
/// file adds to them and changes them ([`Registry::read_alias_file`]).
pub const ALIASES: &[(&str, &str)] = &[
    ("l", "line"),
    ("pl", "polyline"),
    ("c", "circle"),
    ("a", "arc"),
    ("el", "ellipse"),
    ("spl", "spline"),
    ("rec", "rectangle"),
    ("pol", "polygon"),
    ("po", "point"),
    ("xl", "xline"),
    ("h", "hatch"),
    ("t", "mtext"),
    ("dt", "text"),
    ("m", "move"),
    ("co", "copy"),
    ("ro", "rotate"),
    ("sc", "scale"),
    ("mi", "mirror"),
    ("s", "stretch"),
    ("tr", "trim"),
    ("ex", "extend"),
    ("o", "offset"),
    ("f", "fillet"),
    ("cha", "chamfer"),
    ("ar", "array"),
    ("e", "erase"),
    ("x", "explode"),
    ("br", "break"),
    ("j", "join"),
    ("len", "lengthen"),
    ("dli", "dim_linear"),
    ("dal", "dim_aligned"),
    ("dra", "dim_radius"),
    ("ddi", "dim_diameter"),
    ("dan", "dim_angular"),
    ("le", "leader"),
    ("b", "block"),
    ("i", "insert"),
    ("la", "layer"),
    ("lt", "linetype"),
    ("ma", "match_properties"),
    ("di", "distance"),
    ("z", "zoom"),
    ("p", "pan"),
    ("un", "units"),
    // The draw commands' further classic alias (mitcad#4740).
    ("do", "donut"),
    // The modify commands of mitcad#4741 without a classic alias above.
    ("al", "align"),
    ("dr", "draw_order"),
    // Texts, leaders and tables (mitcad#4744).
    ("mld", "mleader"),
    ("tb", "table"),
    ("st", "text_style"),
    ("ed", "text_edit"),
    // Gradient (mitcad#4746).
    ("gd", "gradient"),
    // Blocks (mitcad#4747).
    ("att", "attdef"),
    ("ate", "attribute_edit"),
    ("be", "block_edit"),
    ("bc", "block_close"),
    // Measure, inquiry and the clipboard (mitcad#4750).
    ("mea", "measure"),
    ("aa", "area"),
    ("li", "list"),
    ("ls", "list"),
    // The UCS icon's classic name (mitcad#4902).
    ("ucsicon", "ucs_icon"),
    // Dimensions (mitcad#4745).
    ("dor", "dim_ordinate"),
    ("dba", "dim_baseline"),
    ("dco", "dim_continue"),
    ("dar", "dim_arc"),
    ("d", "dim_style"),
    ("dst", "dim_style"),
    ("dov", "dim_override"),
    // Constraints (mitcad#4753).
    ("gcon", "geometric_constraint"),
    ("dcon", "dimensional_constraint"),
    ("delcon", "delete_constraints"),
    // Constraint display (mitcad#4753).
    ("cbar", "constraint_bar"),
    ("dcdisplay", "dynamic_constraint_display"),
    // External references (mitcad#4755).
    ("xa", "xattach"),
    ("xr", "xref"),
    // Plot (mitcad#4756): its classic alias.
    ("print", "plot"),
    // Purge (mitcad#4757).
    ("pu", "purge"),
    // mitcad#5228.
    ("set", "setvar"),
    // Boundary, Region and the region booleans (mitcad#5218).
    ("bo", "boundary"),
    ("reg", "region"),
    ("uni", "union"),
    ("su", "subtract"),
    ("in", "intersect"),
    // Raster images (mitcad#5219).
    ("iat", "imageattach"),
    ("icl", "imageclip"),
    // Edit Spline (mitcad#5220).
    ("spe", "splinedit"),
    // Edit Polyline (mitcad#5221).
    ("pe", "pedit"),
    // Write Block (mitcad#5223).
    ("w", "wblock"),
    // Clip External Reference (mitcad#5215).
    ("xc", "xclip"),
    // Named views (mitcad#5226).
    ("v", "view"),
    // Add Symbol (mitcad#6225); the app opens its quick search for it.
    ("sy", "symbol"),
];

/// The commands the command line starts, found by id, name or alias.
#[derive(Clone, Debug, Default)]
pub struct Registry {
    defs: Vec<CommandDef>,
    /// Lowercase alias → id; an alias of an id no command has yet starts
    /// nothing.
    aliases: BTreeMap<String, String>,
}

impl Registry {
    /// These commands, without aliases.
    pub fn new(defs: impl IntoIterator<Item = CommandDef>) -> Registry {
        Registry {
            defs: defs.into_iter().collect(),
            aliases: BTreeMap::new(),
        }
    }

    /// The drafting commands with the classic aliases.
    pub fn standard() -> Registry {
        let mut registry = Registry::new(COMMANDS.iter().copied());
        for (alias, id) in ALIASES {
            // A command of the list may not be there yet: its alias waits.
            // A wrong entry is the list's fault; its test finds it.
            let _ = registry.set_alias(alias, id);
        }
        registry
    }

    /// Adds an alias of a command; refused when no command has the id or
    /// the alias is another command's id, name or alias.
    pub fn add_alias(&mut self, alias: &str, id: &str) -> Result<(), String> {
        let key = alias.trim().to_lowercase();
        let Some(target) = self.defs.iter().find(|d| d.id == id).map(|d| d.id) else {
            return Err(format!("no drafting command has the id “{id}”"));
        };
        if key.is_empty() || key.contains(char::is_whitespace) {
            return Err(format!("“{alias}” cannot be typed as one word"));
        }
        if let Some(other) = self.find(&key).filter(|d| d.id != target) {
            return Err(format!("“{alias}” already starts {}", other.name));
        }
        self.aliases.insert(key, target.to_string());
        Ok(())
    }

    /// Makes an alias start the command of `id`, replacing what it started
    /// (the user's alias file over the classic ones). The command need not
    /// be there yet. Refused when the alias is not one word or is a
    /// command's id or name, or `id` is no id.
    pub fn set_alias(&mut self, alias: &str, id: &str) -> Result<(), String> {
        let key = alias.trim().to_lowercase();
        let id = id.trim().to_lowercase();
        if key.is_empty() || key.contains(char::is_whitespace) || key.starts_with('\'') {
            return Err(format!("“{}” cannot be typed as one word", alias.trim()));
        }
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!("“{id}” is not a command's id"));
        }
        if let Some(def) = self
            .defs
            .iter()
            .find(|d| d.id.to_lowercase() == key || d.name.to_lowercase() == key)
        {
            return Err(format!("“{}” is the command {}", alias.trim(), def.name));
        }
        self.aliases.insert(key, id);
        Ok(())
    }

    /// Reads the user's alias file: a line `alias, command` each (the
    /// command by its id), blank lines and lines starting `;` or `#`
    /// skipped; its aliases are added or replace the classic ones. Returns
    /// what it could not read, a line each, in words.
    pub fn read_alias_file(&mut self, text: &str) -> Vec<String> {
        let mut problems = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            let Some((alias, id)) = line.split_once(',') else {
                problems.push(format!(
                    "Line {} of the alias file is no “alias, command”.",
                    n + 1
                ));
                continue;
            };
            if let Err(why) = self.set_alias(alias, id) {
                problems.push(format!("Line {} of the alias file: {why}.", n + 1));
            }
        }
        problems
    }

    /// The aliases as an alias file: a line `alias, command` each, sorted,
    /// after a comment saying how to edit it.
    pub fn alias_file(&self) -> String {
        let mut text = String::from(
            "; MitCad drafting aliases: one \"alias, command\" a line. Lines starting\n\
             ; with ; are comments.\n",
        );
        for (alias, id) in &self.aliases {
            text.push_str(&format!("{alias}, {id}\n"));
        }
        text
    }

    /// Every command, in the order given.
    pub fn defs(&self) -> &[CommandDef] {
        &self.defs
    }

    /// The command typed: its id, its name or an alias, in any case. A
    /// dash before it (`-qselect`, mitcad#5453) asks for the command's
    /// command line steps where the app also offers a dialog for it, as
    /// the established programs type it: here every command is its steps,
    /// so the dash is passed over (an alias of its own with the dash comes
    /// first).
    pub fn find(&self, typed: &str) -> Option<&CommandDef> {
        let key = typed.trim().to_lowercase();
        if key.is_empty() {
            return None;
        }
        let named = |key: &str| {
            self.defs
                .iter()
                .find(|d| d.id.to_lowercase() == key || d.name.to_lowercase() == key)
                .or_else(|| {
                    let id = self.aliases.get(key)?;
                    self.defs.iter().find(|d| d.id == id.as_str())
                })
        };
        named(&key).or_else(|| {
            key.strip_prefix('-')
                .map(str::trim)
                .filter(|rest| !rest.is_empty() && !rest.starts_with('-'))
                .and_then(named)
        })
    }

    /// The aliases of a command, sorted.
    pub fn aliases_of(&self, id: &str) -> Vec<&str> {
        self.aliases
            .iter()
            .filter(|(_, target)| target.as_str() == id)
            .map(|(alias, _)| alias.as_str())
            .collect()
    }

    /// What the typed beginning completes to: the commands whose id, name
    /// or an alias begins with it, in the order given, each once.
    pub fn complete(&self, prefix: &str) -> Vec<&CommandDef> {
        let key = prefix.trim().to_lowercase();
        self.defs
            .iter()
            .filter(|d| {
                d.id.to_lowercase().starts_with(&key)
                    || d.name.to_lowercase().starts_with(&key)
                    || self
                        .aliases
                        .iter()
                        .any(|(alias, id)| id.as_str() == d.id && alias.starts_with(&key))
            })
            .collect()
    }
}

// Live previews (mitcad#5542): the commands that make none.

/// The commands whose steps make no live preview (mitcad#5542): those that
/// act outside the drawing or ask the app to (files read or written,
/// printing, the clipboard, the undo stack, the view), whose work is not
/// given again for every move of the pointer.
pub const NO_PREVIEW: &[&str] = &[
    // The view.
    "zoom",
    "pan",
    "view",
    // The clipboard's copies.
    "copy_clip",
    "copy_base",
    // Files read or written, and what the app opens.
    "xattach",
    "xref",
    "xopen",
    "refedit",
    "refclose",
    "imageattach",
    "pdfattach",
    "wblock",
    "recover",
    "plot",
    // The app's undo stack.
    "u",
    "undo",
    "redo",
];

impl CommandDef {
    /// Whether its steps make a live preview (mitcad#5542): every command
    /// but those of [`NO_PREVIEW`].
    pub fn previews(&self) -> bool {
        !NO_PREVIEW.contains(&self.id)
    }
}
