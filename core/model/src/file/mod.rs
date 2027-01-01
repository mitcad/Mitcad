// SPDX-License-Identifier: MIT
//! Design file (`.mitcad`): the definition state as human-readable JSON.
//! Geometry is not stored; it is recomputed on open.
//!
//! Version 2 (written by this build, see `v2.rs`) saves the parameters, the
//! features in timeline order with their uids, the body names and the
//! timeline marker. A feature's fields are its definition's serde form (see
//! [`crate::features`]); references are uids (`"F3"`, `"F3.b0"`),
//! topological names (`"E{F2:side(c1[c4,c2])|F2:side(c2[c1,c3])}"`, see
//! [`crate::topo`]) and parameter names (`"d3"`). Version 1 files (V0) are
//! read and converted (`v1.rs`).
//!
//! Loading checks the format, the version, the schema, every reference and
//! the values, with the same checks as the commands, so a file can only
//! describe a timeline the commands could build. Errors say where, e.g.
//! `features[5] (Fillet1): radius: parameter d99 does not exist`.
//!
//! ```json
//! {
//!   "format": "mitcad",
//!   "version": 2,
//!   "units": { "length": "mm", "angle": "deg" },
//!   "parameters": [
//!     { "name": "d1", "expression": "60 mm", "unit": "mm", "value": 60.0,
//!       "comment": "Sketch1 width", "owner": "F1" },
//!     { "name": "d2", "expression": "40 mm", "unit": "mm", "value": 40.0,
//!       "comment": "Sketch1 height", "owner": "F1" },
//!     { "name": "d3", "expression": "d1 / 3", "unit": "mm", "value": 20.0,
//!       "comment": "Extrude1 distance", "owner": "F2" },
//!     { "name": "d4", "expression": "2 mm", "unit": "mm", "value": 2.0,
//!       "comment": "Fillet1 radius", "owner": "F3" }
//!   ],
//!   "features": [
//!     { "uid": "F1", "name": "Sketch1", "type": "sketch", "plane": "xy",
//!       "entities": [
//!         { "id": "c1", "type": "line", "start": "p5", "end": "p6" },
//!         { "id": "c2", "type": "line", "start": "p6", "end": "p7" },
//!         { "id": "c3", "type": "line", "start": "p7", "end": "p8" },
//!         { "id": "c4", "type": "line", "start": "p8", "end": "p5" },
//!         { "id": "p5", "type": "point", "at": [0.0, 0.0], "fixed": true },
//!         { "id": "p6", "type": "point", "at": [60.0, 0.0] },
//!         { "id": "p7", "type": "point", "at": [60.0, 40.0] },
//!         { "id": "p8", "type": "point", "at": [0.0, 40.0] } ],
//!       "constraints": [
//!         { "id": "k1", "type": "horizontal", "line": "c1" },
//!         { "id": "k2", "type": "vertical", "line": "c2" },
//!         { "id": "k3", "type": "horizontal", "line": "c3" },
//!         { "id": "k4", "type": "vertical", "line": "c4" } ],
//!       "dimensions": [
//!         { "id": "k5", "type": "length", "line": "c1", "value": "d1" },
//!         { "id": "k6", "type": "length", "line": "c2", "value": "d2" } ] },
//!     { "uid": "F2", "name": "Extrude1", "type": "extrude",
//!       "profiles": [ { "sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}" } ],
//!       "extent": { "type": "distance", "distance": "d3" }, "operation": "new_body" },
//!     { "uid": "F3", "name": "Fillet1", "type": "fillet", "body": "F2.b0",
//!       "edges": [ "E{F2:side(c1[c4,c2])|F2:side(c2[c1,c3])}" ], "radius": "d4",
//!       "narrow_face_ride": "middle_line" }
//!   ],
//!   "bodies": [ { "uid": "F2.b0", "name": "Body1" } ]
//! }
//! ```
//!
//! `units` are the document's default units: bare numbers in expressions
//! are read in them (a parameter's own unit comes first). A parameter is
//! its `expression` and `unit` (`""` for unitless); `value` is the value
//! when saved (millimetres or radians), for readers of the file, and is
//! not read back. Parameters may refer to parameters later in the list.
//! Files written before expressions have only a `value`: it becomes an
//! expression in millimetres (degrees for a parameter a feature uses as an
//! angle), and a name that is now a unit, function or constant (`m`, `E`,
//! `in`, `PI`) is renamed (`m_1`) with a warning
//! ([`crate::Document::load_warnings`]).
//!
//! A parameter copied from another document may also store
//! `expression_units` (`length`, `angle`): the source defaults for implicit
//! units inside its expression. These stay with the parameter through
//! edits, configuration changes and further copies; its declared `unit`
//! takes precedence for that unit's dimensions. Without this field,
//! expressions follow the document's defaults as before. The record of an
//! equation curve copied from another document, a sketch's or a 3D one,
//! stores them for its formulas and range (mitcad#6908).
//!
//! A parameter with limits (mitcad#665) also stores `min`, `max` and
//! `step` (expression texts in its unit, each only when set) and
//! `"strict": true` (a result outside them is refused instead of clamped);
//! `value` is then the limited value.
//!
//! Optional fields: `units` (millimetres and degrees), a parameter's
//! `comment` and `owner` (the feature whose dimension it is), a feature's
//! `"suppressed": true` and `import_note` (what the importer that made it
//! said, mitcad#170), `"marker": n` (the number of features before the
//! timeline marker, when it is not at the end) and `bodies`, whose entries
//! may add `"visible": false`, a `"material"` and an `"appearance"` (F5).
//! Feature coordinates are millimetres and radians, in the coordinates of
//! the feature's component.
//!
//! Components and occurrences (F6, `crate::assembly`), when the design has
//! any: `components` (`uid`, `name`, the feature that made it as
//! `created_by` and, for New Components (mitcad#7513), the number of the
//! area it is of as `created_for`, a linked file as `link` {`path`, `digest`, `feature`, and
//! `envelope`, the detail size, while it is shown by its envelope, with
//! `frames`, the joints' frames on the design's geometry (mitcad#1276);
//! a build before these fields refuses a design that has them}),
//! `occurrences` (`uid`, `component`, `parent`, `number`, `transform` as
//! rows of a rotation and a translation unless the identity, `grounded`,
//! `"visible": false`), `active_component`, `root_component` (the root's
//! name when renamed) and a feature's `component` when it is not the root
//! (`C0`). Files without them load with every feature in the root. An
//! occurrence `transform` off a rotation within 1e-6 opens as it is; one
//! that drifted further (a positive determinant, every singular value
//! between 0.5 and 1.5: drift older builds compounded over many drags,
//! mitcad#1664, mitcad#1666) is straightened to its nearest rotation with
//! a warning that names the occurrence; a scale, a mirror, a degenerate
//! transform or a number that is not finite refuses the file. Saving never
//! writes a transform that opening would refuse. An occurrence whose
//! `number` an earlier one of its component has (an older Replace Component
//! left such, mitcad#6555) takes the next free number, with a warning.
//!
//! The numbers the next feature and occurrence (mitcad#1320) and component
//! (mitcad#6879) take: `next_feature`, `next_occurrence` and
//! `next_component`, each only where it is not one past the largest uid
//! listed (the largest was deleted, or undone after a file had it,
//! mitcad#6877, or the file the design was saved or restored over had it,
//! mitcad#6880), so that a reload does not give a deleted last feature's,
//! occurrence's or component's uid to a new one: a plate item, a
//! comment and a drawing's recorded bodies keep what they referred to on
//! purpose and would attach to it, and so would a design that links this
//! one's sketches and construction geometry, or this one with its
//! components. Reading takes the larger
//! of the stored number and one past the largest uid listed; a file
//! without them (older versions wrote none) counts on from the largest.
//! Builds that do not know them ignore them with the warning of a newer
//! MitCad's fields (mitcad#1132).
//!
//! A component from a library (mitcad#64) has `library` (`library`, `url`,
//! `rev`, `label`, `component`, `path`, `config`, `license`, `authors`,
//! `designation`; [`crate::library::LibraryRef`]); a design with a table of
//! sizes has `configurations` (`selectors`, `parameters`, `default`,
//! `rows`; [`crate::configurations`]). Both are left out otherwise, so
//! files without them are as before.
//!
//! A design that may be a hybrid assembly without asking (mitcad#171:
//! "don't ask again for this design") has `"hybrid_assembly": true`.
//!
//! A design whose importer set a join tolerance (mitcad#298,
//! `Document::set_join_tolerance`) has `"join_tolerance"` (mm). A component
//! copied from a design with another one than this (mitcad#7119) has its own
//! `"join_tolerance"`, 0 for exact joins in a design that has one.
//!
//! Design policy (mitcad#220, `crate::policy`): `root_policy` and a
//! component's `policy`, objects of the nine settings (`sketches`,
//! `features`, `components`, `attach_to_others`,
//! `attachments_from_others`, `first_sketch_attaches`,
//! `first_sketch_attachments_from_others`, `reference_others`,
//! `references_from_others`), left out while they are the general
//! defaults; a missing setting is its general default (the two
//! first-sketch settings, mitcad#293, read as on).
//!
//! Named views (U5), when there are any: `views` (`name`, `eye`, `target`,
//! `up`, `height`, `"perspective": true`, `"orthographic_faces": true` for
//! Perspective with Orthographic Faces, mitcad#2473).
//!
//! Analyses (mitcad#41), when there are any: `analyses` (`name`,
//! `"visible": false`, `type`: `section` with `plane`, `offset`, `flip`;
//! `print` with `bodies`, `bed_face`, `overhang`, `thin_wall`, `estimate`,
//! mitcad#620, and `min_gap`, mitcad#1519; `draft` with `bodies`, `pull`,
//! `occurrence`, `flip`, `angle`, mitcad#2166; `min_radius` with `bodies`,
//! `faces`, `limit`, mitcad#2518; `minimum_distance` with `first`,
//! `second` (picks: `body`, `face`, `edge`, `vertex`, `occurrence`) and
//! `clearance`, mitcad#2519; `zebra` with `bodies`, `faces`,
//! `direction`, `occurrence`, `stripes`, `width`; `curvature` with
//! `bodies`, `faces`, `kind`, `limit`; `isocurve` with `bodies`, `faces`,
//! `count`, `curvature`, `limit`; `environment` with `bodies`, `faces`,
//! `image`, mitcad#2517; `accessibility` with `bodies`, `method`,
//! `direction`, `plane`, `occurrence`, `flip`, `tool_radius`, `obstacles`
//! (picks: `body`, `occurrence`), mitcad#2638; `interference` with
//! `bodies`, none for every body, always `"visible": false`, mitcad#2664;
//! a body as its uid or as `{"body", "occurrence"}`, mitcad#2685;
//! `thickness` with `bodies`, `minimum`, `maximum`, `rules`, `scale`,
//! mitcad#2639; `curvature_comb` with `curves` (each `{"sketch",
//! "curve"}` or `{"body", "edge"}`, with `occurrence`), `teeth`, `size`,
//! `limit`, mitcad#3636; `symmetry` with `bodies`, `mode` (`reference`,
//! `faces`, `points`), `references`, `occurrences` (left out when none
//! has one), `tolerance`, mitcad#3867; `surface_type` with `bodies`,
//! `faces`, mitcad#5960; `tolerance_stack` with `direction`, `occurrence`,
//! `gap` (picks `a`, `b`), `rows` (`name`, `sign`, `from`, `tolerance`,
//! `distribution`), `general`, `least`, `largest`, `cpk`, `tries`, always
//! `"visible": false`, mitcad#7237; `manufacturing` with `bodies` (none for
//! every visible body), `limits` (the user's, by their keys), `pull`,
//! `occurrence`, `flip`, always `"visible": false`, mitcad#7292).
//!
//! Motion studies and contact sets (mitcad#454), when there are any:
//! `motion_studies` (`name`, `steps`, `keys`: `joint`, `motion`, `points`
//! `[[step, value], …]`) and `contact_sets` (`name`, `occurrences` as paths
//! from the root, `"suppressed": true`), see [`crate::motion`].
//!
//! Selection sets (mitcad#2192), when there are any: `selection_sets`
//! (`name`, `members`: each `{"body": "F2.b0"}`, `{"feature": "F5"}` or
//! `{"occurrence": "O1/O4"}`, a body or feature with the `occurrence` path
//! that places it where that is not the root), see
//! [`crate::SelectionSet`]. Members whose items are gone are left out when
//! the design is read.
//!
//! Accepted overlaps (mitcad#7242), when there are any: `accepted_overlaps`
//! (`id`, `bodies`: the two bodies, each as its uid (every placement) or as
//! `{"body", "occurrence"}`, `"every": true`, `names` when it was accepted,
//! `note`, `extent`: `volume` in mm³, `depth` in mm and `places`, the boxes
//! of its pieces in each body's coordinates, and `limits` when not the
//! usual ones: `volume` in percent, `depth` in mm), see
//! [`crate::AcceptedOverlap`]. A component's `link` has the linked design's
//! own as `overlaps`, in that design's names.
//!
//! Explode views (mitcad#2113), when there are any: `explode_views`
//! (`name`, `component` unless the root, `steps`: each with `name`,
//! `occurrences` as paths from the view's component, `bodies`,
//! `placed_bodies` (mitcad#6653: `body` and the `occurrence` path that
//! places it), `distance` and `direction`, `angle` and `axis` (a direction or axis: `vector`, or
//! `occurrence` and `geometry`, and `"flip": true`), `"trails": false`,
//! `point`, `seconds`, and since mitcad#7285 its identity `id` and its
//! `note`; the view's `last_step` is the largest `id` ever given), see
//! [`crate::explode`]. Steps' occurrences that
//! are gone are refused, as the commands leave none; the `occurrence` of a
//! direction or an axis may be gone, and its step says so (mitcad#6658).
//!
//! The drawing book (mitcad#2448), when anything of it is set:
//! `drawing_book` (`title`, `"cover": true`, `drawings`: each with
//! `source`, the linked design's file as its link saves it (left out for
//! the design's own drawing), `drawing`, its id there, and `name`), see
//! [`crate::DrawingBook`]. A drawing that is gone loads; the book's entries
//! say so.
//!
//! Construction sets (mitcad#2514), when there are any:
//! `construction_sets` (`name`, `component` unless the root, `"active":
//! true` on the active one, `members`: each `{"feature": "F5"}` or
//! `{"body": "F7.b0"}`), see [`crate::ConstructionSet`]. Sets of components
//! that are gone and members whose items are gone are left out when the
//! design is read.
//!
//! The order of the browser's folders (mitcad#8211), when any were reordered:
//! `folder_order`, by the component's uid (`{"C0": {"bodies": ["Glass",
//! "Frame"]}}`; the lists: `components`, `bodies`, `sketches`,
//! `construction`). The folders it does not name come after those it does, in
//! the order of their first items.
//!
//! Purchased items (mitcad#2913), when there are any: `purchased_items`
//! (`designation`, `quantity` and `length` expressions of the design's
//! parameters as written, `length` left out when the item has none,
//! `supplier`, `part_number`, `supplier_url` when set), see
//! [`crate::PurchasedItem`]. They are worked out when they are listed, so an
//! item whose expressions the parameters do not work out loads. A component
//! inserted from a design without options, or standing for a component of
//! one, has the design's items as its design gave them (mitcad#2941):
//! `purchased` of the component, each `designation`, `quantity` (per
//! placement), `length` (mm) when it has one, `supplier`, `part_number`,
//! `supplier_url` when set ([`crate::PurchasedRow`]).
//!
//! The components' flow data (mitcad#7193), when there are any: `flow`
//! (`version`, `sources` by their ids, `components`: a block for each
//! component by its uid, the root's `C0`). A block is written as it was
//! read, also with keys this version does not know; the format is in
//! `docs/libraries.md` (*Flow data*). It is at the top level, so that an
//! older version opens the design. A component inserted without options has
//! the block its design gave it: numbers only, points in place of tables,
//! its own `sources` in it.
//!
//! The components' loudspeaker driver data (mitcad#7998), when there are any:
//! `loudspeakers` (`version`, `components`: a block for each component by its
//! uid, the root's `C0`), at the top level and written as read likewise; the
//! format is in `docs/libraries.md` (*Driver data*).
//!
//! The decimals masses, areas and volumes are shown with in Physical
//! Properties and drawings' title blocks (mitcad#3189), 0 to 6, are
//! `physical_decimals`, left out for the automatic texts (designs saved
//! before read so).
//!
//! Property forms (mitcad#3247), when there are any: `property_forms`
//! (`name`, `fields`: `set`, `key`, `label` unless the key is shown,
//! `editor` (`text`, `number`, `yes_no`, `choice`), `choices` of a choice
//! field, `default` (text, a number, true or false, a choice), `"required":
//! true`), in the order they were saved, see [`crate::PropertyForm`].
//!
//! How the design shows lengths (mitcad#3252) is `length_display`,
//! `fractional_inches` or `feet_inches`, left out for decimals (designs
//! saved before read so; a name this version does not know reads as
//! decimals with a warning).
//!
//! The decimal places sketch lengths are shown with (mitcad#3401), for
//! the length units with a choice of their own, are
//! `sketch_length_decimals`, an object of units by their symbols and
//! their places, 0 to 12 (`{"mm": 5, "in": 6}`); left out when no unit has
//! one, and a unit left out shows 4 places (designs saved before read so).
//! Beside it (mitcad#3618): `sketch_length_trim` (true: decimal sketch
//! lengths without trailing zeros), `sketch_angle_decimals` (the places of
//! sketch angles, 0 to 12) and `sketch_angle_trim`, each left out when as
//! before (false, 4, false), which is how designs saved before read.
//!
//! Saved assembly Positions (mitcad#3395), when there are any:
//! `assembly_positions` (`id`, `name`, `joints`: each `{"joint", "motion",
//! "value"}` in mm or radians, with `"occurrence"` for a flexible
//! occurrence's own value (mitcad#3705), `parameters`: each `{"name", "value"}` or
//! `{"name", "text"}`), see [`crate::assembly_positions`]. A projection's
//! `link` names one by its `position` id.
//!
//! Names given by text formulas (mitcad#3861), when there are any:
//! `name_formulas`, with `components` (formulas by component uid, `C0` the
//! root's) and `bodies` (formulas by body uid), each left out when empty.
//! The components' and bodies' names are saved as they are too; a formula
//! gives its name again only at the next change of what it reads.
//!
//! Point clouds (mitcad#2240), when there are any: `point_clouds` (`name`,
//! `"visible": false`, `occurrence`, `placement` (`linear`, `translation`)
//! unless it is the identity, `origin`, `file_name`, `file_points`,
//! `points`: base64 of little-endian 32-bit floats, x, y, z per point from
//! the origin, `colors`: base64 of r, g, b bytes per point), see
//! [`crate::PointCloud`]. Point Cloud Deviation is an analysis (`type`
//! `point_cloud_deviation` with `cloud`, `body`, `faces`, `tolerance`,
//! `max_samples`, `signed`, `limit`). A full import (mitcad#3363) has no
//! `points` and `colors` but `data`: its point data file (`id`, `count`,
//! `"colored": true`, `bytes`, `low`, `high`), which saving puts into the
//! folder `<design name>.points` beside the design file before the design
//! file is written and opening finds there (a file missing there opens the
//! cloud without its points, with a warning), see
//! [`crate::point_cloud_store`]; a build before this field refuses such a
//! design.
//!
//! The direction of gravity (mitcad#1713), when the design has one:
//! `gravity` (`direction`, a unit vector, and `source`: `geometry`, a
//! reference, `occurrence`, the path it was picked at, `"reverse": true`),
//! see [`crate::gravity`].
//!
//! Properties (mitcad#496), when there are any: `property_types` (`name`,
//! `base`, `values`, `unit`, `default`, `description`) and `properties`
//! (`owner`: `C2`, `O3` or `F7.b0`, `sets`: `name`, `properties`: `key`,
//! `type`, `value`, `source` unless `user`, `imported`, `unit`), see
//! [`crate::properties`]. Computed values are never written.
//!
//! Materials of the design (mitcad#640), when there are any: `materials`
//! (`id`, `name`, `density`, `appearance`, `appearances` (mitcad#1055),
//! `filament`, `based_on`, `class` (mitcad#655: `metal`, `plastic`,
//! `other`; `fdm_plastic` and `resin` since mitcad#1102, written only
//! when chosen for a material without print settings, which older versions
//! refuse, as they refuse `wood`, since mitcad#1552), `version`, `origin`, `properties` and `reference`, mitcad#1213,
//! `machining`: `{"group", "numbers"}`, how it is cut, mitcad#7215)
//! and the components' default materials
//! `component_materials` (`[{"component", "material", "appearance"?}]`), see
//! [`crate::material`]; a body's `material` names a built-in material or
//! one of these.
//!
//! Mass property overrides (mitcad#5822), when there are any:
//! `mass_overrides` (`[{"body"?, "component"?, "occurrence"?, "mass",
//! "center"?, "inertia"?}]`: a body, a body at an occurrence path, a
//! component or an occurrence path by uids `O1/O4`; kg, mm and
//! `[ixx, iyy, izz, ixy, ixz, iyz]` in kg mm² in the target's own
//! coordinates), see `document/mass_overrides.rs`.
//!
//! When components were made and copied (mitcad#6671), where no feature
//! says so: `timeline_entries` (`[{"kind", "occurrence", "after"?}]` in
//! timeline order: `new_component`, `paste`, `paste_new`, `move_features`,
//! `move_to_component`, `insert_component` or `insert_from_library`, the
//! occurrence it placed and the feature it is after, none before them all),
//! and `marker_before_entry`, the occurrence of the entry right after the
//! timeline marker when both are after the same feature; see
//! `document/timeline_entries.rs`. Older designs have none.
//!
//! Printer and process profiles of the design (mitcad#640), when there are
//! any: `print_profiles` (`id`, `name`, `kind`, `values`, `slicer`, `raw`,
//! `based_on`, `version`, `origin`), see [`crate::print_profile`]; the
//! components', occurrences' and bodies' choices and overrides are
//! properties of the `Print Printer` and `Print Process` sets.
//!
//! Annotations (mitcad#702), when there are any: `annotations` (`name`,
//! `kind`, `color` `#rrggbb`, `"visible": false`, `group`, the picks `a`
//! and `b` as the `measure` query's selections: `body` with `face`, `edge`
//! or `vertex`, or `datum`, and `occurrence`; `plane`, `line_offset`,
//! `text_offset`, `format`, `tolerance`, a note's `text` and `at`), see
//! `document/annotations.rs`. Their values are not stored. While every one
//! has only the fields of the measurement objects of mitcad#649 (a
//! dimension's `name`, `kind`, `color`, `visible`, `a`, `b`), they are
//! written as `measurements`, which older versions read; both lists are
//! read as annotations. Since mitcad#894 an annotation's `color` may be
//! `auto` (the neutral annotation colour that follows the view's
//! background, the colour of new annotations); one stored with one of the
//! six colours new annotations took in turn before (`#d9480f`, `#1971c2`,
//! `#2f9e44`, `#c2255c`, `#7048e8`, `#e67700`: the program's choice, not
//! the user's) is read as `auto` and written so when saved again. The
//! height of the annotations' texts set for the design (mm, 0.1 to 1000)
//! is `annotation_text_height`, left out for the automatic one.
//!
//! Comments (mitcad#1119), when there are any: `comments` (`id` `C<n>`,
//! `text`, `target` as the `comments` query gives it, `status`, `"orphaned":
//! true`, `author`, `resolution`, `addressed_by`, `replies` {`author`,
//! `text`, `created`}, `created`, `place` the last known place,
//! `last_name` the last name of a CAM setup, an operation or a toolpath
//! pattern it is pinned to, mitcad#7223: a build without that target
//! refuses the design, as it does one with `"design": true`), see
//! `document/comments.rs`; `next_comment`, the number the next id takes,
//! only where it is not one past the largest listed. A design without
//! comments leaves both out, so older versions read it. Builds without
//! comment support treat both as unknown top-level fields: builds with
//! mitcad#1132 ignore them with a warning; earlier builds refuse them.
//!
//! The images of comments and replies (mitcad#2011), when there are any:
//! `comment_attachments` (`comment` `C<n>`, `reply` the reply's number
//! from 1, left out for the comment's own, `id` `A<n>`, `name` the file's
//! name, `image` {`format` `png` or `jpeg`, `width`, `height`, `data` the
//! file in base64}, each checked against its fields on reading, as image
//! references' are), in the comments' order; `next_comment_attachment`,
//! the number the next id takes, only where it is not one past the largest
//! listed. They are kept apart from `comments` so that builds without
//! them open the design, ignoring both with the warning of a newer MitCad
//! (and saving over it drops the images).
//!
//! Purge volumes set by hand (mitcad#705), when there are any:
//! `purge_volumes` (`[{"from", "to", "volume"}]`: material ids and mm³),
//! see [`crate::print_purge`]; a pair of a material the design no longer
//! has is kept.
//!
//! Print plates (mitcad#1050), when there are any: `print_plates` (`id`,
//! `name`, `items` `[{"body"}` or `{"occurrence": [uids]}` with `count`
//! when not 1`]`, `values`: process values by key), see
//! [`crate::print_plates`]; an item whose body or occurrence is not in the
//! design is kept. Builds without plates treat the field as unknown.
//!
//! Filament changes at print heights (mitcad#1596), when there are any:
//! `filament_changes` (`[{"plate", "changes": [{"height", "kind",
//! "material", "appearance", "message"}]}]`: `plate` a print plate's id,
//! left out for the design's own schedule; heights in mm above the print
//! bed, upwards; `kind` left out for a change, `"pause"` for a pause; an
//! event at a plane or face, mitcad#1643, has `at`, a reference, and
//! perhaps `body` in place of `height`, after those at heights), see
//! [`crate::print_changes`]. Builds without them treat the field as
//! unknown; builds before mitcad#1643 refuse a file with `at`.
//!
//! Nozzles assigned to filaments by hand (mitcad#6676), when there are
//! any: `nozzle_assignments` (`[{"plate", "filaments": [{"material",
//! "appearance", "nozzle", "volume"}]}]`: `plate` a print plate's id, left
//! out for the build of a design without plates; `appearance` left out for
//! every one of the material; `nozzle` from 1; `volume`, the nozzle's
//! volume type by the slicer's number, left out for 0), see
//! [`crate::print_nozzles`]. Builds without them treat the field as
//! unknown.
//!
//! CAM (mitcad#1013), when the design has setups or machines: `cam`
//! (`version`, `machines`: `[{"id", "machine", "tools": {"tools"},
//! "origin"}]`, `setups`: `[{"id", "name", "bodies", "stock", "wcs",
//! "work_offset", "safe_height", "machine", "dialect", "post",
//! "probe_work_zero", "notes", "placement", "operations": [{"id", "name", "kind",
//! "tool", "inputs", "depths", "heights", "cutting", ..., "generated"}]}]`,
//! `next_id`), see [`crate::cam`]: `generated` is the fingerprint of the
//! inputs an operation's toolpath was last generated from; toolpaths are
//! not saved. Read tolerantly: fields a newer MitCad adds inside the
//! section are ignored. Builds without CAM treat the field as unknown.
//! An operation with a `tool_containment` or a `boundary_offset`
//! (mitcad#6938) has `{"kind": "tool_containment"}` as its last input, in
//! the file only: a MitCad that knows neither would cut past the Boundary
//! without a word, and cannot read that input (below).
//! A setup's `stock_material` is `{"from": "body"}` or `{"material":
//! "<id>"}` since mitcad#7215, and `cut_as` the cutting group's word it was
//! before; builds before that, whose `stock_material` is a word, cannot read
//! such a section (the `cam` section they cannot read, below). A word is
//! read as before and stays as it is until the design's next edit.
//!
//! Simulation studies (mitcad#1335), when there are any: `simulation`
//! (`studies`: `[{"name", "kind", "bodies", "materials", "supports",
//! "loads", "load_cases", "mesh", "solver", "contact_tolerance"}]`), see
//! [`crate::simulation`]. Results are not saved (a results folder keeps
//! them), but for the numbers and curves a flow study keeps under names
//! (mitcad#6123: `parameters`, the names of the design's parameters it
//! lists, and `kept_results`: `[{"name", "parameters", "settings",
//! "numbers", "curves", "warnings"}]`, both left out when empty). Read tolerantly as CAM's; builds without studies treat the
//! field as unknown.
//!
//! Drawings of the root and the components (mitcad#707), when there are
//! any: `drawings` (`uid` `D<n>`, `name`, `component` unless the root's,
//! `sheets`: `name`, `size`, `orientation`, `projection`, `title_block`,
//! `units`, `annotations`, `views`: `id`, `kind` {`type` `base`,
//! `projected`, `section` or `detail` with its fields}, `place`, `scale`,
//! `style`, `label`, `subject`, `breaks`, `aligned`), see
//! [`crate::drawing::def`]. Their lines are not stored. Since mitcad#1293
//! a base view placed with the whole component is written with the
//! bodies it showed then (`subject` `{"type": "bodies", "bodies": [{"body",
//! "occurrence"}]}`), which older versions read as chosen bodies; a base
//! view (or a laid out section) without a `subject`, as older versions
//! wrote one, is read as before and pinned to the bodies the 3D view shows
//! at the first recompute ([`crate::Document::take_drawing_notes`]).
//!
//! Appearances of the document (mitcad#46), when there are any:
//! `appearances` (`id`, `name`, `base_color`, `metalness`, `roughness`,
//! `specular`, `transmission`, `ior`, `coat`, `coat_roughness`, `emission`,
//! `emission_color`, `opacity`, and a `texture` {`path`, `size`,
//! `rotation`, `projection`, `data`, and the maps `normal`, `roughness`,
//! `metalness`, `occlusion` {`path`, `data`} and `source`, mitcad#313};
//! and its `class` (mitcad#1102), written only when set, and
//! `filament_rgba` (mitcad#6675), written only when true, which older
//! versions refuse, as they refuse the `projection` `uv` and a map's
//! `channel` (`red`, `green`, `blue`; mitcad#1862) and `factor`
//! (mitcad#1874), and a texture's `tint` (sRGB `[r, g, b]`, mitcad#3712),
//! its `displacement` map with the map's `amount` (mm) and a texture
//! without a base colour `path` (other maps only; both mitcad#4093);
//! parameters left out are the default's), see [`crate::appearance`].
//! Embedded images are in their texture's `data` (base64) unless a map's
//! image is embedded or one image is embedded twice: then the file has
//! `images` (`[{"sha256", "data"}]`, each image once) and the textures and
//! maps refer to them by `"image": "<sha256>"` (mitcad#313).
//!
//! Texture sets fetched for library appearances (mitcad#4092), when there
//! are any: `library_textures` (`[{"appearance", "texture"}]`: a library
//! appearance's id and its texture as an appearance's, every image by
//! `"image": "<sha256>"` in `images`). The look's other parameters are the
//! library's of the version that reads the file; an id that version's
//! library does not have is left out on reading. Older versions open the
//! design with a warning that names the field (an unknown one,
//! mitcad#1132) and show the library's own look. Only the sets of looks
//! the design uses are written (mitcad#5142,
//! `DocState::library_looks_in_use`): a set whose look nothing names any
//! more stays in the open design and is left out of the file, its images
//! with it unless an appearance refers to them. A material's look
//! counts as used while a body shows it (mitcad#5654, mitcad#6411,
//! `Document::looks_shown`).
//!
//! Render settings (mitcad#47), when they are not the defaults: `render`
//! with the sections `environment`, `background`, `ground`, `film` and
//! `output` (mitcad#48; fields left out are the defaults), see
//! [`crate::render_settings`].
//!
//! The display state (P9), when it is not the default: `display` with
//! `"origin": true` (the Origin folder shown), `isolated` (`body` and
//! `occurrence`, or an `occurrence` path), `hidden` (View › Show,
//! mitcad#1287) and `folders` (the components' folders hidden by their
//! eyes, mitcad#1771: `{"C0": {"sketches": true}}`, the root's
//! Annotations folder as `"annotations": true`, mitcad#2041; a design
//! without it has every folder shown); timeline groups are `groups`
//! (`name`, `features`, and `folded: true` for one shown folded at first,
//! mitcad#5579).
//!
//! Typed and published parameters and the design's form (mitcad#2691,
//! `docs/parameter-forms.md`): a parameter has `type` when one was set
//! explicitly, `published` when its own flag is set (`true` or `false`;
//! left out, it follows its group), and its form properties when set
//! (`label`, `help`, `widget`, `value_labels`, `value_pictures`,
//! `visible_when`, `formula`, `per_occurrence`). A file written before
//! has `"favorite": true` for a starred parameter: it opens as
//! `"published": true`, and is
//! written with `published` from then on. `parameter_group_properties`
//! keeps the groups' form properties by path (`label`, `help`, `icon`,
//! `collapsed`, `visible_when`, `published`, `order`: the names of the
//! group's own parameters; `""` holds the order of the parameters of no
//! group).
//!
//! The user parameters' groups (mitcad#2180): a grouped user parameter has
//! its group's path, `"group": "Cabinet/Doors"`, and `parameter_groups`
//! lists every group's path (also of a group that holds no parameter), a
//! parent before its subgroups, in the order they were made. A file
//! written before them has every parameter ungrouped.
//!
//! The parameters' numbers (mitcad#6566): a design that links this one as a
//! skeleton knows its user parameters by them, through renames. A user
//! parameter has its number, `"id": 7`, where it is not one past the number
//! of the parameter listed before it (the first one's is 0), and
//! `next_parameter` is the number the next one takes where that is not one
//! past the last one's (the last ones were deleted, or undone after a file
//! had them, mitcad#6876, or the file the design was saved or restored over
//! had them, mitcad#6878). A file written before
//! them has neither: its parameters are numbered in their order. A linked
//! skeleton's parameter has `linked`: `component` (the linked component),
//! `source` (its number there), `created` (when that design was created, by
//! its statistics; left out while not known, mitcad#6874), `name` and
//! `group` (there), and `"gone": true` while the skeleton no longer has it.
//! Its `expression` is its last value, so that the design opens and builds
//! without the skeleton's file; `references.parameters` of the component's
//! link says that the link took them.
//!
//! A modelled thread stores how its ends are cut (`ends`: `run_out` or
//! `flat`, mitcad#1300). One without it, in a file written before it
//! existed, is read as `flat`, the ends threads were cut with then, so
//! that what refers to them keeps working; commands give a new or edited
//! thread `run_out` ([`crate::features::ThreadDef::settle_ends`]). So
//! does a hole's modelled thread (`thread.ends`, mitcad#1307,
//! [`crate::features::HoleDef::settle_thread_ends`]). The same goes for
//! a modelled thread's undercut's `grooves` (mitcad#5242): read as `flat`
//! without it, `run_in` from a command.
//!
//! A sketch stores its entities with their last solved positions (the
//! start of the next solve), constraints, dimensions, linked projections
//! and texts (`core/model-api/src/reference/README.md`). Sketches of earlier files
//! (`shapes`: rectangles and circles, in version 1 and early version 2) are
//! converted to entities, constraints and dimensions with the same curve
//! ids and parameters, so region keys and face names keep resolving.
//!
//! A mesh body imported with texture coordinates (mitcad#1862, a glTF
//! file's) keeps them as its triangulation's UV nodes in its base
//! feature's B-rep data (OCCT's binary format writes them with the
//! triangulation of a face without a surface); older versions read the
//! data and leave them unused.
//!
//! Version 3 (P12a, a design in a project) is version 2 whose base features
//! refer to their B-rep data in the store of the project the file is in by
//! its SHA-256 (`{"format": "occt", "compression": "zlib", "size": n,
//! "sha256": "…"}`, see [`crate::features::Brep`] and [`project`]); a file
//! is version 3 only when it has such references. Designs in a project (a
//! folder with `.mitcad/project.json` above them) are written so, others as
//! version 2 (a single-file design) with the data inside ([`FileFormat`]). Opening resolves the references
//! from the store; data the store lacks leaves the base feature failing
//! with a message, and opening says so in a warning.
//!
//! The display (`display`: the Origin folder, View › Show, the folders'
//! eyes and the rest of what is hidden or shown) is the design's in both
//! versions (mitcad#7679). In a project only Isolate is per user and not
//! versioned: it is kept apart in `.mitcad/local/display/<path in the
//! project>.json` (`{"format": "mitcad-local", "version": 1, "display":
//! {"isolated": [...]}}`), which opening reads. Builds before that kept the
//! whole display there: a design without `display` takes that one when it
//! is opened, and its next save writes it into the design. A design that
//! had a display and hides nothing any more has an empty one (`{}`), which
//! no old file takes the place of.
//!
//! The design's statistics (mitcad#1088), once a stamped save (the
//! application's Save, [`Document::save_file_stamped`]) wrote them:
//! `statistics` (`created`, `last_saved`, `last_saved_by`,
//! `last_saved_with`, and since mitcad#6378 the totals `open_seconds` and
//! `active_seconds`; see `file/statistics.rs`). They are kept beside the
//! definition, not in it: undo leaves them, and a design comparison does
//! not see them.
//!
//! The design's preview (mitcad#1539), once the application's Save wrote
//! one: `preview` (`format` `png`, `width`, `height`, `data`: the PNG in
//! base64), the 3D view as that save left it, 256 px at most a side, which
//! file managers show through `mitcad-thumbnailer` without loading the
//! design (see `mitcad_model_base::design_preview`). Kept beside the
//! definition like the statistics, and changed with them: a save that
//! changes nothing else keeps the preview the file has
//! ([`Document::save_file_previewed`]); autosave and other plain saves
//! write the one the design was read with. The command line tool's saves
//! (mitcad#5009, [`Document::save_file_drawing_preview`], `drawn_preview.rs`)
//! keep a preview the design has and draw one where it has none: the bodies
//! it shows from the isometric view, by the model's software renderer, 256
//! x 192 pixels; a design with no body to draw is saved without one, with a
//! warning. A preview that
//! cannot be read is left out with a warning. Builds before it treat the
//! field as unknown.
//!
//! Top-level fields this build does not know (mitcad#1132) are ignored:
//! a newer MitCad wrote them (`future_notes`, say), and a field added later
//! must not keep an older build from opening the design. Opening names
//! them in a warning ([`crate::Document::load_warnings`]: "this design was
//! written by a newer MitCad: the fields `future_notes`, `next_future_note` were
//! not read") and keeps them with the file they were read from
//! ([`Document::unknown_fields`]). This build cannot write them back, so
//! saving over that file drops them ([`Document::fields_dropped_by_saving`]
//! tells it before the save; the application asks first, Save As to a new
//! file keeps the old one as it is); a save over it clears them, a save to
//! another file keeps them. Unknown fields inside the known ones (a
//! feature's, a parameter's) are still errors that say where, and so is a
//! newer `version`. Builds before this rule refuse a design with an
//! unknown top-level field.
//!
//! Modeled Threads of library components (mitcad#6716): `modeled_threads`,
//! the uids of the features that make them (`["F7"]`), at the top level and
//! not in the features, so that a build before it opens the design with the
//! warning above. It makes those components again from the library design
//! the file keeps, with their threads as thread data; a component linked
//! with its own components is shown by its bodies saved in the file, their
//! threads modeled, until its options change there.
//!
//! The names linked designs gave their joints, as-built joints, rigid
//! groups, constraint sets and motion links (mitcad#7367):
//! `linked_feature_names`, by the uid of the feature made for each
//! (`{"F12": "Hinge"}`), at the top level and not in the links' trees, for
//! the same reason. A feature called otherwise was renamed in the design. A
//! design without them, or saved by a build before them, takes its linked
//! designs' names when it next reads them.
//!
//! What failed in the linked designs when they were last read while the
//! rest of them came in (mitcad#7658): `linked_failures`, by the uid of the
//! feature that holds a design's bodies (`{"F7": [{"feature": "Right",
//! "message": "…"}]}`, with a `detail` for agents where it says more), at
//! the top level for the same reason. That feature warns of them without the
//! design being read again. A design saved by a build before them has none
//! until it next reads the linked design.
//!
//! Which components of linked designs those have from libraries
//! (mitcad#7679): `linked_library_parts`, by the uid of the component made
//! for each (`{"C5": true}`), at the top level for the same reason. Their
//! origins are hidden until the user shows them
//! (`document/library_origins.rs`). A link without them takes them when it
//! next reads its design.
//!
//! The files that linked designs link their components from in turn
//! (mitcad#8096): `linked_nested_files`, by the uid of the component made for
//! each (`{"C5": {"path": "parts/pin.mitcad", "digest": "…"}, "C6": null}`;
//! null: the linked design's own component, or a library's), at the top
//! level for the same reason. `path` is relative to the linked design's
//! folder and `digest` is of the design the bodies here are from, so that a
//! change of the file shows (`document/nested_links.rs`). A link without
//! them takes them when it next reads its design.
//!
//! What linked components took beyond their designs' files (mitcad#8165, Update
//! All Links): `linked_through`, by the component's uid, at the top level for
//! the same reason. `{"C52": {"C6": "…", "C6/C1": "…"}}`: the component's
//! bodies are those of its design with the designs that its links C6, and C1
//! of the design C6 links, had then, by their digests, though its file has
//! others (`document/link_rebuilds.rs`). Without it a component is as its
//! design's file.
//!
//! The mass overrides in effect in the linked designs (mitcad#8185):
//! `linked_masses`, by the linked component's uid, at the top level for the
//! same reason. `{"C3": [{"of": {"body": "F2.b0", "mass": 2.0}}]}`: `of` as
//! an entry of `mass_overrides`, in the linked design's names; for a
//! component's, `occurrences` that place it there and, when it stands for
//! some of its bodies only, those `bodies`; `whole` for the one component
//! the design stands for; `places` (`{"occurrence", "transform"}`) where the
//! design has the coordinates of a given center, for a link without its
//! components (`document/linked_masses.rs`). A link without them takes them
//! when it next reads its design.
//!
//! How components linked from design files were named (mitcad#7917):
//! `linked_component_names`, by the component's uid, at the top level for
//! the same reason. `"own"`: in this design. `{"source": {"source":
//! "Bracket", "base": "Bracket", "given": "Bracket (Long)"}}`: after the
//! linked design, with its Component name (left out where it has none), what
//! the component is named by, and the name given before it was made unique
//! (`document/linked_component_names.rs`). A linked component without one
//! keeps the name it has.
//!
//! What the rows of copied library parts set beside their options
//! (mitcad#8163): `library_row_dimensions`, by the component's uid
//! (`{"C1": [{"name": "k", "parameter": 7, "value": 3.5}]}`), at the top
//! level for the same reason: the parameter's name in the library, the copy's
//! own parameter by its number (left out when it was gone as the copy was saved
//! as a design) and the row's value, in mm or rad, or a text
//! (`document/modified_parts.rs`). A copy without them is not compared.
//!
//! Components with options that do not build, as they last built (mitcad#7978):
//! `last_built_parts`, by the uid of the feature that makes each
//! (`{"F7": {"source": "S1", "config": "Low", "values": {"H": 20.0}}}`), at the
//! top level for the same reason. The design it was made from stays in
//! `library_sources`. What uses the component's faces is followed from it when
//! the component builds again (`document/linked_faces/built.rs`), and it goes
//! then. One whose feature or design is not in the file is left out.
//!
//! Extrusions up to an object that go by their offset, as before MitCad
//! 0.97 (mitcad#7491, `extrude_directions.rs`): `directions_by_offset`,
//! their uids (`["F7"]`), at the top level for the same reason. A file with
//! it, an empty one too, lists them all; without it the program that saved
//! the file last tells which extrusions are such.
//!
//! Sweeps round closed paths with each of their sides in two faces, as before
//! MitCad 0.97 (mitcad#7741, `sweep_starts.rs`): `sweeps_with_older_start`,
//! their uids (`["F5"]`), at the top level for the same reason and read the
//! same way.
//!
//! Extrusions of a body face named by the first of its pieces though it was
//! one face, in a design saved before this list (W-847,
//! `whole_profile_faces.rs`): `whole_profile_faces`, their uids (`["F130"]`),
//! at the top level for the same reason. A file with it, an empty one too,
//! lists them all; without it the programs that had the design tell which
//! extrusions are such.
//!
//! The bodies' grain directions and directions down onto the print bed that
//! follow what moves the bodies (mitcad#7673, `document/body_directions.rs`):
//! `directions_before_moves`, the bodies' fields that are kept as the body
//! lay before a Move/Copy, an Align or a body transfer
//! (`{"F2.b0": ["grain", "print_down"]}`), at the top level for the same
//! reason; only of bodies that such a feature moves. A direction of such a
//! body that is not listed was saved by a build before this: it is on the
//! body as that lies.
//!
//! A `cam` section this build cannot read (mitcad#2581: a value of another
//! build or of a newer one, two operations with one id) does not keep the
//! design from opening either: the design opens without its CAM (no
//! machines, setups or operations), the rest read and checked as always,
//! and a second warning says what is wrong with it ("the design's CAM
//! could not be read, so it opened without its machines, setups and
//! operations: …"). It is kept like the unknown fields
//! ([`UnknownFields::unreadable_cam`]): saving over the file it was read
//! from drops it, so the application asks first, and the warnings say
//! that this MitCad could not read the CAM, not that a newer one wrote it.
//! A section that reads opens as before, and a file broken anywhere else
//! is still refused.
//!
//! The conversation saved with a single-file design (mitcad#3289, the chat
//! panel's Save Conversation to Model): `conversation` (`format`
//! `mitcad-conversation`, `version`, `saved`, `entries`: the chat history's
//! entries of the conversation, see `core/mcp/src/chat/history.rs`), last
//! of all. Kept beside the definition like the statistics and the preview:
//! later saves of the single file keep it, while a save in a project's
//! form leaves it out and the document lets it go, so that no project
//! version holds it; [`conversation`] finds and takes it out of a file's
//! text for the version history and MitCad Cloud. One that cannot be read
//! is left out with a warning. Builds before it treat the field as
//! unknown.
//!
//! Work recovered from an autosave (mitcad#2587) is read from text that
//! no longer has the unknown fields nor the CAM that could not be read:
//! the application has the document keep what its file has
//! ([`Document::keep_fields_not_read`]), so that a save over that file
//! asks first as it does for the design read from it.

pub(crate) mod project;
// A project's settings, shared and of this computer (mitcad#89).
pub mod settings;
mod v1;
pub(crate) mod v2;
// The top id numbers a design file leaves free (mitcad#944).
mod id_reserve;
// The design's statistics: created, last saved, by whom, with which
// MitCad (mitcad#1088).
mod statistics;
pub(crate) use self::statistics::KeptStatistics;
pub use self::statistics::{DesignStatistics, SaveStamp, SessionTime, utc_text};
// The preview the file carries for file managers (mitcad#1539).
pub use mitcad_model_base::design_preview::DesignPreview;
// The conversation saved with a single-file design (mitcad#3289).
pub mod conversation;
// A project's part numbering and the part numbers its designs store
// (mitcad#3538).
pub use mitcad_model_leaves::file::part_numbering;
// Sketch splines saved in a form the geometry kernel cannot build, made in
// the form it builds when the design loads (mitcad#4817).
mod kernel_splines;
// The check right before a design file is replaced: mitcad-cli refuses a
// destination open in a running MitCad (mitcad#5703).
mod write_guard;
pub use self::write_guard::{
    DesignWriteGuard, check_design_write, check_design_write_by, set_design_write_guard,
};
// A project's new B-rep and drafting files held back until the guard lets
// the save through: a refused save leaves none (mitcad#5718).
mod held_store;
use self::held_store::HeldStore;
// The state a recovery copy is written from (mitcad#5863).
mod recovery_state;
pub use self::recovery_state::RecoveryState;
// Which trial version saved a design, and the copy a trial keeps of a
// design it saves over (mitcad#5973).
mod origin;
// The numbers of a file that another version of the design replaces: its
// parameters' (mitcad#6878), features', occurrences' and components'
// (mitcad#6880).
pub mod parameter_numbers;
// A file replaced or removed only while nobody saves it (mitcad#6889, an
// update of a MitCad Cloud project).
mod exchange;
pub use self::exchange::FileExchange;
// Whether two design files differ at most in what is hidden or shown
// (mitcad#7679, a sync's question).
pub use crate::document::{is_link_digest_of, same_but_display};
// What the names of a coil's faces mean in a design saved before the coil
// said it (mitcad#7056).
mod coil_names;
// Which way the extrusions up to an object of an older design go
// (mitcad#7491).
mod extrude_directions;
// How many faces the sides of an older design's sweep round a closed path
// have (mitcad#7741).
mod sweep_starts;
// Which extrusions of an older design name a whole face by one of its pieces
// (W-847).
mod whole_profile_faces;

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use self::project::{
    BREP_DIR, BlobStore, FsStore, GITATTRIBUTES, GITIGNORE, LOCAL_DIR, MemoryStore, PROJECT_MARKER,
    Project, brep_path, check_writable, rename_retrying, shown_path, write_atomically,
};
// The drawings' 2D drafting chunk files of a project (mitcad#4734).
pub use self::project::DRAFTING_DIR;
use crate::document::{DisplayState, DocState, Document, LinkedCopies};
use crate::drawing::shared::SharedDrawing;
use crate::expr::is_reserved_name;
use crate::features::{Brep, FeatureDef, FeatureEntry};
use crate::kernel::Kernel;
pub use crate::sha256::Sha256;
pub use mitcad_drafting::save::chunk_path;

/// Value of the `"format"` field.
pub(crate) const FORMAT: &str = "mitcad";
/// The newest version this build reads; it writes it for files that refer
/// to a project's B-rep store.
pub(crate) const VERSION: u64 = 3;
/// The version of files with all their data inside.
pub(crate) const SINGLE_VERSION: u64 = 2;

/// How [`Document::save_file`] writes a design file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFormat {
    /// Version 3 in a project, else a single-file design.
    Auto,
    /// A single-file design with the B-rep data inside (version 2): outside
    /// projects, for sharing one file, autosave and the import's process.
    Single,
    /// The B-rep data in the project's store (version 3); the file must be
    /// in a project.
    Project,
}

/// A design file that could not be read or written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesignError {
    /// Reading or writing a file failed.
    Io(String),
    /// The design file is rejected.
    File(FileError),
    /// A version 3 file was asked for outside a project.
    NotInProject(String),
}

impl fmt::Display for DesignError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(message) => f.write_str(message),
            Self::File(error) => error.fmt(f),
            Self::NotInProject(path) => write!(
                f,
                "{path} is not in a MitCad project (a folder with {PROJECT_MARKER} \
                 in it or above it)"
            ),
        }
    }
}

impl std::error::Error for DesignError {}

impl From<FileError> for DesignError {
    fn from(error: FileError) -> Self {
        Self::File(error)
    }
}

/// Rejected design file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileError {
    /// The text is not valid JSON.
    Syntax(String),
    /// Valid JSON without the MitCad format marker.
    NotADesign,
    /// Missing, malformed or unsupported file version.
    Version(String),
    /// The JSON does not match the schema of its version.
    Schema(String),
    /// A reference or a value is invalid.
    Invalid(String),
    /// A trial version of this channel saved it, and this MitCad cannot
    /// read it (mitcad#5973).
    Trial(String),
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(message) => write!(f, "not valid JSON: {message}"),
            Self::NotADesign => write!(
                f,
                "not a MitCad design file (\"format\": \"{FORMAT}\" is missing)"
            ),
            Self::Version(message) => f.write_str(message),
            Self::Schema(message) | Self::Invalid(message) => {
                write!(f, "invalid design file: {message}")
            }
            Self::Trial(channel) => write!(
                f,
                "saved by MitCad Trial ({channel}); it uses features this version does not know"
            ),
        }
    }
}

impl std::error::Error for FileError {}

/// The top-level fields of a design file that this build did not read
/// (mitcad#1132), and the file they were read from (None for text read
/// without a path: a version's; recovered work takes them from its file,
/// [`Document::keep_fields_not_read`]). See the module's documentation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnknownFields {
    pub file: Option<PathBuf>,
    /// Their names, sorted: the fields a newer MitCad wrote.
    pub fields: Vec<String>,
    /// What is wrong with the design's CAM section when this build could
    /// not read it (mitcad#2581): the design opened without its machines,
    /// setups and operations, and saving over the file drops them. A
    /// newer build, the same one or another build may have written it.
    pub unreadable_cam: Option<String>,
}

impl UnknownFields {
    /// Every top-level field of the file that was not read, sorted: the
    /// unknown ones and `cam` when it could not be read.
    pub fn not_read(&self) -> Vec<String> {
        let mut all = self.fields.clone();
        if self.unreadable_cam.is_some() {
            all.push("cam".to_owned());
            all.sort();
        }
        all
    }

    /// The warnings on opening the design: the unknown fields
    /// ([`unknown_fields_warning`]), then the CAM that could not be read
    /// ([`unreadable_cam_warning`]).
    pub fn warnings(&self) -> Vec<String> {
        let mut warnings = Vec::new();
        if !self.fields.is_empty() {
            warnings.push(unknown_fields_warning(&self.fields));
        }
        if let Some(reason) = &self.unreadable_cam {
            warnings.push(unreadable_cam_warning(reason));
        }
        warnings
    }

    /// The warning before saving over the file they were read from: what
    /// the save drops, worded for what was not read (mitcad#1132,
    /// mitcad#2581). None when nothing was left unread.
    pub fn dropping_warning(&self) -> Option<String> {
        match (self.fields.as_slice(), &self.unreadable_cam) {
            ([], None) => None,
            (fields, None) => Some(dropped_fields_warning(fields)),
            ([], Some(_)) => Some(
                "saving over this design drops its CAM (machines, setups and operations), which \
                 this MitCad could not read"
                    .to_owned(),
            ),
            ([field], Some(_)) => Some(format!(
                "saving over this design drops its CAM (machines, setups and operations), which \
                 this MitCad could not read, and the field `{field}` that a newer MitCad wrote"
            )),
            (fields, Some(_)) => Some(format!(
                "saving over this design drops its CAM (machines, setups and operations), which \
                 this MitCad could not read, and the fields {} that a newer MitCad wrote",
                quoted_list(fields)
            )),
        }
    }
}

/// `` `a`, `b` `` for a message.
fn quoted_list(fields: &[String]) -> String {
    fields
        .iter()
        .map(|f| format!("`{f}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The warning on opening a design with unknown top-level fields
/// (mitcad#1132): "this design was written by a newer MitCad: the field
/// `future_notes` was not read".
pub fn unknown_fields_warning(fields: &[String]) -> String {
    // One whole message for one field and for several (mitcad#3005).
    let listed = quoted_list(fields);
    if fields.len() == 1 {
        format!("this design was written by a newer MitCad: the field {listed} was not read")
    } else {
        format!("this design was written by a newer MitCad: the fields {listed} were not read")
    }
}

/// The warning on opening a design whose CAM section this build could not
/// read (mitcad#2581), with what is wrong with it.
pub fn unreadable_cam_warning(reason: &str) -> String {
    format!(
        "the design's CAM could not be read, so it opened without its machines, setups and \
         operations: {reason}"
    )
}

/// The warning before saving over the file the unknown top-level fields
/// were read from (mitcad#1132).
pub fn dropped_fields_warning(fields: &[String]) -> String {
    // One whole message for one field and for several (mitcad#3005).
    let listed = quoted_list(fields);
    if fields.len() == 1 {
        format!(
            "saving over this design drops the field {listed} that a newer MitCad wrote and this \
             MitCad did not read"
        )
    } else {
        format!(
            "saving over this design drops the fields {listed} that a newer MitCad wrote and this \
             MitCad did not read"
        )
    }
}

/// Whether `a` and `b` name the same file: their real paths when both
/// exist, else their absolute paths.
fn same_file(a: &Path, b: &Path) -> bool {
    let resolve = |p: &Path| std::fs::canonicalize(p).or_else(|_| std::path::absolute(p));
    matches!((resolve(a), resolve(b)), (Ok(a), Ok(b)) if a == b)
}

impl<K: Kernel> Document<K> {
    /// The design file of this document as a single file, pretty-printed
    /// (see [`crate::file`]): version 2 with the B-rep data inside, unless a
    /// base feature's data is missing (a reference that was not resolved),
    /// which keeps its reference and makes the file version 3.
    pub fn to_json(&self) -> String {
        // Without the assembly shown while it is edited in place
        // (mitcad#2321).
        self.json_from_state(&self.saved_state())
    }

    fn json_from_state(&self, state: &DocState) -> String {
        // A single file: with the conversation saved with it (mitcad#3289).
        v2::save_with_shown(
            state,
            &self.design_statistics(),
            self.kept_design_preview().as_ref(),
            self.kept_conversation().as_ref(),
            self.looks_shown(state).as_ref(),
        )
    }

    /// The conversation saved with this single-file design (mitcad#3289,
    /// [`conversation`]), as its file gave it or as it was set since;
    /// None without one.
    pub fn design_conversation(&self) -> Option<serde_json::Value> {
        self.kept_conversation()
    }

    /// Sets the conversation the design's single file saves with it from
    /// now on (Save Conversation to Model, mitcad#3289); None: none. Not a
    /// change of the design: undo leaves it, and a save in a project's
    /// form leaves it out. A snapshot whose envelope is wrong is refused
    /// ([`conversation::check`]).
    pub fn set_design_conversation(
        &self,
        snapshot: Option<serde_json::Value>,
    ) -> Result<(), DesignError> {
        if let Some(snapshot) = &snapshot {
            conversation::check(snapshot).map_err(|e| DesignError::File(FileError::Invalid(e)))?;
        }
        self.set_kept_conversation(snapshot);
        Ok(())
    }

    /// `state` as it is written over the design file whose bytes are
    /// `existing`, if there is one: new parameters, features, occurrences
    /// and components take no number that its own have had, since the
    /// designs that link the file follow them by their numbers (mitcad#6878,
    /// mitcad#6880: an older version saved over the design). The document
    /// gives none of them from now on either. A design that was never in a
    /// file is another one than the file's, no version of it: it stays as it
    /// is, so that a design made again by the same steps has the same
    /// numbers whatever the file held.
    fn state_over<'s>(&self, existing: Option<&[u8]>, state: &'s DocState) -> Cow<'s, DocState> {
        let next = existing
            .filter(|_| self.was_in_file())
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .map(parameter_numbers::numbers_had)
            .unwrap_or_default();
        self.note_numbers(next);
        let own = state.next_numbers();
        if own.or_later(next) == own {
            return Cow::Borrowed(state);
        }
        let mut kept = state.clone();
        kept.reserve_numbers(next);
        Cow::Owned(kept)
    }

    /// [`Document::to_json`] for a program that writes the text to `path`
    /// itself: over a design file there, new parameters, features,
    /// occurrences and components take none of its numbers, as with
    /// [`Document::save_file`] (mitcad#6878, mitcad#6880).
    pub fn to_json_over(&self, path: &Path) -> String {
        let existing = std::fs::read(path).ok();
        let state = self.saved_state();
        self.json_from_state(&self.state_over(existing.as_deref(), &state))
    }

    /// Writes a single-file copy of the design with `snapshot` as its
    /// saved conversation to `path` (mitcad#3289: a design in a project
    /// saves its conversation so, outside the project, so that no project
    /// version holds it), whole or not at all; the document stays as it
    /// is. Relative links are rebased from the folder of `previous`, the
    /// design's own file, as Save As does. `path` in a project is refused.
    /// Returns the text written.
    pub fn save_copy_with_conversation(
        &self,
        previous: &Path,
        path: &Path,
        snapshot: &serde_json::Value,
    ) -> Result<String, DesignError> {
        conversation::check(snapshot).map_err(|e| DesignError::File(FileError::Invalid(e)))?;
        if Project::find(path).is_some() {
            return Err(DesignError::File(FileError::Invalid(
                "a copy with the conversation is saved outside projects, so that no project \
                 version holds the conversation"
                    .to_owned(),
            )));
        }
        let absolute = |path: &Path| {
            std::path::absolute(path)
                .map_err(|e| DesignError::Io(format!("cannot resolve {}: {e}", path.display())))
        };
        let (previous, target) = (absolute(previous)?, absolute(path)?);
        let mut state = self.saved_state().into_owned();
        if let (Some(from), Some(to)) = (previous.parent(), target.parent()) {
            DocState::link_rebaser(from, to)(&mut state);
        }
        let existing = std::fs::read(path).ok();
        let state = self.state_over(existing.as_deref(), &state);
        let json = v2::save_with_shown(
            &state,
            &self.design_statistics(),
            self.kept_design_preview().as_ref(),
            Some(snapshot),
            self.looks_shown(&state).as_ref(),
        );
        write_atomically(path, json.as_bytes())
            .map_err(|e| DesignError::Io(format!("cannot write {}: {e}", shown_path(path))))?;
        self.note_saved_numbers(&state);
        self.note_in_file();
        Ok(json)
    }

    /// The design file of this document as a project versions it (version
    /// 3): base features' B-rep data goes into `store` (what it has already
    /// is not written again) and the file refers to it; Isolate is left
    /// out, being per user ([`Document::save_file`] keeps it apart). Without
    /// base features and Isolate it is the same as [`Document::to_json`].
    pub fn to_project_json(&self, store: &dyn BlobStore) -> std::io::Result<String> {
        // Without the assembly shown while it is edited in place
        // (mitcad#2321).
        let mut json = self.project_definition(&self.saved_state(), store)?;
        json.push_str(&v2::stamp_text(
            &self.design_statistics(),
            self.kept_design_preview().as_ref(),
            None,
        ));
        Ok(json)
    }

    /// The definition's text ([`v2::definition_text`]) of `state` as a
    /// project versions it ([`Document::to_project_json`]).
    fn project_definition(
        &self,
        state: &DocState,
        store: &dyn BlobStore,
    ) -> std::io::Result<String> {
        let looks_shown = self.looks_shown(state);
        // Drawings' 2D drafting into the project's chunk files
        // (mitcad#4734), where the store has them.
        let chunks = store.drafting_chunks();
        let drafted = chunks.is_some() && state.drawings.iter().any(|d| d.drafting.get().is_some());
        let own_display = self.has_own_display();
        if state.display.isolated.is_empty()
            && !state
                .features
                .iter()
                .any(|f| matches!(f.def, FeatureDef::Base(_)))
            && state.library_sources.is_empty()
            && !drafted
        {
            return Ok(v2::definition_text(
                state,
                looks_shown.as_ref(),
                own_display,
            ));
        }
        let mut written = HashSet::new();
        let mut referring = state.clone();
        referring.display = state.display.without_isolation();
        referring.library_sources = state.library_sources.to_references(store)?;
        for entry in &mut referring.features {
            let FeatureDef::Base(base) = &entry.def else {
                continue;
            };
            let mut base = base.clone();
            for body in &mut base.bodies {
                let sha256 = body.brep.sha256();
                if !body.brep.is_reference() && !written.contains(&sha256) {
                    if !store.contains(&sha256)? {
                        let stored = body.brep.stored().expect("not a reference");
                        store.put(&sha256, &stored)?;
                    }
                    written.insert(sha256);
                }
                body.brep = body.brep.to_reference();
            }
            *entry = Arc::new(FeatureEntry {
                def: FeatureDef::Base(base),
                ..(**entry).clone()
            });
        }
        // Only the chunks edited since the last save are written
        // (`DrawingDrafting::with_chunks_in`).
        if let Some(chunks) = chunks {
            for drawing in &mut referring.drawings {
                if drawing.drafting.get().is_none() {
                    continue;
                }
                let saved = drawing
                    .drafting
                    .with_chunks_in(chunks)
                    .map_err(std::io::Error::other)?;
                SharedDrawing::make_mut(drawing).drafting = saved;
            }
        }
        Ok(v2::definition_text(
            &referring,
            looks_shown.as_ref(),
            own_display,
        ))
    }

    /// Writes the design file to `path`, whole or not at all (a temporary
    /// file renamed over it), in `format`; returns the text written. In a
    /// project the B-rep files are written once the process's guard lets
    /// the save through (a refused save leaves none, mitcad#5718) and
    /// before the design file, so an interruption leaves at most files
    /// nothing refers to, and what is isolated goes to the project's
    /// per-user state ([`Project::local_state_path`]; as far as it can be
    /// written: it is no part of the design). Over a design file, new parameters, features,
    /// occurrences and components take no number that its own have had
    /// (mitcad#6878, mitcad#6880), unless this design was never in a file.
    pub fn save_file(&self, path: &Path, format: FileFormat) -> Result<String, DesignError> {
        self.save_state(path, format, &self.saved_state())
    }

    /// Writes `state` to `path` in `format` ([`Document::save_file`]).
    #[doc(hidden)]
    pub fn save_state(
        &self,
        path: &Path,
        format: FileFormat,
        state: &DocState,
    ) -> Result<String, DesignError> {
        let existing = std::fs::read(path).ok();
        let state = self.state_over(existing.as_deref(), state);
        let text = self.file_text(path, format, &state)?;
        self.write_design_file(path, &state, text)
    }

    /// Writes `text`, the [`Document::file_text`] of `state` for `path`,
    /// with the statistics and the preview the document has now. `state`:
    /// as it goes over the file at `path` (`state_over`).
    fn write_design_file(
        &self,
        path: &Path,
        state: &DocState,
        text: FileText,
    ) -> Result<String, DesignError> {
        let absolute = std::path::absolute(path)
            .map_err(|e| DesignError::Io(format!("cannot resolve {}: {e}", path.display())))?;
        // Replacing a directory entry can succeed even when the existing
        // design itself is read-only. Check access to the actual target.
        check_writable(path)
            .map_err(|e| DesignError::Io(format!("cannot write {}: {e}", shown_path(path))))?;
        let end = self.file_end(&text);
        let FileText {
            definition: mut json,
            project,
            held,
        } = text;
        json.push_str(&end);
        // Immediately before anything beside the design or the design itself
        // is written, after the B-rep data and the text took their time:
        // the process's guard (mitcad-cli: a destination open in a running
        // MitCad, mitcad#5703) may refuse it.
        check_design_write(path).map_err(DesignError::Io)?;
        // The project's new B-rep and drafting chunk files, held back until
        // now (mitcad#5718), before the design file that refers to them.
        if let Some(held) = &held {
            held.write().map_err(|e| {
                DesignError::Io(format!(
                    "cannot write the B-rep data of {} to {}: {e}",
                    path.display(),
                    held.dir().display()
                ))
            })?;
        }
        // A project's file that holds a saved conversation (a single-file
        // design in a folder made a project, not recorded yet) keeps it in
        // a copy outside the project before it is written without it
        // (mitcad#3472); the document holds one only when its file gave it.
        let mut kept = None;
        if project.is_some() && self.kept_conversation().is_some() {
            let existing = std::fs::read(path)
                .ok()
                .and_then(|data| String::from_utf8(data).ok())
                .filter(|text| conversation::has_conversation(text));
            if let Some(existing) = existing {
                kept = conversation::keep_outside_project(path, &existing).map_err(|e| {
                    DesignError::Io(format!(
                        "{} holds a chat conversation saved in it that could not be kept in a \
                         copy outside the project, so the design was not saved: {e}",
                        path.display()
                    ))
                })?;
            }
        }
        // The points of full imports go beside the design before the design
        // file that names them (mitcad#3363).
        place_point_data(path, state)?;
        // The first save of a trial version over a design it did not write
        // keeps the design as it was beside it (mitcad#5973).
        let before_trial = origin::keep_before_trial(path).map_err(|e| {
            DesignError::Io(format!(
                "a copy of {} from before this trial version could not be made, so the design \
                 was not saved: {e}",
                shown_path(path)
            ))
        })?;
        if before_trial.is_some() {
            self.set_before_trial_copy(before_trial);
        }
        write_atomically(path, json.as_bytes())
            .map_err(|e| DesignError::Io(format!("cannot write {}: {e}", shown_path(path))))?;
        // A design that links this file follows its parameters
        // (mitcad#6876), features and occurrences (mitcad#6877) and
        // components (mitcad#6879) by their numbers.
        self.note_saved_numbers(state);
        self.note_in_file();
        if project.is_some() {
            // In a project the design holds no saved conversation
            // (mitcad#3289): its file was written without it, and later
            // copies leave it out too.
            self.set_kept_conversation(None);
            if kept.is_some() {
                self.set_conversation_copy(kept);
            }
        }
        if let Some(local) = project.and_then(|p| p.local_state_path(path)) {
            // The rest of the display is in the design now (mitcad#7679),
            // that of an older MitCad's local file too.
            if !state.display.without_isolation().is_default() {
                self.keep_own_display();
            }
            let isolated = &self.state().display.isolated;
            let _ = if isolated.is_empty() {
                std::fs::remove_file(&local)
            } else {
                let text = serde_json::json!({
                    "format": LOCAL_FORMAT, "version": 1, "display": {"isolated": isolated},
                });
                write_atomically(&local, format!("{text:#}\n").as_bytes())
            };
        }
        if let Some(directory) = absolute.parent() {
            self.set_source_directory(directory);
        }
        // The file the unknown fields were read from no longer has them
        // (mitcad#1132); another file's save leaves them to that one.
        if !self.fields_dropped_by_saving(path).is_empty() {
            self.set_unknown_fields(UnknownFields::default());
        }
        Ok(json)
    }

    /// The top-level fields of the design file this document was read
    /// from that this build did not read (mitcad#1132): a newer MitCad
    /// wrote them; and its CAM section when it could not be read
    /// (mitcad#2581). Empty for a design without them, and after a save
    /// over that file.
    pub fn unknown_fields(&self) -> UnknownFields {
        self.kept_unknown_fields()
    }

    /// The fields saving to `path` drops (mitcad#1132): the top-level
    /// fields not read ([`UnknownFields::not_read`]: the unknown ones, and
    /// `cam` when it could not be read, mitcad#2581) when `path` is the
    /// file they were read from, none for another file. The application
    /// asks before such a save.
    pub fn fields_dropped_by_saving(&self, path: &Path) -> Vec<String> {
        let unknown = self.kept_unknown_fields();
        let not_read = unknown.not_read();
        match &unknown.file {
            Some(file) if !not_read.is_empty() && same_file(file, path) => not_read,
            _ => Vec::new(),
        }
    }

    /// Keeps with the document what the design file at `path` has that
    /// this build does not read ([`fields_not_read`]), as if the document
    /// had been read from that file (mitcad#2587), in place of what it
    /// kept: work recovered from an autosave is read from text that no
    /// longer has the fields a newer MitCad wrote nor the CAM section that
    /// could not be read, so that a save over its file would drop them
    /// unasked. A missing file has nothing to drop: nothing is kept. Text
    /// at `path` that is no design file this build opens is an error, and
    /// the document keeps what it had. Returns what it keeps now.
    pub fn keep_fields_not_read(&self, path: &Path) -> Result<UnknownFields, DesignError> {
        let absolute = std::path::absolute(path)
            .map_err(|e| DesignError::Io(format!("cannot resolve {}: {e}", path.display())))?;
        let unknown = match std::fs::read_to_string(path) {
            Ok(json) => UnknownFields {
                file: Some(absolute),
                ..fields_not_read(&json)?
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => UnknownFields::default(),
            Err(e) => {
                return Err(DesignError::Io(format!(
                    "cannot read {}: {e}",
                    path.display()
                )));
            }
        };
        self.set_unknown_fields(unknown.clone());
        Ok(unknown)
    }

    /// The text [`Document::save_file`] writes to `path` in `format`, up to
    /// its end ([`Document::file_end`]), and the project the file is in
    /// when it goes there. In a project the B-rep and drafting chunk files
    /// it refers to are held in memory ([`FileText::held`]), not written
    /// yet (mitcad#5718).
    fn file_text(
        &self,
        path: &Path,
        format: FileFormat,
        state: &DocState,
    ) -> Result<FileText, DesignError> {
        let project = match format {
            FileFormat::Single => None,
            FileFormat::Auto => Project::find(path),
            FileFormat::Project => Some(
                Project::find(path)
                    .ok_or_else(|| DesignError::NotInProject(path.display().to_string()))?,
            ),
        };
        let (definition, held) = match &project {
            Some(project) => {
                let held = HeldStore::new(project.store());
                let definition = self.project_definition(state, &held).map_err(|e| {
                    DesignError::Io(format!(
                        "cannot write the B-rep data of {} to {}: {e}",
                        path.display(),
                        held.dir().display()
                    ))
                })?;
                (definition, Some(held))
            }
            None => (
                v2::definition_text(state, self.looks_shown(state).as_ref(), false),
                None,
            ),
        };
        Ok(FileText {
            definition,
            project,
            held,
        })
    }

    /// The end of the design file `text` is of, with the statistics and the
    /// preview the document has now; a single file's with the conversation
    /// saved with it (mitcad#3289).
    fn file_end(&self, text: &FileText) -> String {
        let conversation = match text.project {
            Some(_) => None,
            None => self.kept_conversation(),
        };
        v2::stamp_text(
            &self.design_statistics(),
            self.kept_design_preview().as_ref(),
            conversation.as_ref(),
        )
    }

    /// [`Document::save_file`] as the application's Save does it
    /// (mitcad#1088): the design's statistics stamped with `stamp` (the
    /// time, the user, MitCad's version; `created` too for a new design)
    /// when the file changes. A save that would write what the file
    /// already holds (nothing changed, or only what is isolated of a
    /// design in a project) leaves the statistics and the file's bytes as
    /// they were, so that it records no new version. A save that fails
    /// keeps the statistics before it. The folder must exist: unlike
    /// [`Document::save_file`], this makes none (mitcad#7821).
    pub fn save_file_stamped(
        &self,
        path: &Path,
        format: FileFormat,
        stamp: &SaveStamp,
    ) -> Result<String, DesignError> {
        self.save_file_previewed(path, format, stamp, None)
    }

    /// [`Document::save_file_stamped`] with `preview`, the 3D view as the
    /// application's Save sees it, as the design's preview (mitcad#1539).
    /// It replaces the one the design has together with the statistics:
    /// only when the file changes otherwise too, so that a save of an
    /// unchanged design (the view only turned) records no new version.
    /// Without a `preview` the design keeps the one it has. A save that
    /// fails keeps the preview before it.
    pub fn save_file_previewed(
        &self,
        path: &Path,
        format: FileFormat,
        stamp: &SaveStamp,
        preview: Option<DesignPreview>,
    ) -> Result<String, DesignError> {
        self.save_previewed_state(path, format, stamp, preview, &self.saved_state())
    }

    /// Saves a previously named design as another file, preserving the
    /// targets of its relative design links (mitcad#2754). A failed save
    /// leaves the document and its edit history at the old location.
    pub fn save_file_as_previewed(
        &mut self,
        previous: &Path,
        path: &Path,
        format: FileFormat,
        stamp: &SaveStamp,
        preview: Option<DesignPreview>,
    ) -> Result<String, DesignError> {
        self.save_rebased(previous, path, None, |document, state| {
            document.save_previewed_state(path, format, stamp, preview, state)
        })
    }

    /// Writes the design read from `previous` to `path` with `write`, given
    /// the state whose relative links name their original targets from the
    /// new folder, or their copies in `copies` (mitcad#6383); the
    /// document's own links follow once it is written.
    #[doc(hidden)]
    pub fn save_rebased(
        &mut self,
        previous: &Path,
        path: &Path,
        copies: Option<&LinkedCopies>,
        write: impl FnOnce(&Self, &DocState) -> Result<String, DesignError>,
    ) -> Result<String, DesignError> {
        let absolute = |path: &Path| {
            std::path::absolute(path)
                .map_err(|e| DesignError::Io(format!("cannot resolve {}: {e}", path.display())))
        };
        let previous = absolute(previous)?;
        let target = absolute(path)?;
        let (from, to) = match (previous.parent(), target.parent()) {
            (Some(from), Some(to)) if from != to => (from, to),
            _ => return write(self, &self.saved_state()),
        };
        let keep = DocState::link_rebaser(from, to);
        let rebase = |state: &mut DocState| match copies {
            Some(copies) => {
                copies.relink(state, from, to);
            }
            None => keep(state),
        };
        let json = {
            let mut state = self.saved_state().into_owned();
            rebase(&mut state);
            write(self, &state)?
        };
        self.rebase_link_paths(rebase);
        Ok(json)
    }

    fn save_previewed_state(
        &self,
        path: &Path,
        format: FileFormat,
        stamp: &SaveStamp,
        preview: Option<DesignPreview>,
        state: &DocState,
    ) -> Result<String, DesignError> {
        let before = self.kept_statistics();
        let preview_before = self.kept_design_preview();
        let existing = std::fs::read(path).ok();
        let state = self.state_over(existing.as_deref(), state);
        // The long text once (mitcad#7379): what is compared with the file
        // and what is written differ by their ends alone.
        let text = self.file_text(path, format, &state)?;
        let unchanged = existing.is_some_and(|bytes| {
            bytes.strip_prefix(text.definition.as_bytes()) == Some(self.file_end(&text).as_bytes())
        });
        // A folder renamed or removed while the design was open is not made
        // again (mitcad#7821): the design would be saved apart from the
        // folder the user has, and count as saved.
        if std::fs::metadata(project::folder_of(path))
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            return Err(DesignError::Io(format!(
                "cannot write {}: its folder does not exist",
                shown_path(path)
            )));
        }
        if !unchanged {
            self.set_kept_statistics(before.stamped(stamp));
            if let Some(preview) = preview {
                self.set_kept_design_preview(Some(preview));
            }
        }
        let written = self
            .write_design_file(path, &state, text)
            .inspect_err(|_| {
                self.set_kept_statistics(before);
                self.set_kept_design_preview(preview_before);
            })?;
        // The design is this file now: its computed File name follows it
        // (mitcad#6006; Save As too). A plain save_file (a copy, a version)
        // leaves the name.
        self.set_file_name_from_path(path);
        Ok(written)
    }

    /// The preview the design's file carries, or the one the last save
    /// given a preview wrote (mitcad#1539); None for a design without one.
    pub fn design_preview(&self) -> Option<DesignPreview> {
        self.kept_design_preview()
    }

    /// The design's statistics as its file has them, or as the last
    /// stamped save wrote them (mitcad#1088): `created` unknown for a
    /// design whose file was saved before MitCad kept them.
    pub fn design_statistics(&self) -> DesignStatistics {
        self.kept_statistics().file
    }

    /// How long the design has been open and worked on in the open session
    /// (mitcad#6378), as the application counts it from its opening: the
    /// next stamped save that changes the file adds to the totals what
    /// they do not hold yet. No change of the design.
    pub fn set_session_time(&self, time: SessionTime) {
        let mut kept = self.kept_statistics();
        kept.session = time;
        self.set_kept_statistics(kept);
    }

    /// What of the open session the totals hold already (mitcad#6378).
    pub fn counted_session_time(&self) -> SessionTime {
        self.kept_statistics().counted
    }

    /// The same design read from its file again in place of `before`
    /// (Revert, a newer version): the session goes on, so what `before`
    /// has added to the totals is not added once more.
    pub fn continue_session(&self, before: &Self) {
        let earlier = before.kept_statistics();
        let mut kept = self.kept_statistics();
        kept.session = earlier.session;
        kept.counted = earlier.counted;
        self.set_kept_statistics(kept);
    }

    /// Reads a design file of any version from `path`, its B-rep data
    /// from the store of the project it is in. Nothing is evaluated yet.
    pub fn load_design(path: &Path, kernel: K) -> Result<Self, DesignError> {
        let json = std::fs::read_to_string(path)
            .map_err(|e| DesignError::Io(format!("cannot read {}: {e}", path.display())))?;
        Ok(Self::from_json_at(&json, path, kernel)?)
    }

    /// Reads the text of the design file at `path` (read by the caller),
    /// its B-rep data from the store of the project the path is in.
    pub fn from_json_at(json: &str, path: &Path, kernel: K) -> Result<Self, FileError> {
        let absolute = std::path::absolute(path)
            .map_err(|e| FileError::Invalid(format!("cannot resolve {}: {e}", path.display())))?;
        let loaded = load_parts_at(json, path)?;
        // A file without statistics was saved before MitCad kept them
        // (mitcad#1088): its creation is not known. An empty design's file
        // (a project's New Design writes one) is created when first saved.
        let new = loaded.state.features.is_empty();
        // The fields a newer MitCad wrote and the CAM that could not be
        // read, with the file saving over which drops them (mitcad#1132,
        // mitcad#2581).
        let unknown = UnknownFields {
            file: Some(absolute.clone()),
            fields: loaded.unknown_fields,
            unreadable_cam: loaded.unreadable_cam,
        };
        let mut document = Document::from_state(kernel, loaded.state)
            .with_warnings(loaded.warnings)
            .with_statistics(KeptStatistics::read(loaded.statistics, new))
            .with_design_preview(loaded.preview)
            .with_conversation(loaded.conversation)
            .with_unknown_fields(unknown)
            .with_own_display(loaded.own_display);
        if let Some(directory) = absolute.parent() {
            document.set_source_directory(directory);
        }
        // Its computed File name (mitcad#6006).
        document.set_file_name_from_path(&absolute);
        // The design policy of the project the file is in (mitcad#4973).
        document.set_project_policy(crate::project_policy::of_file(&absolute));
        Ok(document)
    }

    /// Reads a design file, its B-rep data from `store` (e.g. an older
    /// version's, P12b).
    pub fn from_json_in(json: &str, store: &dyn BlobStore, kernel: K) -> Result<Self, FileError> {
        let Loaded {
            mut state,
            mut warnings,
            statistics,
            preview,
            unknown_fields,
            unreadable_cam,
            conversation,
            own_display,
        } = load_parts(json)?;
        resolve(&mut state, store, &mut warnings);
        Ok(Document::from_state(kernel, state)
            .with_warnings(warnings)
            .with_statistics(KeptStatistics::read(statistics, false))
            .with_design_preview(preview)
            .with_own_display(own_display)
            .with_conversation(conversation)
            .with_unknown_fields(UnknownFields {
                file: None,
                fields: unknown_fields,
                unreadable_cam,
            }))
    }

    /// The design file of this document with the timeline marker at
    /// `marker` (clamped to the timeline). An edit rolls the marker back
    /// while it is open; the application's autosave writes the marker the
    /// edit restores (P8). The document does not change.
    pub fn to_json_with_marker(&self, marker: usize) -> String {
        let mut saved = self.saved_state();
        let marker = marker.min(saved.features.len());
        if marker != saved.marker {
            // On the side of the entries the edit rolled it back from
            // (mitcad#6671).
            saved
                .to_mut()
                .put_marker(marker, None, self.marker_side.as_ref());
        }
        self.json_from_state(&saved)
    }

    /// Reads a design file of version 1, 2 or 3. Nothing is evaluated yet;
    /// call [`Document::recompute`] to build the geometry. Values the
    /// timeline accepts but recompute rejects, like a zero width, load and
    /// are then reported by recompute, as after a parameter change. The
    /// B-rep references of a version 3 file stay unresolved (their base
    /// features fail); [`Document::load_design`] and
    /// [`Document::from_json_at`] find the project's store.
    ///
    /// Text without statistics (an import's design, recovered work) is a
    /// new design's: its first stamped save sets `created` (mitcad#1088).
    pub fn from_json(json: &str, kernel: K) -> Result<Self, FileError> {
        let loaded = load_parts(json)?;
        Ok(Document::from_state(kernel, loaded.state)
            .with_warnings(loaded.warnings)
            .with_statistics(KeptStatistics::read(loaded.statistics, true))
            .with_design_preview(loaded.preview)
            .with_own_display(loaded.own_display)
            .with_conversation(loaded.conversation)
            .with_unknown_fields(UnknownFields {
                file: None,
                fields: loaded.unknown_fields,
                unreadable_cam: loaded.unreadable_cam,
            }))
    }
}

/// The definition state of a design file (version 1, 2 or 3) and what
/// loading changed. B-rep references stay unresolved.
#[doc(hidden)]
pub fn load_state(json: &str) -> Result<(DocState, Vec<String>), FileError> {
    load_parts(json).map(|loaded| (loaded.state, loaded.warnings))
}

/// A design file's drawings with their 2D drafting, read only
/// (mitcad#5810: Insert's blocks of another design): its definition state
/// alone, nothing built, the drafting of a project's design read from the
/// project's chunk files. Each drawing's id, name and drafting (None for
/// one without drafting, or whose chunk files are missing).
pub fn read_design_drawings(
    path: &Path,
) -> Result<Vec<mitcad_drafting::blocks::import::SourceDrawing>, DesignError> {
    let json = std::fs::read_to_string(path)
        .map_err(|e| DesignError::Io(format!("cannot read {}: {e}", path.display())))?;
    let (state, _) = load_state(&json)?;
    let store = Project::find(path).map(|project| project.store());
    let chunks = store.as_ref().and_then(|s| s.drafting_chunks());
    Ok(state
        .drawings
        .iter()
        .map(|drawing| {
            let mut drafting = drawing.drafting.clone();
            if drafting.is_unread()
                && let Some(chunks) = chunks
            {
                // A chunk file missing leaves the drawing without blocks.
                let _ = drafting.read_chunks(chunks);
            }
            mitcad_drafting::blocks::import::SourceDrawing {
                id: drawing.uid.to_string(),
                name: drawing.name.clone(),
                drafting: drafting.get().map(|d| Arc::new(d.clone())),
            }
        })
        .collect())
}

/// A design file's text as a save computes it ([`Document::file_text`]):
/// the project it is saved into, if any, and that project's new B-rep and
/// drafting chunk files, held back until the save may write (mitcad#5718).
struct FileText {
    /// Up to the file's end ([`v2::definition_text`]).
    pub definition: String,
    pub project: Option<Project>,
    pub held: Option<HeldStore>,
}

/// What a design file gives: its definition state, what loading changed,
/// its statistics, if it has any (mitcad#1088), its preview, if it has one
/// (mitcad#1539), its top-level fields that this build does not know
/// (mitcad#1132), and what is wrong with its CAM section when this build
/// could not read it (mitcad#2581).
struct Loaded {
    pub state: DocState,
    pub warnings: Vec<String>,
    statistics: Option<DesignStatistics>,
    pub preview: Option<DesignPreview>,
    pub unknown_fields: Vec<String>,
    pub unreadable_cam: Option<String>,
    /// The conversation saved with it (mitcad#3289), checked.
    conversation: Option<serde_json::Value>,
    /// It says what is hidden (mitcad#7679), if only that nothing is.
    own_display: bool,
}

/// Takes out of a design file's object (of `version`, its header
/// checked, its statistics and preview taken out) what this build does not
/// read as part of the definition: the top-level fields a newer MitCad
/// wrote, and the CAM section, read (mitcad#1132, mitcad#2581).
fn take_not_read(
    value: &mut serde_json::Value,
    version: u64,
) -> (Vec<String>, Result<Option<crate::cam::CamState>, String>) {
    // Top-level fields a newer MitCad wrote are ignored, with a warning
    // (mitcad#1132). Version 1 files are older than every such field.
    let unknown_fields = match version {
        1 => Vec::new(),
        _ => v2::take_unknown_fields(value),
    };
    // A CAM section this build cannot read (another build's value, two
    // operations with one id) does not lock the model out (mitcad#2581):
    // the design opens without its CAM, says why, and is kept from being
    // saved over unasked like the unknown fields. Version 1 files have no
    // CAM.
    let cam = match version {
        1 => Ok(None),
        _ => v2::take_cam(value),
    };
    (unknown_fields, cam)
}

/// What the text of a design file has that this build does not read
/// (mitcad#2587): the top-level fields a newer MitCad wrote (mitcad#1132)
/// and what is wrong with its CAM section when it cannot be read
/// (mitcad#2581), without a file (see [`Document::keep_fields_not_read`]).
/// Nothing else of the design is read; text that is not a design file
/// this build opens (invalid JSON, a newer version) is an error.
pub fn fields_not_read(json: &str) -> Result<UnknownFields, FileError> {
    let json = json.strip_prefix('\u{feff}').unwrap_or(json);
    let mut value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| FileError::Syntax(e.to_string()))?;
    let version = check_header(&value)?;
    // Read apart from the definition, as load_parts does: no unknown fields.
    if let Some(top) = value.as_object_mut() {
        top.remove("statistics");
        top.remove(mitcad_model_base::design_preview::FIELD);
        top.remove(conversation::FIELD);
    }
    let (fields, cam) = take_not_read(&mut value, version);
    Ok(UnknownFields {
        file: None,
        fields,
        unreadable_cam: cam.err(),
    })
}

/// [`load_state`] with the file's statistics.
fn load_parts(json: &str) -> Result<Loaded, FileError> {
    // Some Windows editors start UTF-8 text with a byte order mark.
    let json = json.strip_prefix('\u{feff}').unwrap_or(json);
    let mut value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| FileError::Syntax(e.to_string()))?;
    // A design another trial version saved that this build cannot read
    // says so (mitcad#5973).
    let writer = origin::WrittenBy::take(&mut value);
    load_value(json, value).map_err(|e| origin::WrittenBy::explain(writer.as_ref(), e))
}

/// [`load_parts`] of the file's text and its JSON value.
fn load_value(json: &str, mut value: serde_json::Value) -> Result<Loaded, FileError> {
    // The B-rep data inside the file decodes within one budget, so that
    // many bodies cannot ask for many times one body's limit (mitcad#928).
    let _budget = crate::features::base::FileBudget::start();
    let version = check_header(&value)?;
    let own_display = value.get("display").is_some_and(|d| !d.is_null());
    // The statistics are no part of the definition (mitcad#1088): taken
    // out before the definition is read.
    let statistics = match value
        .as_object_mut()
        .and_then(|top| top.remove("statistics"))
    {
        None => None,
        Some(statistics) => Some(
            serde_json::from_value::<DesignStatistics>(statistics)
                .map_err(|e| FileError::Schema(format!("statistics: {e}")))?,
        ),
    };
    // Nor is the preview (mitcad#1539): one that cannot be read is left
    // out with a warning, and the design opens as it would without it.
    let preview = value
        .as_object_mut()
        .and_then(|top| top.remove(mitcad_model_base::design_preview::FIELD))
        .filter(|preview| !preview.is_null())
        .map(DesignPreview::from_value);
    // Nor is the conversation saved with it (mitcad#3289): one that cannot
    // be read is left out with a warning, as the preview is.
    let conversation = value
        .as_object_mut()
        .and_then(|top| top.remove(conversation::FIELD))
        .filter(|saved| !saved.is_null())
        .map(|saved| conversation::check(&saved).map(|()| saved));
    // What the names of a coil's faces mean, by the program that saved the
    // file: the next save writes its own (mitcad#7056). (Version 1 files
    // have no coils.)
    if version != 1 {
        coil_names::settle(&mut value, statistics.as_ref());
    }
    // Which way its extrusions up to an object go, by the same program
    // (mitcad#7491).
    let directions = extrude_directions::saved(&value, statistics.as_ref());
    // And whether its sweeps are of that time (mitcad#7741).
    let older_sweeps = sweep_starts::saved_before(&value, statistics.as_ref());
    // And whether it lists the extrusions of whole faces named by a piece
    // (W-847).
    let whole_faces_listed = whole_profile_faces::listed(&value);
    let (unknown_fields, cam) = take_not_read(&mut value, version);
    let (mut state, mut warnings) = match version {
        1 => v1::load(json),
        _ => v2::load(value),
    }?;
    let unreadable_cam = match cam {
        Ok(None) => None,
        Ok(Some(cam)) => {
            state.cam = cam;
            None
        }
        Err(reason) => Some(reason),
    };
    let unknown = UnknownFields {
        file: None,
        fields: unknown_fields,
        unreadable_cam,
    };
    warnings.splice(0..0, unknown.warnings());
    let UnknownFields {
        fields: unknown_fields,
        unreadable_cam,
        ..
    } = unknown;
    let preview = match preview {
        None => None,
        Some(Ok(preview)) => Some(preview),
        Some(Err(e)) => {
            warnings.push(format!("the design's preview is left out: {e}"));
            None
        }
    };
    let conversation = match conversation {
        None => None,
        Some(Ok(conversation)) => Some(conversation),
        Some(Err(e)) => {
            warnings.push(format!(
                "the conversation saved with the design is left out: {e}"
            ));
            None
        }
    };
    // Ids in the top of their type would leave the session too few to
    // hand out (mitcad#944).
    id_reserve::check(&state)?;
    // Driven dimensions of older files get their reference parameters, and
    // stored ones their kind (mitcad#231).
    state
        .settle_references()
        .map_err(|e| FileError::Invalid(e.to_string()))?;
    // A flange's profile sketch on a fixed plane of its own follows the
    // flange's wall from now on (mitcad#1776).
    state.settle_flange_profiles();
    // A part placed from a library before its library gave its material
    // gets it now (mitcad#1817): never a silent default.
    state.settle_library_materials();
    // A Build part whose derived part was given another source names that
    // one from now on (mitcad#7465): the cut list lists it.
    state.settle_build_sources();
    // The extrusions up to an object of a design saved before MitCad 0.97
    // go the way they went then (mitcad#7491).
    extrude_directions::settle(&mut state, directions);
    // Its sweeps round closed paths have the faces they had then, which its
    // later features name (mitcad#7741).
    if older_sweeps {
        sweep_starts::settle(&mut state);
    }
    // An older design's extrusions of a whole face named by the first of its
    // pieces find it (W-847), where the programs that had it tell that it was
    // whole (W-1010).
    if !whole_faces_listed {
        whole_profile_faces::settle(&mut state, statistics.as_ref());
    }
    // Splines a sketch saved in a form the geometry kernel cannot build
    // (Insert DXF before mitcad#4682) are made in the form it builds, the
    // same curves, and the warnings say so (mitcad#4817).
    warnings.extend(kernel_splines::settle(&mut state));
    Ok(Loaded {
        state,
        warnings,
        statistics,
        preview,
        unknown_fields,
        unreadable_cam,
        conversation,
        own_display,
    })
}

/// The definition state of the design file at `path` (its text read by
/// the caller), its B-rep references resolved from the store of the
/// project the path is in; inserted components read other files with it.
#[doc(hidden)]
pub fn load_state_at(json: &str, path: &Path) -> Result<(DocState, Vec<String>), FileError> {
    load_parts_at(json, path).map(|loaded| (loaded.state, loaded.warnings))
}

/// When the design of the design file `text` was created, by its statistics
/// (mitcad#1088), the rest of the text skipped; None when it does not say.
pub(crate) fn design_created(text: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Header {
        #[serde(default)]
        statistics: Option<DesignStatistics>,
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    serde_json::from_str::<Header>(text)
        .ok()?
        .statistics?
        .created
}

/// Whether a file of a design with `parameters` keeps numbers of theirs
/// (mitcad#6566): one from a MitCad before that has none, nor has one whose
/// parameters' numbers are their places, none ever deleted.
pub(crate) fn keeps_parameter_numbers(parameters: &crate::parameters::Parameters) -> bool {
    let (ids, next) = v2::parameter_ids_out(parameters);
    next.is_some() || ids.iter().any(Option::is_some)
}

/// [`load_state_at`] with the file's statistics and unknown fields.
/// Puts the point data files of the design's full imports into the folder
/// beside the design file at `path` (mitcad#3363,
/// [`crate::point_cloud_store::place_beside`]). A file found nowhere (its
/// cloud opened without its points, with a warning) is left out: the design
/// keeps naming it.
fn place_point_data(path: &Path, state: &DocState) -> Result<(), DesignError> {
    for cloud in &state.point_clouds {
        let Some(data) = &cloud.data else {
            continue;
        };
        match crate::point_cloud_store::place_beside(path, data) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(DesignError::Io(format!(
                    "cannot keep the points of point cloud {} beside {}: {e}",
                    cloud.name,
                    path.display()
                )));
            }
        }
    }
    Ok(())
}

/// Finds the point data files of the design's full imports beside the
/// design file at `path` (mitcad#3363); a warning for each found nowhere.
fn find_point_data(path: &Path, state: &DocState, warnings: &mut Vec<String>) {
    let records: Vec<&crate::point_cloud_store::StoredPoints> = state
        .point_clouds
        .iter()
        .filter_map(|c| c.data.as_ref())
        .collect();
    if records.is_empty() {
        return;
    }
    let folder = crate::point_cloud_store::design_folder(path)
        .and_then(|f| f.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    for missing in crate::point_cloud_store::find_beside(path, &records) {
        if let Some(cloud) = state
            .point_clouds
            .iter()
            .find(|c| c.data.as_ref() == Some(missing))
        {
            warnings.push(format!(
                "the points of point cloud {} are missing: the folder {folder} is not beside the \
                 design file; the cloud is kept and shows its points again when the folder is back",
                cloud.name
            ));
        }
    }
}

fn load_parts_at(json: &str, path: &Path) -> Result<Loaded, FileError> {
    let mut loaded = load_parts(json)?;
    find_point_data(path, &loaded.state, &mut loaded.warnings);
    let (state, warnings) = (&mut loaded.state, &mut loaded.warnings);
    match Project::find(path) {
        Some(project) => {
            // Drawings' 2D drafting alone is data in the store too
            // (mitcad#5929).
            if needs_store(state) {
                resolve(state, &project.store(), warnings);
            }
            if let Some(local) = local_display(&project, path, warnings) {
                if loaded.own_display {
                    state.display.isolated = local.isolated;
                } else {
                    // Saved before the design kept its display
                    // (mitcad#7679): this computer's, until a save writes
                    // it into the design.
                    state.display = local;
                    loaded.own_display = !state.display.without_isolation().is_default();
                }
            }
        }
        None => {
            if has_references(state) {
                warnings.push(format!(
                    "{} is not in a MitCad project (a folder with {PROJECT_MARKER} in it or \
                     above it), so the B-rep data it refers to is not found",
                    path.display()
                ));
            }
            // An absent project, not missing or damaged drafting files
            // (mitcad#5929).
            for drawing in state.drawings.iter().filter(|d| d.drafting.is_unread()) {
                eprintln!(
                    "Drawing {}: its 2D drafting is not read: {} is in no MitCad project",
                    drawing.name,
                    path.display()
                );
                warnings.push(format!(
                    "drawing {}: its 2D drafting is kept in the files of the project the design \
                     was saved in, and the design was opened outside that project, so the \
                     drawing cannot be changed: open the design from its project's folder",
                    drawing.name
                ));
            }
        }
    }
    Ok(loaded)
}

/// The definition state of a design file whose B-rep data is in `store`
/// (a library component read from a commit, mitcad#64).
pub(crate) fn load_state_in(
    json: &str,
    store: &dyn BlobStore,
) -> Result<(DocState, Vec<String>), FileError> {
    let (mut state, mut warnings) = load_state(json)?;
    if needs_store(&state) {
        resolve(&mut state, store, &mut warnings);
    }
    Ok((state, warnings))
}

/// The `"format"` of a project's per-user state files.
const LOCAL_FORMAT: &str = "mitcad-local";

/// The display kept for the design file at `path` in the project's per-user
/// state, if there is one: what is isolated, and in a file of a MitCad
/// before mitcad#7679 the rest too. One that cannot be read is left out
/// with a warning.
fn local_display(
    project: &Project,
    path: &Path,
    warnings: &mut Vec<String>,
) -> Option<DisplayState> {
    let local = project.local_state_path(path)?;
    let text = std::fs::read_to_string(&local).ok()?;
    #[derive(serde::Deserialize)]
    struct Local {
        pub format: String,
        #[serde(default)]
        pub display: DisplayState,
    }
    match serde_json::from_str::<Local>(&text) {
        Ok(local) if local.format == LOCAL_FORMAT => Some(local.display),
        Ok(_) => None,
        Err(e) => {
            warnings.push(format!(
                "the display state in {} is left out: {e}",
                local.display()
            ));
            None
        }
    }
}

/// The B-rep data that a design file's base features refer to by SHA-256
/// (version 3), read without loading the file: what a project's store must
/// keep for it (the version history's clean-up, P12b). Data inside the
/// file (version 2) is no reference. Text that is not a design file this
/// build reads is an error, so a caller does not take it for a file that
/// refers to nothing.
pub fn brep_references(json: &str) -> Result<BTreeSet<Sha256>, FileError> {
    #[derive(serde::Deserialize)]
    struct Head {
        pub format: Option<serde_json::Value>,
        pub version: Option<serde_json::Value>,
        #[serde(default)]
        pub features: Vec<serde_json::Value>,
        #[serde(default)]
        pub library_sources: Vec<serde_json::Value>,
    }
    let json = json.strip_prefix('\u{feff}').unwrap_or(json);
    let head: Head = serde_json::from_str(json).map_err(|e| FileError::Syntax(e.to_string()))?;
    let mut header = serde_json::Map::new();
    for (key, value) in [("format", head.format), ("version", head.version)] {
        if let Some(value) = value {
            header.insert(key.to_owned(), value);
        }
    }
    check_header(&serde_json::Value::Object(header))?;
    let mut out = BTreeSet::new();
    for (i, feature) in head.features.iter().enumerate() {
        if feature.get("type").and_then(serde_json::Value::as_str) != Some("base") {
            continue;
        }
        let bodies = feature.get("bodies").and_then(serde_json::Value::as_array);
        for (j, body) in bodies.into_iter().flatten().enumerate() {
            let Some(sha256) = body.pointer("/brep/sha256") else {
                continue;
            };
            let sha256 = sha256
                .as_str()
                .and_then(|text| text.parse().ok())
                .ok_or_else(|| {
                    FileError::Invalid(format!(
                        "features[{i}]: bodies[{j}]: brep: sha256 is not a SHA-256"
                    ))
                })?;
            out.insert(sha256);
        }
    }
    // Library sources kept in the store (mitcad#375).
    for (i, source) in head.library_sources.iter().enumerate() {
        if source.pointer("/design/text").is_some() {
            continue;
        }
        let Some(sha256) = source.pointer("/design/sha256") else {
            continue;
        };
        let sha256 = sha256
            .as_str()
            .and_then(|text| text.parse().ok())
            .ok_or_else(|| {
                FileError::Invalid(format!(
                    "library_sources[{i}]: design: sha256 is not a SHA-256"
                ))
            })?;
        out.insert(sha256);
    }
    Ok(out)
}

/// The 2D drafting chunk files that a design file's drawings refer to by
/// SHA-256 (mitcad#4734), read without loading the file: what a project's
/// `.mitcad/drafting` must keep for it, as [`brep_references`] for its
/// `.mitcad/brep`. Entities kept in the file are no reference.
pub fn drafting_references(json: &str) -> Result<BTreeSet<Sha256>, FileError> {
    #[derive(serde::Deserialize)]
    struct Head {
        #[serde(default)]
        pub drawings: Vec<serde_json::Value>,
    }
    let json = json.strip_prefix('\u{feff}').unwrap_or(json);
    let head: Head = serde_json::from_str(json).map_err(|e| FileError::Syntax(e.to_string()))?;
    let mut out: BTreeSet<Sha256> = BTreeSet::new();
    let mut take = |at: String, chunks: Option<&serde_json::Value>| -> Result<(), FileError> {
        for chunk in chunks
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(sha256) = chunk.get("sha256") else {
                continue;
            };
            let sha256 = sha256
                .as_str()
                .and_then(|text| text.parse::<Sha256>().ok())
                .ok_or_else(|| FileError::Invalid(format!("{at}: sha256 is not a SHA-256")))?;
            out.insert(sha256);
        }
        Ok(())
    };
    for (i, drawing) in head.drawings.iter().enumerate() {
        let Some(drafting) = drawing.get("drafting") else {
            continue;
        };
        take(
            format!("drawings[{i}]: drafting: model"),
            drafting.get("model"),
        )?;
        if let Some(papers) = drafting
            .get("papers")
            .and_then(serde_json::Value::as_object)
        {
            for (key, chunks) in papers {
                take(
                    format!("drawings[{i}]: drafting: papers: {key}"),
                    Some(chunks),
                )?;
            }
        }
        let blocks = drafting.get("blocks").and_then(serde_json::Value::as_array);
        for (j, block) in blocks.into_iter().flatten().enumerate() {
            take(
                format!("drawings[{i}]: drafting: blocks[{j}]"),
                block.get("chunks"),
            )?;
        }
        take(
            format!("drawings[{i}]: drafting: objects"),
            drafting.get("objects"),
        )?;
    }
    Ok(out)
}

/// Refuses to rewrite a design file's text when it has what this build did
/// not read and would drop: fields a newer MitCad wrote (mitcad#1132), a
/// CAM section that could not be read (mitcad#2581).
#[doc(hidden)]
pub fn refuse_not_read(
    unknown_fields: &[String],
    unreadable_cam: Option<&str>,
) -> Result<(), FileError> {
    if !unknown_fields.is_empty() {
        return Err(FileError::Invalid(format!(
            "it has fields a newer MitCad wrote ({}): open and save it in that MitCad first",
            unknown_fields.join(", ")
        )));
    }
    if let Some(reason) = unreadable_cam {
        return Err(FileError::Invalid(format!(
            "its CAM could not be read ({reason}): open it and save it, which drops the CAM, or save \
             it in the MitCad that wrote it first"
        )));
    }
    Ok(())
}

/// The text of a project's design file (version 3) as a single file, the
/// B-rep data it refers to read from `store` and put inside, its
/// statistics and preview kept: what Remove Project writes before the
/// project's store goes (mitcad#1562). None when the file refers to no
/// data (it stays as it is). An error, so that nothing is lost, when data
/// it refers to cannot be read, the file has fields a newer MitCad wrote
/// or its CAM cannot be read ([`refuse_not_read`]).
pub fn single_file_text(json: &str, store: &dyn BlobStore) -> Result<Option<String>, FileError> {
    // Drawings' 2D drafting chunk files are data in the store too
    // (mitcad#5929).
    if !refers_to_store(json)? {
        return Ok(None);
    }
    let Loaded {
        mut state,
        mut warnings,
        statistics,
        preview,
        unknown_fields,
        unreadable_cam,
        // A project's design holds no saved conversation (mitcad#3289).
        ..
    } = load_parts(json)?;
    refuse_not_read(&unknown_fields, unreadable_cam.as_deref())?;
    warnings.clear();
    resolve(&mut state, store, &mut warnings);
    not_read_from_store(&state, &warnings).map_err(FileError::Invalid)?;
    Ok(Some(v2::save_with(
        &state,
        &statistics.unwrap_or_default(),
        preview.as_ref(),
    )))
}

/// The paths of the files a design file links (its linked components',
/// not library parts'), as the file saves them, read without loading the
/// design (mitcad#1719). Text that is not JSON links nothing.
#[doc(hidden)]
pub fn linked_paths(json: &str) -> Vec<String> {
    let json = json.strip_prefix('\u{feff}').unwrap_or(json);
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let components = value
        .get("components")
        .and_then(serde_json::Value::as_array);
    let mut out = Vec::new();
    for component in components.into_iter().flatten() {
        if component.get("library").is_some_and(|l| !l.is_null()) {
            continue;
        }
        let path = component
            .pointer("/link/path")
            .and_then(serde_json::Value::as_str);
        if let Some(path) = path
            && !out.iter().any(|p| p == path)
        {
            out.push(path.to_owned());
        }
    }
    out
}

/// The files of other designs that a design file's drawings show by their
/// file alone (mitcad#6501), as the file saves them, each once, read without
/// loading the design: a view of another design's drawing that names no
/// linked component, and one of a design that uses this one (`containing`).
/// They are no links ([`linked_paths`]): a view makes no loop of links. Text
/// that is not JSON shows none.
#[doc(hidden)]
pub fn viewed_paths(json: &str) -> Vec<String> {
    fn listed<'a>(value: &'a serde_json::Value, key: &str) -> &'a [serde_json::Value] {
        value
            .get(key)
            .and_then(serde_json::Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
    let json = json.strip_prefix('\u{feff}').unwrap_or(json);
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let views = listed(&value, "drawings")
        .iter()
        .flat_map(|drawing| listed(drawing, "sheets"))
        .flat_map(|sheet| listed(sheet, "linked"));
    let mut out: Vec<String> = Vec::new();
    for view in views {
        let by_component = view.get("component").is_some_and(|c| !c.is_null());
        let containing = view
            .get("containing")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        if by_component && !containing {
            continue;
        }
        if let Some(path) = view.get("source").and_then(serde_json::Value::as_str)
            && !out.iter().any(|p| p == path)
        {
            out.push(path.to_owned());
        }
    }
    out
}

/// The text of the design file at `path` copied elsewhere (mitcad#1719):
/// the files it names changed by `relink`, which says whether it changed
/// anything, and the B-rep data it refers to read from the store of the
/// project it is in and put inside, so that the copy stands on its own as
/// a single file. Its statistics and preview are kept. None when the text
/// is good as it is: nothing changed and nothing in a store (also a file
/// that is no design, a board). An error, so that nothing is lost, when
/// data it refers to cannot be read, it has fields a newer MitCad wrote or
/// its CAM cannot be read ([`refuse_not_read`]).
pub(crate) fn relinked_text(
    json: &str,
    path: &Path,
    relink: impl FnOnce(&mut DocState) -> bool,
) -> Result<Option<String>, FileError> {
    // B-rep data, library sources or drawings' 2D drafting in the
    // project's store (mitcad#5929).
    let refers = refers_to_store(json).unwrap_or(false);
    // Without reading the definition: whether the text names other files.
    let names_files = !linked_paths(json).is_empty()
        || ["\"drawing_book\"", "\"assembly_projections\""]
            .iter()
            .any(|field| json.contains(field));
    if !refers && !names_files {
        return Ok(None);
    }
    let Loaded {
        mut state,
        mut warnings,
        statistics,
        preview,
        unknown_fields,
        unreadable_cam,
        // A copy leaves the saved conversation out (mitcad#3289).
        ..
    } = load_parts(json)?;
    if !relink(&mut state) && !refers {
        return Ok(None);
    }
    refuse_not_read(&unknown_fields, unreadable_cam.as_deref())?;
    // Drawings' 2D drafting from the store too (mitcad#5929).
    if needs_store(&state) {
        warnings.clear();
        if let Some(project) = Project::find(path) {
            resolve(&mut state, &project.store(), &mut warnings);
        }
        not_read_from_store(&state, &warnings).map_err(FileError::Invalid)?;
    }
    Ok(Some(v2::save_with(
        &state,
        &statistics.unwrap_or_default(),
        preview.as_ref(),
    )))
}

/// Whether a base feature refers to B-rep data elsewhere.
pub(crate) fn has_references(state: &DocState) -> bool {
    state.features.iter().any(|f| match &f.def {
        FeatureDef::Base(base) => base.bodies.iter().any(|b| b.brep.is_reference()),
        _ => false,
    }) || state.library_sources.has_references()
}

/// Whether a drawing names 2D drafting chunk files that are not read
/// (mitcad#4734): its drafting is in a project's store.
pub(crate) fn has_unread_drafting(state: &DocState) -> bool {
    state.drawings.iter().any(|d| d.drafting.is_unread())
}

/// Whether a definition needs data from a project's store: B-rep data or
/// library sources ([`has_references`]) or drawings' 2D drafting
/// (mitcad#5929: a design whose drafting was its only stored data opened
/// with that drafting unread). Kept apart from [`has_references`], which
/// also chooses the version a file is written in, so that a version 2 file
/// whose drawings refer to chunk files reads as it is.
#[doc(hidden)]
pub fn needs_store(state: &DocState) -> bool {
    has_references(state) || has_unread_drafting(state)
}

/// Whether a design file's text refers to data in its project's store,
/// read without loading the file: B-rep data or library sources
/// ([`brep_references`]) or drawings' 2D drafting chunk files
/// ([`drafting_references`], mitcad#5929). What a copy, Remove Project or a
/// report package must take along. Text that is not a design file this
/// build reads is an error.
pub fn refers_to_store(json: &str) -> Result<bool, FileError> {
    Ok(!brep_references(json)?.is_empty() || !drafting_references(json)?.is_empty())
}

/// Refuses a definition read from its store for a single file when what it
/// refers to is still not read: the file written would refer to data
/// that is not with it. `warnings` are the store's reading warnings.
#[doc(hidden)]
pub fn not_read_from_store(state: &DocState, warnings: &[String]) -> Result<(), String> {
    let why = if warnings.is_empty() {
        String::new()
    } else {
        format!(": {}", warnings.join("; "))
    };
    if has_references(state) {
        return Err(format!("the B-rep data it refers to cannot be read{why}"));
    }
    if has_unread_drafting(state) {
        return Err(format!(
            "the 2D drafting of its drawings cannot be read{why}"
        ));
    }
    Ok(())
}

/// A definition state as a single-file design (version 2), its data
/// inside (a library source of BUILD, mitcad#375).
#[doc(hidden)]
pub fn single_file(state: &DocState) -> String {
    v2::save(state)
}

/// The design file of a new, empty design (what
/// `Document::new_design(..).to_json()` writes: the root and an empty
/// active Component1, both with the general defaults, mitcad#220,
/// mitcad#421), without a geometry kernel: the projects' `new_design`
/// (mitcad#144).
pub fn empty_design() -> String {
    v2::save(&DocState::new_design())
}

/// The design file of a new, empty design in the length unit `length`
/// (what `Document::new_design_in(.., length).to_json()` writes,
/// mitcad#1036): the projects' `new_design` with `units`.
pub fn empty_design_in(length: crate::expr::LengthUnit) -> String {
    v2::save(&DocState::new_design_in(length))
}

/// The file of an empty design in `length` with the layout of `preset` and
/// `display` as its sketch display (mitcad#3618: the application's
/// preferences for new designs): the projects' `new_design` with
/// `sketch_display`.
pub fn empty_design_with(
    length: crate::expr::LengthUnit,
    preset: crate::policy::DesignPreset,
    display: &crate::document::SketchDisplay,
) -> String {
    v2::save(&DocState::new_design_with(length, preset, display))
}

/// The file of an empty design with the chosen preset and length unit.
pub fn empty_design_from_preset(
    length: crate::expr::LengthUnit,
    preset: crate::policy::DesignPreset,
) -> String {
    v2::save(&DocState::new_design_from_preset(length, preset))
}

/// The file of an empty design that starts with a built-in preset or an
/// own preset's settings (mitcad#4973), with `display` as its sketch
/// display when given: the projects' `new_design`.
pub fn empty_design_for(
    length: crate::expr::LengthUnit,
    start: crate::project_policy::StartPreset,
    display: Option<&crate::document::SketchDisplay>,
) -> String {
    v2::save(&DocState::new_design_for(length, start, display))
}

/// [`empty_design_for`] with the first component grounded when
/// `ground_first` (mitcad#6033, Preferences › Design › Ground first
/// component): the projects' `new_design` with `ground_first`.
pub fn empty_design_start(
    length: crate::expr::LengthUnit,
    start: crate::project_policy::StartPreset,
    display: Option<&crate::document::SketchDisplay>,
    ground_first: bool,
) -> String {
    v2::save(&DocState::new_design_start(
        length,
        start,
        display,
        ground_first,
    ))
}

/// [`empty_design_start`] with `material` as the root's default material,
/// when given (mitcad#6570, Preferences › Design › Default material): the projects'
/// `new_design` with `material`.
pub fn empty_design_with_material(
    length: crate::expr::LengthUnit,
    start: crate::project_policy::StartPreset,
    display: Option<&crate::document::SketchDisplay>,
    ground_first: bool,
    material: Option<&crate::document::StartMaterial>,
) -> String {
    v2::save(&DocState::new_design_with_material(
        length,
        start,
        display,
        ground_first,
        material,
    ))
}

/// The preset a design file's design is ([`crate::policy::DesignPreset::of_layout`],
/// mitcad#3547): what the design lists show for a closed design, read from
/// the file's saved policies and structure only, without loading the design
/// (no checks of its features, nothing computed). `Ok(None)` for a custom
/// layout; an error when the text is not a design file. A version 1 file
/// has the root alone with the general defaults: Hybrid.
pub fn design_preset_of_text(json: &str) -> Result<Option<crate::policy::DesignPreset>, FileError> {
    use crate::ids::ComponentUid;
    use crate::policy::{DesignPreset, Policy};
    use serde::Deserialize;

    // Only the fields the preset needs; the others are skipped unread.
    #[derive(Deserialize)]
    struct Layout {
        #[serde(default)]
        pub format: Option<String>,
        #[serde(default)]
        root_policy: Policy,
        #[serde(default)]
        pub components: Vec<LayoutComponent>,
        #[serde(default)]
        pub occurrences: Vec<LayoutOccurrence>,
        #[serde(default)]
        pub features: Vec<LayoutFeature>,
    }
    #[derive(Deserialize)]
    struct LayoutComponent {
        pub uid: ComponentUid,
        #[serde(default)]
        pub policy: Policy,
    }
    #[derive(Deserialize)]
    struct LayoutOccurrence {
        pub component: ComponentUid,
        pub parent: ComponentUid,
    }
    #[derive(Deserialize)]
    struct LayoutFeature {
        #[serde(default)]
        pub component: Option<ComponentUid>,
    }

    let layout: Layout = serde_json::from_str(json).map_err(|e| {
        if e.is_syntax() || e.is_eof() || e.is_io() {
            FileError::Syntax(e.to_string())
        } else {
            FileError::Schema(e.to_string())
        }
    })?;
    if layout.format.as_deref() != Some(FORMAT) {
        return Err(FileError::NotADesign);
    }
    let components: Vec<(ComponentUid, Policy)> = layout
        .components
        .iter()
        .map(|c| (c.uid, c.policy))
        .collect();
    let occurrences: Vec<(ComponentUid, ComponentUid)> = layout
        .occurrences
        .iter()
        .map(|o| (o.component, o.parent))
        .collect();
    let root_features = layout
        .features
        .iter()
        .any(|f| f.component.is_none_or(ComponentUid::is_root));
    Ok(DesignPreset::of_layout(
        &layout.root_policy,
        &components,
        &occurrences,
        root_features,
    ))
}

/// [`design_preset_of_text`] of the design file at `path`.
pub fn design_preset_of_file(path: &Path) -> Result<Option<crate::policy::DesignPreset>, String> {
    let json = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    design_preset_of_text(&json).map_err(|e| e.to_string())
}

/// A length unit by its name, as `set_units` reads it (`mm`, `cm`, `m`,
/// `in`, `ft`, …): the new designs' units (mitcad#1036).
pub fn parse_length_unit(text: &str) -> Result<crate::expr::LengthUnit, String> {
    let unit = crate::expr::Unit::parse(text).map_err(|e| format!("unit “{text}”: {e}"))?;
    match (unit.length(), unit.angle()) {
        (Some((length, 1)), None) => Ok(length),
        _ => Err(format!("“{text}” is not a length unit")),
    }
}

/// Gives the base features' B-rep references their data from `store`.
/// Data the store lacks, or a file that does not hold the data it is named
/// after, leaves the reference (its base feature fails) and adds a warning.
/// Bodies with the same data share it.
fn resolve(state: &mut DocState, store: &dyn BlobStore, warnings: &mut Vec<String>) {
    // Library sources' designs (mitcad#375), and the materials their
    // parts take from them (mitcad#1817).
    state.library_sources.resolve(store, warnings);
    state.settle_library_materials();
    // Drawings' 2D drafting from the project's chunk files (mitcad#4734):
    // one whose files are missing or damaged stays unread, not edited,
    // with a warning.
    // What a person reads says which drawing and what to do; the detail
    // (the file, the digest) goes to the log (mitcad#5929).
    for drawing in &mut state.drawings {
        if !drawing.drafting.is_unread() {
            continue;
        }
        let mut drafting = drawing.drafting.clone();
        let Some(chunks) = store.drafting_chunks() else {
            eprintln!(
                "Drawing {}: its 2D drafting is not read: the store has no {DRAFTING_DIR}",
                drawing.name
            );
            warnings.push(format!(
                "drawing {}: its 2D drafting is kept in the files of the project the design was \
                 saved in, which are not with it here, so the drawing cannot be changed: open \
                 the design from its project's folder",
                drawing.name
            ));
            continue;
        };
        match drafting.read_chunks(chunks) {
            Ok(()) => SharedDrawing::make_mut(drawing).drafting = drafting,
            Err(e) => {
                eprintln!(
                    "Drawing {}: its 2D drafting is not read from {DRAFTING_DIR}: {e}",
                    drawing.name
                );
                let missing = drawing
                    .drafting
                    .references()
                    .iter()
                    .any(|sha256| !chunks.contains(sha256).unwrap_or(false));
                warnings.push(if missing {
                    format!(
                        "drawing {}: files of its 2D drafting are missing from the project, so \
                         the drawing cannot be changed: put the project's files back as they \
                         were and open the design again, or open a saved version of the design \
                         from Version History",
                        drawing.name
                    )
                } else {
                    format!(
                        "drawing {}: files of its 2D drafting in the project are damaged, so the \
                         drawing cannot be changed: put the project's files back as they were \
                         and open the design again, or open a saved version of the design from \
                         Version History",
                        drawing.name
                    )
                });
            }
        }
    }
    let mut found: HashMap<Sha256, Option<Brep>> = HashMap::new();
    // The data read from the store counts against one budget, each piece
    // once however many bodies share it (mitcad#928).
    let mut left = crate::features::base::MAX_FILE_SIZE;
    for (i, entry) in state.features.iter_mut().enumerate() {
        let FeatureDef::Base(base) = &entry.def else {
            continue;
        };
        if !base.bodies.iter().any(|b| b.brep.is_reference()) {
            continue;
        }
        let mut base = base.clone();
        for (j, body) in base.bodies.iter_mut().enumerate() {
            if !body.brep.is_reference() {
                continue;
            }
            let sha256 = body.brep.sha256();
            let brep = found.entry(sha256).or_insert_with(|| {
                let size = body.brep.size();
                let problem = if size > left {
                    format!(
                        "its B-rep data {sha256} is not read: the design's B-rep data exceeds \
                         {} bytes in all",
                        crate::features::base::MAX_FILE_SIZE
                    )
                } else {
                    match store.get(&sha256) {
                        Ok(Some(stored)) => match body.brep.resolve(&stored) {
                            Ok(brep) => {
                                left -= size;
                                return Some(brep);
                            }
                            Err(e) => format!("the file {} is damaged: {e}", brep_path(&sha256)),
                        },
                        Ok(None) => format!(
                            "its B-rep data {sha256} is missing from the project store \
                             ({BREP_DIR})"
                        ),
                        Err(e) => format!("cannot read {}: {e}", brep_path(&sha256)),
                    }
                };
                warnings.push(format!(
                    "features[{i}] ({}): bodies[{j}]: {problem}",
                    entry.name
                ));
                None
            });
            if let Some(brep) = brep {
                body.brep = brep.clone();
            }
        }
        *entry = Arc::new(FeatureEntry {
            def: FeatureDef::Base(base),
            ..(**entry).clone()
        });
    }
}

/// A free name for a parameter of an older file whose name is now a unit,
/// function or constant in expressions (`m`, `E`, `in`, `PI`, `sin`), or
/// None when the name can stay. `taken` holds the names in use.
pub(crate) fn legacy_name(name: &str, taken: &HashSet<String>) -> Option<String> {
    if !is_reserved_name(name) {
        return None;
    }
    (1u32..)
        .map(|n| format!("{name}_{n}"))
        .find(|candidate| !taken.contains(candidate) && !is_reserved_name(candidate))
}

/// Checks the format marker and the version before the schema, so a file
/// from another program or a newer MitCad gets a clear message.
fn check_header(value: &serde_json::Value) -> Result<u64, FileError> {
    if value.get("format").and_then(serde_json::Value::as_str) != Some(FORMAT) {
        return Err(FileError::NotADesign);
    }
    match value.get("version") {
        Some(version) if matches!(version.as_u64(), Some(1..=VERSION)) => {
            Ok(version.as_u64().expect("checked"))
        }
        Some(version) if version.as_u64().is_some_and(|v| v > VERSION) => {
            Err(FileError::Version(format!(
                "the file is version {version}, newer than this MitCad can read \
                 (version {VERSION}); update MitCad to open it"
            )))
        }
        Some(version) => Err(FileError::Version(format!(
            "unsupported design file version {version}"
        ))),
        None => Err(FileError::Version(
            "the design file has no \"version\"".to_owned(),
        )),
    }
}

#[cfg(test)]
mod project_tests;
// Korean folder, project, file and body names saved and reopened
// (mitcad#4011).
#[cfg(test)]
mod hangul_names_tests;
// Saves on a network share while another program reads the design, on the
// real file system (mitcad#4218).
#[cfg(test)]
mod share_tests;
// Designs a trial version saves (mitcad#5973).
#[cfg(test)]
mod origin_tests;
