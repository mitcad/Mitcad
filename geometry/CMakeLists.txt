# SPDX-License-Identifier: MIT
# One source per operation family (see include/mitcad/geometry/geometry.hpp),
# so parallel work on different families touches different files.
add_library(mitcad_geometry STATIC
  src/boolean.cpp
  src/brep_import.cpp
  src/dressup.cpp
  src/extrude.cpp
  src/history.cpp
  src/history.hpp
  src/import.cpp
  src/naming.cpp
  src/profile.cpp
  src/query.cpp
  src/shape.cpp
  src/util.cpp
  src/util.hpp
  src/datum.cpp
  include/mitcad/geometry/boolean.hpp
  include/mitcad/geometry/brep_import.hpp
  include/mitcad/geometry/dressup.hpp
  include/mitcad/geometry/extrude.hpp
  include/mitcad/geometry/geometry.hpp
  include/mitcad/geometry/import.hpp
  include/mitcad/geometry/naming.hpp
  include/mitcad/geometry/profile.hpp
  include/mitcad/geometry/query.hpp
  include/mitcad/geometry/shape.hpp
  include/mitcad/geometry/datum.hpp
  # Face operations: shell, draft, offset, delete, replace, split (F2).
  src/face_select.cpp
  src/face_select.hpp
  src/faceops.cpp
  src/replace.cpp
  src/replace.hpp
  src/split.cpp
  src/tool.cpp
  include/mitcad/geometry/faceops.hpp
  include/mitcad/geometry/split.hpp
  include/mitcad/geometry/tool.hpp)
# Transforms, patterns, mirrors, combine and primitives (F4).
target_sources(mitcad_geometry PRIVATE
  src/pattern.cpp
  src/primitive.cpp
  src/transform.cpp
  include/mitcad/geometry/pattern.hpp
  include/mitcad/geometry/primitive.hpp
  include/mitcad/geometry/transform.hpp)
# Profile features (F1): extrude options, revolve, hole, thread.
target_sources(mitcad_geometry PRIVATE
  src/hole.cpp
  src/reference.cpp
  src/revolve.cpp
  src/sweep.cpp
  src/sweep.hpp
  src/thread.cpp
  src/local_boolean.cpp
  src/local_boolean.hpp
  src/local_placed.cpp
  src/thread_options.hpp
  include/mitcad/geometry/hole.hpp
  include/mitcad/geometry/reference.hpp
  include/mitcad/geometry/revolve.hpp
  include/mitcad/geometry/target.hpp
  include/mitcad/geometry/thread.hpp)
# Sketch planes and projected geometry (S1).
target_sources(mitcad_geometry PRIVATE
  src/sketch_ref.cpp
  include/mitcad/geometry/sketch_ref.hpp)
# Crashes inside OCCT as errors (.f3d import, T1).
target_sources(mitcad_geometry PRIVATE
  src/guard.cpp
  include/mitcad/geometry/guard.hpp)
# Sweeps, lofts, pipes, coils, ribs and webs (F3).
target_sources(mitcad_geometry PRIVATE
  src/loft.cpp
  src/path_sweep.cpp
  src/rib.cpp
  src/spine.cpp
  src/spine.hpp
  include/mitcad/geometry/loft.hpp
  include/mitcad/geometry/path_sweep.hpp
  include/mitcad/geometry/rib.hpp)
# Lofts with end conditions and rails (P2), and the curve and surface
# fitting they share with other features.
target_sources(mitcad_geometry PRIVATE
  src/loft_skin.cpp
  src/loft_skin.hpp
  src/skin.cpp
  src/skin.hpp)
# Fillet and chamfer options (P6): asymmetric and G2 fillets from a chamfer
# whose bevels become blend surfaces; setback and blend corner patches.
target_sources(mitcad_geometry PRIVATE
  src/blend.cpp
  src/blend.hpp
  src/corner.cpp
  src/corner.hpp)
# Sketch text (P3): glyph outlines through OCCT's fonts, with the bundled
# font (third_party/fonts/droid-sans) embedded in the library.
find_package(Freetype REQUIRED)
set(mitcad_font_dir "${PROJECT_SOURCE_DIR}/third_party/fonts/droid-sans")
add_custom_command(
  OUTPUT "${CMAKE_CURRENT_BINARY_DIR}/embedded_fonts.cpp"
  COMMAND "${CMAKE_COMMAND}" "-DOUTPUT=${CMAKE_CURRENT_BINARY_DIR}/embedded_fonts.cpp"
          "-DNAMESPACE=mitcad::geometry::fonts" "-DNAMES=droid_sans,droid_sans_bold"
          "-DPATHS=${mitcad_font_dir}/DroidSans.ttf,${mitcad_font_dir}/DroidSans-Bold.ttf"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/embed.cmake"
  DEPENDS cmake/embed.cmake "${mitcad_font_dir}/DroidSans.ttf" "${mitcad_font_dir}/DroidSans-Bold.ttf"
  COMMENT "Embedding the bundled font"
  VERBATIM)
target_sources(mitcad_geometry PRIVATE
  src/text.cpp
  include/mitcad/geometry/text.hpp
  "${CMAKE_CURRENT_BINARY_DIR}/embedded_fonts.cpp")
target_link_libraries(mitcad_geometry PUBLIC TKService PRIVATE Freetype::Freetype)
if(WIN32)
  # The current user's font list in the registry (mitcad#3488).
  target_link_libraries(mitcad_geometry PRIVATE advapi32)
endif()
# Shapes with their names as bytes, for the store of computed results (P7d).
target_sources(mitcad_geometry PRIVATE
  src/persist.cpp
  include/mitcad/geometry/persist.hpp)
set_property(SOURCE src/persist.cpp APPEND PROPERTY COMPILE_DEFINITIONS "MITCAD_VERSION=\"${PROJECT_VERSION}\"")
# Long operations stopped on request (P7e).
target_sources(mitcad_geometry PRIVATE
  src/cancel.cpp
  include/mitcad/geometry/cancel.hpp)
# Operations leave their inputs as they are: B-rep fingerprints and the
# input check (T0e).
target_sources(mitcad_geometry PRIVATE
  src/input_check.cpp
  include/mitcad/geometry/input_check.hpp)
# Booleans on perforated bodies: holes away from the tool sit out (mitcad#72).
target_sources(mitcad_geometry PRIVATE
  src/far_features.cpp
  src/far_features.hpp)
# The material a near copy of a body lacks, cut only where the two differ
# (the import's history-based guesses, mitcad#85).
target_sources(mitcad_geometry PRIVATE
  src/removed.cpp
  include/mitcad/geometry/removed.hpp)
# Roundings that run over cut-outs of their faces: the cut-outs filled and
# cut out again (mitcad#311).
target_sources(mitcad_geometry PRIVATE
  src/cutouts.cpp
  src/cutouts.hpp)
# Fillets and chamfers of whole circles that run over a neighbouring face,
# built as rings (mitcad#60).
target_sources(mitcad_geometry PRIVATE
  src/ring_dressup.cpp
  src/ring_dressup.hpp)
# Sheet material construction (mitcad#206).
target_sources(mitcad_geometry PRIVATE
  src/sheet.cpp
  src/sheet_chart.cpp
  src/sheet_curve.cpp
  src/sheet_curve.hpp
  src/sheet_trim.cpp
  include/mitcad/geometry/sheet_domain.hpp
  include/mitcad/geometry/sheet_trim.hpp
  include/mitcad/geometry/sheet.hpp)
# Sheet footprints of ordinary cuts across bends (mitcad#1628).
target_sources(mitcad_geometry PRIVATE
  src/sheet_footprint.cpp
  include/mitcad/geometry/sheet_footprint.hpp)
# The faces a run of features made, as solids a pattern copies (its
# optimized compute option).
target_sources(mitcad_geometry PRIVATE
  src/face_copy.cpp
  include/mitcad/geometry/face_copy.hpp)
# The tangent chains of a body's edges and faces, for the hover (mitcad#290).
target_sources(mitcad_geometry PRIVATE
  src/tangent_chain.cpp
  include/mitcad/geometry/tangent_chain.hpp)
# How a new feature's tool lies against bodies: Extrude's automatic
# operation (mitcad#289).
target_sources(mitcad_geometry PRIVATE
  src/contact.cpp
  include/mitcad/geometry/contact.hpp)
# The analytic surfaces and curves of a dressup's walked B-spline faces
# (mitcad#328).
target_sources(mitcad_geometry PRIVATE
  src/canonical.cpp
  src/canonical.hpp)
# BUILD: the face names of derived parts (mitcad#375).
target_sources(mitcad_geometry PRIVATE
  src/build.cpp
  include/mitcad/geometry/build.hpp)
# Helices built as B-reps whose faces run all the turns, and threads whose
# turns meet in one edge (mitcad#235).
target_sources(mitcad_geometry PRIVATE
  src/helix_brep.cpp
  src/helix_brep.hpp)
# Contact sets: bodies that stop each other while joints move (mitcad#454).
target_sources(mitcad_geometry PRIVATE
  src/motion_contact.cpp
  include/mitcad/geometry/motion_contact.hpp)
# Emboss: profiles wrapped onto cylinders (mitcad#458), projected onto any face (mitcad#1091).
target_sources(mitcad_geometry PRIVATE
  src/emboss.cpp
  src/emboss_projection.cpp
  src/emboss_projection.hpp
  src/emboss_taper.cpp
  src/emboss_taper.hpp
  include/mitcad/geometry/emboss.hpp)
# Boundary Fill: the cells tool bodies enclose (mitcad#457).
target_sources(mitcad_geometry PRIVATE
  src/boundary_fill.cpp
  include/mitcad/geometry/boundary_fill.hpp)
# Patch, Stitch and Thicken: surface bodies filled, sewn and made solid (mitcad#456).
target_sources(mitcad_geometry PRIVATE
  src/surfaces.cpp
  include/mitcad/geometry/surfaces.hpp)
# Surface modelling: surface bodies and their features (mitcad#455).
target_sources(mitcad_geometry PRIVATE
  src/surface_sweeps.cpp
  include/mitcad/geometry/surface_sweeps.hpp)
# Surface modelling: Offset Surface, Ruled Surface and Extend (mitcad#455).
target_sources(mitcad_geometry PRIVATE
  src/free_loops.hpp
  src/surface_offsets.cpp
  src/offset_checks.hpp
  include/mitcad/geometry/surface_offsets.hpp)
# Surface modelling: Trim, Untrim, Unstitch and Reverse Normal (mitcad#455).
target_sources(mitcad_geometry PRIVATE
  src/surface_edits.cpp
  include/mitcad/geometry/surface_edits.hpp)
# Plastic part features: the bands of lips and grooves (mitcad#459).
target_sources(mitcad_geometry PRIVATE
  src/plastic.cpp
  include/mitcad/geometry/plastic.hpp)
# Surface modelling: Blend, Boundary, Match and Fair Surface (mitcad#455).
target_sources(mitcad_geometry PRIVATE
  src/sheet_edges.hpp
  src/surface_fills.cpp
  include/mitcad/geometry/surface_fills.hpp
  src/surface_polynomial.cpp
  src/surface_polynomial.hpp)
# Drawings: views with hidden lines removed and round holes (mitcad#471).
target_sources(mitcad_geometry PRIVATE
  src/drawing.cpp
  src/drawing_outline.hpp
  src/hlr_short_parts.cpp
  src/hlr_short_parts.hpp
  include/mitcad/geometry/drawing.hpp)
target_link_libraries(mitcad_geometry PRIVATE TKHLR TKMesh)

# Gears: toothed profiles swept along their axis or ruled to an apex (mitcad#472).
target_sources(mitcad_geometry PRIVATE
  src/gear.cpp
  include/mitcad/geometry/gear.hpp)
# Faces that are pieces of one surface joined into one face, their edges
# along one curve into one edge (a thread's faces over all its turns,
# mitcad#343).
target_sources(mitcad_geometry PRIVATE
  src/face_join.cpp
  src/face_join.hpp)
# Faces of a body moved by a rigid motion, their neighbours following
# (mitcad#343).
target_sources(mitcad_geometry PRIVATE
  src/move_faces.cpp
  include/mitcad/geometry/move_faces.hpp)
# A planar face of a body extruded as a profile (mitcad#535).
target_sources(mitcad_geometry PRIVATE
  src/face_extrude.cpp
  include/mitcad/geometry/face_extrude.hpp)
# A planar face of a body revolved as a profile (mitcad#539).
target_sources(mitcad_geometry PRIVATE
  src/face_revolve.cpp
  include/mitcad/geometry/face_revolve.hpp)
# Blend surfaces of imported bodies stored without their approximation,
# made with OCCT's blend walking (mitcad#621).
target_sources(mitcad_geometry PRIVATE
  src/blend_surfaces.cpp
  src/blend_surfaces.hpp)
# Feature inputs drawn where they were: a Fillet's or a Chamfer's picked
# edges as polylines (mitcad#957).
target_sources(mitcad_geometry PRIVATE
  src/input_edges.cpp
  include/mitcad/geometry/input_edges.hpp)
# Dogbones: relief cylinders at a body's inside corners (mitcad#1011).
target_sources(mitcad_geometry PRIVATE
  src/dogbone.cpp
  include/mitcad/geometry/dogbone.hpp)
# Roundings that take a face away, round a loop of edges, mitred where
# they meet (mitcad#1118).
target_sources(mitcad_geometry PRIVATE
  src/mitred_dressup.cpp
  src/mitred_dressup.hpp)
# Roundings of the valleys where tubes meet, run on through the nodes where
# three of them meet a facet narrower than the radius (mitcad#1205).
target_sources(mitcad_geometry PRIVATE
  src/node_dressup.cpp
  src/node_dressup.hpp)
# Shells whose body has parts no thicker than the wall: the body less a
# cavity where the kernel's thick solid fails (mitcad#1233).
target_sources(mitcad_geometry PRIVATE
  src/shell_cavity.cpp
  src/shell_cavity.hpp
  src/measured_distance.hpp)
# The warning for a fillet or chamfer whose made faces reach to the wrong
# side of the body, a folded or spiked corner (mitcad#1253).
target_sources(mitcad_geometry PRIVATE
  src/dressup_check.cpp
  src/dressup_check.hpp)
# Outlines of faces seen along a direction: Project of a curved face, its
# silhouettes and its seams only on the outline (mitcad#1265; HLR's outlines
# need TKHLR, linked for the drawings).
target_sources(mitcad_geometry PRIVATE
  src/face_outline.cpp
  include/mitcad/geometry/face_outline.hpp)

# Unions of many shapes group by group of meeting boxes, the groups beside
# each other (mitcad#1273).
target_sources(mitcad_geometry PRIVATE
  src/union_groups.cpp
  src/union_groups.hpp)

# Repeated parts: bodies that are copies of one another moved by a rigid
# motion (mitcad#1277).
target_sources(mitcad_geometry PRIVATE
  src/repeated_parts.cpp
  include/mitcad/geometry/repeated_parts.hpp)

# Intersection curves: two sketches' curves swept along their normals and
# the surfaces crossed (mitcad#1405).
target_sources(mitcad_geometry PRIVATE
  src/intersection_curve.cpp
  include/mitcad/geometry/intersection_curve.hpp)

# The item of the body before a feature that an item of its result (a pick
# on the feature's preview) comes from (mitcad#1458).
target_sources(mitcad_geometry PRIVATE
  src/item_origin.cpp
  include/mitcad/geometry/item_origin.hpp)

# Errors a person reads in plain words, their places and the agents'
# detail on a last line the model splits off (mitcad#1612).
target_sources(mitcad_geometry PRIVATE
  include/mitcad/geometry/user_error.hpp)

# Pipes and sweeps that pass through themselves, built in pieces and fused
# (mitcad#1697).
target_sources(mitcad_geometry PRIVATE
  src/pipe_folds.cpp
  src/pipe_folds.hpp)
# Flex: the route of a flexible item past the bodies and the solid along it
# (mitcad#1713; the bodies' triangles need TKMesh, linked for the drawings).
target_sources(mitcad_geometry PRIVATE
  src/flex_mesh.cpp
  src/flex_mesh.hpp
  src/flex_route.cpp
  include/mitcad/geometry/flex_route.hpp)

# Flex: routes of flexible items, the solids of their sections that are not
# round and the end ports of pipes and Flex items (mitcad#1713).
target_sources(mitcad_geometry PRIVATE
  src/flex.cpp
  include/mitcad/geometry/flex.hpp)

# Flex drape: a Flex item let hang, a chain that falls, lies on and wraps
# round the bodies, and the nodes it is kept by (mitcad#1713).
target_sources(mitcad_geometry PRIVATE
  src/flex_drape.cpp
  include/mitcad/geometry/flex_drape.hpp)

# Edges inside one smooth surface (seams, edges between pieces of one
# face) that the views leave out (mitcad#1773).
target_sources(mitcad_geometry PRIVATE
  src/smooth_seams.cpp
  include/mitcad/geometry/smooth_seams.hpp)

# Form bodies: the patches of a control cage's limit surface made faces and
# sewn into a solid or a sheet (mitcad#1757).
target_sources(mitcad_geometry PRIVATE
  src/form.cpp
  include/mitcad/geometry/form.hpp)
# Nearness of shapes and points on surfaces, told without measuring more
# than the answer needs (mitcad#1785).
target_sources(mitcad_geometry PRIVATE
  src/proximity.cpp
  src/proximity.hpp)
# Fill Cavity: the empty spaces of a body below a cap plane (mitcad#1818).
target_sources(mitcad_geometry PRIVATE
  src/fill_cavity.cpp
  include/mitcad/geometry/fill_cavity.hpp)
# What is computed of a shape again and again, kept by the shape's content
# (mitcad#1801).
target_sources(mitcad_geometry PRIVATE
  src/content_cache.cpp
  src/content_cache.hpp)
# A taper whose walls meet or vanish within the extrusion, its topology
# events resolved (mitcad#1851; sweep.cpp's tapered()).
target_sources(mitcad_geometry PRIVATE
  src/taper_events.cpp
  src/taper_events.hpp)
# The same taper of a profile of lines, built from its moving front without a
# boolean (mitcad#5995; tried first by sweep.cpp's tapered()).
target_sources(mitcad_geometry PRIVATE
  src/taper_front.cpp
  src/taper_front.hpp)
# A solid carried through a smooth map of space: those tapers bent onto a
# cylinder or a cone, or along a curved path (mitcad#1854).
target_sources(mitcad_geometry PRIVATE
  src/space_map.cpp
  src/space_map.hpp)
# Press Pull on a face continued Straight or Along the walls, tapered by a
# draft or a scale (mitcad#1850).
target_sources(mitcad_geometry PRIVATE
  src/press_pull.cpp
  include/mitcad/geometry/press_pull.hpp)
# Fillets whose rounded corners meet, built as the body's core swept by the
# ball (mitcad#1954).
target_sources(mitcad_geometry PRIVATE
  src/cored_dressup.cpp
  src/cored_dressup.hpp)
# Boxes over the trimmed faces, not their surfaces' parameter rectangles
# (mitcad#2020): bounding_box, the faces' boxes, drawing views' boxes. Made
# in the analysis library (mitcad#2668, analysis/src/trimmed_box.cpp), whose
# own boxes share them; this header names them here.
target_sources(mitcad_geometry PRIVATE
  include/mitcad/geometry/trimmed_box.hpp)

# Pieces of a face a dressup takes away, left between its own faces, closed
# by a patch at each place (mitcad#1858).
target_sources(mitcad_geometry PRIVATE
  src/remnant_patch.cpp
  src/remnant_patch.hpp)

# Fillets and chamfers with Tangent Chain off on a chain that runs on: kept
# over the selected edges, running out over the next edge (mitcad#2037).
target_sources(mitcad_geometry PRIVATE
  src/runout_dressup.cpp
  src/runout_dressup.hpp)

# The end of a groove rounded as a ball mill ends it: the rounding closed
# round the tube's circle on the extended body, a sphere at the groove's
# radius (mitcad#2154).
target_sources(mitcad_geometry PRIVATE
  src/groove_end.cpp
  src/groove_end.hpp)

# Lofts' Tangent Edges: Merge, a section's tangent edges joined into one
# smooth edge by arc length (mitcad#2162).
target_sources(mitcad_geometry PRIVATE
  src/loft_merge.cpp
  src/loft_merge.hpp)

# Fillet's Full Round: the radius that rounds a face away between its two
# edges, worked out on the body on every build (mitcad#2279).
target_sources(mitcad_geometry PRIVATE
  src/full_round.cpp
  src/full_round.hpp)

# Fillet's sets of picked faces: the edges Topology chooses and a variable
# radius's taper along the face (mitcad#8064).
target_sources(mitcad_geometry PRIVATE
  src/face_sets.cpp
  src/face_sets.hpp)

# A thin wedge's end rounded wider than the bend of its trailing edge: the two
# sides' roundings meet in a ridge (W-379).
target_sources(mitcad_geometry PRIVATE
  src/ridge_rounding.cpp
  src/ridge_rounding.hpp)

# Fillets and chamfers of a straight edge ending on a flat face of a
# rounded body smaller than their section: refused in words where they are
# wider than the body there (mitcad#2229).
target_sources(mitcad_geometry PRIVATE
  src/end_face_dressup.cpp
  src/end_face_dressup.hpp)

# Fillets of edges whose faces come tangent inside them, turning from
# convex to concave there: split where the rounding vanishes (mitcad#2300).
target_sources(mitcad_geometry PRIVATE
  src/vanishing_split.cpp
  src/vanishing_split.hpp)

# Curved sheet faces developed: cylindrical and conical faces converted to
# sheet panels, and how a face bends two ways (mitcad#2435); oblique
# (eccentric) cones developed by their generators (mitcad#2491).
target_sources(mitcad_geometry PRIVATE
  src/sheet_develop.cpp
  include/mitcad/geometry/sheet_develop.hpp
  src/sheet_oblique_cone.cpp
  src/sheet_oblique_cone.hpp)

# Curvature continuous (G2) corners of fillets: the roundings set back to
# planes across their edges and a G2 patch of polynomial faces between them
# (mitcad#2332).
target_sources(mitcad_geometry PRIVATE
  src/g2_corner.cpp
  src/g2_corner.hpp)

# Isoparametric curves: a face's u or v curves as 3D curves, cut to the
# face (mitcad#2522).
target_sources(mitcad_geometry PRIVATE
  src/iso_curve.cpp
  include/mitcad/geometry/iso_curve.hpp)
# Continuity Analysis: the gap, the angle and the curvature difference
# across a body's edges, sampled along each between its faces (mitcad#2521).
target_sources(mitcad_geometry PRIVATE
  src/edge_continuity.cpp
  include/mitcad/geometry/edge_continuity.hpp)
# Midsurface: the mid-surface of a thin-walled solid, its walls found as
# pairs of opposite faces and their mid-surfaces trimmed where they meet
# (mitcad#2643).
target_sources(mitcad_geometry PRIVATE
  src/midsurface.cpp
  include/mitcad/geometry/midsurface.hpp)
target_include_directories(mitcad_geometry PUBLIC include)
# Volumes and areas come from the analysis library's integrals, so that
# every reported volume agrees (query.cpp, brep_import.cpp).
target_link_libraries(mitcad_geometry
  PUBLIC TKernel TKMath TKG2d TKG3d TKGeomBase TKBRep TKTopAlgo TKPrim TKBO TKFillet TKGeomAlgo TKShHealing
         TKBool TKOffset TKFeat
  PRIVATE mitcad_geometry_analysis mitcad_warnings)

if(BUILD_TESTING)
  add_executable(test_geometry
    tests/check.cpp
    tests/check.hpp
    tests/check_core.hpp
    tests/test_boolean.cpp
    tests/test_dressup.cpp
    tests/test_extrude.cpp
    tests/test_faceops.cpp
    tests/test_split.cpp
    tests/test_main.cpp
    tests/test_naming.cpp
    tests/test_profile.cpp
    tests/test_query.cpp
    tests/test_datum.cpp)
  # Transforms, patterns, mirrors, combine and primitives (F4).
  target_sources(test_geometry PRIVATE tests/test_transform.cpp)
  target_sources(test_geometry PRIVATE
    tests/test_extrude_feature.cpp
    tests/test_hole.cpp
    tests/test_revolve.cpp
    tests/test_thread.cpp)
  # Sweeps, lofts, pipes, coils, ribs and webs (F3).
  target_sources(test_geometry PRIVATE tests/test_sweeps.cpp)
  # Sketch text (P3).
  target_sources(test_geometry PRIVATE tests/test_text.cpp)
  # A font file of the model's tests, added to the installed fonts (mitcad#3488).
  set_property(SOURCE tests/test_text.cpp APPEND PROPERTY COMPILE_DEFINITIONS
               "MITCAD_TEST_FONT_DIR=\"${PROJECT_SOURCE_DIR}/core/model/data/fonts\"")
  # The lettering font, a family whose face has its style in its only style
  # name (mitcad#3514).
  set_property(SOURCE tests/test_text.cpp APPEND PROPERTY COMPILE_DEFINITIONS
               "MITCAD_TEST_LETTERING_FONT=\"${PROJECT_SOURCE_DIR}/third_party/fonts/iso-lettering/lettering.ttf\"")
  # Lofts with end conditions and rails, curve and surface fitting (P2).
  target_sources(test_geometry PRIVATE tests/test_skin.cpp)
  # Shapes with their names as bytes (P7d).
  target_sources(test_geometry PRIVATE tests/test_persist.cpp)
  # Long operations stopped on request (P7e).
  target_sources(test_geometry PRIVATE tests/test_cancel.cpp)
  # Operations leave their inputs as they are (T0e), the analyses too.
  target_sources(test_geometry PRIVATE tests/test_input_check.cpp)
  # Booleans on perforated bodies (mitcad#72).
  target_sources(test_geometry PRIVATE tests/test_far_features.cpp)
  # The material a near copy of a body lacks (mitcad#85).
  target_sources(test_geometry PRIVATE tests/test_removed.cpp)
  # A mirror image joined only where it differs from the body (mitcad#88).
  target_sources(test_geometry PRIVATE tests/test_mirror_join.cpp)
  # Roundings wider than a neighbouring face, OCCT's edge overflow (mitcad#121).
  target_sources(test_geometry PRIVATE tests/test_fillet_overflow.cpp)
  # Roundings OCCT's fillet failed on, with the port's patches (mitcad#122).
  target_sources(test_geometry PRIVATE tests/test_fillet_kernel.cpp)
  # Ends, seams and corner caps of OCCT's roundings (mitcad#133).
  target_sources(test_geometry PRIVATE tests/test_fillet_ends.cpp)
  # Allocations that fail inside OCCT, with the port's patch (mitcad#132).
  target_sources(test_geometry PRIVATE tests/test_allocation.cpp)
  # ShapeFix on faces with many holes, with the port's patch 0060 (mitcad#60).
  target_sources(test_geometry PRIVATE tests/test_shapefix.cpp)
  # A chamfer whose pieces meet at a vertex of the edge they reach, with the
  # port's patches 0090 and 0091 (mitcad#160).
  target_sources(test_geometry PRIVATE tests/test_chamfer_kernel.cpp)
  # Shells whose wall makes a narrow face vanish, with the port's patch 0100
  # (mitcad#172).
  target_sources(test_geometry PRIVATE tests/test_shell_vanishing.cpp)
  # Walked roundings that are true rolling balls, with the port's patches
  # 0075-0077 (mitcad#121).
  target_sources(test_geometry PRIVATE tests/test_fillet_rolling_ball.cpp)
  # The faces a run of features made, copied by a pattern's optimized
  # compute option.
  target_sources(test_geometry PRIVATE tests/test_face_copy.cpp)
  # Operations on bodies of thousands of faces, with the port's patch 0110
  # (mitcad#121).
  target_sources(test_geometry PRIVATE tests/test_large_bodies.cpp)
  # Corners where a rounding ends, with the port's patches 0130 and later
  # (mitcad#236).
  target_sources(test_geometry PRIVATE tests/test_fillet_corners.cpp)
  # Chamfers wider than a face beside them, with the port's patches 0140 and
  # later (mitcad#240).
  target_sources(test_geometry PRIVATE tests/test_chamfer_overflow.cpp)
  # Roundings whose results were invalid or whose computation failed, with
  # the port's patches 0150 and later (mitcad#239).
  target_sources(test_geometry PRIVATE tests/test_fillet_results.cpp)
  # Fillet contours that stop where their edges turn, with the port's patch
  # 0180 (mitcad#241).
  target_sources(test_geometry PRIVATE tests/test_fillet_chains.cpp)
  # The tangent chains of a body's edges and faces (mitcad#290).
  target_sources(test_geometry PRIVATE tests/test_tangent_chain.cpp)
  # Roundings that run over cut-outs of their faces (mitcad#311).
  target_sources(test_geometry PRIVATE tests/test_fillet_cutouts.cpp)
  # Section curves of sketches (mitcad#389).
  target_sources(test_geometry PRIVATE tests/test_section_curves.cpp)
  # Roundings cut by a face of the solid they pass through, with the port's
  # patch 0700 (mitcad#343).
  target_sources(test_geometry PRIVATE tests/test_fillet_pierced.cpp)
  # Faces moved by a rigid motion, their neighbours following (mitcad#343).
  target_sources(test_geometry PRIVATE tests/test_move_faces.cpp)
  # A planar face of a body extruded as a profile (mitcad#535).
  target_sources(test_geometry PRIVATE tests/test_face_extrude.cpp)
  # A planar face of a body revolved as a profile (mitcad#539).
  target_sources(test_geometry PRIVATE tests/test_face_revolve.cpp)
  # Fillets and chamfers that take a face away exactly (mitcad#1106).
  target_sources(test_geometry PRIVATE tests/test_dressup_takes_face.cpp)
  # Section Analysis' clip of a threaded revolved body in its profile's plane
  # (mitcad#1230).
  target_sources(test_geometry PRIVATE tests/test_section_clip.cpp)
  # Shells of bodies with parts no thicker than the wall (mitcad#1233).
  target_sources(test_geometry PRIVATE tests/test_shell_thin_parts.cpp)
  # Outlines of faces seen along a direction: Project of a curved face
  # (mitcad#1265).
  target_sources(test_geometry PRIVATE tests/test_face_outline.cpp)
  # Tapers whose walls meet or vanish within the extrusion (mitcad#1851).
  target_sources(test_geometry PRIVATE tests/test_taper_events.cpp)
  # Press Pull on a face continued Straight or Along the walls, tapered
  # (mitcad#1850).
  target_sources(test_geometry PRIVATE tests/test_press_pull.cpp)
  target_link_libraries(test_geometry PRIVATE mitcad_geometry_analysis)
  target_link_libraries(test_geometry PRIVATE mitcad_geometry mitcad_warnings)
  # test_thread.cpp's speed check takes the time scale of a slower machine
  # (mitcad#4718).
  target_link_libraries(test_geometry PRIVATE mitcad_test_time_scale)
  # The suite in parts, a ctest each (geometry.suite.<part>, label
  # geometry_suite): the parts run beside each other and the test runner
  # profiles each, where the whole suite was one 250 s test that every
  # check waited for (mitcad#832). `test_geometry` without arguments still
  # runs every part in one process. The parts are the table in
  # tests/test_main.cpp; geometry.suite_parts fails when this list and that
  # table differ, so that no part is left without its ctest. A new part:
  # its name at the end of this list. A part long enough to hold up a
  # check runs as numbered parts of about equal time (thread.1-3,
  # sweeps.1-5, mitcad#870; skin.1-2, mitcad#4858).
  set(geometry_suite_parts
    naming
    profile
    extrude
    boolean
    dressup
    query
    transform
    faceops
    split
    datum
    extrude_feature
    revolve
    hole
    thread.1
    thread.2
    thread.3
    sweeps.1
    sweeps.2
    sweeps.3
    sweeps.4
    sweeps.5
    text
    skin.1
    skin.2
    persist
    cancel
    input_check
    far_features
    removed
    mirror_join
    fillet_overflow
    fillet_kernel
    fillet_ends
    allocation
    shapefix
    chamfer_kernel
    shell_vanishing
    fillet_rolling_ball
    face_copy
    large_bodies
    fillet_corners
    chamfer_overflow
    fillet_results
    fillet_chains
    tangent_chain
    fillet_cutouts
    section_curves
    fillet_pierced
    move_faces
    face_extrude
    face_revolve
    dressup_takes_face
    section_clip
    shell_thin_parts
    face_outline
    taper_events
    press_pull)
  foreach(part IN LISTS geometry_suite_parts)
    add_test(NAME geometry.suite.${part} COMMAND test_geometry --part ${part})
    set_tests_properties(geometry.suite.${part} PROPERTIES LABELS geometry_suite)
  endforeach()
  add_test(NAME geometry.suite_parts COMMAND test_geometry --check-parts ${geometry_suite_parts})
  # The geometry's other C++ tests, in bundles by subject (mitcad#2497,
  # cmake/TestBundles.cmake): one program per bundle, linked as the
  # application links mitcad_geometry, each ctest running one test of it in
  # a process of its own (`test_geometry_<bundle> <test> [arguments]`, the
  # test's name its file's without `test_`). Each test is registered in
  # tests/bundled/<test file's stem>.cmake, included below; a new test goes
  # in the bundle of its subject:
  #   sheet        sheet metal, flexible parts, Form, Emboss
  #   surfaces     surface bodies, curves, projections, drawings, measures
  #   base         the kernel's guards, files read and written, analyses
  #   booleans     joins, booleans, classifiers, repeated parts
  #   loft_shell   lofts, pipes, shells and offsets
  #   chamfer      chamfers and the dressups' shared parts
  #   fillet_a_e, fillet_f_n, fillet_o_s, fillet_t_z
  #                fillets, by the first letter after `fillet_` in the name
  # A bundle that grows past about 30 tests is split, so that its program
  # stays well within the Windows linker's limits (LNK1140).
  foreach(bundle IN ITEMS sheet surfaces base booleans loft_shell chamfer fillet_a_e fillet_f_n fillet_o_s
                          fillet_t_z)
    mitcad_add_test_bundle(test_geometry_${bundle})
    target_link_libraries(test_geometry_${bundle} PRIVATE mitcad_geometry)
  endforeach()
  # The helpers that check.hpp declares, in every bundle. By the bundles'
  # names and not in the loop: tools/light-checks/test-links.py reads here
  # which sources a bundle has, and does not expand a loop's variable.
  target_sources(test_geometry_sheet PRIVATE tests/check.cpp)
  target_sources(test_geometry_surfaces PRIVATE tests/check.cpp)
  target_sources(test_geometry_base PRIVATE tests/check.cpp)
  target_sources(test_geometry_booleans PRIVATE tests/check.cpp)
  target_sources(test_geometry_loft_shell PRIVATE tests/check.cpp)
  target_sources(test_geometry_chamfer PRIVATE tests/check.cpp)
  target_sources(test_geometry_fillet_a_e PRIVATE tests/check.cpp)
  target_sources(test_geometry_fillet_f_n PRIVATE tests/check.cpp)
  target_sources(test_geometry_fillet_o_s PRIVATE tests/check.cpp)
  target_sources(test_geometry_fillet_t_z PRIVATE tests/check.cpp)
endif()

# Data exchange and analysis services, separate libraries on top of OCCT.
add_subdirectory(io)
add_subdirectory(analysis)

if(BUILD_TESTING)
  # Regression tests of the OCCT port's patches (mitcad#1986): one file per
  # patch in tests/port, p<number>-<topic>.cpp, registering its tests under
  # the patch's number (port_test.hpp), one ctest geometry.port.<number> per
  # number: a ticket with two patches has two files, which one ctest runs. A
  # new patch test adds its file and edits no list here.
  file(GLOB MITCAD_PORT_PATCH_TESTS CONFIGURE_DEPENDS ${CMAKE_CURRENT_SOURCE_DIR}/tests/port/p*.cpp)
  add_executable(test_port_patches tests/port/main.cpp tests/port/port_test.hpp tests/port/on_faces_of.hpp tests/port/domed_sweep.hpp tests/port/tube_into_a_foot.hpp ${MITCAD_PORT_PATCH_TESTS})
  target_link_libraries(test_port_patches PRIVATE mitcad_geometry mitcad_warnings mitcad_test_time_scale)
  foreach(test_file IN LISTS MITCAD_PORT_PATCH_TESTS)
    get_filename_component(test_stem ${test_file} NAME_WE)
    string(SUBSTRING ${test_stem} 1 4 test_part)
    if(TEST geometry.port.${test_part})
      continue()
    endif()
    add_test(NAME geometry.port.${test_part} COMMAND test_port_patches --part ${test_part})
    # 77: the test's reported file is not on this machine (port::skipped).
    set_tests_properties(geometry.port.${test_part} PROPERTIES TIMEOUT 300 SKIP_RETURN_CODE 77)
  endforeach()
  # Keep the wall-clock check of the 40,000-edge face off the
  # ordinary test lane, where concurrent work can exhaust its 8 s limit.
  set_tests_properties(geometry.port.0007 PROPERTIES RUN_SERIAL TRUE LABELS "timing;node-only")
  # Port patch 4171's test rounds a hollow's rim on both its chains (a full
  # round, both loops over 2 m long) and checks the
  # result for self-interferences: minutes on a loaded check machine,
  # inherent to its case (mitcad#4269; the test file's header says more).
  set_tests_properties(geometry.port.4171 PROPERTIES TIMEOUT 600)
endif()

if(BUILD_TESTING)
  # A STEP file whose face bound the reader cannot resolve (port patch 1820,
  # mitcad#2028): geometry.port.1820 reads it through OCCT's document reader
  # with sub-shape names.
  target_link_libraries(test_port_patches PRIVATE TKXSBase TKDE TKDESTEP TKLCAF TKCAF TKXCAF)
endif()

# The tests of the geometry's bundles, each in a file of its own (above,
# mitcad#2497).
if(BUILD_TESTING)
  mitcad_include_bundled_tests("${CMAKE_CURRENT_SOURCE_DIR}/tests/bundled")
endif()

# Pocket Insert's projected slot and axis coverage (mitcad#3672).
target_sources(mitcad_geometry PRIVATE
  src/insertion_prism.cpp
  include/mitcad/geometry/insertion_prism.hpp)

if(BUILD_TESTING)
  # How far a lofted body's side stands out beyond its two mirrored rails
  # (mitcad#2374), on a body exported as .brep: the outermost x of its level
  # sections against their x in the rails' plane y = 0. Not registered as a
  # test of its own: cli.loft_rails_reported runs it on GitHub #607's design
  # (with --most), and by hand it prints the levels.
  add_executable(test_probe_loft_outermost tests/probe_loft_outermost.cpp)
  target_link_libraries(test_probe_loft_outermost PRIVATE mitcad_geometry mitcad_warnings)
endif()

# Sheet faces sampled over their surface's parameters, for an approximate
# development by triangulation (mitcad#2442).
target_sources(mitcad_geometry PRIVATE
  src/sheet_face_grid.cpp
  include/mitcad/geometry/sheet_face_grid.hpp)

# Fillets and chamfers of edges with a corner inside them (a spline
# offset's cut fold): the creased faces split there first (mitcad#2736).
target_sources(mitcad_geometry PRIVATE
  src/edge_corner_split.cpp
  src/edge_corner_split.hpp)

# Drafts that change the body's topology or tilt free-form faces: cut-outs
# the drafted faces run into filled for the draft and cut out again
# (mitcad#2971).
target_sources(mitcad_geometry PRIVATE
  src/draft_cutouts.cpp
  src/draft_cutouts.hpp
  src/draft_rounds.cpp
  src/draft_rounds.hpp
  src/draft_meeting.cpp
  src/draft_meeting.hpp)

# Fillets whose ball rolls off the narrow face beside a closed convex edge,
# over the faces tangent beyond it, onto a face further on (mitcad#3106).
target_sources(mitcad_geometry PRIVATE
  src/rolled_past.cpp
  src/rolled_past.hpp)

# Why a boolean's result is invalid, in words: edges widened far beyond the
# modelling tolerance, a face whose seam the tool body meets (mitcad#3157).
target_sources(mitcad_geometry PRIVATE
  src/invalid_result.cpp
  src/invalid_result.hpp)

# Chamfers whose band on a flat face beside their edge runs into material
# standing on that face (a boss, a pin): refused in words before the
# geometry kernel, never built with that material cut away (mitcad#3164).
target_sources(mitcad_geometry PRIVATE
  src/protrusion_in_band.cpp
  src/protrusion_in_band.hpp)

# Material standing free beside a concave edge, under what a dressup of the
# edge adds: taken off its face for the dressup and joined again whole
# (W-549).
target_sources(mitcad_geometry PRIVATE
  src/standing_material.cpp
  src/standing_material.hpp)

# Check Geometry: what is wrong with a body's B-rep, each finding with the
# faces, edges and vertices it is about (mitcad#3113).
target_sources(mitcad_geometry PRIVATE
  src/geometry_check.cpp
  include/mitcad/geometry/geometry_check.hpp)

# The separate pieces of a body: Split Body's Separate Pieces keeps some of
# them without a splitting tool (mitcad#3208).
target_sources(mitcad_geometry PRIVATE
  src/connected_pieces.cpp
  include/mitcad/geometry/connected_pieces.hpp)

# Profile offsets: sketch regions offset in their plane for a solid Extrude
# or Revolve (mitcad#3211).
target_sources(mitcad_geometry PRIVATE
  src/profile_offset.cpp
  include/mitcad/geometry/profile_offset.hpp)

# Copies of a body's edges as free curves, which a Reference Geometry
# collects with whole bodies and faces into one body (mitcad#3360).
target_sources(mitcad_geometry PRIVATE
  src/edge_copies.cpp
  include/mitcad/geometry/edge_copies.hpp)

# Curves on faces: a free curve through points on a face and a curve offset
# from a source along a face, both lying on the face's surface (mitcad#3532).
target_sources(mitcad_geometry PRIVATE
  src/curve_on_face.cpp
  include/mitcad/geometry/curve_on_face.hpp)

# Free curves of given geometry: a sketch's curves as one shape of free
# edges, which File › Export writes to IGES files (mitcad#3540).
target_sources(mitcad_geometry PRIVATE
  src/free_curves.cpp
  include/mitcad/geometry/free_curves.hpp)

# Seams moved away from a tool body: a boolean whose tool lies on a face of
# revolution across its seam, made again with the seam elsewhere
# (mitcad#3678).
target_sources(mitcad_geometry PRIVATE
  src/moved_seams.cpp
  src/moved_seams.hpp)

# The order of a split face's pieces: a pattern built once numbers its
# copies' pieces as the copy-by-copy build does (mitcad#3751).
target_sources(mitcad_geometry PRIVATE
  src/piece_order.cpp
  include/mitcad/geometry/piece_order.hpp)

# Symmetry Check: each face of a body by how its mirror image in a plane lies
# on the body's own faces (mitcad#3867).
target_sources(mitcad_geometry PRIVATE
  src/symmetry_check.cpp
  include/mitcad/geometry/symmetry_check.hpp)

# Offset and angled sections: a section view along a cutting line of more
# than one leg on its parent (mitcad#3954).
target_sources(mitcad_geometry PRIVATE
  src/drawing_section_path.cpp
  src/drawing_section_path.hpp)

# Walls of an extrusion leaned one by one, each by its own angle (Taper
# Edges, mitcad#3910).
target_sources(mitcad_geometry PRIVATE
  src/wall_taper.cpp
  include/mitcad/geometry/wall_taper.hpp)

# Vertex chamfers: corners of a solid cut off by the triangle through points
# on their three edges, the rest of the edges left sharp (mitcad#3943).
target_sources(mitcad_geometry PRIVATE
  src/vertex_chamfer.cpp
  include/mitcad/geometry/vertex_chamfer.hpp)

# Lines where a body touches itself held inside faces: fillets and chamfers
# on the body with them left out, and a dressup refusal's words
# (mitcad#4111).
target_sources(mitcad_geometry PRIVATE
  src/touching_lines.cpp
  src/touching_lines.hpp
  src/dressup_words.hpp)

# The filling of the corner patches and its tolerances, shared by the
# setback and blend corners and the patches over a dressup's remnants
# (mitcad#4222).
target_sources(mitcad_geometry PRIVATE
  src/corner_filling.hpp)

# A chamfer along a straight run of edges across wedges left by earlier
# bevels: one bevel along the whole line (mitcad#4224).
target_sources(mitcad_geometry PRIVATE
  src/straight_run_dressup.cpp
  src/straight_run_dressup.hpp)

if(BUILD_TESTING)
  # How far each edge's 3D curve lies from its curves on its faces, on a
  # body exported as .brep (mitcad#3986), with its solids and validity. Not
  # registered as a test: a tool to run by hand.
  add_executable(test_probe_edge_curve_gaps tests/probe_edge_curve_gaps.cpp)
  target_link_libraries(test_probe_edge_curve_gaps PRIVATE mitcad_geometry mitcad_warnings)
endif()

# Sketches on general cones and cylinders: how a face is made of straight
# lines, regions raised on such a face and bands along curves on it
# (mitcad#4290).
target_sources(mitcad_geometry PRIVATE
  src/face_rulings.cpp
  include/mitcad/geometry/face_rulings.hpp)

# Roundings that take away a strip ending in a point at both ends, the ball
# resting on the strip's far edge (mitcad#4251).
target_sources(mitcad_geometry PRIVATE
  src/rolled_rim.cpp
  src/rolled_rim.hpp)

# Replace face carrying its tangent chain: the faces tangent to those
# replaced moved with them onto a planar target (mitcad#4429).
target_sources(mitcad_geometry PRIVATE
  src/replace_carried.cpp)

# Faces on a sphere holding its pole or a piece of its seam, rebuilt on the
# sphere turned so that both lie off the face, for Shell and Offset Face
# (mitcad#4498); and the coincident spheres of a boolean's shapes put on
# one axis (mitcad#7156).
target_sources(mitcad_geometry PRIVATE
  src/sphere_poles.cpp
  src/sphere_poles.hpp)

# Offset of faces carrying its tangent chain: the smooth faces running
# along the chosen ones moved with them, the roundings across made again at
# their radius (mitcad#4531).
target_sources(mitcad_geometry PRIVATE
  src/offset_carried.cpp)

# A chamfer whose bevel would cross itself round a rounded corner tighter
# than it reaches, refused with the largest distance that fits
# (mitcad#4563).
target_sources(mitcad_geometry PRIVATE
  src/dressup_crossing.cpp
  src/dressup_crossing.hpp)

# Draft from a parting line: faces drafted from edges of the body, curved
# and non-planar ones too, replaced by the surface through them whose
# rulings make the draft angle with the pull direction (mitcad#4618).
target_sources(mitcad_geometry PRIVATE
  src/parting_draft.cpp
  src/parting_draft.hpp)

# Knurls: a knurled band of DIN 82 / ISO 13444 built at once on cylindrical
# faces, straight, diagonal or crossed (mitcad#4614).
target_sources(mitcad_geometry PRIVATE
  src/knurl.cpp
  include/mitcad/geometry/knurl.hpp)

# Faces narrower than a tolerance taken out of the import's stored bodies,
# their sides sewn into one edge (mitcad#4822).
target_sources(mitcad_geometry PRIVATE
  src/sliver_faces.cpp
  include/mitcad/geometry/sliver_faces.hpp)

# Wrap Body: bodies bent round an axis parallel to a neutral plane, carried
# through the map of space face for face (space_map.cpp) (mitcad#5024).
target_sources(mitcad_geometry PRIVATE
  src/wrap_body.cpp
  include/mitcad/geometry/wrap_body.hpp)

# A jog where a tangent chain breaks: the dressups build on the body
# without it, the narrow band taken out and its sides sewn into one edge
# (mitcad#5169).
target_sources(mitcad_geometry PRIVATE
  src/chain_jogs.cpp
  src/chain_jogs.hpp
  src/narrow_faces.hpp)

if(BUILD_TESTING)
  # Where the import trace's cuts of two nearly coincident final bodies
  # spend their time (mitcad#5505): the kernel's own cut of each less the
  # other, and OCCT's cut alone exact and with fuzzy values, on bodies
  # written as the kernel's B-rep data; with --expect-positive it fails on
  # a solid turned inside out (mitcad#5583). Not registered as a test of
  # its own: cli.f3d_rounded_shell_wall_cut runs it on a design's final
  # bodies.
  add_executable(test_probe_trace_cut tests/probe_trace_cut.cpp)
  target_link_libraries(test_probe_trace_cut PRIVATE mitcad_geometry TKBO TKTopAlgo mitcad_warnings)
endif()

# The corner past a concave rounding's end: whether it holds only the body's
# material just past the end, told by the faces near it and one point
# instead of a boolean through the body (mitcad#5617).
target_sources(mitcad_geometry PRIVATE
  src/corner_past_end.cpp
  src/corner_past_end.hpp)

# Whether an edge is one point to OCCT, for the dressup's short edges that
# make a fillet try the tighter tolerances (defined in dressup.cpp,
# mitcad#5650).
target_sources(mitcad_geometry PRIVATE
  src/one_point_edge.hpp)

# A fillet larger than the face beside its edge allows (a pocket shallower
# than the radius, a neighbouring pocket or the body's side nearer than it
# reaches), refused in words with the radius that fits (mitcad#5723).
target_sources(mitcad_geometry PRIVATE
  src/dressup_wall.cpp
  src/dressup_wall.hpp)

# Picks in objects placed by a transformation (port patch 5877, mitcad#5877):
# geometry.port.5877 picks with OCCT's selector alone, without a view.
if(BUILD_TESTING)
  target_link_libraries(test_port_patches PRIVATE TKV3d)
endif()

# The largest geometry source, src/dressup.cpp, grows with every fillet
# round; the larger object format of MSVC before it runs out of sections
# (C1128, as app/browser/BrowserController.cpp did in mitcad#5985).
if(MSVC)
  set_source_files_properties(src/dressup.cpp PROPERTIES COMPILE_OPTIONS /bigobj)
endif()

# Moved and offset faces whose neighbour would run on past the edge where it
# blends smoothly into the next face, refused instead of carried there
# (mitcad#5838).
target_sources(mitcad_geometry PRIVATE
  src/carried_past.cpp
  src/carried_past.hpp)

# Flat layers united in their plane: the copper and silkscreen of a circuit
# board as one union of the outlines' caps and one sweep, instead of a
# union of hundreds of solids (mitcad#5994).
target_sources(mitcad_geometry PRIVATE
  src/flat_union.cpp
  include/mitcad/geometry/flat_union.hpp)

# The sides a sweep or pipe sweeps along the lines and arcs of a path in no
# plane on their exact surfaces: cylinders, tori, planes, cones, extrusion
# and revolution surfaces instead of B-spline approximations (mitcad#5958).
target_sources(mitcad_geometry PRIVATE
  src/exact_pipe_sides.cpp
  src/exact_pipe_sides.hpp)

# Regions that fill each other's holes (a plate's area round its letters, the
# letters and their counters) united as regions before an extrusion sweeps
# them, instead of the union of their solids (mitcad#6080).
target_sources(mitcad_geometry PRIVATE
  src/profile_fill.cpp
  src/profile_fill.hpp)

# The types of faces' surfaces, a spline face on an analytic surface within
# 1e-7 mm told by that surface: Measure's titles and Surface Type Analysis
# (mitcad#5960).
target_sources(mitcad_geometry PRIVATE
  src/surface_type.cpp
  include/mitcad/geometry/surface_type.hpp)

# Flatten: faces laid flat one by one and joined across the edges they
# share into one net, a surface body in one plane (mitcad#6260).
target_sources(mitcad_geometry PRIVATE
  src/flatten.cpp
  src/face_flat.hpp
  include/mitcad/geometry/flatten.hpp)

# Fillets of an edge that ends in an earlier rounding taking its place: the
# rounding rolled on past that end, on the body with the earlier rounding
# filled back to its sharp edge, and cut off by it (mitcad#6050).
target_sources(mitcad_geometry PRIVATE
  src/ending_roundings.cpp
  src/ending_roundings.hpp)

# Balls that touch the bodies they are joined to without reaching into them
# (a bearing's balls in their grooves), told by the distance from their
# centres instead of a section of surfaces tangent along it (mitcad#6209).
target_sources(mitcad_geometry PRIVATE
  src/ball_contact.cpp
  src/ball_contact.hpp)

# Fillets that run on past an edge's end to where a round face beside it runs
# tangentially into a plane: rounded over the round face continued, on the
# body with the space past the end filled, and cut off by the plane
# (mitcad#6518).
target_sources(mitcad_geometry PRIVATE
  src/tangent_ends.cpp
  src/tangent_ends.hpp)

# The check of a shell's built wall for faces that cross each other or came
# out broken, which OCCT's checker passes (mitcad#6761).
target_sources(mitcad_geometry PRIVATE
  src/wall_crossing.cpp
  src/wall_crossing.hpp)

# A small program that loads the kernel's large library and crashes in a
# call that goes through it (mitcad#6809). Not a test of its own: the ctest
# repo.crash-backtraces-library reads its core dump (Linux only).
if(BUILD_TESTING AND CMAKE_SYSTEM_NAME STREQUAL "Linux")
  add_executable(test_crash_in_library tests/crash_in_library.cpp)
  target_link_libraries(test_crash_in_library PRIVATE mitcad_geometry mitcad_warnings)
endif()

# Solids given face by face with the edges their faces share: a board folded
# along a curved line, planes and cones with a sharp crease (mitcad#6787).
target_sources(mitcad_geometry PRIVATE
  src/exact_body.cpp
  include/mitcad/geometry/exact_body.hpp)

# Work that several threads ask for with the same input, done once, and the
# search past the narrow faces shared so by an imported fillet's candidate
# definitions (mitcad#6804).
target_sources(mitcad_geometry PRIVATE
  src/overflow_search.cpp
  src/overflow_search.hpp
  src/shared_work.hpp)

# The names a coil's faces had before they were built in pieces of a third
# of a turn, beside those they have now (mitcad#7056).
target_sources(mitcad_geometry PRIVATE
  src/coil_names.cpp
  src/coil_names.hpp)

# The names a shape's faces, edges and vertices had before a join merged its
# faces (mitcad#8151, W-768).
target_sources(mitcad_geometry PRIVATE
  src/former_names.cpp
  src/former_names.hpp)

# The leaning walls of a tapered surface extrusion of curves: planes, cones
# and surfaces ruled to the curves' offsets (mitcad#6980).
target_sources(mitcad_geometry PRIVATE
  src/leaning_sheet.cpp
  src/leaning_sheet.hpp)

# Side two of a symmetric extrusion up to an object: side one mirrored about
# the start (mitcad#6958).
target_sources(mitcad_geometry PRIVATE
  src/mirrored_side.cpp
  src/mirrored_side.hpp)

# A curve taken to its nearest points on faces: a Projected Curve normal to
# the faces (mitcad#6977).
target_sources(mitcad_geometry PRIVATE
  src/nearest_curve.cpp
  include/mitcad/geometry/nearest_curve.hpp)

# Rebuild Surface: B-spline faces fitted again with fewer control points
# within a tolerance, their edges' continuity held (mitcad#6976).
target_sources(mitcad_geometry PRIVATE
  src/rebuild_surface.cpp
  src/sheet_faces.hpp
  include/mitcad/geometry/rebuild_surface.hpp)

# The curves of a silhouette or an isocline walked over a face, put on the
# face exactly: face_outline.cpp's isoclines (mitcad#7003).
target_sources(mitcad_geometry PRIVATE
  src/isocline_fit.cpp
  src/isocline_fit.hpp)

# A shell's body with the edges that turn from convex to concave along them
# split there, for the geometry kernel's offset with rounded joins, and the
# pieces joined again on the wall's outside (mitcad#5367).
target_sources(mitcad_geometry PRIVATE
  src/changing_edges.cpp
  src/changing_edges.hpp)

# How far a swept profile reaches towards the center of a bend of its path,
# exactly, and the refusal of a sweep or pipe that says so (mitcad#6957).
target_sources(mitcad_geometry PRIVATE
  src/bend_reach.cpp
  src/bend_reach.hpp)

# A sweep between a straight path and one guide rail that end together, as a
# wing's airfoil to its tip: the profile in planes parallel to its own, the
# sides exact (mitcad#7388).
target_sources(mitcad_geometry PRIVATE
  src/shared_tip_sweep.cpp
  src/shared_tip_sweep.hpp)

# Where a sweep that turns or sizes its profile along the path passes through
# itself, found from the profile's copies (mitcad#7054).
target_sources(mitcad_geometry PRIVATE
  src/varied_folds.cpp
  src/varied_folds.hpp)

# Where a sweep that follows a frame of its own (guide surfaces, a Frenet
# frame, an auxiliary curve, a binormal) places its profile along the path,
# for the same search (mitcad#7059).
target_sources(mitcad_geometry PRIVATE
  src/framed_copies.cpp
  src/framed_copies.hpp)

# A loft's closed sections matched at their corners where the kernel's
# matching from their centres cannot tell which points meet: thin curved
# strips (mitcad#7369).
target_sources(mitcad_geometry PRIVATE
  src/loft_corners.cpp
  src/loft_corners.hpp)

# The circles of a loft along a center line turned to start at the same place
# round it, before the kernel gets them (mitcad#7407).
target_sources(mitcad_geometry PRIVATE
  src/circle_starts.cpp
  src/circle_starts.hpp)

# Profile regions that share a piece of a sketch curve joined into the one
# region of their outline before an emboss or an extrusion sweeps them
# (mitcad#5615, mitcad#7819).
target_sources(mitcad_geometry PRIVATE
  src/touching_profiles.cpp
  src/touching_profiles.hpp)

# Whether a straight segment lies on a trimmed face: a 3D sketch's Line limited
# to a face (mitcad#8106).
target_sources(mitcad_geometry PRIVATE
  src/segment_on_face.cpp
  include/mitcad/geometry/segment_on_face.hpp)

# A surface body cut by a solid: what lies outside the solid stays, a surface
# still (mitcad#8126).
target_sources(mitcad_geometry PRIVATE
  src/sheet_cut.cpp
  src/sheet_cut.hpp)

# The pieces of faces split by a tool or along curves, joined across their
# faces' seams and named (mitcad#1853, mitcad#8103).
target_sources(mitcad_geometry PRIVATE
  src/split_pieces.cpp
  src/split_pieces.hpp)

# Split Body of a surface body: the faces a tool leaves joined, each group a
# sheet of its own, which Trim Surface's pieces are too (mitcad#8127).
target_sources(mitcad_geometry PRIVATE
  src/split_sheet.cpp
  src/surface_groups.cpp
  src/surface_groups.hpp)

# The faces an operation changed between a body and a piece of its result, and
# the volume between the two measured on what changed alone (mitcad#8037).
target_sources(mitcad_geometry PRIVATE
  src/face_change.cpp
  src/face_change.hpp)

# Whether a union holds the material of the solids it joins (mitcad#8094).
target_sources(mitcad_geometry PRIVATE
  src/held_solids.cpp
  src/held_solids.hpp)

# A join or a union far from the origin that the kernel gets wrong, made at
# the origin and moved back (mitcad#8033).
target_sources(mitcad_geometry PRIVATE
  src/near_origin.cpp
  src/near_origin.hpp)

# The ends of a Thicken's walls where free edges cross sharp creases
# (mitcad#8161).
target_sources(mitcad_geometry PRIVATE
  src/crease_ends.cpp
  src/crease_ends.hpp)

# Whether a surface closes on itself, measured where it does not say so: for the
# operations that continue a face past its ends (W-355, W-492).
target_sources(mitcad_geometry PRIVATE
  src/surface_ends.cpp
  src/surface_ends.hpp)

# The merge of faces and edges after a boolean, beside a seam at which a
# surface's two ends lie apart (W-367), and undoing it (mitcad#7449).
target_sources(mitcad_geometry PRIVATE
  src/open_seams.cpp
  src/open_seams.hpp
  src/unmerged_curves.cpp
  src/unmerged_curves.hpp)

# The radius of a rounding on a finished body, read and set between the same
# faces: Fillet Radius (mitcad#8202).
target_sources(mitcad_geometry PRIVATE
  src/rounding_radius.cpp
  include/mitcad/geometry/rounding_radius.hpp)

# The outline of a whole body seen along a sketch's normal: Project of a body
# (mitcad#8213).
target_sources(mitcad_geometry PRIVATE
  src/body_outline.cpp
  include/mitcad/geometry/body_outline.hpp)
