// SPDX-License-Identifier: MIT
//! What each query of the model API is for (mitcad#2636): a sentence or two
//! per query that an external client may run, as a command's JSON Schema
//! gives a command its purpose. The generated API reference opens a query's
//! page with it and `model_reference {"query": …}` answers it as `purpose`.
//!
//! The sentences are for users and integrators: what the query tells, in
//! words, without ticket numbers, history, file names or notes on the code
//! inside. A new query of `mitcad_model_api::classes::external_queries`
//! appends its sentence at the end; the tests below and the API reference's
//! check (`api_reference_tests.rs`) fail without one.

/// The queries' purposes, in the order of the query classification
/// (`core/model-api/src/classes.rs`); new ones at the end.
pub const QUERY_PURPOSES: &[(&str, &str)] = &[
    (
        "document",
        "Gives the state of a document: its features and timeline marker, the number of bodies, the undo and redo labels, its units, its revision and whether it has unsaved changes.",
    ),
    (
        "timeline",
        "Lists the features in timeline order with their status, errors, warnings and notices, the timeline marker and the groups, and the entries that say when components were made and copied: what the timeline shows.",
    ),
    (
        "evaluate",
        "Evaluates an expression with the document's parameters and gives its value and its text in the document's unit, without changing anything.",
    ),
    (
        "formula_help",
        "Helps write an expression: the supported functions with their arguments, the argument the cursor is in and the value of the selected part. It never changes the expression or the parameters.",
    ),
    (
        "printed_fit_parameters",
        "Lists the parameters that hold the clearances of printed fits, with their values and the features and fields that use them.",
    ),
    (
        "parameters",
        "Lists the document's parameters (user parameters, the features' model parameters and the values of driven dimensions) with their expressions, values, units and comments.",
    ),
    (
        "bodies",
        "Lists the bodies at the timeline marker with their names, components, visibility, materials and appearances; on request also their volumes, areas, bounding boxes and shape versions.",
    ),
    (
        "profiles",
        "Lists the closed regions of the sketches that features such as Extrude take as profiles, or those of one sketch.",
    ),
    (
        "autoselect_profiles",
        "Gives the groups of profiles that Autoselect in Solid mode offers for the sketch being worked on: its drawn regions and those of projected geometry.",
    ),
    (
        "sheet_state",
        "Gives the state of a sheet-metal body: its panels with their outlines, its rules, whether it is valid, and what invalidated or blocks it. Without a body it gives every sheet-metal body's state.",
    ),
    (
        "sheet_rules",
        "Gives the resolved fabrication rules of a sheet-metal rules feature, such as its thickness, or those of every rules feature.",
    ),
    (
        "feature",
        "Gives one feature: its name, type, status, errors, warnings and notices, its visibility and its definition.",
    ),
    (
        "faces",
        "Lists the faces of a body with their topological names; on request also their geometry (surface type, area, normal and more), filtered and in pages.",
    ),
    (
        "edges",
        "Lists the edges of a body with their topological names; on request also their geometry (curve type, length, radius and the faces they lie between), filtered and in pages.",
    ),
    (
        "report",
        "Gives a summary of the design in one answer: the timeline and the bodies with their properties, and in a design with components also the components and the bodies as they are placed.",
    ),
    (
        "datums",
        "Lists the construction planes, axes and points with their geometry; on request also the origin's planes and axes.",
    ),
    (
        "datum",
        "Gives the geometry of one construction plane, axis or point, or of a plane or axis of the origin.",
    ),
    (
        "properties",
        "Gives the physical properties of bodies or components: volume, area, mass, center of mass and moments of inertia, from their materials' densities or from densities given.",
    ),
    (
        "measure",
        "Measures one selection (a body's volume, a face's area, an edge's length, a point, a circle, the diameter of the hole a rim goes round, an axis or a plane) or two together: their minimum distance, offset and angle.",
    ),
    (
        "interference",
        "Finds bodies that pass through each other and their shared volume, per occurrence; with motion (a joint's range or a motion study): first contact, ranges, least clearance. Lists uncomputed pairs and accepted overlaps (grown: more than accepted); fitting threads are no interference (kind thread).",
    ),
    (
        "section",
        "Cuts bodies with a plane, without changing them, and gives the section's edges, faces, lengths and areas per body.",
    ),
    (
        "section_plane",
        "Gives what `section` gives for a section plane that may be tilted about an axis, and also that axis.",
    ),
    (
        "threads",
        "Lists the threads on the bodies (thread features and tapped holes) with their standards, sizes, diameters, pitches and the faces they are on; with `linked`, the cosmetic threads of linked bodies and library components instead.",
    ),
    (
        "sketch",
        "Gives a sketch: its plane and frame, its points, curves and texts, its constraints and dimensions, whether it is solved and its degrees of freedom.",
    ),
    (
        "components",
        "Lists the components, the root first, with their features, bodies, occurrences, links and design policies, and names the active one.",
    ),
    (
        "instances",
        "Lists the bodies as the design places them: each body once for every occurrence that places it, with its occurrence path and transform.",
    ),
    (
        "dependents",
        "Lists the features that refer to a feature, directly or through others: what deleting it with its dependents deletes too. In cam, the setups, operations and nests that pick any of them: they stay, without it.",
    ),
    (
        "can_reorder",
        "Tells whether a feature can move to a place in the timeline, and why not when it cannot.",
    ),
    (
        "named_views",
        "Lists the document's named views with their cameras.",
    ),
    (
        "recompute_times",
        "Lists how long each feature the last recompute evaluated took, in timeline order, and their sum.",
    ),
    (
        "thread_sizes",
        "Lists the thread sizes of every thread standard, or of one, with their diameters and pitches.",
    ),
    (
        "cache",
        "Gives the statistics of the recompute cache: its memory use, its hits and misses per feature, and on request what its store on disk holds.",
    ),
    (
        "changes_since_saved",
        "Lists the changes made since the document was last saved, as the labels of their undo steps, or tells that they are not known.",
    ),
    (
        "analyses",
        "Lists the analyses kept in the design, such as section analyses, with their definitions, their visibility and where their planes are at the timeline marker.",
    ),
    (
        "appearances",
        "Lists the appearances of the library and of the document with their parameters.",
    ),
    (
        "appearance_image",
        "Gives an image of an appearance's texture set, such as its base color map, as base64 data.",
    ),
    (
        "render_settings",
        "Gives the document's render settings, every section and field.",
    ),
    (
        "joints",
        "Lists the joints and as-built joints in timeline order with their types, the occurrences they join, their motions, limits and positions and their state.",
    ),
    (
        "joint_dof",
        "Tells how an occurrence can move in its parent component: whether it is grounded, which occurrences move with it, and its remaining degrees of freedom and motions.",
    ),
    (
        "joint_drag",
        "Tells where the occurrences would move, and the joints' values, if an occurrence were dragged from a point to a target or toward the pointer's ray, without moving anything.",
    ),
    (
        "joint_frame",
        "Gives the frame a joint origin on some geometry gives at the timeline marker, in a component's coordinates: where a joint on that geometry would sit.",
    ),
    (
        "configurations",
        "Gives the design's configuration table with its options, rows and rules; given rules are checked against it without changing anything.",
    ),
    (
        "library_parts",
        "Lists the components inserted from component libraries with their library records, versions and occurrences.",
    ),
    (
        "parts_list",
        "Lists the components with their designations, quantities and library details: the rows of the Parts List.",
    ),
    (
        "constraint_row",
        "Tells what kinds of geometry two references are, which assembly constraint types fit them, the likeliest first, and their current offset, angle and twist.",
    ),
    (
        "move_to_component",
        "Tells what moving features into a component would do (the component, the bodies it would get and whether the design becomes a hybrid assembly), without changing anything.",
    ),
    (
        "feature_references",
        "Lists the features a feature definition refers to and the components they are in.",
    ),
    (
        "profile",
        "Gives the region a profile reference means now, also after its sketch changed, with the current keys of every region it means.",
    ),
    (
        "flat_pattern",
        "Gives the flat pattern of a sheet-metal body: every bend developed while the fixed panel stays, with its outlines and bend lines in the fixed panel's coordinates.",
    ),
    (
        "flat_point",
        "Maps a position on a sheet-metal body's flat pattern to the body, or a point of the body to the flat pattern, with the material depth from the front surface.",
    ),
    (
        "sheet_reference",
        "Tells what a picked face or edge of a sheet-metal body stands for: the panel, bend or wall and the boundary it belongs to.",
    ),
    (
        "sheet_seam",
        "Gives the two boundaries of the seam two panels of a sheet-metal body share, the stationary one first.",
    ),
    (
        "sheet_bodies",
        "Lists the sheet-metal bodies at the timeline marker with their rules, thickness, bend radius, panels and bends, and the state of their flat patterns.",
    ),
    (
        "sheet_corner_edges",
        "Gives the thickness edge that each stored corner of a sheet-metal corner round or chamfer lies on in the body at the timeline marker.",
    ),
    (
        "policy",
        "Gives a component's design policy, its settings and preset, and for each setting the items that break it; it can report as if another policy were set.",
    ),
    (
        "policies",
        "Lists the design policy of every component and how many items break each.",
    ),
    (
        "sketch_supports",
        "Tells which components' faces and planes a component's next sketch may not be attached to under the design policies, and why.",
    ),
    (
        "reparent_occurrence",
        "Tells what moving an occurrence to another parent would do (the occurrences that move with it and the joints and groups that hold them), without changing anything.",
    ),
    (
        "plane_geometry",
        "Lists the edges and vertices of the visible bodies that lie in a sketch's plane, in sketch coordinates: what the sketch tools snap to and pick.",
    ),
    (
        "tangent_chains",
        "Lists the tangent chains of a body's edges at the timeline marker: what a pick takes with Tangent Chain on.",
    ),
    (
        "thread_chamfer",
        "Gives the default end chamfer of a thread size.",
    ),
    (
        "build_preview",
        "Tells what placing a BUILD part, a panel or a connection would make (its frame, length and ends), without changing anything.",
    ),
    (
        "build_parts",
        "Lists the BUILD components with their roles, sources, designations, suppliers, lengths and ends.",
    ),
    (
        "build_junctions",
        "Lists where BUILD parts meet: each junction's kind, the ends that meet there and what connects them.",
    ),
    (
        "build_cut_list",
        "Gives the cut list of the BUILD parts: identical pieces grouped with their lengths, ends and quantities, with the saw's kerf taken into account.",
    ),
    (
        "build_end_meets",
        "Lists the ends of the BUILD profiles cut to length and what each end meets.",
    ),
    (
        "build_host",
        "Gives the BUILD host: the component new BUILD parts go into.",
    ),
    (
        "library_usage",
        "Lists the library components the design uses, with their libraries and how many times each is placed.",
    ),
    (
        "motion_studies",
        "Lists the motion studies with their steps and keys.",
    ),
    (
        "study_values",
        "Gives the joints' values at a step of a motion study.",
    ),
    (
        "contact_sets",
        "Lists the contact sets with their occurrences and whether each is suppressed.",
    ),
    (
        "contact_check",
        "Lists the pairs of bodies in the active contact sets that pass through each other at the timeline marker.",
    ),
    (
        "motion_link_offset",
        "Gives the offset a motion link between two joints would take as built.",
    ),
    (
        "transfer_bodies",
        "Tells where bodies can be transferred to: every placed component by its occurrence path, and why a component cannot take them.",
    ),
    (
        "gear_values",
        "Gives a gear's derived values (module, pitch, diameters and more) from a gear feature or a definition.",
    ),
    (
        "gear_link",
        "Gives the motion link command that links a gear to its mate, or the reason it cannot.",
    ),
    (
        "property_sets",
        "Gives the properties of a body, an occurrence or a component at each level, the most specific first; on request also their computed values.",
    ),
    (
        "property_types",
        "Lists the property types, the standard ones and the design's, with their base types, units, defaults and uses.",
    ),
    (
        "property_search",
        "Finds the components, occurrences and bodies whose properties match a key, or a key with a comparison such as `Mass > 10 kg`.",
    ),
    (
        "mount_frames",
        "Lists the mount frames of a component and of the components placed in it, at the timeline marker.",
    ),
    (
        "pulley_values",
        "Gives a pulley's derived values (pitch diameter, toothed width and more) from a pulley feature or a definition, and the belt lengths that fit.",
    ),
    (
        "bearing_values",
        "Gives a printable bearing's derived values (bore, outside diameter, width and its rolling elements) from a bearing feature or a definition.",
    ),
    (
        "bearing_sizes",
        "Lists the printable bearing sizes, or those that fit a shaft or a hole of a diameter with a clearance.",
    ),
    (
        "seat_frame",
        "Gives where a seat on a shaft puts the seated item at the timeline marker: its origin and axis in the component's coordinates.",
    ),
    (
        "print_overhangs",
        "Finds the faces of bodies that overhang more than an angle in a print direction, with their areas and triangles.",
    ),
    (
        "print_thickness",
        "Finds where bodies are thinner than a minimum wall thickness for printing, and the thinnest place of each body.",
    ),
    (
        "print_estimate",
        "Estimates what printing bodies takes: volumes, filament length and mass, and cost.",
    ),
    (
        "materials",
        "Lists the materials: the built-in ones the design does not replace, then the design's own, with their fields.",
    ),
    (
        "body_material",
        "Gives the material of a body where an occurrence places it, and where it comes from: the body, its component's default or the print material.",
    ),
    (
        "material_conflicts",
        "Lists the bodies whose appearance was set by hand and would change with a material.",
    ),
    (
        "print_keys",
        "Lists the keys of the printer, process and filament settings in display order, with their names and kinds.",
    ),
    (
        "print_profiles",
        "Lists the design's print profiles with their fields and the owners that chose each.",
    ),
    (
        "print_settings",
        "Gives the print settings that apply to a body, an occurrence or a component, level by level, the nearest first, and the printer, process and filament that result.",
    ),
    (
        "build_volume",
        "Gives the build volume of the root's printer: its bed outline, excluded areas and height.",
    ),
    (
        "place_frame",
        "Gives where a placement puts an item at the timeline marker: its origin and axes.",
    ),
    (
        "gear_pair",
        "Designs a pair of gears for a ratio between two placements (their teeth, module and center distance), without changing anything.",
    ),
    (
        "belt_drive",
        "Designs a belt drive for a ratio between two placements (the pulleys' teeth, the center distance and the belt lengths that fit), without changing anything.",
    ),
    (
        "belt_check",
        "Checks a belt for two pulleys already made: the center distance from their axes and the belt lengths that fit.",
    ),
    (
        "measurements",
        "Lists the measurements kept in the design with their definitions and their values measured at the timeline marker.",
    ),
    (
        "annotations",
        "Lists the annotations kept in the design with their definitions and their values measured at the timeline marker, as `measurements` does.",
    ),
    (
        "geometric_characteristics",
        "Lists the geometric characteristics a feature control frame can state, such as flatness and position, with their symbols.",
    ),
    (
        "next_datum_letter",
        "Gives the letter a new datum label takes.",
    ),
    (
        "parameters_csv",
        "Gives the parameters as a CSV table: all of them, or only those of the kinds asked for, such as the user parameters.",
    ),
    (
        "parameters_csv_preview",
        "Tells what importing a CSV table of parameters would do, without changing anything.",
    ),
    (
        "purge_volumes",
        "Gives the purge volumes between the materials of bodies printed together, with the values each material uses.",
    ),
    (
        "purge_defaults",
        "Gives the purge volumes that a material of a color takes when it has none of its own.",
    ),
    (
        "drawings",
        "Lists the design's drawings with their components and sheets.",
    ),
    (
        "drawing",
        "Gives a drawing: its sheets with their views, annotations and title block, and on request the views' drawn geometry.",
    ),
    (
        "drawing_pick",
        "Tells what a click at a place on a drawing sheet picks: a point, a line, a circle or a dimension of a view.",
    ),
    (
        "drawing_hatch",
        "Tells which body a point on a section view falls on and how the sheet hatches it: its own and its component's choices and whether it is cut.",
    ),
    (
        "sketch_fragment",
        "Copies sketch geometry: the chosen curves, points and texts with what holds them, ready to paste into a sketch.",
    ),
    (
        "sketch_blocks",
        "Lists the sketch blocks with their instances, the blocks they hold and an outline for a preview.",
    ),
    (
        "image_references",
        "Lists the image references with their planes, placements, sizes and files.",
    ),
    (
        "image_reference_image",
        "Gives the image file of an image reference as base64 data.",
    ),
    (
        "image_reference_outline",
        "Tells where an image with a number of pixels would lie on a plane with a placement: its corners, for a preview.",
    ),
    (
        "configure",
        "Tells what choosing configuration options would give (each option's value and allowed values, the matching row, the problems and the rules' warnings), without changing anything: of the design, of an inserted component, or of a library's component before it is inserted.",
    ),
    (
        "check_rules",
        "Goes through the combinations of the configuration options and reports the values the rules never allow, the rules that never apply and the combinations left without a value.",
    ),
    (
        "tables",
        "Lists the design's tables with their columns and rows, the parameters that use them and their problems.",
    ),
    ("table_csv", "Gives a table as CSV."),
    (
        "table_csv_preview",
        "Tells what importing CSV into a table would do, without changing anything.",
    ),
    (
        "cut_sheet",
        "Gives a cut sheet: the parts laid out on it with their counts and outlines, and its warnings.",
    ),
    (
        "annotation_text_height",
        "Gives the text height of annotations: the one set, the one in use and the automatic one, with the series of heights to choose from.",
    ),
    (
        "hole_sizes",
        "Lists the clearance holes and recesses for screw sizes, or for one size or thread.",
    ),
    (
        "feature_inputs",
        "Gives the edges and faces a feature picked, as they were at its last build, as polylines and meshes for the view.",
    ),
    (
        "configuration_rows_csv",
        "Gives the rows of a closed configuration table as CSV.",
    ),
    (
        "configuration_rows_csv_preview",
        "Tells what importing CSV rows into a closed configuration table would do, without changing anything.",
    ),
    (
        "make_differences",
        "Lists the bodies whose material or print settings differ from their component's.",
    ),
    (
        "save_component_as_design",
        "Tells whether a component can be saved as a design of its own, what it refers to, and why it cannot when it cannot.",
    ),
    (
        "center_of_mass",
        "Gives the center of mass, mass and volume of the design's bodies, and how many of them have no material.",
    ),
    (
        "design_properties",
        "Gives the design's component name, its summary properties, such as its title, author and keywords, and its statistics, such as when it was created and last saved and how long it has been open and worked on.",
    ),
    (
        "comments",
        "Lists the comments, or those with a status or on a target, with their targets and places.",
    ),
    (
        "comment_attachment",
        "Gives an image attached to a comment, as base64 data.",
    ),
    (
        "drawing_snap",
        "Tells where a drawing annotation being placed or dragged, a view being dragged, or a point clicked or dragged on the sheet would snap (to the spacing of the dimensions beside it, or to the drawing's grid while its Snap to Grid is on), without changing anything.",
    ),
    (
        "print_plates",
        "Lists the print plates with their items, values, nozzle assignments and the bodies they print, and the bodies on no plate.",
    ),
    (
        "plate_layout",
        "Gives where the pieces of a print plate lie on its bed.",
    ),
    (
        "material_units",
        "Gives the units material properties are shown in: metric or imperial, and the temperature unit.",
    ),
    (
        "material_dataset",
        "Searches the built-in dataset of typical material properties and gives the matches with the dataset's license and source.",
    ),
    (
        "export_materials",
        "Gives materials as JSON or CSV for saving to a file.",
    ),
    (
        "drawing_corners",
        "Lists the points a click picks on the views of a drawing sheet: the ends of their edges.",
    ),
    (
        "feature_curves",
        "Lists the curves of the Intersection Curve features before the timeline marker, as polylines.",
    ),
    (
        "sketch_loop",
        "Gives the closed loop of a sketch that a curve belongs to.",
    ),
    (
        "sketch3d",
        "Gives a 3D sketch: its support, frame, points and curves, and on request a path through its curves.",
    ),
    (
        "design_review",
        "Reviews the design against modeling and printing rules and lists the findings with their levels, messages and advice.",
    ),
    (
        "print_min_gap",
        "Finds the pairs of bodies printed in place that are closer than a gap and could fuse, with their closest points.",
    ),
    (
        "filament_changes",
        "Gives the filament changes at print heights of a print plate or of the design.",
    ),
    (
        "plane_geometry_key",
        "Gives a key that changes whenever what `plane_geometry` reads for a sketch changes, so that an earlier answer can be reused while the key stays.",
    ),
    (
        "filament_change_preview",
        "Gives the colored bands that the filament changes paint on the printed bodies, as the view draws them while the changes are edited.",
    ),
    (
        "joint_poses",
        "Tells where the occurrences a joint moves are at given values of one of its motions: the frames of an animation.",
    ),
    (
        "flex",
        "Gives a Flex item's route: its item, nodes, length, smallest bend, polyline and on request its frames, and the problems found.",
    ),
    (
        "flex_items",
        "Lists the Flex items before the timeline marker with their bodies, lengths and the parameters that hold the lengths.",
    ),
    (
        "end_ports",
        "Lists the end ports that a Pipe or a Flex item can connect to: those of a feature, of a body or of the whole design.",
    ),
    (
        "flex_hang",
        "Gives the Flex item that hangs under gravity, or nothing when none does.",
    ),
    (
        "gravity",
        "Gives the design's gravity direction, where it comes from and which Flex item hangs.",
    ),
    (
        "cam_setups",
        "Lists the CAM setups with their operations, work coordinates and stock.",
    ),
    ("cam_operations", "Lists the operations of a CAM setup."),
    (
        "cam_toolpaths",
        "Gives the toolpaths of a CAM setup's operations: their moves (or only how many there are), tools, spindle speeds and cut lengths.",
    ),
    (
        "cam_post",
        "Gives the G-code of a CAM setup in a machine's dialect and units.",
    ),
    (
        "cam_post_split",
        "Plans one program per tool for a milling setup: each file's operations and the order the files run in.",
    ),
    (
        "cam_machines",
        "Lists the CAM machines with their tools and the setups that use them.",
    ),
    (
        "cam_dialects",
        "Lists the G-code dialects a CAM setup can be posted in.",
    ),
    (
        "cam_simulate",
        "Simulates cutting a CAM setup's stock and gives the material left, the volume removed and the rapid moves that cut.",
    ),
    (
        "parameter_range",
        "Tries a parameter at several values on a copy of the design and tells how the bodies and features change at each value, without changing the design.",
    ),
    (
        "form_cage",
        "Gives a Form's control cage: its vertices, edges, faces and creases, as an editor draws and picks them.",
    ),
    (
        "form_limit",
        "Gives the limit surface of a Form's control cage as a triangle mesh, for a quick preview.",
    ),
    (
        "library_source",
        "Gives the design file of a library source as the design keeps it, at the version its components are pinned to.",
    ),
    (
        "sketch_surface",
        "Gives a sketch's points on the face it lies on, front and back, for the view and the pointer.",
    ),
    (
        "joint_holder",
        "Tells which component holds a set of picks for a joint, and how it relates to the active component.",
    ),
    (
        "face_run",
        "Tells how a face's walls continue and whether the face is a feature's moving end, for Press Pull.",
    ),
    (
        "sheet_flange_corners",
        "Gives the corners a flange on several edges of a sheet-metal body would have, for choosing a miter per corner.",
    ),
    (
        "assembly_path",
        "Checks the way a body goes into place: it is slid along a direction or turned about an axis past other bodies, and the answer gives the first position where it runs into one of them.",
    ),
    (
        "sheet_metal_list",
        "Lists every sheet-metal body the design places with its quantity, thickness, material and developed size: the rows of the Sheet Metal list.",
    ),
    (
        "sheet_process",
        "Gives the sheet-metal process profile of a component and the commands that profile offers.",
    ),
    (
        "mesh_stats",
        "Gives the counts of a mesh body (vertices, triangles, open and non-manifold edges and holes), its area and whether it is closed.",
    ),
    (
        "print_job",
        "Tells what a print job would send for bodies and a slicer (their materials, plates and settings), before it is sent.",
    ),
    (
        "boundary_regions",
        "Lists the closed regions that tool bodies and planes enclose at the timeline marker and places points among them, for Boundary Fill.",
    ),
    (
        "parameter_groups",
        "Lists the groups of user parameters with their parameters, a parent before its subgroups.",
    ),
    (
        "draft_analysis",
        "Analyzes the draft angles of the faces of bodies for a pull direction and gives the areas with too little draft.",
    ),
    (
        "draft_silhouette",
        "Gives the silhouette curve feature that the bodies and the pull direction of a draft analysis start, or why there is none.",
    ),
    (
        "selection_sets",
        "Lists the selection sets with their members.",
    ),
    (
        "print_service_check",
        "Tells which bodies may be sent to a print service: a body placed by a library component whose license forbids printing is not printable, and the answer says why.",
    ),
    (
        "point_clouds",
        "Lists the point clouds with their placements, point counts and bounds.",
    ),
    (
        "point_cloud_points",
        "Gives the points of a point cloud as base64 data, with their transform into the design and their colors.",
    ),
    (
        "point_cloud_deviation",
        "Gives the statistics of how far a point cloud lies from the bodies.",
    ),
    (
        "decals",
        "Lists the decals with their faces, placements, sizes and files.",
    ),
    (
        "decal_image",
        "Gives the image file of a decal as base64 data.",
    ),
    (
        "decal_outline",
        "Tells where a decal of a size would lie on a face with a placement, for a preview.",
    ),
    (
        "build_end_caps",
        "Lists the end caps of the BUILD profiles; with ends and a thickness it also previews new caps without changing the design.",
    ),
    (
        "build_piping_choices",
        "Tells which piping components of the libraries fit the choices and the picked end, with sizes, depth and angle steps.",
    ),
    (
        "build_piping_ends",
        "Lists the pipe ends of the design, each with its place, joint, size and whether something is joined to it.",
    ),
    (
        "build_piping_cells",
        "Lists the placed piping components with the features each one's timeline cell holds: its joint, bound length, welds, fasteners and its component's own.",
    ),
    (
        "build_piping_part",
        "Gives a placed piping component's choices, angle, depth and length, as an edit starts from them.",
    ),
    (
        "build_frame_plates",
        "Lists the base plates, end plates, splice plates and gussets of the frames with their fields; with input it also previews new ones without changing the design.",
    ),
    (
        "build_trims",
        "Lists the ends of BUILD profiles trimmed to a face; with to and members it also previews trimming more without changing the design.",
    ),
    (
        "build_frame_welds",
        "Tells which welds a frame would get at once, which joints are welded or bolted already and which cannot be welded and why.",
    ),
    (
        "cope_template",
        "Unrolls the outside of a coped tube end flat: the outline of a template to wrap round the tube, in mm.",
    ),
    (
        "build_clashes",
        "Lists the nuts, screws and washers of the slot connectors that touch each other, their connector or other fasteners, with how far they overlap in mm.",
    ),
    (
        "explode_views",
        "Lists the exploded views with their steps and the occurrences each step moves.",
    ),
    (
        "explode_view",
        "Gives an exploded view at a time of its animation: how far each step has gone and on request where the bodies are.",
    ),
    (
        "point_cloud_alignment",
        "Tells where aligning a point cloud would move it, without moving it.",
    ),
    (
        "cam_tool_shape",
        "Gives a CAM tool as it would be kept, with the outlines of a turning tool's insert and holder, or a milling tool's outline and its holder of the holder library.",
    ),
    (
        "cam_lathe_code",
        "Reads the holder's or insert's code of a grooving, parting or threading tool (MGEHR 2020-3, 16ER AG60): width, size, hand, inside or outside, thread angle. Null when it is no such code.",
    ),
    (
        "cam_tool_bodies",
        "Gives what the simulation draws for each operation's tool of a setup: a milling tool's revolved outline with its holder or the spindle nose, a turning tool's insert and holder outlines with their thickness.",
    ),
    (
        "cam_fixtures",
        "Gives the fixtures of a CAM setup (the bodies that hold the stock: a vise, clamps, a plate), each with its name and its mesh in the design's coordinates, as the simulation draws them.",
    ),
    (
        "cam_table",
        "Gives the table of a CAM setup's machine (T-slot table, grid plate with named holes, or a flat bed) in the setup's work coordinates, as the simulation draws it: at its known position on the machine, otherwise centered under the stock.",
    ),
    (
        "cam_holders",
        "Lists the tool holders of the holder library (spindle tapers BT30, BT40, BT50, TTS with ER, DC16 and drill chuck noses) with their revolved outlines, or gives the holder a name such as BT40-ER32-70 makes; also the holders of the user's own saved from bodies.",
    ),
    (
        "cam_holder_from_body",
        "Gives the tool holder a body would save as: modeled with its axis on Z, the gauge line on the XY plane and the holder down along -Z; its outline, gauge length and diameter.",
    ),
    (
        "min_radius_analysis",
        "Finds the faces of bodies whose radius of curvature is smaller than a limit, such as places a cutter cannot reach.",
    ),
    (
        "construction_sets",
        "Lists the construction sets with their members and which one is active.",
    ),
    (
        "minimum_distance",
        "Gives the minimum distance between two selections, where it is and whether it keeps a clearance.",
    ),
    (
        "edge_continuity",
        "Measures the continuity across edges of bodies (gaps, tangent angles and changes of curvature) at samples along each edge.",
    ),
    (
        "surface_analysis",
        "Gives a surface quality analysis of the faces of bodies, such as zebra stripes or curvature, as colored meshes for the view and its numbers.",
    ),
    (
        "curvature_comb",
        "Gives the curvature combs of curves and edges: their teeth for drawing them, each curve's tightest bend and smallest radius, the portions under a radius limit, and the radius at a picked place.",
    ),
    (
        "cut_sheet_cutting",
        "Gives the cutting paths of a cut sheet for a plasma torch: each part's loops moved by half the kerf, in the order they are cut.",
    ),
    (
        "gear_drive_values",
        "Gives the derived values of a gear drive, such as a planetary set's ring teeth, center distance and ratios.",
    ),
    (
        "gear_drive",
        "Gives the gear drive a component belongs to: its definition, what it made and its values.",
    ),
    (
        "form",
        "Gives a form: the published parameters as fields in sections by group, with labels, help, widgets, allowed values, whether each is shown, the rows and the problems; of the design (also with values to try), of an inserted component in its values, or of a library's component before it is inserted.",
    ),
    (
        "mount_preview",
        "Shows a component before it is inserted: its name and mount frames and, with a mount, where the placement would put it and the joint it would make, or why it is refused. Nothing changes.",
    ),
    (
        "installed_libraries",
        "Lists the component libraries on this computer, each at its newest version, with its component counts by category; with a search, a library or a category the components in pages, with options and rows on request: what insert_component's library and a Build command's part name. Nothing is fetched.",
    ),
    (
        "accessibility_analysis",
        "Analyzes which faces of bodies a tool reaches from a direction or a plane, with the rest of the design in the way and an optional tool radius, and gives each face as accessible, partly accessible or not accessible with the areas.",
    ),
    (
        "thickness_analysis",
        "Gives the wall thickness behind every face of bodies, as colored pieces for the view, the thinnest and the thickest wall, and the walls under a minimum and over a maximum.",
    ),
    (
        "midsurface_patches",
        "Gives a Midsurface's patches: their faces, the wall's faces on either side and the wall's thickness (mean, least and greatest).",
    ),
    (
        "welds",
        "Lists the design's welds with their kind, parts, size, side and process, their joint edges and welds, and their total length, filler volume and mass, with the totals of the welds that are built.",
    ),
    (
        "cam_height_of",
        "Gives the work Z of a vertex, point, level edge or flat level face in a CAM setup's work coordinates, for an operation's heights, or why it is not level.",
    ),
    (
        "cam_setup_work",
        "Gives the work zero, axes, stock and stock material a new or edited CAM setup would have with the fields given, and where its toolpath patterns' copies would be, or why those fields would be refused or could not be machined, without changing the design.",
    ),
    (
        "cam_points_path",
        "Gives the contour a lathe setup's points profile rows make, in work coordinates, or why the rows cannot make one, without changing the design.",
    ),
    (
        "cam_hole_plan",
        "Gives Make Hole Operations' plan for a milling setup: its holes in groups within the asked diameters, each with the drill picked for it (a tapped group its tap drill) and the operations that drill them, one Spot then one Drill a group, ready to add, without changing the design.",
    ),
    (
        "cam_holes",
        "Lists the holes and bosses of a milling setup's bodies along its Z: their faces, centers, diameters, tops, bottoms and steps, whether through, partial, countersunk or open from the setup's side, and the groups of alike holes; with a drilling, the holes it picks and its Hole Selection adds.",
    ),
    (
        "cam_auto_bottom",
        "Gives the depth a milling contour or drilling operation cuts to with its Bottom left empty, and where that depth comes from, before the operation is added or changed.",
    ),
    (
        "simulation_studies",
        "Lists the design's simulation studies with their bodies, materials, supports, loads, load cases and mesh and solver settings.",
    ),
    (
        "simulation_check",
        "Tells whether a simulation study can be solved, and what keeps it from being solved in words: a body that is gone, a material without the values the analysis needs, a face no body has, no supports or no loads.",
    ),
    (
        "simulation_results",
        "Gives a solved study's results: the mesh and its checks, the solver, each load case's largest displacement and stress, lowest safety factor and reactions, and the values at a point. Each kind of study adds its own numbers and curves.",
    ),
    (
        "simulation_field",
        "Gives the outside of a solved study's mesh colored by a result (a stress, a temperature, the flow's speed or pressure), with the lowest and highest values, the probes labeled and, when asked, a section; a study solved over time at a chosen time.",
    ),
    (
        "board_options",
        "Gives the options a circuit board linked from its board file is read with: which holes are drilled, whether its copper and silkscreen are bodies, whether stand-ins come in for footprints without a model and parts left out of the bill of materials with theirs, and the file it follows.",
    ),
    (
        "cam_thread_standard",
        "Gives a standard thread's numbers for lathe threading, outside or in a bore: its form, pitch, diameters at both ends and the depth the toolpath takes, without changing the design.",
    ),
    (
        "cam_turn_face",
        "Gives where a face picked for lathe threading lies in a lathe setup's work coordinates: its start and end along the axis and its diameter, without changing the design.",
    ),
    (
        "cam_operation_auto",
        "Gives the values a new or edited milling operation takes for its empty fields, such as its heights, bottom, step down, feeds and stepover, with where each comes from, without changing the design.",
    ),
    (
        "cam_cutting_calculate",
        "Gives conservative starting speeds and feeds from the speeds and feeds calculator: a tool's spindle speed, feed and plunge feed for a work material on a machine, or an operation's speeds, stepover and step down for its kind of cut, with the reasons in words, without changing the design.",
    ),
    (
        "cam_playback",
        "Gives the stock of a milling setup's program at any place (moves cut and the share of the next), forwards or backwards, from a session the model keeps: a new session's grid, stock, part and findings, then only the heights changed since the last answer, without changing the design.",
    ),
    (
        "cam_setup_sheet",
        "Gives a setup's sheet for the operator as one HTML page to print, in the setup's program units: the parts, the setup's facts, the design's version, the program's code, the tools in load order, the operations with speeds, feeds, depths and notes, and the pattern copies, without changing the design.",
    ),
    (
        "cam_setup_sheet_labels",
        "Lists the setup sheet's words in English, for translating them into the labels of a setup sheet, without changing the design.",
    ),
    (
        "cam_sanity_check",
        "Checks a setup before its program is posted, as flags and one HTML page: toolpaths out of date or failed, unsuitable coolants, plunges into solid stock, stock left above the part, loose pieces, heights and pictures; also compares the reviewed program with the saved file. Nothing changes.",
    ),
    (
        "cam_timeline",
        "Gives a milling setup's program as a timeline: every move's start time and duration in seconds, kind, feed and end point, the tool changes, retracts and spindle spin-up between operations, and the time per operation and per tool, without changing the design.",
    ),
    (
        "cam_my_post_template",
        "Gives a post of your own to start from: a built-in dialect copied as it writes today, with an id the design does not use, the plain post `generic` that is no controller's own, or one of the design's posts of your own.",
    ),
    (
        "cam_my_post_export",
        "Gives the text of a post file of one of the design's posts of your own, to share it, without changing the design.",
    ),
    (
        "image_reference_trace",
        "Tells which lines, arcs, circles and splines tracing an image reference into a sketch would make, and the traced paths, without changing anything.",
    ),
    // Machines and Tools' tool tables (mitcad#2839).
    (
        "cam_tool_uses",
        "Lists the CAM operations that cut with a machine's tools, with the tool number each uses, and the numbers they use that no tool of the machine has.",
    ),
    (
        "cam_tools_place",
        "Gives a CAM machine with tools added as they would be, each keeping its number when free or taking the next free one, and the tools the machine cannot take with the reasons, without changing the design.",
    ),
    (
        "cam_tools_export",
        "Gives the text of a file of a CAM machine's tools: a CSV or tab-separated table in millimeters, a MitCad tools file, or the machine file with its tools.",
    ),
    // Purchased items of a design (mitcad#2913).
    (
        "purchased_items",
        "Lists the purchased items of the design, or of a component inserted with options, with the quantity and length their parameters give or why they give none.",
    ),
    // A Contour's outlines and their arrows (mitcad#3018).
    (
        "cam_contour_outlines",
        "Gives a new or edited 2D Contour's outlines, numbered as its flipped outlines count them, each closed one with an arrow halfway along it pointing to the side of the line the tool runs on and whether it is flipped from the operation's Side, without changing the design.",
    ),
    // Select Chain of a contour's picks (mitcad#3013).
    (
        "cam_edge_chain",
        "Gives the loop of edges round the face beside an edge that is level with a CAM setup's work plane, in order from the edge: the whole outline one picked edge stands for.",
    ),
    (
        "cam_edge_path",
        "Gives the edges of a body between the ones picked for a CAM operation: the shortest way along its edges to one more edge, or the ways that close the picked ones into an outline.",
    ),
    (
        "kerf_cuts",
        "Gives a Kerf Cuts feature's kerf layout, or the previewed one's: the number of kerfs, their width, spacing and centers along the board, the wood between them, how open they stay at the target, the bend's radii, angle and arc, the board's thickness, length and cut depth, and a slanted kerf's helix.",
    ),
    (
        "bend_board",
        "Gives a Bend Board feature's bend, or the previewed one's: for each Kerf Cuts it bends the Amount, the angle turned of its target, its hinges and their angle, how open its kerfs are at the face and the radius reached, the hinges along the board and the axis they turn about.",
    ),
    (
        "board_states",
        "Lists the boards a Bend Board bent: each one's body, whether it is flat or bent at the timeline marker, and its last switch between the two.",
    ),
    // Blend Curve's picks (mitcad#3116).
    (
        "sketch_curve_ends",
        "Gives where a curve of a sketch or a 3D sketch starts and ends in space, as a Blend Curve takes its ends.",
    ),
    // Show Surrounding Bodies (mitcad#3114).
    (
        "surrounding_bodies",
        "Lists the bodies placed within a distance (1 mm by default) of one body where its occurrence places it, measured exactly between the placed shapes, touching ones included, each with whether it is shown and its distance.",
    ),
    // Bend tables as an unfold method (mitcad#3122).
    (
        "sheet_bend_table",
        "Lists the bend tables MitCad ships, and gives the rows and CSV text of the bend table of sheet rules, of an allowance as the rules take it, or of a shipped table.",
    ),
    (
        "check_geometry",
        "Checks bodies for defects before stitching, shelling or booleans: openings, gaps between free edges, non-manifold edges and vertices, small or collapsed edges and faces, crossing or turned faces and invalid geometry, each with where it is. Nothing changes.",
    ),
    // Where Used of a parameter (mitcad#3112).
    (
        "parameter_uses",
        "Lists every use of a parameter in the design: the dimensions and feature fields that refer to it directly or through other parameters' formulas, those formulas and its other stored uses, or the parameters an expression refers to.",
    ),
    // Show Mesh and a simulation study's report (mitcad#3352).
    (
        "simulation_mesh",
        "Gives the outside of a solved study's mesh colored by the quality of its elements, with the element edges and the worst elements, for showing the mesh on the bodies.",
    ),
    (
        "simulation_report",
        "Gives a simulation study's report as an HTML page: its bodies, materials, supports, loads, contacts and mesh, and its results with reactions, probes and the convergence history.",
    ),
    // A thread size's undercut (mitcad#3137).
    (
        "thread_undercut",
        "Gives the standard thread undercut of a metric thread size from the public tables: its width, bottom diameter, corner radius and transition angle, on a shaft or in a tapped hole.",
    ),
    // The bend table in the bends' order (mitcad#3124).
    (
        "bend_table",
        "Gives a sheet-metal body's bend table as the bend table export writes it, without writing a file: one row per piece of each bend line on its Flat Pattern, in the order the bends are made in, with the bend's number, direction, angle, inside radius, K factor, allowance and the line's ends.",
    ),
    // The decimals of masses, areas and volumes (mitcad#3189).
    (
        "physical_decimals",
        "Gives how many decimals the design shows masses, areas and volumes with in Physical Properties and drawing title blocks, or null for the automatic texts.",
    ),
    // The sheet a Contour Roll would join (mitcad#3216).
    (
        "contour_roll_join",
        "Gives the sheet-metal body a Contour Roll would join when its profile is the given sketch curves: one line along a free straight edge of a flat face of that sheet, from one end of the edge to the other. Nothing changes.",
    ),
    // A mesh body's triangles (mitcad#3366).
    (
        "mesh_triangles",
        "Gives triangles of a mesh body with their corners: those with the numbers asked for, or the one nearest a point and how far the point lies from it, numbered as Remove Region takes them.",
    ),
    // The parameters by model location (mitcad#3255).
    (
        "parameter_locations",
        "Lists every parameter's direct uses with the model paths of each dimension and field use: the sketch, feature, body and component placements from child to parent, then the formulas and other uses. Nothing changes.",
    ),
    // What a Material pick would change (mitcad#3365).
    (
        "material_targets",
        "Lists the bodies a component owns (hidden ones too) or the bodies given, with each one's material, its binding and, for a linked design's body, what the source gives and any override; says whether they agree and whether linked materials are edited in their source. Nothing changes.",
    ),
    // Terrain Volume of a point cloud's ground (mitcad#3363).
    (
        "terrain_volume",
        "Measures the volumes of a point cloud's ground above and below a datum elevation inside a boundary, from every point the cloud keeps collected into a height grid of the given cell, with the area measured. Nothing changes.",
    ),
    // Property forms (mitcad#3247).
    (
        "property_forms",
        "Lists the design's property forms with their fields in order, and the text of a forms file with them that another design reads with import_property_forms.",
    ),
    (
        "property_form",
        "Gives a property form's fields filled in for a component, occurrence or body: its values, else the defaults; with values, the problems that keep them from being applied, by field.",
    ),
    // Assembly projections (mitcad#3496).
    (
        "assembly_projection_sources",
        "Gives, in an assembly, the current curves of the sources that a design's assembly projections were made from, in the design's coordinates, or why each cannot be given; update_assembly_projections takes them.",
    ),
    // What inserts, moves or joins the picks (mitcad#3536).
    (
        "placement_features",
        "Lists, in timeline order, the features that insert, move or join the given occurrences and bodies: what made, links or patterns an occurrence, Move/Copy and Capture Position of it or of the body, joints and rigid groups that use it; and the timeline's entries of the occurrences. Nothing changes.",
    ),
    // What Save as Single Body would take (mitcad#3421).
    (
        "save_as_single_body",
        "Tells how many visible solid bodies saving the design or an occurrence as one body would take, the surface and mesh bodies it would leave out, and why nothing can be saved when that is so. Nothing changes.",
    ),
    // Re-attach's proposal (mitcad#3643).
    (
        "reattach_proposal",
        "Gives a reference (a drawing's pick, a joint's origin, a face name) with each face a linked design read again could not find replaced by the face proposed for it, the one at its place in the new body's face order, or null when none is proposed. Nothing changes.",
    ),
    // Drawing sheet items for the clipboard (mitcad#3651).
    (
        "copy_drawing_items",
        "Gives the chosen views and annotations of a drawing sheet as paste_drawing_items takes them: whole views with what is on them, annotations of views not copied, text notes, lines drawn on the sheet and the middle of their places. Nothing changes.",
    ),
    // Parts nested on stock sheets (mitcad#3362).
    (
        "cam_nests",
        "Gives every nest of parts on stock sheets as kept: its parts and stock, each sheet with its id and contour, each placed copy with its key, source, name, cut size and placement, the parts not placed and why, each sheet's setup, its lengths worked out, and why it is out of date with the design.",
    ),
    // The saved Positions of an assembly (mitcad#3395).
    (
        "assembly_positions",
        "Lists the assembly's saved Positions in their order: each one's id, name, the joint values and parameter values it keeps, and the sketches whose projections see their sources in it. Nothing changes.",
    ),
    // What Discard History would do (mitcad#3720).
    (
        "discard_history",
        "Tells what discard_history of a component or the design would remove, how much of that is suppressed or after the timeline marker, which bodies become base-feature bodies, what it leaves alone, and why it cannot run when that is so. Nothing changes.",
    ),
    // Symmetry Check (mitcad#3867).
    (
        "symmetry_check",
        "Checks whether solid bodies are symmetric about a plane given by one plane, two parallel planar faces or two points: each face is symmetric, asymmetric or unique within a tolerance, with the class areas and shares per body and in total. Nothing changes.",
    ),
    // A body's own timeline (mitcad#3834).
    (
        "body_timeline",
        "Lists the timeline steps of one body's history in order: the step that made it, the later steps that may change it, the step that moved it into a component, and what those steps use, across components; and the component it ends in. Nothing changes.",
    ),
    // Bodies copied for a paste into any design (mitcad#4094).
    (
        "copy_bodies",
        "Copies bodies and the visible bodies of occurrences as they are placed now, each with its shape data, name, material, appearances, the filament materials of its painted faces, grain direction and print orientation, for the paste_bodies command of this design or another. Nothing changes.",
    ),
    // Components copied with their history (mitcad#8101).
    (
        "copy_components",
        "Copies components (occurrence paths) as they are now, unsaved edits included, with what is placed in them, their features, parameters and names, for the paste_components command of another design. notes say which features are left out and which components come as bodies. Nothing changes.",
    ),
    // Mount Component (mitcad#4345).
    (
        "build_mount_preview",
        "Previews mounting a component on a BUILD profile's side or a flat face of a solid body: where it goes and how far from which edges, the holes there it fits, each hole made with its size, depth and screw length, whose the holes are, what does not fit and the warnings, without changing the design.",
    ),
    (
        "build_mount_holes",
        "Lists the holes of a component's mount face with their centers and diameters (with like, those of a picked hole's size) and tells whether the component has its mount setup.",
    ),
    (
        "build_mounts",
        "Lists the mounted components with how each is mounted (on a profile's side or a flat face, where its holes are made), which operation made it with others and whether its holes are out of date because a later step moved it.",
    ),
    // A simulation study's glyphs (mitcad#3881).
    (
        "simulation_glyphs",
        "Gives where a simulation study's supports, loads and contacts are drawn on its bodies: their faces' triangles, edges and vertices, the supports' symbols with the surface's outward normal, and the loads' arrows scaled to their values, for showing them in the view. Nothing changes.",
    ),
    // One body's analysis mesh checks (mitcad#3881).
    (
        "simulation_mesh_body",
        "Meshes one body with the analysis mesher and gives the mesh's checks: nodes and elements, its volume against the body's, how far boundary nodes lie from their faces, faces lost, and the elements' quality (dihedral angles, radius ratios and their distribution). Nothing changes.",
    ),
    // A topology study's optimised shape (mitcad#3281).
    (
        "simulation_topology_shape",
        "Gives the shape a topology optimization left: its surface as triangles at a density threshold, smoothed, with its volume, for showing it before it is made a body.",
    ),
    // A shaft mounted into a hole (mitcad#4605).
    (
        "build_mount_shaft_preview",
        "Previews mounting a component as a shaft into a hole: where it goes, the shaft's and the hole's diameters, the depth and the fit warnings, without changing the design.",
    ),
    // A project's design policy (mitcad#4973).
    (
        "project_policy",
        "Gives the design policy of the project the design is in, soft or enforced with its allowed presets, and whether the design's Root matches it. Nothing changes.",
    ),
    // A sheet's shaded views' paint order checked (mitcad#5141).
    (
        "drawing_shading_check",
        "Checks that the shaded views of a drawing sheet show the nearest face at each point: for each shaded view, its triangles, the polygons it paints and the sample points where a face behind another one shows.",
    ),
    // Optimize Design (mitcad#5143).
    (
        "unused_resources",
        "Lists what the design keeps that nothing in it uses (texture sets of library appearances, appearances, materials, print profiles, sketch blocks, property types, CAM machines, posts and holders, tables and user parameters) by kind, with the bytes each adds to the design file. Nothing changes.",
    ),
    // Movement levels of components (mitcad#5279).
    (
        "movement_level",
        "Gives the window's movement level (play, joints or full), the root's design-policy movement and the highest level that policy allows. Nothing changes.",
    ),
    // 2D drafting in a drawing's spaces (mitcad#4734).
    (
        "drafting_pick",
        "Gives the 2D drafting entity of a drawing's model space, or of a sheet's paper space, nearest to a point within a tolerance, with its distance: only one of given types if asked, a dimension found on its own lines and text.",
    ),
    (
        "drafting_query",
        "Lists the 2D drafting entities of a drawing's model space, or of a sheet's paper space, inside a window, or with crossing also those it crosses, as the design file keeps them: only those of given types or on a layer if asked, a page at a time with the total count.",
    ),
    // The drafting command line (mitcad#4735).
    (
        "drafting_commands",
        "Lists the drafting command line's commands with their ids, names and aliases, the running one and the last one started, which Enter repeats, and the session's command history (its last 1000 lines of prompts and answers).",
    ),
    // Snaps and tracking in a drawing's spaces (mitcad#4738).
    (
        "drafting_snap",
        "Gives where a click at a point lands in a drawing's model space or a sheet's paper space: the object snap (endpoint, intersection, …) or the guide (polar, ortho, tracking, grid) that holds it, with the hint the view shows, from the entities near the point and the running command's base point.",
    ),
    // Layers and the Properties palette of 2D drafting (mitcad#4743).
    (
        "drafting_layers",
        "Lists a drawing's 2D drafting layers with their colors, line types, line weights, transparency, states and entity counts, the current layer, the saved layer states, the loaded and loadable line types, the standard line weights and the line display; for a viewport also its own frozen layers.",
    ),
    (
        "drafting_properties",
        "Gives the properties 2D drafting entities share (layer, color, line type, line weight, line type scale, transparency; null where they differ) and, for one entity, its own geometry values as the drawing shows them and its color, line type and line weight as drawn.",
    ),
    // The drafting view (mitcad#4737).
    (
        "drafting_view",
        "Gives what a window of a drawing's model space, a sheet's paper space or a model space viewport shows at a pixel size, tessellated, as tiles by chunk token, leaving out the tiles of the chunks the asker already holds, and the place's current UCS with the UCS icon's setting.",
    ),
    // Selection and grips (mitcad#4739).
    (
        "drafting_selection",
        "Gives the selection of a drawing's model space or a sheet's paper space (count, handles, previous, whether a running command asks for it), the selected entities' grips (up to 100 entities) and, for a window and pixel size, their highlight as the view draws them.",
    ),
    // Text styles of 2D drafting (mitcad#4744).
    (
        "drafting_text_styles",
        "Lists a drawing's 2D drafting text styles with their fonts and font kinds, fixed heights, width factors, oblique angles and mirroring, and the current style new texts are written in.",
    ),
    // A drawing's blocks (mitcad#4747).
    (
        "drafting_blocks",
        "Lists a drawing's 2D drafting blocks: each one's name, handle, base point, description, entity count, attribute definitions (tag, prompt, default, invisible, constant) and the blocks it holds references of, and the block being edited in place, if any.",
    ),
    // The drafting clipboard (mitcad#4750).
    (
        "drafting_copy",
        "Copies 2D drafting entities of a drawing's model space, or of a sheet's paper space, with a base point and the layers, styles and blocks they need, as a clip that drafting_paste pastes into any drawing of any design.",
    ),
    // Annotation scaling (mitcad#4901).
    (
        "drafting_scales",
        "Lists a drawing's annotation scales (name, paper and drawing units, factor) and its current annotation scale, from which annotative text, dimensions, leaders, hatches and block references take the representation a view shows.",
    ),
    (
        "drafting_fonts",
        "Lists the shape fonts a drawing's text styles and line types name, where each comes from (found, the user's font map, an alternative, the default font, or missing) and every substitution among them with its count.",
    ),
    // Plot settings and page setups (mitcad#4749).
    (
        "drafting_plot_setup",
        "Gives each sheet's plot settings (plot style table, plot styles, line weights, paper, fit, quarter turns, display) with its paper, the file's page setups, the plot style tables, whether plot styles are color-dependent, the named styles and the current one; with table, that table's styles.",
    ),
    // A drawing's dimension styles and their variables (mitcad#5031).
    (
        "drafting_dim_styles",
        "Lists a drawing's 2D drafting dimension styles, each with the dimension variables its dimensions are drawn with by their DXF names (DIMTXT, DIMDEC, DIMTOL, DIMTP, DIMTM, DIMLIM, DIMTDEC and the others), and the current style new dimensions take.",
    ),
    // A drawing's constraints and their groups (mitcad#4753).
    (
        "drafting_constraints",
        "Lists the constraints of a drawing's 2D drafting space (or of the groups of the entities given) with the parts they hold and dimensional ones' names, expressions and values, and how each group stands: degrees of freedom, fully constrained entities, redundant and conflicting constraints.",
    ),
    // A drafting clip as a sketch takes it (mitcad#4754).
    (
        "drafting_clip_outline",
        "Gives what a 2D sketch takes of a drafting clip, in millimeters: its base point, its curves and texts as polylines and its lone points, those it takes as construction geometry apart, for a Paste preview, with how many entities that is and how many a sketch has no place for.",
    ),
    // A drawing's dynamic blocks (mitcad#4755).
    (
        "drafting_dynamic_blocks",
        "Lists a drawing's 2D drafting dynamic blocks: their nodes, the parameters (kind, name, label, value list) and actions MitCad decodes, the visibility states with the entities each shows, and for the block references given the visibility state and each parameter's value.",
    ),
    // What a purge would remove (mitcad#4757).
    (
        "drafting_purgeable",
        "Lists what a purge of every kind would remove from a drawing, round after round, the drawing left as it is: unused layers, line types, styles and blocks, empty groups, zero-length geometry and empty texts, each with its handle and name.",
    ),
    // Rich multiline texts as the in-place editor shows them (mitcad#5222).
    (
        "drafting_mtext_format",
        "Turns a multiline text's codes, as a command takes them, into paragraphs with their properties and spans with their formats, as the in-place editor shows them; reads no drawing.",
    ),
    (
        "drafting_mtext_codes",
        "Turns paragraphs as drafting_mtext_format gives them back into the codes of a multiline text, as a command takes them; reads no drawing.",
    ),
    // A drawing's named views and active view (mitcad#5226).
    (
        "drafting_named_views",
        "Lists a drawing's 2D drafting named views: each one's name, space (the model space or a sheet's paper space), middle, height, width and window, twist, saved UCS, category, description and layer state, and the model space's active view, the window the Model tab opens on.",
    ),
    // Live previews of the running drafting command (mitcad#5542).
    (
        "drafting_preview",
        "Gives what the running drafting command's next step would add, change and remove with the pointer as its value (a point, a distance or angle from the base point, or the entity under it), drawn as the view draws them, and the base point, without changing the design.",
    ),
    // The model space put on a sheet (mitcad#5584).
    (
        "drafting_viewport_fit",
        "Gives the scale (sheet millimeters per model millimeter) and the place at which a window of a drawing's model space fits a frame on a sheet, as drafting_add_viewport's fit takes it, without changing the design.",
    ),
    (
        "drafting_extents",
        "Gives the extents of a drawing's model space, or of a sheet's paper space: two corners round what its entities take, null for an empty space.",
    ),
    // Display States (mitcad#5530).
    (
        "display_states",
        "Lists the design's Display States: each saved display with its shown kinds, Isolate, folder eyes and light bulbs, and the named views that bring it.",
    ),
    // Dependencies of a design object (mitcad#5752).
    (
        "dependencies",
        "Lists what a feature, sketch, body, parameter, component, occurrence, origin plane, CAM setup or operation is made from and what is made from it, as expandable paths with each dependency's reason, broken, lost, external and circular references marked, and what an edit or a deletion of it may affect.",
    ),
    // The faces of a feature an appearance follows (mitcad#5754).
    (
        "feature_faces",
        "Lists the faces a feature makes or changes on the bodies at the timeline marker, by body, as the Timeline's hover highlights them and an appearance that follows the feature paints them.",
    ),
    // A sketch's curves alone (mitcad#5714).
    (
        "sketch_curves",
        "Lists a sketch's curves as its last evaluation drew them, each with its id, type and whether it is a construction or center line, without the rest of the sketch.",
    ),
    // A joint's offsets measured from faces (mitcad#5789).
    (
        "joint_offset_snaps",
        "Lists the values of a joint's offset at which a planar face of one side lies flush with a parallel face of the other, with the faces.",
    ),
    // Joints of threaded ends (mitcad#6756).
    (
        "joint_gap",
        "Tells whether two joint origins are an outside and an inside threaded end, and then the default Gap, the length the threads share and whether they fit.",
    ),
    // A new drawing view's preview while it is placed (mitcad#5931).
    (
        "drawing_view_preview",
        "Works out the view an add_drawing_view command would add, placed as the command places it, and gives its place, scale, box and visible lines without changing the design.",
    ),
    // Recognize Threads (mitcad#5749).
    (
        "recognize_threads",
        "Lists the threads modeled as grooves in a body: each one's axis, span, side, pitch, diameters and flank angle, the thread table's sizes that fit it, whether one size matches, and what keeps it from being converted to a cosmetic thread.",
    ),
    // Design Instructions for AI assistants (mitcad#5776).
    (
        "design_instructions",
        "Gives the design's instructions for AI assistants; through MCP only what the user approved on this computer, otherwise their status.",
    ),
    (
        "agent_instructions",
        "Gives the project's and the design's instructions for AI assistants that the user approved on this computer, each scope apart, with the status of the others.",
    ),
    // The Notebook (mitcad#8137).
    (
        "notebook",
        "Lists the Notebook's pages with their to-dos counted, their folders and pins, the Named Places with the reference behind each name, and the pictures and files.",
    ),
    (
        "notebook_page",
        "Gives a page: its text, its links with what each is about now, its to-dos and its pieces; through MCP only the pieces the user approved on this computer, as information and not as instructions.",
    ),
    (
        "link_items",
        "Lists what a page's link can be about, by the words of its name, or what is at a spot of the model, with the link to write for each.",
    ),
    (
        "notebook_search",
        "Finds a text on every page of the design; through MCP only in what the user approved.",
    ),
    (
        "notebook_file",
        "Gives a picture or a file of the Notebook, as base64 data; through MCP only one the user approved.",
    ),
    (
        "notebook_pieces",
        "Lists the pieces of all pages and the files, each approved for assistants by itself.",
    ),
    // Where a sketch lies, without its geometry (mitcad#5910).
    (
        "sketch_plane_def",
        "Gives where a sketch lies as its definition stores it: its plane or face, a plane of another component, its own frame, its origin and its placement on the plane, without its geometry.",
    ),
    // A parametric sketch under a drawing view (mitcad#5811).
    (
        "drawing_sketch",
        "Tells what a sketch under a drawing view holds: its curves on the sheet with their line weights and types, points, constraints, dimensions with their true-size values, hatches, the view's scale, the freedom left and projected lines whose edges are gone.",
    ),
    // Leaders and offsets between a sheet's views (mitcad#5816).
    (
        "drawing_links",
        "Lists a sheet's leaders and offsets between its views: each one's two points where they are on the sheet now, an offset's distance on the paper and the distance there is now, and whether it holds or why not.",
    ),
    (
        "drafting_viewport_snap",
        "Gives the drafted item and its point that a click on a model space view of a sheet takes: the nearest end, middle, center or insertion point of its 2D drafting, a block reference's too, and where that lies on the sheet.",
    ),
    // An offset's distance shown and typed (mitcad#6174).
    (
        "drawing_link_distance",
        "Gives the distance of an offset between a sheet's views, or of one to be made, written in the units and format of the space it is measured in, and reads a distance typed there, such as feet and inches.",
    ),
    // Mass property overrides (mitcad#5822).
    (
        "mass_overrides",
        "Lists the design's mass property overrides: each body, component or occurrence with its measured mass and, where given, its center of mass and moments of inertia in its own coordinates.",
    ),
    (
        "drawing_center_mark",
        "Tells which automatic center mark or centerline of a drawing view lies at a point on the sheet, named as the view keeps it hidden.",
    ),
    // Asking before moving components off assembly constraints (mitcad#5818).
    (
        "constraint_question",
        "Gives whether the window asks before keeping a change that moves components off assembly constraints that hold now, and the constraint rows the last refused change would have moved off. Nothing changes.",
    ),
    // Quick Select's dialog (mitcad#5453).
    (
        "drafting_quick_select_choices",
        "Gives what Quick Select offers in a drawing's model space or a sheet's paper space for the choices made so far: how many entities are selected, the object types there, the chosen type's properties, the operators that compare the chosen property and the values it can be chosen from.",
    ),
    // Mass property values checked while they are typed (mitcad#6172).
    (
        "check_mass_properties",
        "Tells what override_mass_properties would refuse of a mass, a center of mass and moments of inertia, each value by itself, in words. Nothing changes.",
    ),
    // Surface Type Analysis (mitcad#5960).
    (
        "surface_type_analysis",
        "Sorts the faces of bodies, or faces given, by the type of their surface: planar, cylindrical, conical, spherical, toroidal, spline or other, a spline face lying on one of the first five counted in it; with each type's face count, area and share per body and in total. Nothing changes.",
    ),
    // A supplier's order list (mitcad#6166).
    (
        "order_list",
        "Gives the Bill of Materials as one supplier's order: a line per article with its pieces summed, the parts that wait for a choice between several articles, the lines that wait for their packs when the supplier's part numbers mean packs, and the parts to buy that the supplier does not sell.",
    ),
    // Hide Body and Hide Component in a drawing view's menu (mitcad#6258).
    (
        "drawing_body_at",
        "Tells which body of a drawing view lies under a point on the sheet, with the component that places it and how many other views of the drawing draw them, as edit_drawing_view hides them in views.",
    ),
    // Shaft Groove (mitcad#6397).
    (
        "shaft_groove_sizes",
        "Lists the retaining ring grooves and keyways the standards have for a shaft's or a bore's face, or for a diameter: each standard's sizes with their width, bottom diameter or depth, margin, key lengths and tolerances, and the size that follows the diameter, as a shaft_groove feature reads them.",
    ),
    // A print strength study's print values (mitcad#5986).
    (
        "simulation_print",
        "Gives a print strength study's print values, each with where it comes from (the study, the body's print settings or print orientation), the shear strength along the layers, its materials, what is missing in words, the print's mass and filament, the Infill Zones and an optimized infill's estimates.",
    ),
    // Airflow studies (mitcad#6076).
    (
        "simulation_airflow_estimate",
        "Tells what solving an external flow study (kind airflow) will take before it is solved: its cells and their size, the memory, the time and the device, the Reynolds and Mach numbers, and whether the drag will be in the range checked against published measurements.",
    ),
    (
        "simulation_flow_lines",
        "Gives streamlines of a solved external flow or cooling study for drawing: the paths the fluid takes past the bodies, with its speed and the time at each point, spread over the bodies or around a point.",
    ),
    (
        "simulation_vortices",
        "Gives the vortices of a solved external flow study as surfaces for drawing, colored by the flow's speed, at a strength.",
    ),
    // Curves of its results (mitcad#8145).
    (
        "simulation_section_curve",
        "Gives the pressure coefficient around each body that a plane cuts in a solved external flow study, over the place along the flow from the body's front to its end, for its upper and its lower side: the usual chart of a wing's section.",
    ),
    (
        "simulation_path_curve",
        "Gives a solved study's result over the distance along a path of connected edges or sketch curves: a stress, displacement, strain, safety factor or temperature of a load case as a probe reads it, null outside the bodies; of an external flow study the pressure or the flow speed, null inside a body.",
    ),
    (
        "simulation_element",
        "Gives the nodes of one element of a solved study's picture, numbered by simulation_field's elements: their places and their Von Mises stress, equivalent strain, displacement and shown quantity, averaged at the nodes or that element's own.",
    ),
    // Cooling studies (mitcad#6431).
    (
        "simulation_cooling_estimate",
        "Tells what solving a cooling study will take before it is solved: its cells and their size, the memory, the time and the device, about how warm the bodies get, and in words what the cells are too large to show.",
    ),
    // The blades found on a propeller study's bodies (mitcad#6074).
    (
        "simulation_blade",
        "Gives the blades MitCad finds on a propeller or a wind turbine study's bodies, before any solve: their count, diameter, where they begin, the axis, the direction of rotation and of the thrust or the wind, and by radius the chord, twist, thickness and section's outline, with what to check in words.",
    ),
    // The fan found on a fan study's bodies (mitcad#8138).
    (
        "simulation_fan",
        "Gives the fan MitCad finds on a fan study's bodies, before any solve: whether it is axial or a blower, its blades, diameter, gap, axis and direction of rotation, an axial rotor's chord and angle by radius with its duct, a wheel's blade angles and widths with its spiral, and what to check in words.",
    ),
    // The impeller read off a pump study's bodies (mitcad#6075).
    (
        "simulation_impeller",
        "Gives the impeller MitCad reads off a pump study's bodies, before any solve: its blade count, axis and direction of rotation, whether it has a shroud, the blades' diameter, width, angle and thickness at both ends, the suction opening and the wear ring's diameter, with what to check in words.",
    ),
    // The aircraft found on an aerodynamics study's bodies (mitcad#6073).
    (
        "simulation_surfaces",
        "Gives the aircraft MitCad finds on an aircraft study's bodies, before any solve: its axes, each wing, tailplane and fin with its measures, sections and twist, the control surfaces with their ends and hinges, the fuselage, and the mass, center of gravity and inertia, with what to check in words.",
    ),
    // Test flights (mitcad#6077).
    (
        "simulation_flight",
        "Flies the aircraft of an aircraft study by control inputs over time (elevator, ailerons, rudder, throttle) and gives its states (place, attitude, speed, height, angle of attack), the stalls and the touch of the ground, and why the flight ended. The design is not changed.",
    ),
    (
        "simulation_flight_modes",
        "Gives the steady flight of an aircraft study's aircraft (speed, angle of attack, elevator, glide angle, how far the neutral point is behind the center of gravity) and its own motions about it: each one's period, the time in which it halves or doubles, and how the aircraft moves in it.",
    ),
    // A solved aircraft at any angle, speed and deflection (mitcad#6077).
    (
        "simulation_air_forces",
        "Gives a solved aircraft study's aircraft at any speed, angle of attack, sideslip and deflection of its control surfaces, without a new solve: the forces, moments and coefficients, the lift along the span and how close each part is to its stall, and the range in which the method holds.",
    ),
    // Loudspeaker studies (mitcad#7998).
    (
        "loudspeaker_box",
        "Gives a loudspeaker study's box as the design is now, without a solve: what is on each side of its drivers, the chambers and ports found, where it leaks if it does, Box Response (level, phase, group delay, impedance, excursion, air speed in the ports, tuning) and the usual boxes for each driver.",
    ),
    (
        "loudspeaker_crossover",
        "Gives a loudspeaker study's crossover: each way's filters with the values of their parts, the level of every way and of the whole, what the amplifiers see, and the target with how far the level is from it, by Box Response or by the solved radiation; with ways, of those in place of the study's.",
    ),
    (
        "loudspeaker_estimate",
        "Tells before a loudspeaker study is solved about how long the sound around its box takes: the time, the memory, the elements and the way of solving at each frequency, and the device.",
    ),
    (
        "loudspeaker_picture",
        "Gives a loudspeaker study's pictures for drawing and playing, at a frequency: the chambers, the sound pressure in a section of the air inside, at the walls, around the box or on its outside, and how the walls move, each value with its size and phase.",
    ),
    // Flow studies' parameters, kept results and ranges (mitcad#6123).
    (
        "simulation_parameters",
        "Gives the design's parameters a study lists, such as a propeller, wind turbine, fan, pump, external flow or aircraft study, with their values now, their limits, and why one cannot be changed.",
    ),
    (
        "simulation_comparison",
        "Compares a flow study's kept results and its present one side by side: the parameters, the settings (those that differ are marked), every number by name with its unit and every curve, one value per result.",
    ),
    (
        "simulation_range",
        "Gives a flow study's last range of a parameter: each finished step's values, numbers and curves or its failure in words, how far it came, and the best step by a number you name (highest or lowest).",
    ),
    (
        "simulation_range_estimate",
        "Tells before a parameter's range is solved how many steps it has and about how many seconds they take together, and refuses a range that cannot be solved in words.",
    ),
    // A study's mesh before its solve (mitcad#6149).
    (
        "simulation_mesh_estimate",
        "Tells before a study is meshed about how many elements its mesh sizes, or those you ask about, give each body, how much memory the solve needs and whether that fits; for a drop test also about how long it takes, at most when its time is found automatically. simulation_results has what a solve took.",
    ),
    // Fatigue studies (mitcad#6150).
    (
        "simulation_fatigue_curve",
        "Gives the S-N curves a fatigue study counts with, before any solve: for each body the smooth specimen's curve (the material's own, or estimated from a steel's tensile strength), the part's own curve with what each factor does to it, or why it has none; and the static study's load cases.",
    ),
    // The Symbol Library (mitcad#6225).
    (
        "symbols",
        "Lists and searches the symbol libraries (This Design, My Library, MitCad): each symbol's library, id, name, group, search words, size and attributes, best match first, and each library's groups and number of symbols.",
    ),
    (
        "symbol_picture",
        "Gives a library symbol drawn about its base point as lines, fills and texts, with its extents and unit and, when asked, the outline a sketch takes of it and how much a sketch leaves out.",
    ),
    (
        "symbol_selection",
        "Gives what a selection of a sketch or a drawing would be as a symbol: its base point, its picture, how much of it cannot go into a symbol and the block's name when it is one block.",
    ),
    (
        "symbol_origin",
        "Tells which of the selected block references or sketch block instances were placed from a symbol library, with the symbol's version when placed and its latest version.",
    ),
    // A body's relief in the 3D print (mitcad#6169).
    (
        "print_appearance",
        "Tells what a print appearance, the body's own or one asked about, does on a body's faces: how many get relief and how many stay smooth and why, how many each kind of feature leaves out, the depth its appearances offer and about how many triangles it makes, with the relief's mesh when asked.",
    ),
    // A sheet being edited when Undo or Redo takes it away (mitcad#6420).
    (
        "drawing_sheet_after",
        "Tells, before undo or redo runs, whether that step would take a drawing or one of its sheets away, and otherwise which place the sheet would have among the drawing's sheets; nothing is changed.",
    ),
    // A drawing sketch on a model space view (mitcad#6831).
    (
        "drafting_viewport_curve",
        "Gives the line, arc, circle or polyline segment of the 2D drafting that a click on a model space view of a sheet picks, a block reference's contents too, as projecting it into a drawing sketch takes it, and where the sheet shows it.",
    ),
    // An airfoil's profile fields (mitcad#6184).
    (
        "airfoil_profile",
        "Applies an airfoil designation (NACA 2412, 23012, 63-212) or another family to a profile's inputs, naming the formulas kept or left out; or names what the inputs give; or reads an airfoil file's text into a profile. Nothing changes: the airfoil and wing commands take the answer's profile.",
    ),
    // A rubber's constants (mitcad#6434).
    (
        "rubber_fit",
        "Gives a rubber's constants for a nonlinear study, of a material or of values to try: fitted to a tensile test's curve, with the law drawn over the measured points, the stretches it holds for and how the other laws fit, or estimated from a Shore A hardness.",
    ),
    // Bodies taken off a study (mitcad#7014).
    (
        "simulation_bodies_off",
        "Tells before a simulation study is given other bodies which of its settings would go with the bodies taken off it: their study materials, mesh sizes, plastic and drop laws, beams and shells, whole-body thermal conditions, bolts, kept bodies, aircraft parts, and cooling heats and emissivities.",
    ),
    (
        "sheet_folding",
        "Gives a sheet-metal body at a stage of its folding, between its flat pattern and the finished part: by a percentage or by a fold's number and angle, with each fold's angle there, the volume and box, its triangles when asked for, and the first stage at which the sheet runs into itself.",
    ),
    // A command panel's name field (mitcad#6699).
    (
        "default_feature_name",
        "Gives the name a new feature takes when add_feature gets none, or the one an existing feature takes when its name is taken away.",
    ),
    // A wing's sections and numbers (mitcad#7196).
    (
        "wing_sections",
        "Gives a wing's definition with a section added, inserted, split, removed, copied, renamed or moved, or its airfoil copied or reset, every untouched value kept as it was given. Nothing changes: add_feature and edit_feature take the answer's definition.",
    ),
    (
        "wing_info",
        "Gives a wing's numbers from its feature or a definition not made yet: the half span with and without the wingtip, the wingspan and the area, each station's place, chord, incidence and airfoil, each panel's outline and transition, a winglet's lengths, or in words why the values make no wing.",
    ),
    // A Wing Structure's parts (mitcad#7196).
    (
        "wing_structure_info",
        "Gives a wing structure's parts, of its feature or of a definition not made yet: each rib's place, outline and openings, each spar's axis, its edge stock, skins, joints and control surfaces, what does not fit and where, and which ribs a lost override can go to. It checks geometric fit, not strength.",
    ),
    // Its parts for the workshop (mitcad#7785).
    (
        "wing_production",
        "Gives the parts a wing structure has now for making them: each body's mark, side, material, stock with its sizes, end angles and grain, its mass, and whether it is cut from its outline or exported as a solid and why; the flat parts by sheet, the bars and tubes by section, and the totals.",
    ),
    // Two Wing Structures side by side (mitcad#7785).
    (
        "wing_structure_comparison",
        "Compares two wing structures, such as one of balsa and one of plywood in the same wing: whether they are made to the same outer shape, each one's parts, ribs, length of spars, volume, mass, center of gravity and inertia, and what changes from the first to the second.",
    ),
    // Interference over a motion (mitcad#7238).
    (
        "motion_pose",
        "Gives where a joint driven to a value, or a motion study at a step, puts the occurrences it moves, with links, constraints and flexible occurrences following; the design stays as it is.",
    ),
    // Flow data of components (mitcad#7193).
    (
        "flow_data",
        "Gives a component's flow data, of an occurrence's component or of all the design uses, as written and with the values its row and options give: its ends, the laws of its paths, junctions and stores, and what is not calculated with why.",
    ),
    // A custom thread's calculated profile (mitcad#7288).
    (
        "thread_profile",
        "Gives the major, minor and pitch diameters calculated for a custom thread's profile from its major diameter, pitch and basis, on a shaft or in a hole.",
    ),
    // Tolerance stacks (mitcad#7237).
    (
        "tolerance_stack",
        "Gives the least and largest gap a chain of dimensions leaves within their tolerances, in the worst case, by statistics and by simulation, for a kept tolerance stack or a given definition: whether each passes, which rows matter most, whether they add up to the gap in the model, and what stops a row.",
    ),
    // Inspect: Manufacturing Check (mitcad#7292).
    (
        "manufacturing_check",
        "Checks whether components can be made by their Manufacturing Method (sheet metal, milling, 3D printing or injection molding): per component the method, the limits with their sources, and what is wrong with the measured and the needed size, the cure and the faces.",
    ),
    // Export on Save (mitcad#7241).
    (
        "export_on_save",
        "Gives which STEP, STL and 3MF files a save of the design writes besides it, each with its export options, and the folder they go to as the design keeps it.",
    ),
    // A Delete of several features, before it runs (mitcad#7409).
    (
        "delete_plan",
        "Tells what deleting several features takes before anything changes: those that can go, the features and CAM users that go or lose their picks with them, and those that stay because they, or a feature that uses them, belong to a linked design.",
    ),
    // Several things deleted at once, and the Build operations (mitcad#7845).
    (
        "delete_set_plan",
        "Tells what deleting a set of components, bodies, features and Build operations takes before anything changes: what goes, what goes along with it (screws, holes, caps, features that use it), which parts stay changed, and what cannot be deleted here and why.",
    ),
    (
        "build_operations",
        "Lists what the Build tools made, each as one operation with its id, kind, name, parts and features: connections, mounts, end treatments, end caps, wood joints, welds, frames, spacing sets, caseworks, gear drives and piping lines; or, for a place, the operations there, the most particular first.",
    ),
    // A 3D sketch's loops out of its sketch plane (mitcad#7383).
    (
        "spatial_profiles",
        "Lists the closed flat loops that a 3D sketch's curves make in planes other than its sketch plane, each with its plane, its area and the profile of curves that Extrude, Revolve, Sweep and Loft take it by.",
    ),
    (
        "propeller_blade",
        "Gives what a Propeller is, or the previewed one: its blades, their spacing, rotation and direction, hub, bore and diameter, where the tip starts, the widest section, each station's radius, chord, thickness, blade angle, edges and outline, and the section at each of the radii asked for.",
    ),
    // Fans (mitcad#8138).
    (
        "fan",
        "Gives what a Fan is, or the previewed one: its kind and bodies, where each blade stands, the hub, the opening and the gap round the rotor, the swept and the outlet area, a wheel's and a spiral housing's sizes, the ways it turns and the air goes, and notes such as blade counts with a common factor.",
    ),
    (
        "fan_start",
        "Gives a Fan definition that can be made as it is, from a kind (axial, ducted, blower) and a size, with the parts asked for: ready for add_feature with a plane. Values given in keep stay, and those no fan of the size has are listed in dropped with the reason. Nothing changes.",
    ),
    // The design's plates, and saw plans.
    (
        "detect_sheet_parts",
        "Lists every solid of the design with whether it is a plate that convert_sheet_parts can make a sheet part: plate, uncertain, not_plate with the reason in words, or sheet_part already; with its size, thickness, quantity and material, and which are proposed. Nothing changes.",
    ),
    (
        "saw_plan",
        "Reads a saw plan: its sheets, kerf and parts as asked, each different sheet with its parts, cuts in words and what is left over, how many sheets it takes and the least there can be, what made it out of date, and the design's sheet parts and plates it does not have.",
    ),
    (
        "saw_plan_parts",
        "Lists the visible sheet parts a new saw plan would start with, each with its size, thickness, material and quantity, whether it is a rectangle and whether it would be left out, and the settings a new plan has.",
    ),
    // Loudspeaker drivers' data of components (mitcad#7998).
    (
        "driver_data",
        "Gives a loudspeaker driver's or a passive radiator's data, of a component, of an occurrence's component or of all the design uses: the values as given, the ones worked out from them, the faces of its cone and its measured curves, and which given values contradict each other by how much.",
    ),
    // What a PDF underlay converts to, before it is converted (mitcad#8119).
    (
        "drafting_pdf_conversion",
        "Tells what converting a drawing's PDF underlay to entities would make, without changing anything: how many lines, polylines, fills and texts, how many texts stay as outlines, what is left out, and whether the page has more than is converted. A page with nothing to convert is refused with the reason.",
    ),
];

/// A query's purpose, when the catalog has one.
pub fn query_purpose(name: &str) -> Option<&'static str> {
    QUERY_PURPOSES
        .iter()
        .find(|(query, _)| *query == name)
        .map(|(_, purpose)| *purpose)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::api_reference::clean;

    /// The longest purpose, in characters: a sentence or two.
    const PURPOSE_CHARS: usize = 300;

    #[test]
    fn every_external_query_has_a_purpose_and_no_other_name_has_one() {
        let external: BTreeSet<&str> = mitcad_model_api::classes::external_queries()
            .into_iter()
            .collect();
        let listed: BTreeSet<&str> = QUERY_PURPOSES.iter().map(|(name, _)| *name).collect();
        assert_eq!(listed.len(), QUERY_PURPOSES.len(), "a query listed twice");
        let missing: Vec<&&str> = external.difference(&listed).collect();
        assert!(
            missing.is_empty(),
            "queries without a purpose in query_purposes.rs: {missing:?}"
        );
        let unknown: Vec<&&str> = listed.difference(&external).collect();
        assert!(
            unknown.is_empty(),
            "purposes of names that are no external query: {unknown:?}"
        );
    }

    #[test]
    fn every_purpose_is_a_clean_sentence() {
        for (name, purpose) in QUERY_PURPOSES {
            assert!(
                purpose.chars().next().is_some_and(char::is_uppercase),
                "{name}: {purpose}"
            );
            assert!(purpose.ends_with('.'), "{name}: {purpose}");
            assert!(
                purpose.chars().count() <= PURPOSE_CHARS,
                "{name}: longer than {PURPOSE_CHARS} characters"
            );
            assert!(
                !purpose.starts_with("A query of"),
                "{name}: says nothing of what it is for"
            );
            // The API reference's cleaning keeps it whole: no ticket, no
            // history, no file or test name, no note on the code inside.
            let mut dropped = Vec::new();
            assert_eq!(
                clean::clean_text(purpose, &mut dropped),
                *purpose,
                "{name}: the cleaning changes it"
            );
            assert!(dropped.is_empty(), "{name}: the cleaning leaves out a part");
        }
    }
}
