// SPDX-License-Identifier: MIT
//! An example request of each query whose topic file has none
//! (mitcad#5594): the generated API reference shows it on the query's page
//! and `model_reference {"query": …}` answers it as `example`, so that
//! every query a client may run has a request to start from.
//!
//! The reference's own examples come first: a query whose topic file has
//! a JSON example that names it (a code block or inline code
//! `{"query": "<name>", …}`), or whose table row lists no fields, needs no
//! entry here. Each example is one JSON object whose `query` is its name,
//! with the fields its table row in the topic files lists; the ids in it
//! (`F2`, `F2.b0`, `O1`, `C2`, setup `1`, `D1`) stand for those of a
//! design. A new query of `mitcad_model_api::classes::external_queries`
//! without an example in its topic file appends one at the end; the API
//! reference's check (`api_reference_tests.rs`) fails without either.

/// The queries' examples, the JSON text of each request; new ones at the
/// end.
pub const QUERY_EXAMPLES: &[(&str, &str)] = &[
    (
        "evaluate",
        r#"{"query": "evaluate", "expression": "width / 2 + 5 mm"}"#,
    ),
    ("datums", r#"{"query": "datums", "origin": true}"#),
    ("datum", r#"{"query": "datum", "uid": "F3"}"#),
    (
        "properties",
        r#"{"query": "properties", "bodies": ["F2.b0"]}"#,
    ),
    (
        "interference",
        r#"{"query": "interference", "bodies": ["F2.b0", "F5.b0"], "min_volume": 0.001}"#,
    ),
    (
        "section",
        r#"{"query": "section", "plane": "xz", "bodies": ["F2.b0"]}"#,
    ),
    ("threads", r#"{"query": "threads", "cosmetic": true}"#),
    ("instances", r#"{"query": "instances", "properties": true}"#),
    ("dependents", r#"{"query": "dependents", "uid": "F2"}"#),
    (
        "can_reorder",
        r#"{"query": "can_reorder", "uid": "F4", "index": 1}"#,
    ),
    (
        "thread_sizes",
        r#"{"query": "thread_sizes", "standard": "iso_metric"}"#,
    ),
    ("cache", r#"{"query": "cache", "disk": true}"#),
    (
        "appearance_image",
        r#"{"query": "appearance_image", "id": "my_red", "map": "base_color"}"#,
    ),
    ("joint_dof", r#"{"query": "joint_dof", "occurrence": "O1"}"#),
    (
        "joint_frame",
        r#"{"query": "joint_frame", "occurrence": "O1", "geometry": {"body": "F2.b0", "face": "F2:end_b"}}"#,
    ),
    ("configurations", r#"{"query": "configurations"}"#),
    ("library_parts", r#"{"query": "library_parts"}"#),
    (
        "constraint_row",
        r#"{"query": "constraint_row", "a": {"occurrence": "O1", "geometry": {"body": "F2.b0", "face": "F2:end_b"}}, "b": {"occurrence": "O2", "geometry": {"body": "F2.b0", "face": "F2:end_a"}}}"#,
    ),
    (
        "move_to_component",
        r#"{"query": "move_to_component", "bodies": ["F2.b0"]}"#,
    ),
    (
        "feature_references",
        r#"{"query": "feature_references", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c1}"}], "extent": {"type": "distance", "distance": 10}, "operation": "join"}}"#,
    ),
    (
        "profile",
        r#"{"query": "profile", "sketch": "F1", "region": "r{c1}"}"#,
    ),
    (
        "policy",
        r#"{"query": "policy", "component": "C2", "preset": "part"}"#,
    ),
    (
        "sketch_supports",
        r#"{"query": "sketch_supports", "component": "C2"}"#,
    ),
    (
        "thread_chamfer",
        r#"{"query": "thread_chamfer", "designation": "M6x1", "standard": "iso_metric"}"#,
    ),
    (
        "build_preview",
        r#"{"query": "build_preview", "part": {"source": "S1"}, "at": {"point": [200, 0, 100]}}"#,
    ),
    ("build_junctions", r#"{"query": "build_junctions"}"#),
    (
        "build_end_meets",
        r#"{"query": "build_end_meets", "component": "C3"}"#,
    ),
    ("library_usage", r#"{"query": "library_usage"}"#),
    (
        "study_values",
        r#"{"query": "study_values", "study": "Study1", "step": 50}"#,
    ),
    (
        "motion_link_offset",
        r#"{"query": "motion_link_offset", "a": {"joint": "F7", "motion": "rz"}, "b": {"joint": "F8", "motion": "tx"}, "coupling": {"type": "rack_pinion", "radius": {"occurrence": "O2", "geometry": {"body": "F4.b0", "face": "F4:side(c1)"}}}}"#,
    ),
    ("gear_values", r#"{"query": "gear_values", "uid": "F5"}"#),
    ("gear_link", r#"{"query": "gear_link", "gear": "F5"}"#),
    (
        "property_sets",
        r#"{"query": "property_sets", "body": "F2.b0", "computed": true}"#,
    ),
    (
        "property_search",
        r#"{"query": "property_search", "text": "Mass > 10 kg"}"#,
    ),
    (
        "mount_frames",
        r#"{"query": "mount_frames", "occurrence": "O1"}"#,
    ),
    (
        "mount_preview",
        r#"{"query": "mount_preview", "path": "board.mitcad", "base": "/project/designs"}"#,
    ),
    (
        "pulley_values",
        r#"{"query": "pulley_values", "uid": "F4", "belt_lengths": [200, 280]}"#,
    ),
    (
        "bearing_values",
        r#"{"query": "bearing_values", "uid": "F6"}"#,
    ),
    (
        "bearing_sizes",
        r#"{"query": "bearing_sizes", "fit": "bore", "diameter": 8, "clearance": 0.5}"#,
    ),
    (
        "seat_frame",
        r#"{"query": "seat_frame", "seat": {"shaft": {"body": "F2.b0", "face": "F2:side(c1)"}, "offset": 3}}"#,
    ),
    (
        "print_overhangs",
        r#"{"query": "print_overhangs", "bodies": ["F2.b0"], "down": [0, 0, -1]}"#,
    ),
    (
        "print_thickness",
        r#"{"query": "print_thickness", "bodies": ["F2.b0"], "minimum": 0.8, "triangles": false}"#,
    ),
    (
        "print_estimate",
        r#"{"query": "print_estimate", "bodies": ["F2.b0"]}"#,
    ),
    (
        "body_material",
        r#"{"query": "body_material", "body": "F2.b0"}"#,
    ),
    (
        "material_conflicts",
        r#"{"query": "material_conflicts", "bodies": ["F2.b0"], "material": null}"#,
    ),
    ("print_keys", r#"{"query": "print_keys", "set": "process"}"#),
    (
        "print_settings",
        r#"{"query": "print_settings", "body": "F2.b0"}"#,
    ),
    (
        "place_frame",
        r#"{"query": "place_frame", "at": {"axis": "F5", "offset": 10}}"#,
    ),
    (
        "gear_pair",
        r#"{"query": "gear_pair", "first": {"axis": "F5"}, "second": {"axis": "F6"}, "ratio": 2}"#,
    ),
    (
        "belt_drive",
        r#"{"query": "belt_drive", "first": {"axis": "F5"}, "second": {"axis": "F6"}, "ratio": 2, "profile": "gt2_2mm"}"#,
    ),
    (
        "belt_check",
        r#"{"query": "belt_check", "pulleys": ["F4", "F7"]}"#,
    ),
    ("measurements", r#"{"query": "measurements"}"#),
    (
        "geometric_characteristics",
        r#"{"query": "geometric_characteristics"}"#,
    ),
    ("next_datum_letter", r#"{"query": "next_datum_letter"}"#),
    (
        "parameters_csv_preview",
        r#"{"query": "parameters_csv_preview", "csv": "name,expression,comment\r\nwidth,40 mm,the plate's width\r\n"}"#,
    ),
    (
        "purge_volumes",
        r#"{"query": "purge_volumes", "bodies": ["F2.b0", "F5.b0"]}"#,
    ),
    (
        "purge_defaults",
        r##"{"query": "purge_defaults", "color": "#FF0000"}"##,
    ),
    ("drawings", r#"{"query": "drawings"}"#),
    (
        "drawing",
        r#"{"query": "drawing", "drawing": "D1", "sheet": 0, "geometry": false}"#,
    ),
    (
        "image_reference_image",
        r#"{"query": "image_reference_image", "name": "Image1"}"#,
    ),
    (
        "image_reference_outline",
        r#"{"query": "image_reference_outline", "plane": "xy", "pixels": [1600, 1200], "at": [0, 0, 0], "width": 400}"#,
    ),
    (
        "configure",
        r#"{"query": "configure", "values": {"Length": 800}}"#,
    ),
    ("check_rules", r#"{"query": "check_rules", "limit": 1000}"#),
    ("tables", r#"{"query": "tables", "name": "Screws"}"#),
    (
        "cut_sheet",
        r#"{"query": "cut_sheet", "drawing": "CutSheet1", "geometry": false}"#,
    ),
    (
        "annotation_text_height",
        r#"{"query": "annotation_text_height"}"#,
    ),
    ("hole_sizes", r#"{"query": "hole_sizes", "size": "M6"}"#),
    (
        "feature_inputs",
        r#"{"query": "feature_inputs", "uid": "F4"}"#,
    ),
    (
        "save_component_as_design",
        r#"{"query": "save_component_as_design", "component": "C2"}"#,
    ),
    ("comments", r#"{"query": "comments", "status": "open"}"#),
    (
        "comment_attachment",
        r#"{"query": "comment_attachment", "comment": "C1", "id": "A2"}"#,
    ),
    ("notebook", r#"{"query": "notebook"}"#),
    ("notebook_page", r#"{"query": "notebook_page", "id": "N1"}"#),
    ("link_items", r#"{"query": "link_items", "text": "rib"}"#),
    (
        "notebook_search",
        r#"{"query": "notebook_search", "text": "bearing"}"#,
    ),
    (
        "notebook_file",
        r#"{"query": "notebook_file", "name": "test.png"}"#,
    ),
    ("notebook_pieces", r#"{"query": "notebook_pieces"}"#),
    (
        "drawing_snap",
        r#"{"query": "drawing_snap", "point": {"drawing": "D1", "at": [150, 120], "view": 1}}"#,
    ),
    (
        "material_units",
        r#"{"query": "material_units", "units": "imperial", "temperature": "F"}"#,
    ),
    (
        "material_dataset",
        r#"{"query": "material_dataset", "search": "6061"}"#,
    ),
    (
        "export_materials",
        r#"{"query": "export_materials", "format": "csv"}"#,
    ),
    (
        "drawing_corners",
        r#"{"query": "drawing_corners", "drawing": "D1", "sheet": 0}"#,
    ),
    ("feature_curves", r#"{"query": "feature_curves"}"#),
    (
        "filament_change_preview",
        r#"{"query": "filament_change_preview", "bodies": ["F2.b0"]}"#,
    ),
    ("flex", r#"{"query": "flex", "uid": "F7", "frames": true}"#),
    ("end_ports", r#"{"query": "end_ports", "feature": "F7"}"#),
    (
        "cam_operations",
        r#"{"query": "cam_operations", "setup": 1}"#,
    ),
    (
        "cam_toolpaths",
        r#"{"query": "cam_toolpaths", "setup": 1, "operations": [1, 2], "moves": false}"#,
    ),
    (
        "cam_post",
        r#"{"query": "cam_post", "setup": 1, "units": "millimetres"}"#,
    ),
    (
        "cam_post_split",
        r#"{"query": "cam_post_split", "setup": 1}"#,
    ),
    (
        "cam_points_path",
        r#"{"query": "cam_points_path", "setup": 2, "points": [{"x": 36, "z": 0}, {"x": 36, "z": -6}, {"x": 40, "angle": "90 deg", "corner": 1, "chamfer": true}, {"z": -10, "angle": 180}]}"#,
    ),
    ("cam_holes", r#"{"query": "cam_holes", "setup": 1}"#),
    (
        "cam_simulate",
        r#"{"query": "cam_simulate", "setup": 1, "resolution": 0.5}"#,
    ),
    ("form_cage", r#"{"query": "form_cage", "uid": "F3"}"#),
    (
        "form_limit",
        r#"{"query": "form_limit", "uid": "F3", "levels": 2}"#,
    ),
    (
        "library_source",
        r#"{"query": "library_source", "source": "S1"}"#,
    ),
    (
        "sketch_surface",
        r#"{"query": "sketch_surface", "sketch": "F3", "points": [[0, 0], [10, 5]]}"#,
    ),
    (
        "face_run",
        r#"{"query": "face_run", "body": "F2.b0", "face": "F2:end_b"}"#,
    ),
    (
        "draft_analysis",
        r#"{"query": "draft_analysis", "bodies": ["F2.b0"], "pull": {"body": "F2.b0", "face": "F2:end_a"}, "triangles": false}"#,
    ),
    (
        "draft_silhouette",
        r#"{"query": "draft_silhouette", "bodies": ["F2.b0"]}"#,
    ),
    (
        "print_service_check",
        r#"{"query": "print_service_check", "bodies": ["F2.b0"]}"#,
    ),
    ("point_clouds", r#"{"query": "point_clouds"}"#),
    (
        "point_cloud_points",
        r#"{"query": "point_cloud_points", "name": "PointCloud1", "max_points": 10000}"#,
    ),
    (
        "point_cloud_deviation",
        r#"{"query": "point_cloud_deviation", "cloud": "PointCloud1", "body": "F2.b0", "tolerance": 0.1, "worst": 5}"#,
    ),
    (
        "decal_image",
        r#"{"query": "decal_image", "name": "Decal1"}"#,
    ),
    (
        "decal_outline",
        r#"{"query": "decal_outline", "face": {"body": "F1.b0", "face": "F1:top"}, "pixels": [400, 200], "at": [20, 20, 20], "width": 30}"#,
    ),
    ("build_end_caps", r#"{"query": "build_end_caps"}"#),
    ("build_frame_plates", r#"{"query": "build_frame_plates"}"#),
    ("build_trims", r#"{"query": "build_trims"}"#),
    (
        "build_frame_welds",
        r#"{"query": "build_frame_welds", "input": {"members": ["C2"], "frame": true}}"#,
    ),
    (
        "cope_template",
        r#"{"query": "cope_template", "component": "C3", "end": "a"}"#,
    ),
    (
        "build_piping_choices",
        r#"{"query": "build_piping_choices", "choice": {"material": "Stainless steel", "joint": "press", "shape": "elbow_90"}, "at": {"occurrence": "O1", "frame": "end_b"}}"#,
    ),
    ("build_piping_ends", r#"{"query": "build_piping_ends"}"#),
    ("build_piping_cells", r#"{"query": "build_piping_cells"}"#),
    (
        "build_piping_part",
        r#"{"query": "build_piping_part", "occurrence": "O2"}"#,
    ),
    (
        "build_clashes",
        r#"{"query": "build_clashes", "components": ["C12"]}"#,
    ),
    (
        "explode_view",
        r#"{"query": "explode_view", "name": "Explode1", "time": 1.5}"#,
    ),
    (
        "point_cloud_alignment",
        r#"{"query": "point_cloud_alignment", "name": "PointCloud1", "body": "F2.b0", "faces": ["F2:end(r{c1})"], "start": "shape"}"#,
    ),
    (
        "cam_tool_shape",
        r#"{"query": "cam_tool_shape", "tool": {"number": 3, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": "6 mm", "flutes": 3}}"#,
    ),
    (
        "cam_holders",
        r#"{"query": "cam_holders", "name": "BT40-ER32-70"}"#,
    ),
    (
        "cam_holder_from_body",
        r#"{"query": "cam_holder_from_body", "body": "F2.b0"}"#,
    ),
    (
        "cam_tool_bodies",
        r#"{"query": "cam_tool_bodies", "setup": 1}"#,
    ),
    ("cam_table", r#"{"query": "cam_table", "setup": 1}"#),
    ("cam_fixtures", r#"{"query": "cam_fixtures", "setup": 1}"#),
    (
        "min_radius_analysis",
        r#"{"query": "min_radius_analysis", "bodies": ["F2.b0"], "limit": 1, "triangles": false}"#,
    ),
    (
        "minimum_distance",
        r#"{"query": "minimum_distance", "first": [{"body": "F2.b0"}], "second": [{"occurrence": "O1"}], "clearance": 6}"#,
    ),
    (
        "surface_analysis",
        r#"{"query": "surface_analysis", "analysis": {"type": "zebra", "bodies": ["F2.b0"], "direction": "z", "stripes": 12, "width": 0.5}, "geometry": false}"#,
    ),
    (
        "gear_drive_values",
        r#"{"query": "gear_drive_values", "drive": {"type": "planetary", "module": 1, "face_width": 8, "sun_teeth": 18, "planet_teeth": 30, "planets": 3, "fixed": "ring", "planet_bore": 6}}"#,
    ),
    (
        "gear_drive",
        r#"{"query": "gear_drive", "component": "C3"}"#,
    ),
    ("form", r#"{"query": "form", "component": "C3"}"#),
    (
        "installed_libraries",
        r#"{"query": "installed_libraries", "search": "profile 30x30", "limit": 20}"#,
    ),
    (
        "accessibility_analysis",
        r#"{"query": "accessibility_analysis", "bodies": ["F2.b0"], "method": "direction", "direction": "z", "triangles": false}"#,
    ),
    (
        "thickness_analysis",
        r#"{"query": "thickness_analysis", "bodies": ["F2.b0"], "minimum": 1.5, "rules": false, "triangles": false}"#,
    ),
    (
        "cam_setup_work",
        r#"{"query": "cam_setup_work", "changes": {"machine": "mill"}}"#,
    ),
    (
        "cam_auto_bottom",
        r#"{"query": "cam_auto_bottom", "setup": 1, "operation": {"kind": {"type": "pocket"}, "tool": 1}}"#,
    ),
    (
        "board_options",
        r#"{"query": "board_options", "component": "C2"}"#,
    ),
    (
        "cam_lathe_code",
        r#"{"query": "cam_lathe_code", "code": "MGEHR2020-3; MGMN300-M"}"#,
    ),
    (
        "cam_thread_standard",
        r#"{"query": "cam_thread_standard", "standard": "iso_metric", "designation": "M10x1.5"}"#,
    ),
    (
        "cam_turn_face",
        r#"{"query": "cam_turn_face", "setup": 2, "input": {"kind": "face", "body": "F2.b0", "face": "F2:side(c1)"}}"#,
    ),
    (
        "cam_my_post_template",
        r#"{"query": "cam_my_post_template", "dialect": "linuxcnc", "name": "My LinuxCNC"}"#,
    ),
    (
        "cam_my_post_export",
        r#"{"query": "cam_my_post_export", "dialect": "my:shop-grbl"}"#,
    ),
    (
        "image_reference_trace",
        r#"{"query": "image_reference_trace", "name": "Image1", "sketch": "F2"}"#,
    ),
    (
        "cam_tool_uses",
        r#"{"query": "cam_tool_uses", "machine": "mill"}"#,
    ),
    (
        "cam_cutting_calculate",
        r#"{"query": "cam_cutting_calculate", "setup": 1, "operation": 2}"#,
    ),
    ("cam_timeline", r#"{"query": "cam_timeline", "setup": 1}"#),
    (
        "cam_setup_sheet",
        r#"{"query": "cam_setup_sheet", "setup": 1, "design": "Bracket"}"#,
    ),
    (
        "cam_setup_sheet_labels",
        r#"{"query": "cam_setup_sheet_labels"}"#,
    ),
    (
        "cam_sanity_check",
        r#"{"query": "cam_sanity_check", "setup": 1, "design": "Bracket"}"#,
    ),
    (
        "cam_hole_plan",
        r#"{"query": "cam_hole_plan", "setup": 1, "min": 3, "max": 12}"#,
    ),
    (
        "cam_playback",
        r#"{"query": "cam_playback", "setup": 1, "at": {"done": 120, "fraction": 0.5}}"#,
    ),
    (
        "cam_tools_place",
        r#"{"query": "cam_tools_place", "machine": {"id": "router", "machine": {"name": "Router", "controller": "grbl"}, "tools": {"tools": []}}, "tools": [{"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": "6 mm", "flutes": 2}], "reserved": [2]}"#,
    ),
    (
        "cam_tools_export",
        r#"{"query": "cam_tools_export", "machine": {"id": "router", "machine": {"name": "Router", "controller": "grbl"}, "tools": {"tools": [{"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": "6 mm", "flutes": 2}]}}, "format": "csv"}"#,
    ),
    (
        "purchased_items",
        r#"{"query": "purchased_items", "component": "C3"}"#,
    ),
    (
        "cam_edge_chain",
        r#"{"query": "cam_edge_chain", "setup": 1, "body": "F2.b0", "edge": "E{F2:end_b|F2:side(c1)}"}"#,
    ),
    (
        "cam_edge_path",
        r#"{"query": "cam_edge_path", "setup": 1, "body": "F2.b0", "picked": ["E{F2:end_b|F2:side(c1)}"], "to": "E{F2:end_b|F2:side(c3)}"}"#,
    ),
    (
        "surrounding_bodies",
        r#"{"query": "surrounding_bodies", "body": "F2.b0", "occurrence": "O1", "within": 2}"#,
    ),
    (
        "thread_undercut",
        r#"{"query": "thread_undercut", "designation": "M10x1.5"}"#,
    ),
    ("physical_decimals", r#"{"query": "physical_decimals"}"#),
    (
        "property_forms",
        r#"{"query": "property_forms", "names": ["Purchasing"]}"#,
    ),
    (
        "property_form",
        r#"{"query": "property_form", "name": "Purchasing", "owner": "C1"}"#,
    ),
    (
        "assembly_projection_sources",
        r#"{"query": "assembly_projection_sources", "requests": [{"sketch": "F3", "index": 0, "component": "C2", "edited": "O1", "occurrence": "O2", "body": "F2.b0", "source": "F2:end_b", "direction": [0, 0, 1], "design": "/designs/part.mitcad"}]}"#,
    ),
    (
        "placement_features",
        r#"{"query": "placement_features", "picks": [{"occurrence": "O1"}, {"occurrence": "O2", "body": "F2.b0"}]}"#,
    ),
    (
        "save_as_single_body",
        r#"{"query": "save_as_single_body", "occurrence": "O1"}"#,
    ),
    (
        "symmetry_check",
        r#"{"query": "symmetry_check", "bodies": ["F2.b0"], "mode": "faces", "references": [{"body": "F2.b0", "face": "F2:end_a"}, {"body": "F2.b0", "face": "F2:end_b"}], "tolerance": 0.01, "triangles": false}"#,
    ),
    (
        "build_mount_holes",
        r#"{"query": "build_mount_holes", "component": "Bracket", "face": {"body": "F3.b0", "face": "F3:bottom"}}"#,
    ),
    (
        "build_mount_preview",
        r#"{"query": "build_mount_preview", "component": "Bracket", "at": {"occurrence": "O2", "geometry": {"body": "F5.b0", "face": "F5:top"}, "point": [60.5, 40.2, 10]}, "measure_from": {"edge": {"body": "F5.b0", "edge": "E{F5:side1|F5:top}"}}}"#,
    ),
    ("build_mounts", r#"{"query": "build_mounts"}"#),
    (
        "build_mount_shaft_preview",
        r#"{"query": "build_mount_shaft_preview", "component": "Rod", "shaft": {"body": "F4.b0", "face": "F4:side0"}, "point": [20, 203, 1]}"#,
    ),
    (
        "surface_type_analysis",
        r#"{"query": "surface_type_analysis", "bodies": ["F2.b0"], "triangles": false}"#,
    ),
    (
        "order_list",
        r#"{"query": "order_list", "supplier": "wurth", "region": "FI"}"#,
    ),
    (
        "shaft_groove_sizes",
        r#"{"query": "shaft_groove_sizes", "face": {"body": "F2.b0", "face": "F2:side0"}, "kind": "retaining_ring"}"#,
    ),
    ("simulation_studies", r#"{"query": "simulation_studies"}"#),
    (
        "simulation_check",
        r#"{"query": "simulation_check", "study": "Bracket"}"#,
    ),
    (
        "simulation_results",
        r#"{"query": "simulation_results", "study": "Bracket", "load_case": "Service", "at": [100, 5, 10]}"#,
    ),
    (
        "simulation_field",
        r#"{"query": "simulation_field", "study": "Bracket", "load_case": "Service", "quantity": "von_mises", "scale": 0}"#,
    ),
    (
        "simulation_mesh",
        r#"{"query": "simulation_mesh", "study": "Bracket", "worst": 10}"#,
    ),
    (
        "simulation_mesh_body",
        r#"{"query": "simulation_mesh_body", "body": "Body1", "mesh": {"max_size": 5}}"#,
    ),
    (
        "simulation_topology_shape",
        r#"{"query": "simulation_topology_shape", "study": "Bracket", "threshold": 0.5}"#,
    ),
    (
        "simulation_print",
        r#"{"query": "simulation_print", "study": "PrintStrength1"}"#,
    ),
    (
        "simulation_blade",
        r#"{"query": "simulation_blade", "study": "Propeller1"}"#,
    ),
    (
        "simulation_fan",
        r#"{"query": "simulation_fan", "study": "Fan1"}"#,
    ),
    (
        "simulation_airflow_estimate",
        r#"{"query": "simulation_airflow_estimate", "study": "ExternalFlow1"}"#,
    ),
    (
        "simulation_flow_lines",
        r#"{"query": "simulation_flow_lines", "study": "ExternalFlow1", "count": 40}"#,
    ),
    (
        "simulation_vortices",
        r#"{"query": "simulation_vortices", "study": "ExternalFlow1", "strength": 1}"#,
    ),
    (
        "simulation_section_curve",
        r#"{"query": "simulation_section_curve", "study": "ExternalFlow1", "section": {"normal": [0, 1, 0], "share": 0.5}}"#,
    ),
    (
        "simulation_path_curve",
        r#"{"query": "simulation_path_curve", "study": "ExternalFlow1", "path": [{"sketch": "F2", "curve": "c1"}], "quantity": "air_speed"}"#,
    ),
    (
        "simulation_element",
        r#"{"query": "simulation_element", "study": "Static1", "element": 12, "quantity": "von_mises", "averaging": "unaveraged"}"#,
    ),
    (
        "simulation_cooling_estimate",
        r#"{"query": "simulation_cooling_estimate", "study": "Cooling1"}"#,
    ),
    (
        "simulation_impeller",
        r#"{"query": "simulation_impeller", "study": "Pump1"}"#,
    ),
    (
        "simulation_surfaces",
        r#"{"query": "simulation_surfaces", "study": "Aircraft1"}"#,
    ),
    (
        "simulation_flight",
        r#"{"query": "simulation_flight", "study": "Aircraft1", "seconds": 20, "every": 0.5, "controls": [{"t": 0, "elevator": 0}, {"t": 2, "elevator": 0.3}, {"t": 3, "elevator": 0}]}"#,
    ),
    (
        "simulation_flight_modes",
        r#"{"query": "simulation_flight_modes", "study": "Aircraft1"}"#,
    ),
    (
        "simulation_air_forces",
        r#"{"query": "simulation_air_forces", "study": "Aircraft1", "speed": 10, "angle": 4, "sideslip": 0, "controls": {"Elevator": -3}}"#,
    ),
    (
        "loudspeaker_box",
        r#"{"query": "loudspeaker_box", "study": "Loudspeaker1"}"#,
    ),
    (
        "loudspeaker_crossover",
        r#"{"query": "loudspeaker_crossover", "study": "Loudspeaker1", "basis": "radiation"}"#,
    ),
    (
        "loudspeaker_estimate",
        r#"{"query": "loudspeaker_estimate", "study": "Loudspeaker1"}"#,
    ),
    (
        "loudspeaker_picture",
        r#"{"query": "loudspeaker_picture", "study": "Loudspeaker1", "show": "around", "frequency": 500}"#,
    ),
    (
        "simulation_parameters",
        r#"{"query": "simulation_parameters", "study": "Propeller1"}"#,
    ),
    (
        "simulation_comparison",
        r#"{"query": "simulation_comparison", "study": "Propeller1"}"#,
    ),
    (
        "simulation_range",
        r#"{"query": "simulation_range", "study": "Propeller1", "best_by": "efficiency", "goal": "highest"}"#,
    ),
    (
        "simulation_range_estimate",
        r#"{"query": "simulation_range_estimate", "study": "Propeller1", "parameters": [{"parameter": "Pitch", "first": "120 mm", "last": "180 mm", "steps": 5}]}"#,
    ),
    (
        "simulation_mesh_estimate",
        r#"{"query": "simulation_mesh_estimate", "study": "Bracket", "mesh": {"max_size": 2}}"#,
    ),
    (
        "simulation_fatigue_curve",
        r#"{"query": "simulation_fatigue_curve", "study": "Fatigue1"}"#,
    ),
    (
        "rubber_fit",
        r#"{"query": "rubber_fit", "rubber": {"law": "mooney_rivlin", "curve": [[1, 0], [1.2, 0.5], [1.6, 1.1], [2, 1.5]]}}"#,
    ),
    (
        "simulation_bodies_off",
        r#"{"query": "simulation_bodies_off", "study": "Bracket", "bodies": ["F1.b0"]}"#,
    ),
    (
        "sheet_folding",
        r#"{"query": "sheet_folding", "body": "F3.b0", "fold": 2, "degrees": 45, "collision": true}"#,
    ),
    (
        "wing_sections",
        r#"{"query": "wing_sections", "uid": "F1", "op": "split", "section": "p1", "at_ratio": "40 %"}"#,
    ),
    ("wing_info", r#"{"query": "wing_info", "uid": "F1"}"#),
    (
        "wing_structure_info",
        r#"{"query": "wing_structure_info", "uid": "F2"}"#,
    ),
    (
        "wing_production",
        r#"{"query": "wing_production", "uid": "F2"}"#,
    ),
    (
        "wing_structure_comparison",
        r#"{"query": "wing_structure_comparison", "structures": ["F2", "F3"]}"#,
    ),
    (
        "motion_pose",
        r#"{"query": "motion_pose", "motion": {"joint": "Hinge", "motion": "rz"}, "at": 0.5}"#,
    ),
    ("flow_data", r#"{"query": "flow_data", "component": "C2"}"#),
    (
        "thread_profile",
        r#"{"query": "thread_profile", "major": 20, "pitch": 4, "basis": "trapezoidal"}"#,
    ),
    (
        "tolerance_stack",
        r#"{"query": "tolerance_stack", "name": "ToleranceStack1"}"#,
    ),
    (
        "manufacturing_check",
        r#"{"query": "manufacturing_check", "bodies": ["F3.b0"], "method": "Milling", "limits": {"smallest_cutter": 4}}"#,
    ),
    (
        "delete_plan",
        r#"{"query": "delete_plan", "uids": ["F2", "F3", "F5"]}"#,
    ),
    (
        "delete_set_plan",
        r#"{"query": "delete_set_plan", "components": ["O4"], "operations": ["mount:C7"]}"#,
    ),
    ("build_operations", r#"{"query": "build_operations"}"#),
    (
        "spatial_profiles",
        r#"{"query": "spatial_profiles", "sketch": "F2"}"#,
    ),
    (
        "propeller_blade",
        r#"{"query": "propeller_blade", "uid": "F1", "radii": [60, 90]}"#,
    ),
    ("fan", r#"{"query": "fan", "uid": "F1"}"#),
    (
        "fan_start",
        r#"{"query": "fan_start", "kind": "axial", "size": "120 mm", "keep": {"count": 9}}"#,
    ),
    ("detect_sheet_parts", r#"{"query": "detect_sheet_parts"}"#),
    (
        "saw_plan",
        r#"{"query": "saw_plan", "drawing": "Saw Plan 1"}"#,
    ),
    ("saw_plan_parts", r#"{"query": "saw_plan_parts"}"#),
    (
        "driver_data",
        r#"{"query": "driver_data", "component": "C2"}"#,
    ),
];

/// A query's example request, when the catalog has one.
pub fn query_example(name: &str) -> Option<&'static str> {
    QUERY_EXAMPLES
        .iter()
        .find(|(query, _)| *query == name)
        .map(|(_, example)| *example)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::Value;

    use super::*;
    use crate::api_reference::clean;

    #[test]
    fn every_example_is_a_request_of_its_own_external_query() {
        let external: BTreeSet<&str> = mitcad_model_api::classes::external_queries()
            .into_iter()
            .collect();
        let mut seen = BTreeSet::new();
        for (name, example) in QUERY_EXAMPLES {
            assert!(seen.insert(*name), "{name}: listed twice");
            assert!(
                external.contains(name),
                "{name}: an example of a name that is no external query"
            );
            let value: Value = serde_json::from_str(example)
                .unwrap_or_else(|error| panic!("{name}: not JSON ({error}): {example}"));
            assert_eq!(
                value.get("query").and_then(Value::as_str),
                Some(*name),
                "{name}: the example asks another query"
            );
            assert!(!clean::names_ticket(example), "{name}: names a ticket");
        }
    }
}
