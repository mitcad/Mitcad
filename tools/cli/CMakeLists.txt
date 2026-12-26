# SPDX-License-Identifier: MIT
# mitcad-cli: the model and the kernel without the user interface.
add_executable(mitcad-cli main.cpp library.cpp library.hpp projects.cpp projects.hpp)
# Paths and arguments as UTF-8 on Windows too (cmake/Utf8CodePage.cmake).
mitcad_utf8_code_page(mitcad-cli)
target_link_libraries(mitcad-cli PRIVATE mitcad_ffi mitcad_geometry mitcad_geometry_io mitcad_warnings)
# `mitcad-cli --version` (mitcad#1170).
target_compile_definitions(mitcad-cli PRIVATE MITCAD_VERSION="${PROJECT_VERSION}")

# mitcad-cli render (mitcad#48, docs/rendering.md "Final render"). It makes
# the scene and the job as File > Render Image does (the application's
# render/RenderBatch, with Qt Core and Gui, no widgets) and runs the render
# worker mitcad-render; it links none of the renderer's libraries.
set(app "${PROJECT_SOURCE_DIR}/app")
target_sources(mitcad-cli PRIVATE render.cpp render.hpp
  "${app}/framework/Appearances.cpp" "${app}/framework/Appearances.hpp"
  "${app}/render/DocumentScene.cpp" "${app}/render/DocumentScene.hpp"
  "${app}/render/RenderBatch.cpp" "${app}/render/RenderBatch.hpp"
  "${app}/render/RenderDevice.cpp" "${app}/render/RenderDevice.hpp"
  "${app}/render/RenderMesh.cpp" "${app}/render/RenderMesh.hpp"
  "${app}/render/RenderScene.cpp" "${app}/render/RenderScene.hpp")
set_target_properties(mitcad-cli PROPERTIES AUTOMOC ON)
target_include_directories(mitcad-cli PRIVATE "${app}")
target_include_directories(mitcad-cli SYSTEM PRIVATE "${MITCAD_CGLTF_INCLUDE_DIR}")
target_link_libraries(mitcad-cli PRIVATE Qt6::Gui TKMesh TKFillet TKPrim TKTopAlgo TKGeomBase TKG3d TKBRep)
if(APPLE)
  target_link_libraries(mitcad-cli PRIVATE mitcad_mac_work)
endif()
# A mixed installation at start-up (mitcad#1454): the OCCT DLLs loaded
# against this build's stamp (cmake/OcctBuildStamp.cmake), as mitcad.exe
# checks them.
target_sources(mitcad-cli PRIVATE "${app}/update/BuildStamp.hpp" "${app}/update/InstallationCheck.cpp"
               "${app}/update/InstallationCheck.hpp" "${app}/update/RunningPrograms.hpp")
mitcad_occt_build_stamp(mitcad-cli)

# The imports, which the import corpus tests run, apart from the other
# commands (tools/check-all.sh runs the corpus again when they change).
target_sources(mitcad-cli PRIVATE import.cpp import.hpp)
# Drawings with views, dimensions and a hole table (mitcad#471).
target_sources(mitcad-cli PRIVATE drawing.cpp drawing.hpp)
# Display meshings compared face by face (mitcad#644): the view's mesh
# options from app/view/ViewTessellation.hpp.
target_sources(mitcad-cli PRIVATE mesh_compare.cpp mesh_compare.hpp)
# A DXF file's 2D content converted to a design (mitcad#4751).
target_sources(mitcad-cli PRIVATE drafting.cpp drafting.hpp)
# A trial package's identity file (mitcad#5973, docs/updates.md "Trial
# versions"): the bundled command-line program is the same trial.
target_sources(mitcad-cli PRIVATE "${app}/framework/TrialIdentity.hpp" "${app}/framework/TrialIdentityFile.cpp"
               "${app}/framework/TrialIdentityFile.hpp")
target_compile_definitions(mitcad-cli PRIVATE MITCAD_TRIAL_IDENTITY=$<BOOL:${MITCAD_TRIAL_IDENTITY}>
                           MITCAD_UPDATE_TEST_HOOKS=$<BOOL:${MITCAD_UPDATE_TEST_HOOKS}>)

if(BUILD_TESTING)
  # Synthetic planar-face profiles with the real model/kernel bridge
  # (mitcad#1138). The same executable writes queried-key UI fixtures.
  add_executable(test_face_profiles test-face-profiles.cpp)
  mitcad_utf8_code_page(test_face_profiles)
  target_link_libraries(test_face_profiles PRIVATE mitcad_ffi mitcad_geometry Qt6::Core mitcad_warnings)
  if(APPLE)
    target_link_libraries(test_face_profiles PRIVATE mitcad_mac_work)
  endif()
  add_test(NAME cli.face_bounded_profiles COMMAND test_face_profiles)
  set_tests_properties(cli.face_bounded_profiles PROPERTIES TIMEOUT 180)

  set(scripts "${CMAKE_CURRENT_SOURCE_DIR}/tests")
  # Each script builds a part with commands and checks it with expectations.
  foreach(script block_fillet_chamfer join cut_split names_follow_parameters)
    add_test(NAME cli.${script} COMMAND mitcad-cli run "${scripts}/${script}.json")
  endforeach()
  # Profile features (F1), with the volumes of the T0 reference models.
  foreach(script f1_extrude f1_revolve f1_hole f1_thread f1_thread_chamfer f1_failures f1_tapped_hole_threads
                 f1_thread_part_chamfer)
    add_test(NAME cli.${script} COMMAND mitcad-cli run "${scripts}/${script}.json")
  endforeach()
  # A design saved before a modelled thread's pieces were numbered along
  # its axis: its other references hold, an old name of a whole turn's
  # piece is reported (mitcad#490).
  add_test(NAME cli.thread_old_piece_names COMMAND mitcad-cli run "${scripts}/thread_old_piece_names.json"
                                                   --open "${scripts}/thread_old_piece_names.mitcad")
  # Thin walls along open chains and closed loops of sketch curves (mitcad#463).
  add_test(NAME cli.f1_thin_curves COMMAND mitcad-cli run "${scripts}/f1_thin_curves.json")
  # Thin walls along open and closed splines and chains with splines on
  # each side (mitcad#2594).
  add_test(NAME cli.f1_thin_splines COMMAND mitcad-cli run "${scripts}/f1_thin_splines.json")
  # A thin wall along each kind of sketch curve: line, arc, circle, splines
  # of both kinds, ellipse and its arc, conic, equation curve, offset curve,
  # slot and polygon sides, a construction line, a line and spline chain
  # (mitcad#2594).
  add_test(NAME cli.f1_thin_curve_types COMMAND mitcad-cli run "${scripts}/f1_thin_curve_types.json")
  # A taper that closes the profile partway names the walls that meet (mitcad#1186).
  add_test(NAME cli.f1_taper_closes COMMAND mitcad-cli run "${scripts}/f1_taper_closes.json")
  # Press-fit holes for printed parts: hex, square and crush ribs (mitcad#1517).
  add_test(NAME cli.press_fit_holes COMMAND mitcad-cli run "${scripts}/press_fit_holes.json")
  # Assembly cut scope preserves component-local geometry and split ownership.
  set(cut_scope "${CMAKE_CURRENT_BINARY_DIR}/extrude-cut-scope.mitcad")
  add_test(NAME cli.extrude_cut_scope COMMAND mitcad-cli run "${scripts}/extrude_cut_scope.json" --save "${cut_scope}")
  set_tests_properties(cli.extrude_cut_scope PROPERTIES FIXTURES_SETUP cli_cut_scope)
  add_test(NAME cli.extrude_cut_scope_reopened COMMAND mitcad-cli run "${scripts}/extrude_cut_scope_reopened.json" --open "${cut_scope}")
  set_tests_properties(cli.extrude_cut_scope_reopened PROPERTIES FIXTURES_REQUIRED cli_cut_scope)

  # Transforms, patterns, mirrors, combine and primitives (F4): the volumes
  # of the T0 reference models (MITCAD_F3D_MODELS) and analytic ones.
  foreach(script f4_combine f4_mirror f4_mirror_feature f4_move f4_align_scale
                 f4_pattern_bodies f4_pattern_features f4_pattern_circular f4_primitives
                 pattern_at_points f4_pattern_face_copy f4_pattern_merging_join)
    add_test(NAME cli.${script} COMMAND mitcad-cli run "${scripts}/${script}.json")
  endforeach()
  # Copies of bodies joined to them, scale patterns and copies scaled
  # about their own centres (mitcad#539).
  add_test(NAME cli.f4_pattern_scaled COMMAND mitcad-cli run "${scripts}/f4_pattern_scaled.json")
  # Pattern on Path along a body's edges, with and without a tangent chain (mitcad#2105).
  add_test(NAME cli.f4_pattern_edge_path COMMAND mitcad-cli run "${scripts}/f4_pattern_edge_path.json")
  # Cone (mitcad#2239): a cone's and a frustum's volumes, its faces, a
  # negative height, a fillet on the base edge through a radius change,
  # equal radii refused, a cone cut from a box.
  add_test(NAME cli.primitive_cone COMMAND mitcad-cli run "${scripts}/primitive_cone.json")
  # A mirrored tapped hole (mitcad#2501): the copy's wall has the hole's
  # cosmetic thread at its own place, part and hand, and follows edits.
  add_test(NAME cli.f4_mirror_tapped_hole COMMAND mitcad-cli run "${scripts}/f4_mirror_tapped_hole.json")
  # A mirrored and a patterned cosmetic Thread feature (mitcad#2537): each
  # copy of the boss has the thread at its own place, and follows edits; a
  # copy of the boss alone has none.
  add_test(NAME cli.f4_mirror_threaded_boss COMMAND mitcad-cli run "${scripts}/f4_mirror_threaded_boss.json")

  # Face operations (F2): the T0 models' volumes, names through edits, failures.
  foreach(script f2_fillet_chamfer f2_shell_draft f2_face_ops f2_names_follow_parameters f2_failures)
    add_test(NAME cli.${script} COMMAND mitcad-cli run "${scripts}/${script}.json")
  endforeach()
  # Offset Face on a piece of a split face: the seam becomes a step (mitcad#1928).
  foreach(script offset_split_face)
    add_test(NAME cli.${script} COMMAND mitcad-cli run "${scripts}/${script}.json")
  endforeach()

  # The general sketch (S1): drawing tools, planes, frames and projections
  # extruded, with analytic volumes.
  foreach(script s1_sketch_tools)
    add_test(NAME cli.${script} COMMAND mitcad-cli run "${scripts}/${script}.json")
  endforeach()
  # Sketch text, patterns and offsets (P3, P4): extruded letters against
  # their regions' areas, patterned holes and an ellipse's offset.
  add_test(NAME cli.p34_text_patterns COMMAND mitcad-cli run "${scripts}/p34_text_patterns.json")

  # Sweeps, lofts, pipes, coils, ribs and webs (F3): the T0 models' volumes
  # and analytic ones, names through parameter edits, failures.
  foreach(script f3_sweep f3_loft f3_pipe_coil f3_rib_web f3_names_follow_parameters f3_failures
                 f3_rib_extend_ends f3_rib_direction f3_web_corners f3_rib_web_pattern)
    add_test(NAME cli.${script} COMMAND mitcad-cli run "${scripts}/${script}.json")
  endforeach()
  # A rib's and a web's Draft Angle (mitcad#2102): drafted, edited, patterned.
  add_test(NAME cli.f3_rib_web_draft COMMAND mitcad-cli run "${scripts}/f3_rib_web_draft.json")
  # A rib's Direction Normal to Curves (mitcad#2398): a three-line chain with
  # a slanted middle offset 30 as its far side, sharp and round corners,
  # flipped, drafted and with Extend Ends; analytic volumes and the far
  # faces 30 from the curves' faces.
  add_test(NAME cli.f3_rib_normal COMMAND mitcad-cli run "${scripts}/f3_rib_normal.json")
  # A loft's Tangent Edges merged (mitcad#2162): a slot to a circle is one
  # side face, with two and three sections and a tangent end; fillets on the
  # merged faces build through the slot edited into a rectangle and back.
  add_test(NAME cli.f3_loft_tangent_edges COMMAND mitcad-cli run "${scripts}/f3_loft_tangent_edges.json")
  # Plastic part features and plastic rules (mitcad#459): analytic volumes,
  # the rules' defaults and warnings, refused rims and hooks.
  add_test(NAME cli.plastic COMMAND mitcad-cli run "${scripts}/plastic.json")
  # Gears (mitcad#472), a script per kind of gear, each in a small model
  # (mitcad#2845: the one script of every kind needed over 8 GB); gears is
  # the spur gears.
  foreach(script gears gears_helical gears_internal gears_rack gears_bevel gears_bore gears_cycloid
                 gears_cycloid_internal gears_cycloid_helical gears_worm gears_crown gears_link)
    add_test(NAME cli.${script} COMMAND mitcad-cli run "${scripts}/${script}.json")
  endforeach()
  # The second worm pair (mitcad#2892): a wheel and the worm meshing it, apart
  # from gears_worm's worm making its wheel, each pair's check of
  # interference in a process of its own.
  add_test(NAME cli.gears_worm_mesh COMMAND mitcad-cli run "${scripts}/gears_worm_mesh.json")
  # Lantern gears and their drivers (mitcad#2607): meshing without
  # interference, a lantern gear's volume, a lantern pair of Gear Pair.
  add_test(NAME cli.gears_lantern COMMAND mitcad-cli run "${scripts}/gears_lantern.json")
  # Hypocycloid discs (mitcad#2607): a disc and its pin ring of its own, a
  # disc and the lantern gear it rolls in, without interference.
  add_test(NAME cli.gears_hypocycloid COMMAND mitcad-cli run "${scripts}/gears_hypocycloid.json")
  # Spiral bevel gears and bevel gears on the spherical involute
  # (mitcad#2607): pairs that clear each other.
  add_test(NAME cli.gears_spiral_bevel COMMAND mitcad-cli run "${scripts}/gears_spiral_bevel.json")
  # A throated worm wheel made by its worm's pair, and a crown gear pair of
  # Gear Pair (mitcad#2607): each pair clear of the other part, each in a
  # process of its own.
  add_test(NAME cli.gears_worm_throated COMMAND mitcad-cli run "${scripts}/gears_worm_throated.json")
  add_test(NAME cli.gears_crown_pair COMMAND mitcad-cli run "${scripts}/gears_crown_pair.json")
  # Timing belt pulleys (mitcad#562).
  add_test(NAME cli.pulleys COMMAND mitcad-cli run "${scripts}/pulleys.json")
  # Printable bearings (mitcad#577): the bodies solids that do not touch and
  # keep their clearances; the 608's bodies written as the parts of one
  # 3MF object.
  set(bearings "${CMAKE_CURRENT_BINARY_DIR}/bearings")
  file(MAKE_DIRECTORY "${bearings}")
  add_test(NAME cli.bearings
    COMMAND mitcad-cli run "${scripts}/bearings.json" --save "${bearings}/bearings.mitcad")
  set_tests_properties(cli.bearings PROPERTIES FIXTURES_SETUP cli_bearings)
  add_test(NAME cli.bearings_3mf
    COMMAND mitcad-cli export "${bearings}/bearings.mitcad" "${bearings}/bearing.3mf"
            --bodies F1.b0,F1.b1,F1.b2,F1.b3,F1.b4,F1.b5,F1.b6,F1.b7,F1.b8,F1.b9,F1.b10,F1.b11)
  set_tests_properties(cli.bearings_3mf PROPERTIES FIXTURES_REQUIRED cli_bearings PASS_REGULAR_EXPRESSION
    "\"format\":\"3mf\",\"meshes\":\\[{\"body\":\"F1\\.b0\"[^]]*\"body\":\"F1\\.b1\"[^]]*\"body\":\"F1\\.b11\"[^]]*\\]")
  # Mortise and Tenon (mitcad#1012): crossing boards, blind, through and with
  # rounded corners, the mortise the tenon grown by the clearance; refusals.
  add_test(NAME cli.mortise_tenon COMMAND mitcad-cli run "${scripts}/mortise_tenon.json")
  # The curve tools (mitcad#1777): a Helix Curve on a cylinder's face and a
  # growing one about an axis, pipes along them; a surface Helix of a line,
  # the helicoid's area; its Intersection Curve with a cylinder, a pipe along
  # it as along the Helix Curve.
  add_test(NAME cli.curve_tools COMMAND mitcad-cli run "${scripts}/curve_tools.json")
  # Isoparametric Curve (mitcad#2522): a cylinder's u curve piped as a
  # cylinder and its v curve as a torus, three evenly spaced, and the
  # curves following the cylinder made taller.
  add_test(NAME cli.isoparametric_curve COMMAND mitcad-cli run "${scripts}/isoparametric_curve.json")

  # Components and occurrences (F6): placements, subassemblies, timeline
  # moves, components made by features and copies, with world-space
  # volumes, boxes and centres of mass; then external components: the
  # assembly saved, inserted linked and as a copy, edited, and the link
  # following the edit when the design opens again.
  add_test(NAME cli.f6_components COMMAND mitcad-cli run "${scripts}/f6_components.json")
  # Derives: linked copies of other components' bodies (mitcad#324).
  add_test(NAME cli.f6_derive COMMAND mitcad-cli run "${scripts}/f6_derive.json")
  # The BUILD tab (mitcad#375): profiles placed on sides and ends, bound,
  # mitred and connected, from the synthetic sources of build_parts.mitcad;
  # build_corners: a connector with its nut at each corner of a frame
  # (mitcad#1115).
  foreach(script build_frame build_connect build_corners)
    add_test(NAME cli.${script} COMMAND mitcad-cli run "${scripts}/${script}.json"
                                          --open "${scripts}/build_parts.mitcad")
  endforeach()
  # A design of the first rule's connectors opens when placing them again
  # is refused: the report with a warning (mitcad#1151).
  add_test(NAME cli.build_upgrade_refused
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DSCRIPTS=${scripts}"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/build-upgrade-refused"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/build-upgrade-refused-test.cmake")
  # Explicit move destinations keep real OCCT geometry and external support
  # links in place across nested rotations, undo/redo and save/reopen (#201).
  set(move_destination "${CMAKE_CURRENT_BINARY_DIR}/move-destination.mitcad")
  add_test(NAME cli.move_destination COMMAND mitcad-cli run "${scripts}/move_destination.json"
           --save "${move_destination}")
  set_tests_properties(cli.move_destination PROPERTIES FIXTURES_SETUP cli_move_destination)
  add_test(NAME cli.move_destination_reopened
           COMMAND mitcad-cli run "${scripts}/move_destination_reopened.json" --open "${move_destination}")
  set_tests_properties(cli.move_destination_reopened PROPERTIES FIXTURES_REQUIRED cli_move_destination)
  # Moving an occurrence to another parent keeps real OCCT geometry and the
  # links through it in place across turned parents, undo/redo and
  # save/reopen (mitcad#219).
  set(reparent_occurrence "${CMAKE_CURRENT_BINARY_DIR}/reparent-occurrence.mitcad")
  add_test(NAME cli.reparent_occurrence COMMAND mitcad-cli run "${scripts}/reparent_occurrence.json"
           --save "${reparent_occurrence}")
  set_tests_properties(cli.reparent_occurrence PROPERTIES FIXTURES_SETUP cli_reparent_occurrence)
  add_test(NAME cli.reparent_occurrence_reopened
           COMMAND mitcad-cli run "${scripts}/reparent_occurrence_reopened.json" --open "${reparent_occurrence}")
  set_tests_properties(cli.reparent_occurrence_reopened PROPERTIES FIXTURES_REQUIRED cli_reparent_occurrence)
  # Texture map sets embedded once per image, saved and opened again (mitcad#313).
  set(texture_maps "${CMAKE_CURRENT_BINARY_DIR}/texture-maps.mitcad")
  add_test(NAME cli.texture_maps COMMAND mitcad-cli run "${scripts}/texture_maps.json" --save "${texture_maps}")
  set_tests_properties(cli.texture_maps PROPERTIES FIXTURES_SETUP cli_texture_maps)
  add_test(NAME cli.texture_maps_reopened
           COMMAND mitcad-cli run "${scripts}/texture_maps_reopened.json" --open "${texture_maps}")
  set_tests_properties(cli.texture_maps_reopened PROPERTIES FIXTURES_REQUIRED cli_texture_maps)
  set(f6 "${CMAKE_CURRENT_BINARY_DIR}/f6")
  file(MAKE_DIRECTORY "${f6}")
  add_test(NAME cli.f6_assembly COMMAND mitcad-cli run "${scripts}/f6_assembly.json" --save "${f6}/plate.mitcad")
  set_tests_properties(cli.f6_assembly PROPERTIES FIXTURES_SETUP cli_f6_part)
  add_test(NAME cli.f6_insert COMMAND mitcad-cli run "${scripts}/f6_insert.json" --save "${f6}/linked.mitcad")
  set_tests_properties(cli.f6_insert PROPERTIES WORKING_DIRECTORY "${f6}"
    FIXTURES_REQUIRED cli_f6_part FIXTURES_SETUP cli_f6_linked)
  add_test(NAME cli.f6_part_edit COMMAND mitcad-cli run "${scripts}/f6_part_edit.json"
                                         --open "${f6}/plate.mitcad" --save "${f6}/plate.mitcad")
  set_tests_properties(cli.f6_part_edit PROPERTIES FIXTURES_REQUIRED cli_f6_linked FIXTURES_SETUP cli_f6_edited)
  add_test(NAME cli.f6_link_update COMMAND mitcad-cli info "${f6}/linked.mitcad")
  set_tests_properties(cli.f6_link_update PROPERTIES FIXTURES_REQUIRED cli_f6_edited PASS_REGULAR_EXPRESSION
    "Warning: plate is updated from plate\\.mitcad.*Placed bodies: 8.*plate:1/Plate:1/Plate \\(F2\\.b0\\): volume 8000\\.000 mm3")

  # A version 1 file of V0 opens and recomputes to the same geometry.
  add_test(NAME cli.info_v1 COMMAND mitcad-cli info "${scripts}/v1_boss.mitcad")
  set_tests_properties(cli.info_v1 PROPERTIES PASS_REGULAR_EXPRESSION
    "F6 Fillet1 \\(fillet\\): ok.*Body1 \\(F2\\.b0\\): volume 48403\\.451 mm3")
  # OCCT's crash handlers (catch_occt_crashes): the same file with its
  # fillet crashing inside the geometry kernel (a test hook) reports the
  # fillet failed and the bodies before it, instead of crashing. On Linux
  # OCCT's handler names the signal (on macOS it is SIGSEGV or SIGBUS, as a
  # fault can arrive as either). On Windows a crash outside OCCT's own
  # code (compiled with /EHa) reaches OCCT's handler through the C
  # runtime's SIGSEGV, which names the access violation (with the OCCT
  # port's patch 0034; without it OCCT 8 locked its mutex twice and the
  # error was "resource deadlock would occur").
  if(WIN32)
    set(crash_error "error: fillet: ACCESS VIOLATION")
  elseif(APPLE)
    set(crash_error "error: fillet: SIG(SEGV|BUS)")
  else()
    set(crash_error "error: fillet: SIGSEGV")
  endif()
  add_test(NAME cli.occt_crash COMMAND mitcad-cli info "${scripts}/v1_boss.mitcad")
  set_tests_properties(cli.occt_crash PROPERTIES ENVIRONMENT "MITCAD_TEST_OCCT_CRASH=fillet"
    PASS_REGULAR_EXPRESSION "F6 Fillet1 \\(fillet\\): ${crash_error}.*Body1 \\(F2\\.b0\\): volume")
  # So is a crash in the section analysis' booleans (mitcad#392): the
  # section query of the analysis script fails with the error.
  # Since the bodies are clipped in parallel (mitcad#438) Windows names the
  # body and may gather several threads' crashes ("Body1: Multiple
  # exceptions: OSD_Exception_ACCESS_VIOLATION: ACCESS VIOLATION ...").
  if(WIN32)
    set(crash_error "(section|Body[0-9]+): .*ACCESS VIOLATION")
  elseif(APPLE)
    set(crash_error "section: SIG(SEGV|BUS)")
  else()
    set(crash_error "section: SIGSEGV")
  endif()
  add_test(NAME cli.occt_crash_section COMMAND mitcad-cli run "${scripts}/analysis.json")
  set_tests_properties(cli.occt_crash_section PROPERTIES ENVIRONMENT "MITCAD_TEST_OCCT_CRASH=section"
    PASS_REGULAR_EXPRESSION "steps\\[[0-9]+\\]: .*${crash_error}")
  # A fillet whose kernel call does not return (a test hang of a minute,
  # deaf to any cancel, mitcad#1917) is given up at the kernel's time limit:
  # the feature fails in words, the bodies are reported, and the process
  # ends at once although the call still runs (without its static
  # destructors).
  add_test(NAME cli.kernel_time_limit COMMAND mitcad-cli info "${scripts}/v1_boss.mitcad")
  set_tests_properties(cli.kernel_time_limit PROPERTIES
    ENVIRONMENT "MITCAD_TEST_KERNEL_HANG=60;MITCAD_KERNEL_TIME_LIMIT=1" TIMEOUT 30
    PASS_REGULAR_EXPRESSION
      "F6 Fillet1 \\(fillet\\): error: the geometry kernel did not finish within 1 s. the operation was given up.*Body1 \\(F2\\.b0\\): volume")

  # Saving the result of a script, then reading it back.
  set(saved "${CMAKE_CURRENT_BINARY_DIR}/join.mitcad")
  add_test(NAME cli.save COMMAND mitcad-cli run "${scripts}/join.json" --save "${saved}")
  set_tests_properties(cli.save PROPERTIES FIXTURES_SETUP cli_saved)
  add_test(NAME cli.info_saved COMMAND mitcad-cli info "${saved}" --json)
  set_tests_properties(cli.info_saved PROPERTIES FIXTURES_REQUIRED cli_saved
    PASS_REGULAR_EXPRESSION "\"name\": \"Body1\"")

  add_test(NAME cli.failed_expectation COMMAND mitcad-cli run "${scripts}/failing.json")
  set_tests_properties(cli.failed_expectation PROPERTIES WILL_FAIL TRUE)

  # An item put on another print plate says which plate it left
  # (mitcad#1595); the line comes only after every expectation passed.
  add_test(NAME cli.plate_move COMMAND mitcad-cli run "${scripts}/plate_move.json")
  set_tests_properties(cli.plate_move PROPERTIES PASS_REGULAR_EXPRESSION
    "Plates: Body1 moved from one to two \\(count 2\\)\n.*Body1 \\(F1\\.b0\\)")

  # Construction geometry and analysis (F5): datums checked through queries,
  # physical properties, measurement and comparison with a STEP file.
  foreach(script construction analysis holed_block face_separation face_geometry print_min_gap)
    add_test(NAME cli.${script} COMMAND mitcad-cli run "${scripts}/${script}.json")
  endforeach()
  add_test(NAME cli.properties COMMAND mitcad-cli run "${scripts}/analysis.json" --properties)
  set_tests_properties(cli.properties PROPERTIES PASS_REGULAR_EXPRESSION
    "Physical properties:.*Body1 \\(F2\\.b0\\): Steel, density 7\\.85 g/cm3.*mass 0\\.376800 kg.*Body2 \\(F4\\.b0\\): Aluminum")
  add_test(NAME cli.properties_json
    COMMAND mitcad-cli info "${scripts}/v1_boss.mitcad" --json --properties --density 1)
  set_tests_properties(cli.properties_json PROPERTIES PASS_REGULAR_EXPRESSION
    "\"properties\": {.*\"density\": 1\\.0")
  set(top "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})")
  set(bottom "F2:start(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})")
  add_test(NAME cli.measure
    COMMAND mitcad-cli measure "${scripts}/holed_block.json" "Body1/${top}" "Body1/${bottom}")
  # ASCII only: on Windows ctest decodes the output in the console code page,
  # so the UTF-8 "°" after the angle would not match.
  set_tests_properties(cli.measure PROPERTIES PASS_REGULAR_EXPRESSION
    "area 1386\\.902.*Distance: 20\\.000000 mm.*Angle: 180\\.000000")
  set(step "${CMAKE_CURRENT_BINARY_DIR}/holed-block.step")
  add_test(NAME cli.compare_step_file COMMAND mitcad-geomtool make holed-block "${step}")
  set_tests_properties(cli.compare_step_file PROPERTIES FIXTURES_SETUP cli_step)
  add_test(NAME cli.compare_step COMMAND mitcad-cli compare-step "${scripts}/holed_block.json"
    "${step}" --max-deviation 1e-4 --max-relative 1e-6)
  set_tests_properties(cli.compare_step PROPERTIES FIXTURES_REQUIRED cli_step
    PASS_REGULAR_EXPRESSION "Within the limits")
  # A different body exceeds the limit: exit status 1.
  add_test(NAME cli.compare_step_differs COMMAND mitcad-cli compare-step
    "${scripts}/construction.json" "${step}" --body F2.b0 --step-body 0 --max-deviation 0.01 --json)
  set_tests_properties(cli.compare_step_differs PROPERTIES FIXTURES_REQUIRED cli_step WILL_FAIL TRUE)
  # Data exchange: round trips through every format inside a script (files
  # in its working directory), then the export, import and import-f3d
  # commands on its design and on a small .f3d file.
  set(exchange "${CMAKE_CURRENT_BINARY_DIR}/exchange")
  file(MAKE_DIRECTORY "${exchange}")
  add_test(NAME cli.exchange
    COMMAND mitcad-cli run "${scripts}/exchange.json" --save "${exchange}/exchange.mitcad")
  set_tests_properties(cli.exchange PROPERTIES WORKING_DIRECTORY "${exchange}"
    FIXTURES_SETUP cli_exchange)
  add_test(NAME cli.export
    COMMAND mitcad-cli export "${exchange}/exchange.mitcad" "${exchange}/out.step"
            --bodies Bracket,F4.b0 --schema ap242 --unit in)
  set_tests_properties(cli.export PROPERTIES FIXTURES_REQUIRED cli_exchange
    FIXTURES_SETUP cli_exported PASS_REGULAR_EXPRESSION "\"bodies\":\\[\"F2\\.b0\",\"F4\\.b0\"\\]")
  add_test(NAME cli.import COMMAND mitcad-cli import "${exchange}/out.step" --structure base
                                   --save "${exchange}/imported.mitcad")
  set_tests_properties(cli.import PROPERTIES FIXTURES_REQUIRED cli_exported PASS_REGULAR_EXPRESSION
    "Bracket \\(F1\\.b0\\): volume 23946\\.350 mm3.*Bracket \\(2\\) \\(F1\\.b1\\): volume 47892\\.699 mm3")
  # The same file, an assembly that places both bodies' parts (one moved),
  # with its structure kept (mitcad#1274): a component per part.
  add_test(NAME cli.import_components COMMAND mitcad-cli import "${exchange}/out.step")
  set_tests_properties(cli.import_components PROPERTIES FIXTURES_REQUIRED cli_exported PASS_REGULAR_EXPRESSION
    "C1 Bracket: 1 features, 1 occurrences.*C2 Bracket \\(2\\): 1 features, 1 occurrences.*Bracket:1/Bracket \\(F1\\.b0\\): volume 23946\\.350 mm3, center of mass \\[79\\.958")
  # Paths with letters outside ASCII, which failed on Windows before the
  # UTF-8 code page (cmake/Utf8CodePage.cmake).
  add_test(NAME cli.non_ascii_paths
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DSCRIPT=${scripts}/join.json"
            "-DDIR=${CMAKE_CURRENT_BINARY_DIR}/non-ascii-paths"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/non-ascii-paths-test.cmake")
  add_test(NAME cli.export_mesh
    COMMAND mitcad-cli export "${exchange}/exchange.mitcad" "${exchange}/out.stl"
            --refinement low --ascii)
  set_tests_properties(cli.export_mesh PROPERTIES FIXTURES_REQUIRED cli_exchange
    PASS_REGULAR_EXPRESSION "\"format\":\"stl\"")
  # 3MF for slicers (mitcad#13): the bodies as the parts of one object; the
  # Bracket's mesh (23946.35 mm3 after the script's change) within the
  # refinement's deviation.
  add_test(NAME cli.export_3mf
    COMMAND mitcad-cli export "${exchange}/exchange.mitcad" "${exchange}/out.3mf" --refinement high)
  set_tests_properties(cli.export_3mf PROPERTIES FIXTURES_REQUIRED cli_exchange PASS_REGULAR_EXPRESSION
    "\"format\":\"3mf\",\"meshes\":\\[{\"body\":\"F2\\.b0\",\"name\":\"Bracket\",\"triangles\":[0-9]+,\"volume\":2394[56]\\.")
  # Mesh bodies (an STL file's triangles) in surface operations
  # (mitcad#399): refused by name, left out of all bodies.
  set(mesh_bodies "${CMAKE_CURRENT_BINARY_DIR}/mesh-bodies")
  file(MAKE_DIRECTORY "${mesh_bodies}")
  add_test(NAME cli.mesh_bodies COMMAND mitcad-cli run "${scripts}/mesh_bodies.json")
  set_tests_properties(cli.mesh_bodies PROPERTIES WORKING_DIRECTORY "${mesh_bodies}")
  # USDZ for AR viewers (mitcad#123): the exchange design's shown bodies
  # as shaded meshes with their materials.
  add_test(NAME cli.export_usdz
    COMMAND mitcad-cli export "${exchange}/exchange.mitcad" "${exchange}/out.usdz" --refinement low)
  set_tests_properties(cli.export_usdz PROPERTIES FIXTURES_REQUIRED cli_exchange PASS_REGULAR_EXPRESSION
    "\"format\":\"usdz\",\"materials\":\\[[^]]+\\].*\"warnings\":\\[\\]")
  # Animated USDZ (mitcad#1597): two boxes, one moved over three frames by
  # a run script; two_boxes.usdz stays in the folder for OpenUSD's reading
  # (tools/usdz-check/check-animation.py, docs/development.md).
  set(usdz_animation "${CMAKE_CURRENT_BINARY_DIR}/usdz-animation")
  file(MAKE_DIRECTORY "${usdz_animation}")
  add_test(NAME cli.export_usdz_animation COMMAND mitcad-cli run "${scripts}/usdz_animation.json")
  set_tests_properties(cli.export_usdz_animation PROPERTIES WORKING_DIRECTORY "${usdz_animation}")
  # Exports in a coordinate system's frame (mitcad#1775): a block written
  # to STEP, IGES and STL in a frame at its corner and read back there.
  set(coordinate_system "${CMAKE_CURRENT_BINARY_DIR}/coordinate-system")
  file(MAKE_DIRECTORY "${coordinate_system}")
  add_test(NAME cli.export_coordinate_system COMMAND mitcad-cli run "${scripts}/coordinate_system.json")
  set_tests_properties(cli.export_coordinate_system PROPERTIES WORKING_DIRECTORY "${coordinate_system}")
  # The bodies in their components' coordinates (mitcad#19).
  add_test(NAME cli.export_component
    COMMAND mitcad-cli export "${exchange}/exchange.mitcad" "${exchange}/local-out.step"
            --bodies Bracket --coordinates component)
  set_tests_properties(cli.export_component PROPERTIES FIXTURES_REQUIRED cli_exchange
    PASS_REGULAR_EXPRESSION "\"bodies\":\\[\"F2\\.b0\"\\],\"error\":null,\"format\":\"step\"")
  add_test(NAME cli.export_sketch
    COMMAND mitcad-cli export-sketch "${exchange}/exchange.mitcad" Sketch1 "${exchange}/sketch.dxf" --r12)
  set_tests_properties(cli.export_sketch PROPERTIES FIXTURES_REQUIRED cli_exchange
    PASS_REGULAR_EXPRESSION "\"entities\":4")
  # Design files of version 3 (P12a): the exchange design's base features
  # converted into a project's B-rep store and back.
  add_test(NAME cli.project_v3
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DSOURCE=${exchange}/exchange.mitcad"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/project-v3" -P "${CMAKE_CURRENT_SOURCE_DIR}/project-test.cmake")
  set_tests_properties(cli.project_v3 PROPERTIES FIXTURES_REQUIRED cli_exchange)
  # Version history (P12b): versions of the exchange design in a project
  # with history, an older version opened and restored; checked with the
  # system's git where it is installed.
  find_package(Git QUIET)
  add_test(NAME cli.version_history
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DSOURCE=${exchange}/exchange.mitcad"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/version-history" "-DGIT=${GIT_EXECUTABLE}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/history-test.cmake")
  set_tests_properties(cli.version_history PROPERTIES FIXTURES_REQUIRED cli_exchange)
  # Comparison of versions (P12c): two versions of a block, a version and
  # the saved file, and two files, as text and JSON, with volumes and areas.
  add_test(NAME cli.diff
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/diff"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/diff-test.cmake")
  # Remote repositories (P12 remote): the exchange design's project connected to a
  # bare repository, opened from it, pushed and fetched both ways; needs the
  # system's git.
  if(GIT_FOUND)
    add_test(NAME cli.remote
      COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DGIT=${GIT_EXECUTABLE}"
              "-DSOURCE=${exchange}/exchange.mitcad" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/remote"
              -P "${CMAKE_CURRENT_SOURCE_DIR}/remote-test.cmake")
    set_tests_properties(cli.remote PROPERTIES FIXTURES_REQUIRED cli_exchange)
  endif()
  # A project's folders and designs (mitcad#144): made, listed, moved and
  # deleted as versions, every refusal, and with git a Cloud project's push.
  add_test(NAME cli.project_folders
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DGIT=${GIT_EXECUTABLE}"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/project-folders" -P "${CMAKE_CURRENT_SOURCE_DIR}/folders-test.cmake")

  # .f3d bodies without history: Mitcad's own ASM test bodies in an .f3d.
  add_test(NAME cli.f3d_file COMMAND test_exchange --write-f3d "${exchange}/bodies.f3d")
  set_tests_properties(cli.f3d_file PROPERTIES FIXTURES_SETUP cli_f3d)
  add_test(NAME cli.import_f3d COMMAND mitcad-cli import-f3d "${exchange}/bodies.f3d" --bodies-only
                                       --save "${exchange}/bodies.mitcad")
  set_tests_properties(cli.import_f3d PROPERTIES FIXTURES_REQUIRED cli_f3d FIXTURES_SETUP cli_f3d_saved
    PASS_REGULAR_EXPRESSION
    "Imported 2 bodies of bodies\\.f3d.*Body1 \\(F1\\.b0\\): volume 1000\\.000 mm3.*Body2 \\(F2\\.b0\\): volume 6283\\.185 mm3")
  add_test(NAME cli.info_f3d COMMAND mitcad-cli info "${exchange}/bodies.mitcad")
  set_tests_properties(cli.info_f3d PROPERTIES FIXTURES_REQUIRED cli_f3d_saved PASS_REGULAR_EXPRESSION
    "F1 Base1 \\(base\\): ok.*Body1 \\(F1\\.b0\\): volume 1000\\.000 mm3.*Body2 \\(F2\\.b0\\): volume 6283\\.185 mm3")
  # Without --bodies-only the timeline import (T1): this file has no
  # timeline, so its stored bodies come in as one base feature, with the
  # report's warning about it as its import note (mitcad#170).
  add_test(NAME cli.import_f3d_timeline COMMAND mitcad-cli import-f3d "${exchange}/bodies.f3d")
  set_tests_properties(cli.import_f3d_timeline PROPERTIES FIXTURES_REQUIRED cli_f3d PASS_REGULAR_EXPRESSION
    "bodies\\.f3d: 0 timeline items.*F1 Stored bodies \\(base\\): warning: Nothing replayed: the file's bodies come in as they are \\(F1\\).*Body1 \\(F1\\.b0\\): volume 1000\\.000 mm3")
  # What retries on the file's exact state do with the bodies that match
  # it (mitcad#283): keep or replace; anything else is refused.
  add_test(NAME cli.import_f3d_retry_bodies
    COMMAND mitcad-cli import-f3d "${exchange}/bodies.f3d" --retry-bodies replace)
  set_tests_properties(cli.import_f3d_retry_bodies PROPERTIES FIXTURES_REQUIRED cli_f3d PASS_REGULAR_EXPRESSION
    "bodies\\.f3d: 0 timeline items")
  add_test(NAME cli.import_f3d_retry_bodies_refused
    COMMAND mitcad-cli import-f3d "${exchange}/bodies.f3d" --retry-bodies ask)
  set_tests_properties(cli.import_f3d_retry_bodies_refused PROPERTIES FIXTURES_REQUIRED cli_f3d
    PASS_REGULAR_EXPRESSION "--retry-bodies needs keep or replace")
  # The own-start time scale (mitcad#847): taken with a factor, refused
  # without one above 0.
  add_test(NAME cli.import_f3d_own_start_time_scale
    COMMAND mitcad-cli import-f3d "${exchange}/bodies.f3d" --own-start-time-scale 3)
  set_tests_properties(cli.import_f3d_own_start_time_scale PROPERTIES FIXTURES_REQUIRED cli_f3d
    PASS_REGULAR_EXPRESSION "bodies\\.f3d: 0 timeline items")
  add_test(NAME cli.import_f3d_own_start_time_scale_refused
    COMMAND mitcad-cli import-f3d "${exchange}/bodies.f3d" --own-start-time-scale 0)
  set_tests_properties(cli.import_f3d_own_start_time_scale_refused PROPERTIES FIXTURES_REQUIRED cli_f3d
    PASS_REGULAR_EXPRESSION "--own-start-time-scale needs a factor greater than 0")
  # A rounding whose result deviates from the file's (mitcad#379): a
  # synthetic design (a cube whose history bevels an edge, its timeline a
  # dump with a rounding of that edge) comes in with the file's bevel and
  # the deviation listed by default, and with the rounding kept parametric
  # with --accept-deviations, the final body keeping its deviation.
  add_test(NAME cli.f3d_deviation_files COMMAND test_exchange --write-f3d-deviation "${exchange}/deviation")
  set_tests_properties(cli.f3d_deviation_files PROPERTIES FIXTURES_SETUP cli_f3d_deviation)
  add_test(NAME cli.import_f3d_deviation
    COMMAND mitcad-cli import-f3d "${exchange}/deviation/Rounding.f3d" --dump "${exchange}/deviation/Rounding.dump.json")
  set_tests_properties(cli.import_f3d_deviation PROPERTIES FIXTURES_REQUIRED cli_f3d_deviation
    PASS_REGULAR_EXPRESSION
    "Fillet1 +FilletFeature +fallback[^\n]*\n +deviating result \\(not kept\\): volume change -8\\.5841 mm³ against the file's -20\\.0000 \\(\\+57\\.1 %\\).*Body1 \\(F2\\.b0\\): volume 980\\.000 mm3")
  add_test(NAME cli.import_f3d_deviation_kept
    COMMAND mitcad-cli import-f3d "${exchange}/deviation/Rounding.f3d" --dump "${exchange}/deviation/Rounding.dump.json"
            --accept-deviations 2)
  set_tests_properties(cli.import_f3d_deviation_kept PROPERTIES FIXTURES_REQUIRED cli_f3d_deviation
    PASS_REGULAR_EXPRESSION
    "Fillet1 +FilletFeature +parametric -> F3 \\(not verified\\): its result deviates from the file's. kept parametric at the user's choice: volume change -8\\.5841.*F3 Fillet1 \\(fillet\\): warning: Deviation from the file accepted at import.*Body1 \\(F2\\.b0\\): volume 991\\.416 mm3")
  add_test(NAME cli.import_f3d_deviation_refused
    COMMAND mitcad-cli import-f3d "${exchange}/deviation/Rounding.f3d" --accept-deviations 2,,3)
  set_tests_properties(cli.import_f3d_deviation_refused PROPERTIES FIXTURES_REQUIRED cli_f3d_deviation
    PASS_REGULAR_EXPRESSION "--accept-deviations needs all, none or timeline indices separated by commas")
  # The timeline replayed up to an item (mitcad#4951): with --last-item 1
  # the extrusion is replayed and the rounding after it, which
  # --accept-deviations 2 keeps parametric otherwise, takes the file's
  # bodies without being tried, the report saying where the import stopped;
  # anything but a timeline index is refused.
  add_test(NAME cli.import_f3d_last_item
    COMMAND mitcad-cli import-f3d "${exchange}/deviation/Rounding.f3d" --dump "${exchange}/deviation/Rounding.dump.json"
            --accept-deviations 2 --last-item 1)
  set_tests_properties(cli.import_f3d_last_item PROPERTIES FIXTURES_REQUIRED cli_f3d_deviation
    PASS_REGULAR_EXPRESSION
    "Extrude1 +ExtrudeFeature +parametric.*Fillet1 +FilletFeature +fallback.*warning: the import was stopped at Fillet1: it and the modeling items after it took the file's bodies without being replayed"
    FAIL_REGULAR_EXPRESSION "Fillet1 +FilletFeature +parametric")
  add_test(NAME cli.import_f3d_last_item_refused
    COMMAND mitcad-cli import-f3d "${exchange}/deviation/Rounding.f3d" --last-item -1)
  set_tests_properties(cli.import_f3d_last_item_refused PROPERTIES FIXTURES_REQUIRED cli_f3d_deviation
    PASS_REGULAR_EXPRESSION "--last-item needs a timeline index \\(0 or more\\)")
  # Only the timeline items asked for replayed (mitcad#5992): the rounding,
  # not among them, takes the file's bodies without being tried, the report
  # saying so; a range backwards and a run without the history are refused.
  add_test(NAME cli.import_f3d_replay_items
    COMMAND mitcad-cli import-f3d "${exchange}/deviation/Rounding.f3d" --dump "${exchange}/deviation/Rounding.dump.json"
            --accept-deviations 2 --replay-items 0-1)
  set_tests_properties(cli.import_f3d_replay_items PROPERTIES FIXTURES_REQUIRED cli_f3d_deviation
    PASS_REGULAR_EXPRESSION
    "Extrude1 +ExtrudeFeature +parametric.*Fillet1 +FilletFeature +fallback[^\n]*not replayed: the import was asked for other timeline items.*warning: only the timeline items asked for were replayed"
    FAIL_REGULAR_EXPRESSION "Fillet1 +FilletFeature +parametric")
  add_test(NAME cli.import_f3d_replay_items_refused
    COMMAND mitcad-cli import-f3d "${exchange}/deviation/Rounding.f3d" --replay-items 1,3-2)
  set_tests_properties(cli.import_f3d_replay_items_refused PROPERTIES FIXTURES_REQUIRED cli_f3d_deviation
    PASS_REGULAR_EXPRESSION "--replay-items needs timeline indices or ranges of them")
  add_test(NAME cli.import_f3d_replay_items_no_verify
    COMMAND mitcad-cli import-f3d "${exchange}/deviation/Rounding.f3d" --replay-items 1 --no-verify)
  set_tests_properties(cli.import_f3d_replay_items_no_verify PROPERTIES FIXTURES_REQUIRED cli_f3d_deviation
    PASS_REGULAR_EXPRESSION "--replay-items does not go with --no-verify")
  # After an import whose geometry kernel hung (mitcad#82): the exit status
  # of the import (1 when every try hung, 0 when one finished) while the
  # threads the hang watchdog gave up still run, not a crash at exit.
  add_test(NAME cli.import_f3d_hang_exit
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DFILE=${exchange}/bodies.f3d"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/hang-exit-test.cmake")
  set_tests_properties(cli.import_f3d_hang_exit PROPERTIES FIXTURES_REQUIRED cli_f3d)
  # Components of other documents (mitcad#196): a synthetic assembly that
  # places a part once and a sub-assembly (which places the part) twice,
  # with its reference folder next to it; then the same with the folder
  # named otherwise and without references.json: the documents are
  # missing (their components stay empty, the report names them) until the
  # folder is given with --references, where the files' GUIDs tell them.
  add_test(NAME cli.f3d_references_files
    COMMAND test_exchange --write-f3d-references "${exchange}/references")
  add_test(NAME cli.f3d_references_moved_files
    COMMAND test_exchange --write-f3d-references "${exchange}/references-moved" parts)
  set_tests_properties(cli.f3d_references_files cli.f3d_references_moved_files PROPERTIES
    FIXTURES_SETUP cli_f3d_references)
  add_test(NAME cli.import_f3d_references
    COMMAND mitcad-cli import-f3d "${exchange}/references/Assembly v1.f3d")
  set_tests_properties(cli.import_f3d_references PROPERTIES FIXTURES_REQUIRED cli_f3d_references
    PASS_REGULAR_EXPRESSION
    "3 of other documents \\(3 filled from their files\\).*documents referred to: 2 linked from their files, 0 not.*Part \\(version 2\\): linked, occurrences: 1, from [^\n]*Part v2\\.f3d \\(reference folder\\).*Holder \\(version 1\\): linked, occurrences: 2.*Placed bodies: 3.*center of mass \\[55\\.000, 5\\.000, 5\\.000\\].*center of mass \\[5\\.000, 55\\.000, 25\\.000\\].*center of mass \\[5\\.000, 105\\.000, 25\\.000\\]")
  add_test(NAME cli.import_f3d_references_missing
    COMMAND mitcad-cli import-f3d "${exchange}/references-moved/Assembly v1.f3d")
  set_tests_properties(cli.import_f3d_references_missing PROPERTIES FIXTURES_REQUIRED cli_f3d_references
    PASS_REGULAR_EXPRESSION
    "documents referred to: 0 linked from their files, 2 not.*the document of Inserted component \\(version 2\\): missing.*warning: components of other documents stay empty.*Placed bodies: 0")
  add_test(NAME cli.import_f3d_references_folder
    COMMAND mitcad-cli import-f3d "${exchange}/references-moved/Assembly v1.f3d"
            --references "${exchange}/references-moved/parts")
  set_tests_properties(cli.import_f3d_references_folder PROPERTIES FIXTURES_REQUIRED cli_f3d_references
    PASS_REGULAR_EXPRESSION
    "documents referred to: 2 linked from their files, 0 not.*\\(by its GUID\\).*Placed bodies: 3")
  # The assembly with its documents side by side in one ordinary folder,
  # without a reference folder or references.json (mitcad#3539): each
  # document is the file of the assembly's folder that is it (its
  # manifest's GUID), the bodies at the occurrences' placements, without
  # a folder given; the app's import worker lists the same files before
  # the import (its preflight) as the import takes.
  add_test(NAME cli.f3d_references_beside_files
    COMMAND test_exchange --write-f3d-references "${exchange}/references-beside" .)
  set_tests_properties(cli.f3d_references_beside_files PROPERTIES FIXTURES_SETUP cli_f3d_references_beside)
  add_test(NAME cli.import_f3d_references_beside
    COMMAND mitcad-cli import-f3d "${exchange}/references-beside/Assembly v1.f3d")
  set_tests_properties(cli.import_f3d_references_beside PROPERTIES FIXTURES_REQUIRED cli_f3d_references_beside
    PASS_REGULAR_EXPRESSION
    "3 of other documents \\(3 filled from their files\\).*documents referred to: 2 linked from their files, 0 not.*Part \\(version 2\\): linked, occurrences: 1, from [^\n]*Part v2\\.f3d \\(beside the design\\).*Holder \\(version 1\\): linked, occurrences: 2, from [^\n]*Holder v1\\.f3d \\(beside the design\\).*Placed bodies: 3.*center of mass \\[55\\.000, 5\\.000, 5\\.000\\].*center of mass \\[5\\.000, 55\\.000, 25\\.000\\].*center of mass \\[5\\.000, 105\\.000, 25\\.000\\]")
  if(TARGET mitcad)
    add_test(NAME app.import_f3d_references_beside_worker
      COMMAND "${CMAKE_COMMAND}" "-DAPP=$<TARGET_FILE:mitcad>" "-DCLI=$<TARGET_FILE:mitcad-cli>"
              "-DASSEMBLY=${exchange}/references-beside/Assembly v1.f3d"
              "-DWORK=${exchange}/references-beside-worker"
              -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-references-beside-worker-test.cmake")
    set_tests_properties(app.import_f3d_references_beside_worker PROPERTIES
      FIXTURES_REQUIRED cli_f3d_references_beside TIMEOUT 180)
    if(WIN32)
      set_tests_properties(app.import_f3d_references_beside_worker PROPERTIES
        ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
  endif()
  # The same assembly in an .f3z package with the documents it refers to
  # (mitcad#229), whose manifests list the GUIDs of the documents they refer
  # to as well as their own, and whose root sorts first: each reference
  # comes from its own design of the package (by DesignDescription.json,
  # named from it; without it by the GUIDs, never the root or a design
  # being imported), the root is never imported for a reference, and the
  # part (referred to by the assembly and the holder) is imported once.
  add_test(NAME cli.f3d_references_package_files
    COMMAND test_exchange --write-f3d-package "${exchange}/package")
  set_tests_properties(cli.f3d_references_package_files PROPERTIES FIXTURES_SETUP cli_f3d_package)
  add_test(NAME cli.import_f3d_references_package
    COMMAND mitcad-cli import-f3d "${exchange}/package/Package.f3z")
  set_tests_properties(cli.import_f3d_references_package PROPERTIES FIXTURES_REQUIRED cli_f3d_package
    ENVIRONMENT "MITCAD_IMPORT_TRACE=1"
    PASS_REGULAR_EXPRESSION
    "import: the document urn:mitcad\\.test:fs\\.file:vf\\.part\\?version=2 again, imported before.*3 of other documents \\(3 filled from their files\\).*documents referred to: 2 linked from their files, 0 not.*Packaged part \\(version 2\\): linked, occurrences: 1, from [^\n]*Package\\.f3z \\(package\\).*Packaged holder \\(version 1\\): linked, occurrences: 2, from [^\n]*Package\\.f3z \\(package\\).*Placed bodies: 3.*center of mass \\[55\\.000, 5\\.000, 5\\.000\\].*center of mass \\[5\\.000, 55\\.000, 25\\.000\\].*center of mass \\[5\\.000, 105\\.000, 25\\.000\\]"
    FAIL_REGULAR_EXPRESSION
    "from [^\n]*!0a5e3b10\\);vf\\.part\\?version=2 from.*vf\\.part\\?version=2 from;refers back")
  add_test(NAME cli.import_f3d_references_package_plain
    COMMAND mitcad-cli import-f3d "${exchange}/package/Package-plain.f3z" --design 0a5e3b10)
  set_tests_properties(cli.import_f3d_references_package_plain PROPERTIES FIXTURES_REQUIRED cli_f3d_package
    ENVIRONMENT "MITCAD_IMPORT_TRACE=1"
    PASS_REGULAR_EXPRESSION
    "documents referred to: 2 linked from their files, 0 not.*occurrences: 1, from [^\n]*Package-plain\\.f3z \\(package\\).*Placed bodies: 3"
    FAIL_REGULAR_EXPRESSION
    "from [^\n]*!0a5e3b10\\);vf\\.part\\?version=2 from.*vf\\.part\\?version=2 from;refers back")
  # The package's documents imported side by side (mitcad#2449, its narrow
  # test since mitcad#2738): with four threads and with one, the same design
  # (mitcad-cli diff), the documents linked, the bodies placed, the part
  # imported once.
  add_test(NAME cli.import_f3d_references_threads
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DPACKAGE=${exchange}/package/Package.f3z"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-references-threads"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-references-threads-test.cmake")
  set_tests_properties(cli.import_f3d_references_threads PROPERTIES FIXTURES_REQUIRED cli_f3d_package)
  if(TARGET mitcad)
    add_test(NAME app.import_f3d_package_worker
      COMMAND "${CMAKE_COMMAND}" "-DAPP=$<TARGET_FILE:mitcad>" "-DCLI=$<TARGET_FILE:mitcad-cli>"
              "-DPACKAGE=${exchange}/package/Package.f3z" "-DWORK=${exchange}/package-worker"
              -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-package-worker-test.cmake")
    set_tests_properties(app.import_f3d_package_worker PROPERTIES FIXTURES_REQUIRED cli_f3d_package TIMEOUT 180)
    if(WIN32)
      set_tests_properties(app.import_f3d_package_worker PROPERTIES
        ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
  endif()
  # The items the import replays, counted for the progress dialog's total
  # (mitcad#2635, --count-items): the design's and those of each document
  # it imports, once each, the design first and the documents depth first
  # in the design's order. The assembly: itself, the part, the holder (whose
  # part is the one counted already); the package likewise by its designs
  # (the root never again); the deviation design with its dump: the dump's
  # three items.
  add_test(NAME cli.import_f3d_count_items_references
    COMMAND mitcad-cli import-f3d "${exchange}/references/Assembly v1.f3d" --count-items)
  set_tests_properties(cli.import_f3d_count_items_references PROPERTIES FIXTURES_REQUIRED cli_f3d_references
    PASS_REGULAR_EXPRESSION "Assembly v1\\.f3d.*Part v2\\.f3d.*Holder v1\\.f3d"
    # (Each entry names its file twice, as its design's label and in its
    # path: a document counted twice has two such labels.)
    FAIL_REGULAR_EXPRESSION
    "\"design\": \"Part v2\\.f3d\".*\"design\": \"Part v2\\.f3d\";\"design\": \"Holder v1\\.f3d\".*\"design\": \"Holder v1\\.f3d\"")
  add_test(NAME cli.import_f3d_count_items_package
    COMMAND mitcad-cli import-f3d "${exchange}/package/Package.f3z" --count-items)
  set_tests_properties(cli.import_f3d_count_items_package PROPERTIES FIXTURES_REQUIRED cli_f3d_package
    PASS_REGULAR_EXPRESSION "!0a5e3b10.*!9c8d7e30.*!5b6c7d20"
    FAIL_REGULAR_EXPRESSION "!0a5e3b10.*!0a5e3b10;!9c8d7e30.*!9c8d7e30;!5b6c7d20.*!5b6c7d20")
  add_test(NAME cli.import_f3d_count_items_dump
    COMMAND mitcad-cli import-f3d "${exchange}/deviation/Rounding.f3d" --dump "${exchange}/deviation/Rounding.dump.json"
            --count-items)
  set_tests_properties(cli.import_f3d_count_items_dump PROPERTIES FIXTURES_REQUIRED cli_f3d_deviation
    PASS_REGULAR_EXPRESSION "\"items\": 3[^0-9]"
    FAIL_REGULAR_EXPRESSION "\"items\": [0-24-9]")

  # The .ipt import (mitcad#60): Mitcad's own test part (a cube and a
  # cylinder, inches, aluminium), saved and opened, and compared with a
  # STEP file of its bodies. Real part files under MITCAD_IPT_CORPUS are
  # imported and compared with their STEP references (ipt-corpus.cmake),
  # several at once; skipped without the corpus.
  add_test(NAME cli.ipt_file COMMAND test_exchange --write-ipt "${exchange}/part.ipt")
  set_tests_properties(cli.ipt_file PROPERTIES FIXTURES_SETUP cli_ipt)
  add_test(NAME cli.import_ipt COMMAND mitcad-cli import-ipt "${exchange}/part.ipt" --save "${exchange}/part.mitcad")
  set_tests_properties(cli.import_ipt PROPERTIES FIXTURES_REQUIRED cli_ipt FIXTURES_SETUP cli_ipt_saved
    PASS_REGULAR_EXPRESSION
    "Imported 2 bodies of part\\.ipt \\(2 solids, 2 valid. 0 not built\\).*part number: MITCAD-TEST-1. material: Aluminum \\(MitCad's aluminum\\). units: in.*Body1 \\(F1\\.b0\\): valid solid, volume 1000\\.000 mm3.*Body2 \\(F2\\.b0\\): valid solid, volume 6283\\.185 mm3")
  add_test(NAME cli.info_ipt COMMAND mitcad-cli info "${exchange}/part.mitcad")
  set_tests_properties(cli.info_ipt PROPERTIES FIXTURES_REQUIRED cli_ipt_saved
    PASS_REGULAR_EXPRESSION "F1 Base1 \\(base\\): ok.*F2 Base2 \\(base\\): ok.*Body2 \\(F2\\.b0\\): volume 6283\\.185 mm3")
  add_test(NAME cli.export_ipt COMMAND mitcad-cli export "${exchange}/part.mitcad" "${exchange}/part.step")
  set_tests_properties(cli.export_ipt PROPERTIES FIXTURES_REQUIRED cli_ipt_saved FIXTURES_SETUP cli_ipt_step)
  add_test(NAME cli.import_ipt_reference
    COMMAND mitcad-cli import-ipt "${exchange}/part.ipt" --reference "${exchange}/part.step" --deviation)
  set_tests_properties(cli.import_ipt_reference PROPERTIES FIXTURES_REQUIRED cli_ipt_step PASS_REGULAR_EXPRESSION
    "reference part\\.step: 2 STEP solids, largest relative difference [0-9.e+-]+ \\(limit 1e-6\\), surface deviation [0-9.e+-]+ mm: pass")
  # A part with a design (mitcad#60, stages 2 and 3): the parameter, the
  # sketch and the extrusion replayed parametric, making the stored cube.
  add_test(NAME cli.ipt_design_file COMMAND test_exchange --write-ipt-design "${exchange}/designed.ipt")
  set_tests_properties(cli.ipt_design_file PROPERTIES FIXTURES_SETUP cli_ipt_design)
  # The replay's hang watchdog (--hang-limit): a try that hangs comparing
  # the final bodies is given up, and the next one compares by volume.
  add_test(NAME cli.import_ipt_hang_exit
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DFILE=${exchange}/designed.ipt"
            -DMODE=import-ipt -P "${CMAKE_CURRENT_SOURCE_DIR}/hang-exit-test.cmake")
  set_tests_properties(cli.import_ipt_hang_exit PROPERTIES FIXTURES_REQUIRED cli_ipt_design)
  add_test(NAME cli.import_ipt_design COMMAND mitcad-cli import-ipt "${exchange}/designed.ipt")
  set_tests_properties(cli.import_ipt_design PROPERTIES FIXTURES_REQUIRED cli_ipt_design PASS_REGULAR_EXPRESSION
    "Imported 1 bodies of designed\\.ipt.*parameters: 4 model, 1 user.*expressions: 5 translated, 5 agree.*2 timeline items: 2 parametric, 0 partial, 0 fallback, 0 skipped.*F1 Sketch1 \\(sketch\\): ok.*F2 Extrusion1 \\(extrude\\): ok")
  # Design files of other formats as components (mitcad#1894): both test
  # parts imported and saved, then inserted as copies into one design, the
  # app's Import into this design; one undo step takes both out.
  add_test(NAME cli.import_ipt_design_saved
    COMMAND mitcad-cli import-ipt "${exchange}/designed.ipt" --save "${exchange}/designed.mitcad")
  set_tests_properties(cli.import_ipt_design_saved PROPERTIES FIXTURES_REQUIRED cli_ipt_design
    FIXTURES_SETUP cli_ipt_design_saved)
  add_test(NAME cli.import_into_design COMMAND mitcad-cli run "${scripts}/import_into_design.json")
  set_tests_properties(cli.import_into_design PROPERTIES WORKING_DIRECTORY "${exchange}"
    FIXTURES_REQUIRED "cli_ipt_saved;cli_ipt_design_saved")
  # Dropped on a face while a component that is not the root is active: the
  # placement in that component's coordinates lands at the drop point.
  add_test(NAME cli.import_into_design_cube
    COMMAND mitcad-cli run "${PROJECT_SOURCE_DIR}/tools/ui-scripts/import-into-design.json"
            --save "${exchange}/cube.mitcad")
  set_tests_properties(cli.import_into_design_cube PROPERTIES FIXTURES_SETUP cli_import_into_design_cube)
  add_test(NAME cli.import_into_design_drop COMMAND mitcad-cli run "${scripts}/import_into_design_drop.json")
  set_tests_properties(cli.import_into_design_drop PROPERTIES WORKING_DIRECTORY "${exchange}"
    FIXTURES_REQUIRED cli_import_into_design_cube)
  add_test(NAME ipt.corpus
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DRUNNER=$<TARGET_FILE:mitcad_run_parallel>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/ipt-corpus" -P "${CMAKE_CURRENT_SOURCE_DIR}/ipt-corpus.cmake")
  set_tests_properties(ipt.corpus PROPERTIES SKIP_REGULAR_EXPRESSION "ipt corpus: skipped")
  # The .iam import (mitcad#60, stage 4): a test project of assemblies saved
  # on another machine (mitcad_ipt::testassembly): parts found relative to
  # the assembly and by name, one missing, a sub-assembly, hidden, grounded
  # and suppressed occurrences; every placement checked against the one
  # the file displays and every placed part against its stored range box. Real assemblies under
  # MITCAD_IAM_CORPUS (else MITCAD_IPT_CORPUS): iam-corpus.cmake.
  add_test(NAME cli.iam_files COMMAND test_exchange --write-iam "${exchange}/iam")
  set_tests_properties(cli.iam_files PROPERTIES FIXTURES_SETUP cli_iam)
  add_test(NAME cli.import_iam
    COMMAND mitcad-cli import-iam "${exchange}/iam/top.iam" --save "${exchange}/iam/top.mitcad")
  set_tests_properties(cli.import_iam PROPERTIES FIXTURES_REQUIRED cli_iam FIXTURES_SETUP cli_iam_saved
    FAIL_REGULAR_EXPRESSION "light bulbs:;visibility:"
    PASS_REGULAR_EXPRESSION
    "Imported assembly top\\.iam: 7 occurrences placed \\(1 suppressed, 1 hidden, 1 of missing files, 0 not placed\\). 4 part files \\(3 imported, 1 missing, 0 failed. 3 identities confirmed, 0 differ\\), 1 sub-assemblies. units: mm.*files found: 1 by name, 1 missing, 3 relative to the assembly.*check: 7 of 7 placements agree with the displayed ones.*check: 5 of 5 parts. bodies lie within their stored range boxes")
  add_test(NAME cli.info_iam COMMAND mitcad-cli info "${exchange}/iam/top.mitcad")
  set_tests_properties(cli.info_iam PROPERTIES FIXTURES_REQUIRED cli_iam_saved
    PASS_REGULAR_EXPRESSION "F1 Base1 \\(base\\): ok.*Bodies: 5")
  # With --history, each part's design replayed: the cube's sketch and
  # extrusion.
  add_test(NAME cli.import_iam_history COMMAND mitcad-cli import-iam "${exchange}/iam/top.iam" --history)
  set_tests_properties(cli.import_iam_history PROPERTIES FIXTURES_REQUIRED cli_iam PASS_REGULAR_EXPRESSION
    "part [^\n]*cube\\.ipt [^\n]*imported: 1 bodies \\(1 valid, 0 not built\\). features 2 parametric")
  # The parts' outcomes with --history (mitcad#507): the three part files
  # counted before the first is imported and traced (part n of 3), the cube
  # replayed, the pair (twice) as its stored bodies, having no design. The
  # two placed cube occurrences contribute one hidden sketch from their
  # shared source definition. A forced replay failure falls back to bodies
  # and contributes no light-bulb counts.
  add_test(NAME cli.import_iam_history_parts COMMAND mitcad-cli import-iam "${exchange}/iam/top.iam" --history)
  set_tests_properties(cli.import_iam_history_parts PROPERTIES FIXTURES_REQUIRED cli_iam
    ENVIRONMENT "MITCAD_IMPORT_TRACE=1" PASS_REGULAR_EXPRESSION
    "part [123] of 3: cube\\.ipt: replayed in [0-9.]+ s.*parts with their design history: 1 replayed, 2 as their stored bodies.*visibility: 1 hidden by the file, 0 hidden by default.*cube\\.ipt [^\n]*imported: 1 bodies \\(1 valid, 0 not built\\). features 2 parametric. replayed: 2 items, [0-9]+ verified")
  add_test(NAME cli.import_iam_history_fallback COMMAND mitcad-cli import-iam "${exchange}/iam/top.iam" --history)
  set_tests_properties(cli.import_iam_history_fallback PROPERTIES FIXTURES_REQUIRED cli_iam
    FAIL_REGULAR_EXPRESSION "light bulbs:;visibility:"
    ENVIRONMENT "MITCAD_IMPORT_TRACE=1;MITCAD_TEST_IAM_REPLAY_FAIL=cube.ipt" PASS_REGULAR_EXPRESSION
    "part [123] of 3: cube\\.ipt: bodies in [0-9.]+ s.*parts with their design history: 0 replayed, 3 as their stored bodies.*cube\\.ipt [^\n]*imported: 1 bodies \\(1 valid, 0 not built\\). bodies only: the replay failed: MITCAD_TEST_IAM_REPLAY_FAIL names it")
  add_test(NAME cli.import_ipt_iam COMMAND mitcad-cli import-ipt "${exchange}/iam/sub/sub.iam")
  set_tests_properties(cli.import_ipt_iam PROPERTIES FIXTURES_REQUIRED cli_iam PASS_REGULAR_EXPRESSION
    "Imported assembly sub\\.iam: 2 occurrences placed.*1 part files \\(1 imported, 0 missing.*check: 2 of 2 placements agree.*check: 2 of 2 parts. bodies lie within their stored range boxes")
  # Placements that mirror or scale (mitcad#1903): the cube mirrored and
  # scaled, the sub-assembly mirrored, each a copy of the bodies where the
  # file has them, with a warning; the placed bodies' boxes from the saved
  # design.
  add_test(NAME cli.import_iam_mirrored
    COMMAND mitcad-cli import-iam "${exchange}/iam/mirrored.iam" --save "${exchange}/iam/mirrored.mitcad")
  set_tests_properties(cli.import_iam_mirrored PROPERTIES FIXTURES_REQUIRED cli_iam FIXTURES_SETUP cli_iam_mirrored
    PASS_REGULAR_EXPRESSION
    "Imported assembly mirrored\\.iam: 6 occurrences placed \\(0 suppressed, 0 hidden, 0 of missing files, 0 not placed\\).*check: 5 of 5 placements agree with the displayed ones.*check: 5 of 5 parts. bodies lie within their stored range boxes.*warning: cube:2: the placement mirrors or scales it. a copy is placed where the file has it.*warning: cube:3: the placement mirrors or scales it.*warning: sub:1: the placement mirrors or scales it")
  add_test(NAME cli.info_iam_mirrored COMMAND mitcad-cli info "${exchange}/iam/mirrored.mitcad")
  set_tests_properties(cli.info_iam_mirrored PROPERTIES FIXTURES_REQUIRED cli_iam_mirrored
    PASS_REGULAR_EXPRESSION "cube \\(1\\):1/[^\n]*\n *bounding box \\[40\\.000, 0\\.000, 0\\.000\\] - \\[50\\.000, 10\\.000, 10\\.000\\].*cube \\(2\\):1/[^\n]*volume 8000\\.000 mm3[^\n]*\n *bounding box \\[0\\.000, 200\\.000, 0\\.000\\] - \\[20\\.000, 220\\.000, 20\\.000\\].*sub:1/pair:1/[^\n]*\n *bounding box \\[0\\.000, -110\\.000, 0\\.000\\] - \\[10\\.000, -100\\.000, 10\\.000\\]")
  # An assembly converted from a building model whose parts got no bodies
  # (mitcad#1913): each part without geometry says so, the one its
  # translation report lists with what the report says of it, and the part
  # whose result lists a body its B-rep record lacks as bodies not found.
  add_test(NAME cli.import_iam_converted COMMAND mitcad-cli import-iam "${exchange}/iam/converted.iam")
  set_tests_properties(cli.import_iam_converted PROPERTIES FIXTURES_REQUIRED cli_iam
    PASS_REGULAR_EXPRESSION
    "Imported assembly converted\\.iam: 5 occurrences placed \\(0 suppressed, 0 hidden, 0 of missing files, 0 not placed\\). 4 part files \\(4 imported, 0 missing, 0 failed.*\n  parts without geometry: 2 \\(1 as a translation report says\\). parts that list bodies not found: 1\n.*part [^\n]*cube\\.ipt [^\n]*imported: 1 bodies \\(1 valid, 0 not built\\)\n.*part [^\n]*empty\\.ipt [^\n]*2 occurrences[^\n]*imported: 0 bodies \\(0 valid, 0 not built\\). no geometry: the translation report says: No Bodies Read From File\\.\n.*part [^\n]*bare\\.ipt [^\n]*imported: 0 bodies \\(0 valid, 0 not built\\). no geometry in the file\n.*part [^\n]*listed\\.ipt [^\n]*imported: 0 bodies \\(0 valid, 0 not built\\). the bodies it lists were not found\n.*warning: parts without geometry: 1: the translation report the assembly keeps, of its conversion from a \\.rvt file, says of each: No Bodies Read From File\\.\n.*warning: parts without geometry: 1: their files hold no bodies[^\n]*\n.*warning: parts that list bodies the import did not find in them: 1")
  # The part alone: its listed body not found, said in words.
  add_test(NAME cli.import_ipt_listed COMMAND mitcad-cli import-ipt "${exchange}/iam/listed.ipt")
  set_tests_properties(cli.import_ipt_listed PROPERTIES FIXTURES_REQUIRED cli_iam PASS_REGULAR_EXPRESSION
    "Imported 0 bodies of listed\\.ipt.*warning: the part lists 1 bodies that neither its B-rep record nor a mesh feature holds: they were not imported")
  # Missing files found (mitcad#2658): the test project's missing part moved
  # out of the project (test_exchange --write-iam-moved): listed as missing
  # with the occurrence that uses it; found by a search folder; found as a
  # file chosen for it under another name (said in the report), a chosen
  # file that is not there warned of; and, imported missing, its empty
  # component filled afterwards by Locate Missing File (--locate), saved
  # with the part's body.
  add_test(NAME cli.iam_moved_files COMMAND test_exchange --write-iam-moved "${exchange}/iam-moved")
  set_tests_properties(cli.iam_moved_files PROPERTIES FIXTURES_SETUP cli_iam_moved)
  add_test(NAME cli.import_iam_list_files COMMAND mitcad-cli import-iam "${exchange}/iam/top.iam" --list-files)
  set_tests_properties(cli.import_iam_list_files PROPERTIES FIXTURES_REQUIRED cli_iam PASS_REGULAR_EXPRESSION
    "Files of assembly top\\.iam: 1 missing\n.*part C:.Elsewhere.Library.missing\\.ipt: missing \\(used by missing:1\\)")
  add_test(NAME cli.import_iam_search_paths
    COMMAND mitcad-cli import-iam "${exchange}/iam/top.iam" --search "${exchange}/iam-moved/library")
  set_tests_properties(cli.import_iam_search_paths PROPERTIES FIXTURES_REQUIRED "cli_iam;cli_iam_moved"
    PASS_REGULAR_EXPRESSION
    "7 occurrences placed \\(1 suppressed, 1 hidden, 0 of missing files, 0 not placed\\). 4 part files \\(4 imported, 0 missing, 0 failed. 4 identities confirmed, 0 differ\\).*files found: 1 by name, 1 in a searched folder, 3 relative to the assembly.*check: 7 of 7 placements agree with the displayed ones.*check: 6 of 6 parts. bodies lie within their stored range boxes.*part [^\n]*missing\\.ipt \\(in a searched folder, 1 occurrences, identity confirmed\\): imported: 1 bodies")
  add_test(NAME cli.import_iam_files
    COMMAND mitcad-cli import-iam "${exchange}/iam/top.iam" --file "missing.ipt=${exchange}/iam-moved/renamed/bracket.ipt"
            --file "found.ipt=${exchange}/iam-moved/not-there.ipt")
  set_tests_properties(cli.import_iam_files PROPERTIES FIXTURES_REQUIRED "cli_iam;cli_iam_moved"
    PASS_REGULAR_EXPRESSION
    "4 part files \\(4 imported, 0 missing, 0 failed. 4 identities confirmed, 0 differ\\).*files found: 1 as chosen, 1 by name, 3 relative to the assembly.*part [^\n]*bracket\\.ipt \\(as chosen, 1 occurrences, identity confirmed\\): imported: 1 bodies.*warning: missing\\.ipt: the file chosen for it has another name: bracket\\.ipt.*warning: found\\.ipt: the file chosen for it is not there: [^\n]*not-there\\.ipt")
  add_test(NAME cli.import_iam_locate
    COMMAND mitcad-cli import-iam "${exchange}/iam/top.iam" --locate "missing.ipt=${exchange}/iam-moved/renamed/bracket.ipt"
            --save "${exchange}/iam/located.mitcad")
  set_tests_properties(cli.import_iam_locate PROPERTIES FIXTURES_REQUIRED "cli_iam;cli_iam_moved"
    FIXTURES_SETUP cli_iam_located PASS_REGULAR_EXPRESSION
    "4 part files \\(3 imported, 1 missing, 0 failed.*Located missing file missing\\.ipt: part [^\n]*bracket\\.ipt into missing: 1 bodies, the file has another name")
  add_test(NAME cli.info_iam_located COMMAND mitcad-cli info "${exchange}/iam/located.mitcad")
  set_tests_properties(cli.info_iam_located PROPERTIES FIXTURES_REQUIRED cli_iam_located
    PASS_REGULAR_EXPRESSION "Bodies: 6")
  # Every assembly of the corpus (iam-corpus.cmake). The five that take 20
  # to 70 s each in a check have a test of their own, by content id
  # (mitcad#6060), and iam.corpus checks all the others: one test of them
  # all took 146 to 212 s. Its largest assembly by occurrences (1,326) is
  # not one of them: it imports in 3.4 s, but its peak of 1.5 GiB sets the
  # memory limit of each child of its test, so few of the slow ones ran at
  # once beside it. An assembly whose file changes has another id: it is
  # then checked by iam.corpus, never by none.
  set(iam_own_assemblies 5776e241 871c07bf c71542a1 c9bbb1af fb22ddd0)
  list(JOIN iam_own_assemblies "," iam_own_list)
  add_test(NAME iam.corpus
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DRUNNER=$<TARGET_FILE:mitcad_run_parallel>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/iam-corpus" "-DLEAVE=${iam_own_list}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/iam-corpus.cmake")
  set_tests_properties(iam.corpus PROPERTIES SKIP_REGULAR_EXPRESSION "iam corpus: skipped")
  foreach(iam_assembly IN LISTS iam_own_assemblies)
    add_test(NAME iam.corpus_assembly.${iam_assembly}
      COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DRUNNER=$<TARGET_FILE:mitcad_run_parallel>"
              "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/iam-corpus-assembly/${iam_assembly}" "-DASSEMBLY=${iam_assembly}"
              -P "${CMAKE_CURRENT_SOURCE_DIR}/iam-corpus.cmake")
    set_tests_properties(iam.corpus_assembly.${iam_assembly} PROPERTIES
      SKIP_REGULAR_EXPRESSION "iam corpus: skipped")
  endforeach()
  # Reorient Design on the test files' bench (c71542a1) and drawer
  # (1dc60c2a) assemblies, found by content id under MITCAD_IAM_CORPUS (else MITCAD_IPT_CORPUS)
  # (mitcad#537): every offered turn taken, the drawer also turned twice.
  # In nine parts (mitcad#4802): one test of it all took 730 to 1030 s
  # (3000 s its limit), the longest single test of the corpus step. Each
  # part imports its design (75 s) and takes three turns or two (25 to 60 s
  # each, in a check), in a folder of its own, so that the test runner
  # spreads the parts over the nodes. Each part's TIMEOUT comes from the
  # known-good times: the whole test's longest of 5.-8.12.2026 (1161 s),
  # shared out by the part's import and turns as the check of 14.12.2026
  # timed them (1034 s in all; reorient-corpus.cmake prints each one's
  # seconds now), a quarter more and 60 s. Fields: name, design, kind,
  # turns, TIMEOUT.
  set(reorient_parts
    "c71542a1.history.x|c71542a1|history|x90,x180,x270|396"
    "c71542a1.history.y|c71542a1|history|y90,y180,y270|378"
    "c71542a1.history.z|c71542a1|history|z90,z180,z270|358"
    "c71542a1.history.planes|c71542a1|history|xz,yz|270"
    "c71542a1.bodies.x|c71542a1|bodies|x90,x180,x270|322"
    "c71542a1.bodies.y|c71542a1|bodies|y90,y180,y270|303"
    "c71542a1.bodies.z|c71542a1|bodies|z90,z180,z270|278"
    "c71542a1.bodies.planes|c71542a1|bodies|xz,yz|258"
    "1dc60c2a|1dc60c2a|history||131")
  foreach(reorient_part IN LISTS reorient_parts)
    string(REPLACE "|" ";" reorient_fields "${reorient_part}")
    list(GET reorient_fields 0 reorient_name)
    list(GET reorient_fields 1 reorient_design)
    list(GET reorient_fields 2 reorient_kind)
    list(GET reorient_fields 3 reorient_turns)
    list(GET reorient_fields 4 reorient_timeout)
    add_test(NAME iam.corpus_reorient.${reorient_name}
      COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
              "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/iam-corpus-reorient/${reorient_name}"
              "-DDESIGN=${reorient_design}" "-DKIND=${reorient_kind}" "-DTURNS=${reorient_turns}"
              "-DLIMIT=${reorient_timeout}" -P "${CMAKE_CURRENT_SOURCE_DIR}/reorient-corpus.cmake")
    set_tests_properties(iam.corpus_reorient.${reorient_name} PROPERTIES
      SKIP_REGULAR_EXPRESSION "reorient corpus: skipped" TIMEOUT ${reorient_timeout})
  endforeach()

  # The IFC import (mitcad#273): the reader's test building (written by
  # mitcad-cli at the test, never kept), every product accounted for: the
  # storeys as components, the wall's extrusion with its opening cut, the
  # window type's two occurrences, the clipped column, the faceted cube and
  # the tetrahedron mesh, with their volumes. Real files under
  # MITCAD_IFC_CORPUS: ifc-corpus.cmake, each file in a child process of
  # its own, several at once (mitcad_run_parallel, mitcad#4897).
  set(ifc "${CMAKE_CURRENT_BINARY_DIR}/ifc")
  file(MAKE_DIRECTORY "${ifc}")
  add_test(NAME cli.ifc_file COMMAND mitcad-cli import-ifc --write-test "${ifc}/building.ifc")
  set_tests_properties(cli.ifc_file PROPERTIES FIXTURES_SETUP cli_ifc)
  add_test(NAME cli.import_ifc COMMAND mitcad-cli import-ifc "${ifc}/building.ifc" --save "${ifc}/building.mitcad")
  set_tests_properties(cli.import_ifc PROPERTIES FIXTURES_REQUIRED cli_ifc FIXTURES_SETUP cli_ifc_saved
    PASS_REGULAR_EXPRESSION
    "Imported building\\.ifc \\(IFC4 IFC4, view ReferenceView_V1\\.2, from Mitcad test\\): 16 products in 4 components.*outcomes: 1 axes, 4 component, 1 cut, 1 mesh, 2 not_imported, 2 occurrence, 4 parametric, 1 stored.*check: 1 of 1 element volumes agree.*#100 IFCWALL 'Wall A' 1WALL00000000000000000: parametric \\(1 bodies, 4 features, volume 2800000000\\.0 mm3\\).*#400 IFCCOLUMN 'Column' [^\n]*: parametric \\(1 bodies, 4 features, volume 400000000\\.0 mm3\\).*#500 [^\n]*: stored \\(1 bodies, 1 features, volume 1000000000\\.0 mm3\\).*#600 [^\n]*: mesh \\(1 bodies, 1 features, volume 166666666\\.7 mm3\\).*map #140 'Window type': 2 occurrences")
  add_test(NAME cli.info_ifc COMMAND mitcad-cli info "${ifc}/building.mitcad")
  set_tests_properties(cli.info_ifc PROPERTIES FIXTURES_REQUIRED cli_ifc_saved
    PASS_REGULAR_EXPRESSION "Wall A 1WALL00000000000000000")
  add_test(NAME ifc.corpus
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DRUNNER=$<TARGET_FILE:mitcad_run_parallel>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/ifc-corpus"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/ifc-corpus.cmake")
  set_tests_properties(ifc.corpus PROPERTIES SKIP_REGULAR_EXPRESSION "ifc corpus: skipped")
  # The .rvt import (mitcad#274): the reader's test project (two levels, a
  # column, a wall, a surface's saved mesh) one component per level, and
  # its test family's metadata. The corpus's MIT-licensed project (by its
  # content id under MITCAD_RVT_CORPUS): every building element on its
  # level; skipped without the corpus.
  add_test(NAME cli.rvt_files COMMAND test_exchange --write-rvt "${exchange}/project.rvt")
  add_test(NAME cli.rfa_file COMMAND test_exchange --write-rfa "${exchange}/family.rfa")
  set_tests_properties(cli.rvt_files cli.rfa_file PROPERTIES FIXTURES_SETUP cli_rvt)
  add_test(NAME cli.import_rvt
    COMMAND mitcad-cli import-rvt "${exchange}/project.rvt")
  set_tests_properties(cli.import_rvt PROPERTIES FIXTURES_REQUIRED cli_rvt PASS_REGULAR_EXPRESSION
    "project\\.rvt \\(rvt\\), saved by release 2024.*Imported 3 bodies: 1 saved meshes, 1 boxes at a family type's transform, 1 boxes.*Ground: 2 bodies.*Upper: 1 bodies")
  add_test(NAME cli.import_rfa COMMAND mitcad-cli import-rvt "${exchange}/family.rfa")
  set_tests_properties(cli.import_rfa PROPERTIES FIXTURES_REQUIRED cli_rvt PASS_REGULAR_EXPRESSION
    "family\\.rfa \\(rfa\\), saved by release 2020.*family: Test Family & Co.*a family file: its metadata only")
  # The building test project (mitcad#275): its walls and floor rebuilt as
  # features checked against the geometry the file keeps of them (else
  # their stored boxes), its levels' planes, its grid's axis, its
  # material's appearance and its link found next to it; saved and opened,
  # with the link's elements in their place.
  add_test(NAME cli.rvt_building_files COMMAND test_exchange --write-rvt-building "${exchange}/rvt-building")
  set_tests_properties(cli.rvt_building_files PROPERTIES FIXTURES_SETUP cli_rvt_building)
  add_test(NAME cli.import_rvt_building
    COMMAND mitcad-cli import-rvt "${exchange}/rvt-building/building.rvt" --save "${exchange}/rvt-building/building.mitcad")
  set_tests_properties(cli.import_rvt_building PROPERTIES FIXTURES_REQUIRED cli_rvt_building
    FIXTURES_SETUP cli_rvt_building_saved PASS_REGULAR_EXPRESSION
    "Built 6 elements as features \\(2 floor, 4 wall\\), checked against the geometry the file keeps of them \\(else their stored boxes\\). of those kinds none came in as meshes or boxes.*4 level planes, 2 grid axes, 0 grid arcs, 2 appearances.*link linked\\.rvt: linked\\.rvt, 4 elements")
  add_test(NAME cli.info_rvt_building COMMAND mitcad-cli info "${exchange}/rvt-building/building.mitcad")
  set_tests_properties(cli.info_rvt_building PROPERTIES FIXTURES_REQUIRED cli_rvt_building_saved PASS_REGULAR_EXPRESSION
    "F5 Basic Wall:Brick 6:30 \\(extrude\\): ok.*F19 Floor:Slab 6:32 \\(2\\) \\(extrude\\): ok.*Bodies: 8.*Components: 6 .*linked\\.rvt : 1:1/Ground \\(1\\):1/Basic Wall:Brick 6:30 \\(2\\) \\(F15\\.b0\\): volume 2867080717\\.[0-9]+ mm3, center of mass \\[33489\\.900, ")
  # The corpus's project and its link check run in child processes at once
  # (mitcad_run_parallel, mitcad#875), as do the .dwg corpus's drawings.
  add_test(NAME rvt.corpus
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DRUNNER=$<TARGET_FILE:mitcad_run_parallel>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/rvt-corpus"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/rvt-corpus.cmake")
  set_tests_properties(rvt.corpus PROPERTIES SKIP_REGULAR_EXPRESSION "rvt corpus: skipped")
  # The .dwg import (mitcad#453): the reader's test drawing (a block of a
  # cube inserted in another block with a cylinder, both inserted twice and
  # as an array, an insert scaled by 2, 3D faces, a polyface and a
  # subdivision mesh, a line) in each container layout: two components
  # with their occurrences, six bodies, the line left out. The trial
  # models under MITCAD_DWG_CORPUS (dwg-corpus.cmake): skipped without it.
  set(dwg "${CMAKE_CURRENT_BINARY_DIR}/dwg")
  file(MAKE_DIRECTORY "${dwg}")
  foreach(version R14 R2000 R2004 R2007 R2010 R2013 R2018)
    add_test(NAME cli.dwg_file_${version} COMMAND mitcad-cli import-dwg --write-test "${dwg}/test-${version}.dwg" --version ${version})
    set_tests_properties(cli.dwg_file_${version} PROPERTIES FIXTURES_SETUP cli_dwg_${version})
    add_test(NAME cli.import_dwg_${version}
      COMMAND mitcad-cli import-dwg "${dwg}/test-${version}.dwg" --save "${dwg}/test-${version}.mitcad" --check
              --expect "length_mm=82.732,chord_distance_mm=44,tube_diameter_mm=2,mass_kg=0.0306,density_kg_m3=1000000,solids=3,components=2")
    set_tests_properties(cli.import_dwg_${version} PROPERTIES FIXTURES_REQUIRED cli_dwg_${version} PASS_REGULAR_EXPRESSION
      "Imported test-${version}\\.dwg \\(dwg ${version} \\(AC[0-9]+\\)\\): 6 bodies \\(3 solids, 3 meshes. 6 valid\\), 2 components.*Component Segment: 1 bodies, 2 occurrences \\(2 placements\\).*Component Brace: 1 bodies, 8 occurrences \\(10 placements\\).*Left out: 1 LINE.*Checks: 11 of 11 pass")
  endforeach()
  # A solid none of whose faces can be built (its point records hold no
  # positions, so every loop is lost) is left out as not built, and the
  # drawing's other bodies come in (mitcad#589: such a body ended the whole
  # import, or came in as a solid of infinite planes).
  add_test(NAME cli.dwg_file_empty_solid
    COMMAND mitcad-cli import-dwg --write-test "${dwg}/empty-solid.dwg" --case empty-solid)
  set_tests_properties(cli.dwg_file_empty_solid PROPERTIES FIXTURES_SETUP cli_dwg_empty_solid)
  add_test(NAME cli.import_dwg_empty_solid COMMAND mitcad-cli import-dwg "${dwg}/empty-solid.dwg")
  set_tests_properties(cli.import_dwg_empty_solid PROPERTIES FIXTURES_REQUIRED cli_dwg_empty_solid PASS_REGULAR_EXPRESSION
    "Imported empty-solid\\.dwg \\(dwg R2018 \\(AC1032\\)\\): 6 bodies \\(3 solids, 3 meshes. 6 valid\\), 2 components.*Not built: 3DSOLID 64: its B-rep record holds no body with faces.*Check every body built: FAIL")
  add_test(NAME dwg.corpus
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DRUNNER=$<TARGET_FILE:mitcad_run_parallel>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/dwg-corpus"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/dwg-corpus.cmake")
  set_tests_properties(dwg.corpus PROPERTIES SKIP_REGULAR_EXPRESSION "dwg corpus: skipped")

  # The .3dm import (mitcad#1715): the reader's sample model (a box B-rep,
  # a cylinder B-rep on a surface of revolution, an extruded plate with a
  # hole and a round extrusion, a mesh, a curve, a block placed twice), in
  # centimetres: five bodies of the model, the block a component with its
  # body and two occurrences, the curve left out by design. A block that
  # holds an instance of itself becomes a component once, that instance
  # left out (not placed without end). The models listed under
  # MITCAD_3DM_CORPUS (3dm-corpus.cmake): skipped without it.
  set(dir_3dm "${CMAKE_CURRENT_BINARY_DIR}/3dm")
  file(MAKE_DIRECTORY "${dir_3dm}")
  add_test(NAME cli.3dm_file COMMAND mitcad-cli import-3dm --write-test "${dir_3dm}/sample.3dm")
  set_tests_properties(cli.3dm_file PROPERTIES FIXTURES_SETUP cli_3dm)
  add_test(NAME cli.import_3dm
    COMMAND mitcad-cli import-3dm "${dir_3dm}/sample.3dm" --save "${dir_3dm}/sample.mitcad" --check)
  set_tests_properties(cli.import_3dm PROPERTIES FIXTURES_REQUIRED cli_3dm PASS_REGULAR_EXPRESSION
    "Imported sample\\.3dm \\(\\.3dm version 70, MitCad test file\\): 6 bodies \\(5 solids, 1 meshes. 6 valid\\), 1 components.*Units: centimeters \\(10\\.0 mm per unit\\).*Component Bolt: 1 bodies, 2 occurrences.*Left out: 1 curve.*Checks: 3 of 3 pass")
  add_test(NAME cli.3dm_file_block_in_itself
    COMMAND mitcad-cli import-3dm --write-test "${dir_3dm}/block-in-itself.3dm" --case block-in-itself)
  set_tests_properties(cli.3dm_file_block_in_itself PROPERTIES FIXTURES_SETUP cli_3dm_block_in_itself)
  add_test(NAME cli.import_3dm_block_in_itself COMMAND mitcad-cli import-3dm "${dir_3dm}/block-in-itself.3dm")
  set_tests_properties(cli.import_3dm_block_in_itself PROPERTIES FIXTURES_REQUIRED cli_3dm_block_in_itself
    PASS_REGULAR_EXPRESSION
    "Imported block-in-itself\\.3dm \\(\\.3dm version 70, MitCad test file\\): 1 bodies \\(1 solids, 0 meshes. 1 valid\\), 1 components.*Component Loop: 1 bodies, 1 occurrences.*Left out: 1 block instance \\(a block placed inside itself\\).*Checks: 2 of 3 pass")
  # A SubD object (mitcad#1757): the test writer's cube net of archive
  # version 80 (a creased edge, a semi-sharp edge, a corner, a vertex on no
  # face) comes in as an editable Form feature named after its object, its
  # cage closed with both creases and the corner, built as a solid by the
  # kernel; the vertex left out and the averaged sharpness are warnings.
  add_test(NAME cli.3dm_file_subd
    COMMAND mitcad-cli import-3dm --write-test "${dir_3dm}/subd.3dm" --case subd)
  set_tests_properties(cli.3dm_file_subd PROPERTIES FIXTURES_SETUP cli_3dm_subd)
  add_test(NAME cli.import_3dm_subd
    COMMAND mitcad-cli import-3dm "${dir_3dm}/subd.3dm" --save "${dir_3dm}/subd.mitcad" --check)
  set_tests_properties(cli.import_3dm_subd PROPERTIES FIXTURES_REQUIRED cli_3dm_subd
    FIXTURES_SETUP cli_3dm_subd_saved PASS_REGULAR_EXPRESSION
    "Imported subd\\.3dm \\(\\.3dm version 80, MitCad test file\\): 0 bodies.*Form blob: 8 vertices, 6 faces, 2 creased edges, 1 corners, closed.*Objects taken: SubD 1.*Warning: the Form of the object \"blob\" on the layer Solids: a vertex of the SubD on no face was left out.*Checks: 3 of 3 pass")
  # The imported Form is an editable Form: its cage as the file's, a vertex
  # moved with form.move, the body rebuilt.
  add_test(NAME cli.import_3dm_subd_edit
    COMMAND mitcad-cli run "${scripts}/import_3dm_subd_form.json" --open "${dir_3dm}/subd.mitcad")
  set_tests_properties(cli.import_3dm_subd_edit PROPERTIES FIXTURES_REQUIRED cli_3dm_subd_saved)
  # Blocks of the review mitcad#1838: a block member on a switched-off
  # layer is left out (once, though the block is placed twice), so the
  # file's two B-reps are one taken and one left out; a block placed once
  # at scale 2 is copied in place, its 1000 mm3 box 8000 mm3 in the report.
  add_test(NAME cli.3dm_file_block_hidden_layer
    COMMAND mitcad-cli import-3dm --write-test "${dir_3dm}/block-hidden-layer.3dm" --case block-hidden-layer)
  set_tests_properties(cli.3dm_file_block_hidden_layer PROPERTIES FIXTURES_SETUP cli_3dm_block_hidden_layer)
  add_test(NAME cli.import_3dm_block_hidden_layer
    COMMAND mitcad-cli import-3dm "${dir_3dm}/block-hidden-layer.3dm" --check)
  set_tests_properties(cli.import_3dm_block_hidden_layer PROPERTIES FIXTURES_REQUIRED cli_3dm_block_hidden_layer
    PASS_REGULAR_EXPRESSION
    "Imported block-hidden-layer\\.3dm \\(\\.3dm version 70, MitCad test file\\): 1 bodies \\(1 solids, 0 meshes. 1 valid\\), 1 components.*Component Bracket: 1 bodies, 2 occurrences.*Objects taken: B-rep 1, block instance 2\n.*Left out: 1 B-rep \\(hidden in the file\\).*Volume of the solids: 1000\\.0 mm3.*Checks: 3 of 3 pass")
  add_test(NAME cli.3dm_file_block_scaled
    COMMAND mitcad-cli import-3dm --write-test "${dir_3dm}/block-scaled.3dm" --case block-scaled)
  set_tests_properties(cli.3dm_file_block_scaled PROPERTIES FIXTURES_SETUP cli_3dm_block_scaled)
  add_test(NAME cli.import_3dm_block_scaled
    COMMAND mitcad-cli import-3dm "${dir_3dm}/block-scaled.3dm" --check)
  set_tests_properties(cli.import_3dm_block_scaled PROPERTIES FIXTURES_REQUIRED cli_3dm_block_scaled
    PASS_REGULAR_EXPRESSION
    "Imported block-scaled\\.3dm \\(\\.3dm version 70, MitCad test file\\): 1 bodies \\(1 solids, 0 meshes. 1 valid\\), 0 components.*Objects taken: B-rep 1, block instance 1\n.*Volume of the solids: 8000\\.0 mm3.*Checks: 3 of 3 pass")
  add_test(NAME 3dm.corpus
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DRUNNER=$<TARGET_FILE:mitcad_run_parallel>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/3dm-corpus"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/3dm-corpus.cmake")
  set_tests_properties(3dm.corpus PROPERTIES SKIP_REGULAR_EXPRESSION "3dm corpus: skipped")
  # The public-domain glTF sample (mitcad#1826, core/gltf/samples, CC0)
  # through OCCT: a stand of two mesh bodies as a component turned Z up and
  # a marker of the design, metres as millimetres.
  add_test(NAME cli.import_gltf COMMAND mitcad-cli run "${scripts}/gltf_sample.json")
  set_tests_properties(cli.import_gltf PROPERTIES WORKING_DIRECTORY "${PROJECT_SOURCE_DIR}/core/gltf/samples")
  # Real, openly licensed glTF files listed under MITCAD_GLTF_CORPUS
  # (gltf-corpus.cmake), each checked by its script of facts read from the
  # file: skipped without it.
  add_test(NAME gltf.corpus
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/gltf-corpus"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/gltf-corpus.cmake")
  set_tests_properties(gltf.corpus PROPERTIES SKIP_REGULAR_EXPRESSION "gltf corpus: skipped")
  # The .serp import (mitcad#1870) through OCCT: the test file of
  # serp-test-file (B-reps OCCT wrote in its binary format: a box, a
  # B-spline surface, a block placed twice; a mesh, a hidden object, a
  # text and a point cloud, layout and history record left out; in
  # centimetres) imported with import_file and checked by
  # tests/serp_sample.json; the same file as a newer format version is
  # refused in words. Real files listed under MITCAD_SERP_CORPUS
  # (serp-corpus.cmake): skipped without it.
  set(dir_serp "${CMAKE_CURRENT_BINARY_DIR}/serp")
  file(MAKE_DIRECTORY "${dir_serp}")
  add_test(NAME cli.serp_file COMMAND mitcad-cli serp-test-file "${dir_serp}/sample.serp")
  set_tests_properties(cli.serp_file PROPERTIES FIXTURES_SETUP cli_serp)
  add_test(NAME cli.import_serp COMMAND mitcad-cli run "${scripts}/serp_sample.json")
  set_tests_properties(cli.import_serp PROPERTIES FIXTURES_REQUIRED cli_serp WORKING_DIRECTORY "${dir_serp}")
  add_test(NAME cli.serp_file_newer
    COMMAND mitcad-cli serp-test-file "${dir_serp}/newer.serp" --case newer)
  set_tests_properties(cli.serp_file_newer PROPERTIES FIXTURES_SETUP cli_serp_newer)
  add_test(NAME cli.import_serp_newer COMMAND mitcad-cli import "${dir_serp}/newer.serp")
  set_tests_properties(cli.import_serp_newer PROPERTIES FIXTURES_REQUIRED cli_serp_newer
    PASS_REGULAR_EXPRESSION "newer\\.serp: the file was made by a newer version of its program")
  add_test(NAME serp.corpus
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/serp-corpus"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/serp-corpus.cmake")
  set_tests_properties(serp.corpus PROPERTIES SKIP_REGULAR_EXPRESSION "serp corpus: skipped")
  # Plane surfaces in the ground's plane (mitcad#1738): the test writer's
  # three plane surfaces drawn facing up at z 0, each in another of the
  # file's forms, come in facing up and render lit from above, not black
  # (the ground a hair under the lowest bodies). Needs Python (its PNG
  # reader is tools/libraries'); the render is skipped without a worker.
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.render_3dm_plane_surfaces
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/render-3dm-sheets-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>" --worker "$<TARGET_FILE:mitcad-render>"
              --libraries "${PROJECT_SOURCE_DIR}/tools/libraries"
              --work "${CMAKE_CURRENT_BINARY_DIR}/render-3dm-plane-surfaces")
    set_tests_properties(cli.render_3dm_plane_surfaces PROPERTIES TIMEOUT 120
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1" SKIP_REGULAR_EXPRESSION "3dm plane surfaces: skipped")
  endif()

  # FreeCAD .FCStd import: a small document made by the test (B-rep shapes
  # from mitcad-geomtool), imported against a reference, saved and opened.
  add_test(NAME cli.import_fcstd
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DGEOMTOOL=$<TARGET_FILE:mitcad-geomtool>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fcstd" -P "${CMAKE_CURRENT_SOURCE_DIR}/fcstd-test.cmake")
  # FreeCAD documents under MITCAD_FCSTD_CORPUS (the reference models of
  # tools/freecad-export with their dumps, FreeCAD's examples): every file
  # imports, and those with a dump match it; skipped without the corpus.
  # The files are checked several at once (mitcad_run_parallel, mitcad#70).
  add_test(NAME freecad.corpus
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DRUNNER=$<TARGET_FILE:mitcad_run_parallel>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fcstd-corpus" -P "${CMAKE_CURRENT_SOURCE_DIR}/fcstd-corpus.cmake")
  set_tests_properties(freecad.corpus PROPERTIES SKIP_REGULAR_EXPRESSION "FreeCAD corpus: skipped")
  # Single FreeCAD documents, found by their content ids under the folders
  # of MITCAD_FCSTD_CORPUS and the folders beside them (reported ones):
  # no fallback, the Body's volume as FreeCAD's within 1e-6 relative
  # (mitcad#997) and the outcomes of the objects a fault was reported on
  # (mitcad#1195); skipped without them.
  add_test(NAME freecad.corpus_designs
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fcstd-designs" -P "${CMAKE_CURRENT_SOURCE_DIR}/fcstd-designs.cmake")
  set_tests_properties(freecad.corpus_designs PROPERTIES SKIP_REGULAR_EXPRESSION "FreeCAD designs: skipped")
  # FreeCAD documents reported with import faults, found by their content
  # ids under MITCAD_FCSTD_CORPUS and its `reported` folders: the objects
  # each fault was about come in as the report expects (mitcad#998);
  # skipped without the files.
  add_test(NAME freecad.reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fcstd-reported" -P "${CMAKE_CURRENT_SOURCE_DIR}/fcstd-reported.cmake")
  set_tests_properties(freecad.reported PROPERTIES SKIP_REGULAR_EXPRESSION "reported FreeCAD files: skipped")

  # Designs saved by earlier versions under MITCAD_DESIGN_CORPUS (project
  # folders): every one opens with no sketch failing (mitcad#249); skipped
  # without the corpus.
  add_test(NAME designs.corpus
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" -P "${CMAKE_CURRENT_SOURCE_DIR}/designs-corpus.cmake")
  set_tests_properties(designs.corpus PROPERTIES SKIP_REGULAR_EXPRESSION "design corpus: skipped")

  # .solidcraft designs with their history (mitcad#450): the test designs
  # written by hand for the import, checked against the values worked out
  # for them; and the designs under MITCAD_SOLIDCRAFT_CORPUS, checked against
  # their expected values where they have them (skipped without the corpus).
  add_test(NAME cli.import_solidcraft
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DDESIGNS=${CMAKE_SOURCE_DIR}/core/solidcraft/tests/designs"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/solidcraft" -P "${CMAKE_CURRENT_SOURCE_DIR}/solidcraft-test.cmake")
  add_test(NAME solidcraft.corpus
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/solidcraft-corpus"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/solidcraft-corpus.cmake")
  set_tests_properties(solidcraft.corpus PROPERTIES SKIP_REGULAR_EXPRESSION "SolidCraft corpus: skipped")

  # Single .f3d designs checked item by item (mitcad#311; one row file each
  # in f3d-designs/, read when the test runs, mitcad#4252), found by their
  # content ids under MITCAD_F3D_CORPUS and MITCAD_F3D_BACKUP and the
  # `-reported` folders beside them (mitcad#1175): the items
  # named come in parametric, none after a retry on the file's exact state,
  # and reading the file and applying its appearances take less time than
  # the replay, and a design with a time limit (seconds in a release build,
  # three times that in a debug build) opens within it (mitcad#642);
  # skipped without the designs. The designs run at once, each in a child
  # process (mitcad#832); the imports try an item from its own start, the
  # first route, SLOWER times as long too (--own-start-time-scale,
  # mitcad#847), so that a debug build's item started beside the rest of
  # the corpus step does not run out of that time (a debug build's path
  # pattern of b832916a takes 18 s by itself, the route 30 s).
  if(CMAKE_BUILD_TYPE STREQUAL "Debug")
    set(f3d_designs_slower 3)
  else()
    set(f3d_designs_slower 1)
  endif()
  # The designs at once again (RUNNER, mitcad#874): in 0.32.0-rc2 a thread's
  # sizing offset ran past its 2 s on the wall clock beside the others, the
  # thread took the tube's route and a rounding along it (db73863f's
  # Fillet4) ran out of its item time. The import's time limits are on a
  # clock that leaves the load out now, and a definition cut short at its
  # share goes on on its worker for the second round.
  # In parts (mitcad#4782), as a sharper alarm, not a looser one: one test
  # of all the designs grew from 240-360 s to 1300-1500 s under a check's
  # load (61 designs, 2206 s of children) and a slowed design hid among the
  # others until the whole test hit its 1500 s timeout. The designs are
  # dealt into F3D_DESIGN_PARTS ctests, f3d.corpus_designs.1 to .16, of about
  # the same time by their rows' known-good `check time:` (f3d_design_deal
  # in f3d-design-rows.cmake; each part's run deals them alike and checks
  # its own), which the test runner spreads over the nodes and slots. Each
  # part's TIMEOUT comes from its own designs' known-good times
  # (f3d_design_part_timeout: its longest design or half their sum,
  # whichever is longer, half as much more and 60 s, mitcad#5073), every
  # one far under the former 1500 s, so a design that gets slower fails its
  # own part, which ends itself just before it and names its designs. The row
  # files and the corpus folders' lab queues are read here for that, and a
  # row file or a lab queue added or changed configures again.
  # Sixteen parts, and the designs over about 60 s in none of them
  # (mitcad#6060): the eight parts took 166 to 346 s, each held by one to
  # three such designs. Those (their rows' `own test:`) are the ctests
  # f3d.slow_designs.<id> (ctests/f3d-slow-designs.cmake), run twice a day;
  # the other 70 add up to 1108 s of children, 97 s at most in a part one
  # after another, the longest 54 s.
  include("${CMAKE_CURRENT_SOURCE_DIR}/f3d-design-rows.cmake")
  file(GLOB f3d_design_row_files CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/f3d-designs/*.txt")
  set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS ${f3d_design_row_files})
  f3d_design_folders(f3d_design_folders_found)
  foreach(f3d_folder IN LISTS f3d_design_folders_found)
    if(EXISTS "${f3d_folder}/lab-queue.txt")
      set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${f3d_folder}/lab-queue.txt")
    endif()
  endforeach()
  f3d_design_rows_read("${CMAKE_CURRENT_SOURCE_DIR}/f3d-designs")
  set(F3D_DESIGN_PARTS 16)
  # The lab-queued designs (never checked) are left out of the deal, as each
  # part's run leaves them out (f3d_design_deal).
  f3d_design_deal(${F3D_DESIGN_PARTS} ${f3d_designs})
  foreach(f3d_part RANGE 1 ${F3D_DESIGN_PARTS})
    add_test(NAME f3d.corpus_designs.${f3d_part}
      COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-designs"
              "-DSLOWER=${f3d_designs_slower}" "-DRUNNER=$<TARGET_FILE:mitcad_run_parallel>"
              "-DPART=${f3d_part}" "-DPARTS=${F3D_DESIGN_PARTS}" "-DTIMEOUT=${f3d_part_${f3d_part}_timeout}"
              -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-designs.cmake")
    # Its designs' count for the test runner (mitcad#4837): it plans the
    # part's children by the designs' history only once that history has
    # every one of them, not by the few a part cut short by its timeout
    # recorded (one design's history planned one child at a time).
    # And its designs' ids (mitcad#4852): the runner plans the part by
    # exactly those designs, each by its newest run in whichever part ran
    # it, so a new deal plans at once and not by the part's previous one.
    list(LENGTH f3d_part_${f3d_part} f3d_part_count)
    set(f3d_part_ids "")
    foreach(f3d_part_design IN LISTS f3d_part_${f3d_part})
      string(REGEX REPLACE "\\|.*" "" f3d_part_id "${f3d_part_design}")
      list(APPEND f3d_part_ids "${f3d_part_id}")
    endforeach()
    list(JOIN f3d_part_ids "," f3d_part_keys)
    set_tests_properties(f3d.corpus_designs.${f3d_part} PROPERTIES SKIP_REGULAR_EXPRESSION "f3d designs: skipped"
      TIMEOUT ${f3d_part_${f3d_part}_timeout}
      ENVIRONMENT "MITCAD_CORPUS_COUNT=${f3d_part_count};MITCAD_CORPUS_KEYS=${f3d_part_keys}")
  endforeach()

  # .f3d designs driven by their user parameters (mitcad#641), found by
  # their content ids likewise: imported, their parameters changed and
  # recomputed, every feature without an error and each body's bounding box
  # as the parameters derive it (or the reference export of the change);
  # skipped without the designs.
  add_test(NAME f3d.corpus_parameters
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-parameters"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-parameters.cmake")
  set_tests_properties(f3d.corpus_parameters PROPERTIES SKIP_REGULAR_EXPRESSION "f3d parameters: skipped")

  # The reference sheet-metal hems of every form (mitcad#1378), found by
  # their content ids in MITCAD_F3D_MODELS: each hem parametric and
  # verified against the file's history; skipped without the designs.
  add_test(NAME f3d.reference_hems
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-hems-test.cmake")
  set_tests_properties(f3d.reference_hems PROPERTIES SKIP_REGULAR_EXPRESSION "reference hems: skipped")

  # An inserted design moved by a joint on a part inside it (mitcad#1892),
  # found by its content id in MITCAD_F3D_BACKUP with its reference folder:
  # the inserted design lands where the file places it, not where the path
  # to one of its parts does; skipped without the design.
  add_test(NAME f3d.placed_inside
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-placed-inside"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-placed-inside-test.cmake")
  set_tests_properties(f3d.placed_inside PROPERTIES SKIP_REGULAR_EXPRESSION "f3d placed inside: skipped")

  # Recompute speed (P10): a generated model with the joins, patterns and
  # fillets that slowed down imported designs, saved, then opened with the
  # time of each feature reported (ctest -V, or Testing/Temporary/
  # LastTest.log). The time limit is about ten times the usual time (0.5 s
  # in a release build, 3.3 s in a Linux debug build), so only a large
  # slowdown fails: before T1d's patterns the model took 6.6 s in release.
  set(perf "${CMAKE_CURRENT_BINARY_DIR}/perf")
  file(MAKE_DIRECTORY "${perf}")
  add_test(NAME cli.perf_model COMMAND mitcad-cli run "${scripts}/perf_model.json" --save "${perf}/perf_model.mitcad")
  set_tests_properties(cli.perf_model PROPERTIES FIXTURES_SETUP cli_perf)
  if(CMAKE_BUILD_TYPE STREQUAL "Debug")
    set(perf_limit 30)
    set(perf_join_limit 15)
    set(perf_holes_limit 10)
  else()
    set(perf_limit 5)
    set(perf_join_limit 5)
    set(perf_holes_limit 8)
  endif()
  add_test(NAME cli.perf_recompute COMMAND mitcad-cli info "${perf}/perf_model.mitcad" --timings)
  # The timed tests run alone (RUN_SERIAL), also under ctest -j.
  set_tests_properties(cli.perf_recompute PROPERTIES FIXTURES_REQUIRED cli_perf TIMEOUT ${perf_limit}
    RUN_SERIAL TRUE
    PASS_REGULAR_EXPRESSION "F12 Fillet2 \\(fillet\\): ok.*Recompute: 12 features in [0-9.]+ ms")
  # Joins near bodies they do not touch (T0d): a 90-copy pattern of pins on
  # a ring inside eight tubes, every pin within the tubes' boxes. The limit
  # is two to three times the usual time (5.9 s in a Linux debug build, 2 s
  # with the Windows build's RelWithDebInfo, 0.7 s in a Linux release
  # build); before T0d the model took 29.6 s in debug, 3.1 s in release.
  add_test(NAME cli.perf_join_model COMMAND mitcad-cli run "${scripts}/perf_join_pattern.json"
                                            --save "${perf}/perf_join.mitcad")
  set_tests_properties(cli.perf_join_model PROPERTIES FIXTURES_SETUP cli_perf_join)
  add_test(NAME cli.perf_join_recompute COMMAND mitcad-cli info "${perf}/perf_join.mitcad" --timings)
  set_tests_properties(cli.perf_join_recompute PROPERTIES FIXTURES_REQUIRED cli_perf_join
    TIMEOUT ${perf_join_limit} RUN_SERIAL TRUE
    PASS_REGULAR_EXPRESSION "F17 CircularPattern2 \\(circular_pattern\\): ok.*Recompute: 17 features in [0-9.]+ ms")

  # Perforated plates (mitcad#72): a 35 x 35 hole pattern, then cuts and a
  # join next to the holes. 2 s in a release build (6 s before mitcad#72),
  # 3 s in a Linux debug build; the limit is about three times the usual
  # time.
  add_test(NAME cli.perf_holes_model COMMAND mitcad-cli run "${scripts}/perf_holes.json"
                                             --save "${perf}/perf_holes.mitcad")
  set_tests_properties(cli.perf_holes_model PROPERTIES FIXTURES_SETUP cli_perf_holes)
  add_test(NAME cli.perf_holes_recompute COMMAND mitcad-cli info "${perf}/perf_holes.mitcad" --timings)
  set_tests_properties(cli.perf_holes_recompute PROPERTIES FIXTURES_REQUIRED cli_perf_holes
    TIMEOUT ${perf_holes_limit} RUN_SERIAL TRUE
    PASS_REGULAR_EXPRESSION "F11 Extrude5 \\(extrude\\): ok.*Recompute: 11 features in [0-9.]+ ms")
  # Their display meshing (mitcad#884): the body meshed twice by the view's
  # final tier (planes through Delabella, checked), every face triangulated
  # and no plane made again by the default insertion, which takes minutes
  # on the two planes of 1,187 holes. 5 s in a Linux release build with the
  # open (each meshing 1.3 s, 2.7 s before OCCT port patches 1080 and
  # 1081); the limit only catches a plane gone to the default insertion or
  # a large slowdown.
  if(CMAKE_BUILD_TYPE STREQUAL "Debug")
    set(perf_holes_mesh_limit 120)
  else()
    set(perf_holes_mesh_limit 30)
  endif()
  add_test(NAME cli.perf_holes_mesh COMMAND mitcad-cli mesh-compare "${perf}/perf_holes.mitcad" --a checked
                                            --b checked)
  # No plane redone: the five square notch walls, whose corners are
  # cocircular, failed in Delabella where long double has 53 bits (MSVC,
  # ARM) until OCCT port patch 1082 (mitcad#1919).
  set_tests_properties(cli.perf_holes_mesh PROPERTIES FIXTURES_REQUIRED cli_perf_holes
    TIMEOUT ${perf_holes_mesh_limit} RUN_SERIAL TRUE
    PASS_REGULAR_EXPRESSION "1 bodies, 1257 faces \\(42 planes\\), without a triangulation a 0 b 0..*planes redone a 0 b 0 \\(a checked, b checked\\)")
  if(WIN32)
    set_property(TEST cli.perf_holes_mesh APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()

  # Sketches with many patterned circles (mitcad#670): one circle and a
  # 10 x 10 rectangular sketch pattern of it, a full solve and drag steps,
  # each step's time printed (run --timings; ctest -V). The _5 and _20
  # scripts are the same at 25 and 400 circles, for measurements, as is
  # tools/ui-sketch-pattern-speed-test.sh in the application. In mitcad#670
  # the script took about 1 s in a Linux release build and 1.5 s in a Linux
  # debug build; the limit only catches a large slowdown.
  add_test(NAME cli.perf_sketch_pattern COMMAND mitcad-cli run "${scripts}/perf_sketch_pattern_10.json" --timings)
  set_tests_properties(cli.perf_sketch_pattern PROPERTIES TIMEOUT 20 RUN_SERIAL TRUE
    PASS_REGULAR_EXPRESSION "Timing steps\\[16\\] sketch\\.drag: [0-9.]+ ms.*F1 Sketch1 \\(sketch\\): ok")
  # The same at 20 x 20, 400 circles (mitcad#677): the solver's cost grows
  # about linearly with the copies since each copy is bound to its
  # neighbour. The sketch query of step 18 (a solve and the analysis of the
  # whole sketch) took 650 ms in a Linux release build with every copy
  # bound to the original and takes about 5 ms now: it must stay under
  # 100 ms. The drag steps also find the sketch's regions (about 0.75 s of
  # each step in mitcad#677, mitcad#678); the time limit only catches a
  # large slowdown.
  add_test(NAME cli.perf_sketch_pattern_20 COMMAND mitcad-cli run "${scripts}/perf_sketch_pattern_20.json" --timings)
  set_tests_properties(cli.perf_sketch_pattern_20 PROPERTIES TIMEOUT 120 RUN_SERIAL TRUE
    PASS_REGULAR_EXPRESSION "Timing steps\\[18\\] expect sketch: [0-9]?[0-9]\\.[0-9]+ ms.*F1 Sketch1 \\(sketch\\): ok")
  # The timed tests above keep the processors to themselves, not the build
  # tree (mitcad#2953): with the label "timing" the test runner runs each
  # alone on its own host, a cluster node below the sensitive load or this
  # machine, instead of alone across every host of the run; plain ctest -j
  # keeps their RUN_SERIAL.
  set_property(TEST cli.perf_recompute cli.perf_join_recompute cli.perf_holes_recompute
    cli.perf_holes_mesh cli.perf_sketch_pattern cli.perf_sketch_pattern_20
    APPEND PROPERTY LABELS timing)

  # The result store (P7d): the perf model opened with an empty store fills
  # it (every result the store takes, however quick), opened again takes
  # them from it with the same bodies (the four sketches are evaluated), and
  # a copy with its last fillet edited evaluates only that after them.
  set(store "${perf}/store")
  set(volume "Body1 \\(F2\\.b0\\): volume 80967\\.896 mm3")
  add_test(NAME cli.store_clean COMMAND "${CMAKE_COMMAND}" -E rm -rf "${store}")
  set_tests_properties(cli.store_clean PROPERTIES FIXTURES_SETUP cli_store_clean)
  add_test(NAME cli.store_fill COMMAND mitcad-cli info "${perf}/perf_model.mitcad"
                                       --result-store "${store}" --persist-min-ms 0)
  set_tests_properties(cli.store_fill PROPERTIES FIXTURES_REQUIRED "cli_perf;cli_store_clean"
    FIXTURES_SETUP cli_store
    PASS_REGULAR_EXPRESSION "restored from store: 0, evaluated: 12. stored: 8 .*${volume}")
  add_test(NAME cli.store_hit COMMAND mitcad-cli info "${perf}/perf_model.mitcad"
                                      --result-store "${store}" --persist-min-ms 0)
  set_tests_properties(cli.store_hit PROPERTIES FIXTURES_REQUIRED cli_store
    PASS_REGULAR_EXPRESSION "restored from store: 8, evaluated: 4. stored: 0 .*F12 Fillet2 \\(fillet\\): ok.*${volume}")
  add_test(NAME cli.store_edit_file COMMAND mitcad-cli run "${scripts}/store_edit.json"
                                            --open "${perf}/perf_model.mitcad" --save "${perf}/perf_edit.mitcad")
  set_tests_properties(cli.store_edit_file PROPERTIES FIXTURES_REQUIRED cli_perf FIXTURES_SETUP cli_store_edited)
  add_test(NAME cli.store_edit COMMAND mitcad-cli info "${perf}/perf_edit.mitcad"
                                       --result-store "${store}" --persist-min-ms 0)
  set_tests_properties(cli.store_edit PROPERTIES FIXTURES_REQUIRED "cli_store;cli_store_edited"
    PASS_REGULAR_EXPRESSION "restored from store: 7, evaluated: 5. stored: 1 .*F12 Fillet2 \\(fillet\\): ok")
  # The caches' diagnostics (the cache query): where the results came from,
  # the process's memory and the store's files.
  add_test(NAME cli.store_diagnostics COMMAND mitcad-cli info "${perf}/perf_model.mitcad"
                                              --result-store "${store}" --diagnostics)
  set_tests_properties(cli.store_diagnostics PROPERTIES FIXTURES_REQUIRED cli_store
    PASS_REGULAR_EXPRESSION
    "Cache: {\"last_recompute\":{\"cached\":0,.*\"restored\":8,\"restored_packed\":[0-9]+},\"memory\":{.*\"process\":{\"heap\":[0-9]+,\"peak_resident\":[0-9]+,\"resident\":[1-9][0-9]*},\"store\":{.*\"disk\":{.*\"by_type\":\\[{.*\"type\":\"(rectangular|circular)_pattern\"")

  # Small UI gaps (P9): a full round and a chamfer as wide as a rib build at
  # their size; a dome on a boss built 0.1 % smaller is information; a plane
  # at 90 radians warns.
  add_test(NAME cli.p9_warnings COMMAND mitcad-cli run "${scripts}/p9_warnings.json")

  # A block's end rounded to a half round in one fillet keeps its top and
  # bottom named, as in two fillets (mitcad#821).
  add_test(NAME cli.fillet_meeting_roundings COMMAND mitcad-cli run "${scripts}/fillet_meeting_roundings.json")

  # Lofts with end conditions and rails (P2): analytic volumes, rails, and
  # a conditioned loft following an edit of the face it starts from.
  add_test(NAME cli.p2_loft_conditions COMMAND mitcad-cli run "${scripts}/p2_loft_conditions.json")

  # Decimal commas in values and expressions (mitcad#2): the same volumes
  # as with points, and expressions kept with points.
  add_test(NAME cli.decimal_commas COMMAND mitcad-cli run "${scripts}/decimal_commas.json")

  # The final render from the command line (mitcad#48): a design rendered by
  # the render worker in every format.
  # With the render prefix's devices (cmake/Render.cmake), which the
  # worker's --list-devices names as its GPU types (mitcad#5527).
  get_property(mitcad_cli_cycles_devices GLOBAL PROPERTY MITCAD_CYCLES_DEVICES)
  string(REPLACE ";" "," mitcad_cli_cycles_devices "${mitcad_cli_cycles_devices}")
  add_test(NAME cli.render
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DWORKER=$<TARGET_FILE:mitcad-render>"
            "-DSCRIPT=${scripts}/render_scene.json" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/render"
            "-DDEVICES=${mitcad_cli_cycles_devices}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/render-test.cmake")
  # Seconds normally; a hung GPU fails it in two minutes (mitcad#146).
  set_tests_properties(cli.render PROPERTIES TIMEOUT 120)
  # Texture map sets in the final render (mitcad#314): maps that change the
  # image, a missing one and one that is no image left out.
  add_test(NAME cli.render_texture_maps
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DWORKER=$<TARGET_FILE:mitcad-render>"
            "-DSCRIPT=${scripts}/render_texture_maps.json" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/render-texture-maps"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/render-texture-maps-test.cmake")
  set_tests_properties(cli.render_texture_maps PROPERTIES TIMEOUT 120)

  # Joints between occurrences (mitcad#55): joints placed on the geometry
  # kernel's faces and edges, saved and opened again.
  set(joints "${CMAKE_CURRENT_BINARY_DIR}/joints")
  file(MAKE_DIRECTORY "${joints}")
  add_test(NAME cli.joints COMMAND mitcad-cli run "${scripts}/joints.json" --save "${joints}/joints.mitcad")
  set_tests_properties(cli.joints PROPERTIES FIXTURES_SETUP cli_joints)
  add_test(NAME cli.joints_info COMMAND mitcad-cli info "${joints}/joints.mitcad")
  set_tests_properties(cli.joints_info PROPERTIES FIXTURES_REQUIRED cli_joints PASS_REGULAR_EXPRESSION
    "F6 Joint1 \\(joint\\): ok.*F7 Joint2 \\(joint\\): ok")
  # A new joint's moving side where its origins meet at the offset, a new
  # offset that moves it and a drag kept although a move in the timeline
  # places it (mitcad#1745, a reported roller assembly reduced).
  add_test(NAME cli.joint_start COMMAND mitcad-cli run "${scripts}/joint_start.json")

  # Motion studies and contact sets (mitcad#454): a study played and a
  # slider stopped at a wall by a contact set on the kernel's bodies, saved
  # and opened again.
  set(motion_contact "${CMAKE_CURRENT_BINARY_DIR}/motion-contact")
  file(MAKE_DIRECTORY "${motion_contact}")
  add_test(NAME cli.motion_contact COMMAND mitcad-cli run "${scripts}/motion_contact.json"
           --save "${motion_contact}/motion_contact.mitcad")
  set_tests_properties(cli.motion_contact PROPERTIES FIXTURES_SETUP cli_motion_contact)
  add_test(NAME cli.motion_contact_info COMMAND mitcad-cli info "${motion_contact}/motion_contact.mitcad")
  set_tests_properties(cli.motion_contact_info PROPERTIES FIXTURES_REQUIRED cli_motion_contact
    PASS_REGULAR_EXPRESSION "F7 Joint1 \\(joint\\): ok")

  # Motion links (mitcad#466): a rack and pinion sized by the pinion's round
  # face, driven from either side, saved and opened again.
  set(motion_links "${CMAKE_CURRENT_BINARY_DIR}/motion-links")
  file(MAKE_DIRECTORY "${motion_links}")
  add_test(NAME cli.motion_links COMMAND mitcad-cli run "${scripts}/motion_links.json"
           --save "${motion_links}/motion_links.mitcad")
  set_tests_properties(cli.motion_links PROPERTIES FIXTURES_SETUP cli_motion_links)
  add_test(NAME cli.motion_links_info COMMAND mitcad-cli info "${motion_links}/motion_links.mitcad")
  set_tests_properties(cli.motion_links_info PROPERTIES FIXTURES_REQUIRED cli_motion_links
    PASS_REGULAR_EXPRESSION "F9 MotionLink1 \\(motion_link\\): ok")

  # Emboss (mitcad#458): a rectangle and a text wrapped onto a rod, raised
  # and sunk, a square on its end face, with analytic volumes.
  add_test(NAME cli.emboss COMMAND mitcad-cli run "${scripts}/emboss.json")
  # Emboss by projection (mitcad#1091): a square and a text projected onto
  # a ball, a square onto a B-spline face and one partly off it, a square
  # along a direction onto a box's top.
  add_test(NAME cli.emboss_projection COMMAND mitcad-cli run "${scripts}/emboss_projection.json")

  # Boundary Fill (mitcad#457): the cells of overlapping boxes as new
  # bodies, a cell of two solids cut from and joined to a plate, saved and
  # opened again.
  set(boundary_fill "${CMAKE_CURRENT_BINARY_DIR}/boundary-fill")
  file(MAKE_DIRECTORY "${boundary_fill}")
  add_test(NAME cli.boundary_fill COMMAND mitcad-cli run "${scripts}/boundary_fill.json"
           --save "${boundary_fill}/boundary_fill.mitcad")
  set_tests_properties(cli.boundary_fill PROPERTIES FIXTURES_SETUP cli_boundary_fill)
  add_test(NAME cli.boundary_fill_info COMMAND mitcad-cli info "${boundary_fill}/boundary_fill.mitcad")
  set_tests_properties(cli.boundary_fill_info PROPERTIES FIXTURES_REQUIRED cli_boundary_fill
    PASS_REGULAR_EXPRESSION "F3 BoundaryFill1 \\(boundary_fill\\): ok.*F7 BoundaryFill2 \\(boundary_fill\\): ok")

  # Assembly constraints (mitcad#148): a pin inserted into a hole, on its
  # axis with the depth free and dragged along it, conflicting rows named,
  # saved and opened again.
  set(constraints "${CMAKE_CURRENT_BINARY_DIR}/constraints")
  file(MAKE_DIRECTORY "${constraints}")
  add_test(NAME cli.constraints COMMAND mitcad-cli run "${scripts}/constraints.json"
           --save "${constraints}/constraints.mitcad")
  set_tests_properties(cli.constraints PROPERTIES FIXTURES_SETUP cli_constraints)
  add_test(NAME cli.constraints_info COMMAND mitcad-cli info "${constraints}/constraints.mitcad")
  set_tests_properties(cli.constraints_info PROPERTIES FIXTURES_REQUIRED cli_constraints
    PASS_REGULAR_EXPRESSION "F6 Constraint2 \\(constraint_set\\): ok.*F8 Constraint3 \\(constraint_set\\): ok")

  # Component libraries (mitcad#64, mitcad#63): a small fastener library
  # made by the generator, fetched, its parts inserted, compared and
  # updated; needs git and Python. The generator makes three parts at the
  # same time (mitcad#7010; PROCESSORS books their cores).
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(GIT_FOUND AND Python3_Interpreter_FOUND)
    add_test(NAME cli.library
      COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DGIT=${GIT_EXECUTABLE}"
              "-DPYTHON=${Python3_EXECUTABLE}"
              "-DGENERATOR=${PROJECT_SOURCE_DIR}/tools/libraries/make-fastener-library.py"
              "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/library" -P "${CMAKE_CURRENT_SOURCE_DIR}/library-test.cmake")
    set_tests_properties(cli.library PROPERTIES PROCESSORS 3)
    # Mitcad's profile library (mitcad#375): the generator on synthetic
    # sections, a bracket and a panel made in the test; the library checked,
    # fetched, searched and its connectors fitted to junctions.
    add_test(NAME cli.profile-library
      COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DGIT=${GIT_EXECUTABLE}"
              "-DPYTHON=${Python3_EXECUTABLE}"
              "-DGENERATOR=${PROJECT_SOURCE_DIR}/tools/libraries/make-profile-library.py"
              "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/profile-library"
              -P "${CMAKE_CURRENT_SOURCE_DIR}/profile-library-test.cmake")
    # The timber parts (mitcad#478): the generator on the test's timber
    # group files (boards, a sheet, wood fasteners, a bracket, a hanger, a
    # post base); their manifest fields, designs and pickers.
    add_test(NAME cli.timber-library
      COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DGIT=${GIT_EXECUTABLE}"
              "-DPYTHON=${Python3_EXECUTABLE}"
              "-DGENERATOR=${PROJECT_SOURCE_DIR}/tools/libraries/make-profile-library.py"
              "-DGROUPS=${CMAKE_CURRENT_SOURCE_DIR}/tests/timber-groups"
              "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/timber-library"
              -P "${CMAKE_CURRENT_SOURCE_DIR}/timber-library-test.cmake")
    # The fasteners' rendered previews (mitcad#526): a socket screw and a
    # wood screw in the generators' studio, their size, coverage and
    # finish's colours; kept when unchanged; drawn without a render worker.
    # Skipped where the worker cannot render.
    add_test(NAME cli.library-previews
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/library-previews-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>" --worker "$<TARGET_FILE:mitcad-render>"
              --libraries "${PROJECT_SOURCE_DIR}/tools/libraries"
              --work "${CMAKE_CURRENT_BINARY_DIR}/library-previews")
    set_tests_properties(cli.library-previews PROPERTIES TIMEOUT 600
      SKIP_REGULAR_EXPRESSION "library previews: skipped")
    # A library version is tagged once (mitcad#1372): each generator with
    # --commit refuses a --version whose tag its --out repository already
    # has, naming the tag, before it makes anything; tools/libraries'
    # library_tags.py on a throwaway repository of the build tree.
    add_test(NAME cli.library-tags
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/library-tags-test.py"
              --libraries "${PROJECT_SOURCE_DIR}/tools/libraries" --git "${GIT_EXECUTABLE}"
              --work "${CMAKE_CURRENT_BINARY_DIR}/library-tags")
    set_tests_properties(cli.library-tags PROPERTIES ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
    # Library designs of several parts (mitcad#2909): a case of two bodies
    # added with `library add --part`, checked, fetched and inserted as a
    # component per part, the parts list's two rows; needs git.
    add_test(NAME cli.library-parts
      COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DGIT=${GIT_EXECUTABLE}"
              "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/library-parts"
              -P "${CMAKE_CURRENT_SOURCE_DIR}/library-parts-test.cmake")
  endif()
  # The fastener generator's dimension tables (mitcad#900): sizes, pitches,
  # length series, each standard's rows and the earlier versions' rows;
  # needs only Python.
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.fastener-tables
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fastener-tables-test.py"
              --libraries "${PROJECT_SOURCE_DIR}/tools/libraries")
    # The parts cut to length (mitcad#1950): the profile generator's length
    # option and stock rows for every part of the group files with
    # build.length; needs only Python.
    add_test(NAME cli.profile-length-options
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/profile-length-options-test.py"
              --libraries "${PROJECT_SOURCE_DIR}/tools/libraries")
    set_tests_properties(cli.profile-length-options PROPERTIES ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  endif()
  # BUILD on the generated profile library (mitcad#376, mitcad#377): one
  # profile of each system and slot width with its frames and mass per
  # metre, and the linear parts on a small frame with their joints driven;
  # skipped without MITCAD_PROFILES_LIBRARY (the generated library's folder).
  add_test(NAME build.profiles
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/build-profiles"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/build-profiles-test.cmake")
  set_tests_properties(build.profiles PROPERTIES SKIP_REGULAR_EXPRESSION "build profiles: skipped")
  # The timber parts of the generated library (mitcad#478): every family's
  # sizes and marking, sections, densities, the fasteners and connectors;
  # skipped without MITCAD_PROFILES_LIBRARY.
  add_test(NAME build.timber
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/build-timber"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/build-timber-test.cmake")
  set_tests_properties(build.timber PROPERTIES SKIP_REGULAR_EXPRESSION "build timber: skipped")
  # A sketch edit that splits the regions an extrusion uses (mitcad#407):
  # every piece stays extruded, with a warning naming them.
  add_test(NAME cli.region_split_pieces COMMAND mitcad-cli run "${scripts}/region_split_pieces.json")
endif()

# Live updates (mitcad#89): mitcad-cli live test. Its tests need no broker:
# a password over plain text is refused, a broker that cannot be reached is
# reported (the client against brokers is tested in core.vcs).
target_sources(mitcad-cli PRIVATE live.cpp live.hpp)
if(BUILD_TESTING)
  add_test(NAME cli.live_insecure COMMAND mitcad-cli live test mqtt://127.0.0.1:9 --user someone)
  set_tests_properties(cli.live_insecure PROPERTIES ENVIRONMENT "MITCAD_MQTT_PASSWORD=secret"
    PASS_REGULAR_EXPRESSION "sent only over TLS")
  add_test(NAME cli.live_unreachable COMMAND mitcad-cli live test mqtt://127.0.0.1:9 --timeout 3)
  set_tests_properties(cli.live_unreachable PROPERTIES PASS_REGULAR_EXPRESSION
    "connect: failed \\([0-9]+ ms\\).*Warning: mqtt://127.0.0.1:9 is plain text.*Failed: ")
endif()

# Pattern at Points (mitcad#197): actual shared-component geometry in
# rotated nested occurrences, and the same definition opened in a fresh process.
if(BUILD_TESTING)
  set(point_components "${CMAKE_CURRENT_BINARY_DIR}/pattern_at_points_components.mitcad")
  add_test(NAME cli.pattern_at_points_components
    COMMAND mitcad-cli run "${scripts}/pattern_at_points_components.json" --save "${point_components}")
  set_tests_properties(cli.pattern_at_points_components PROPERTIES FIXTURES_SETUP cli_point_components)
  add_test(NAME cli.pattern_at_points_components_reopen
    COMMAND mitcad-cli run "${scripts}/pattern_at_points_components_reopen.json" --open "${point_components}")
  set_tests_properties(cli.pattern_at_points_components_reopen PROPERTIES FIXTURES_REQUIRED cli_point_components)
endif()

# Sheet Face (mitcad#206): analytic curved-hole/island geometry and rule
# lifecycle, including shared nested occurrences and independent copies.
if(BUILD_TESTING)
  foreach(sheet_case sheet_face_geometry sheet_face_components)
    set(sheet_file "${CMAKE_CURRENT_BINARY_DIR}/${sheet_case}.mitcad")
    add_test(NAME cli.${sheet_case}
      COMMAND mitcad-cli run "${scripts}/${sheet_case}.json" --save "${sheet_file}")
    set_tests_properties(cli.${sheet_case} PROPERTIES FIXTURES_SETUP cli_${sheet_case})
    add_test(NAME cli.${sheet_case}_reopen
      COMMAND mitcad-cli run "${scripts}/${sheet_case}_reopen.json" --open "${sheet_file}")
    set_tests_properties(cli.${sheet_case}_reopen PROPERTIES FIXTURES_REQUIRED cli_${sheet_case})
  endforeach()
endif()

# Folded sheet features (mitcad#207): independently calculated dimensions and
# volumes, both native Bend inputs, contour corners and persistence.
if(BUILD_TESTING)
  foreach(sheet_case sheet_flange_geometry sheet_fold_geometry sheet_fold_reliefs sheet_bend_coplanar
                     sheet_bend_positioned sheet_corner_round sheet_corner_chamfer
                     sheet_flange_components)
    set(sheet_file "${CMAKE_CURRENT_BINARY_DIR}/${sheet_case}.mitcad")
    add_test(NAME cli.${sheet_case}
      COMMAND mitcad-cli run "${scripts}/${sheet_case}.json" --save "${sheet_file}")
    set_tests_properties(cli.${sheet_case} PROPERTIES FIXTURES_SETUP cli_${sheet_case})
    add_test(NAME cli.${sheet_case}_reopen
      COMMAND mitcad-cli run "${scripts}/${sheet_case}_reopen.json" --open "${sheet_file}")
    set_tests_properties(cli.${sheet_case}_reopen PROPERTIES FIXTURES_REQUIRED cli_${sheet_case})
  endforeach()
  # A flange at the edge, the imports' flanges whose bend starts at the
  # selected edge (mitcad#211).
  add_test(NAME cli.sheet_flange_edge COMMAND mitcad-cli run "${scripts}/sheet_flange_edge.json")
  # A simple hole through a sheet keeps it a sheet (mitcad#211).
  add_test(NAME cli.sheet_hole COMMAND mitcad-cli run "${scripts}/sheet_hole.json")
  # A flange whose trim reaches an existing bend's seam: adjacent flanges,
  # a flange on a wall's side edge (mitcad#211).
  add_test(NAME cli.sheet_flange_adjacent COMMAND mitcad-cli run "${scripts}/sheet_flange_adjacent.json")
  add_test(NAME cli.sheet_flange_on_wall COMMAND mitcad-cli run "${scripts}/sheet_flange_on_wall.json")
  # Hems up to 180 degrees, the side-tangent position, the outer-tangent
  # datum and widths from the boundary's middle (mitcad#242).
  add_test(NAME cli.sheet_flange_hem COMMAND mitcad-cli run "${scripts}/sheet_flange_hem.json")
  # Bends past 180 degrees: rolled, teardrop, rope and double hems, their
  # volumes and flat lengths (mitcad#1378).
  add_test(NAME cli.sheet_flange_hem_past COMMAND mitcad-cli run "${scripts}/sheet_flange_hem_past.json")
  # The Hem command's forms (mitcad#2112): flat, open and rolled hems give
  # the imports' flanges' bodies, an edit through all six forms, refusals.
  add_test(NAME cli.sheet_hem_forms COMMAND mitcad-cli run "${scripts}/sheet_hem_forms.json")
  # Walls of one sheet that meet: a full open corner accepted, a face
  # contact and a penetration refused naming both walls (mitcad#1409).
  add_test(NAME cli.sheet_open_corner COMMAND mitcad-cli run "${scripts}/sheet_open_corner.json")
  # Corner joints of a closing flange: Open and Half Open (mitcad#1410).
  add_test(NAME cli.sheet_flange_corner COMMAND mitcad-cli run "${scripts}/sheet_flange_corner.json")
  # A flange on several connected edges with mitred corners and a corner
  # gap (mitcad#1872): a box's three edges Inside and Outside, gaps 0 and 1,
  # turned down, a wall running past, refusals; the sides of two faces a
  # bend joins, walls in one plane mitred on the bend's bisecting line.
  add_test(NAME cli.sheet_flange_edges COMMAND mitcad-cli run "${scripts}/sheet_flange_edges.json")
  add_test(NAME cli.sheet_flange_edges_bend COMMAND mitcad-cli run "${scripts}/sheet_flange_edges_bend.json")
  # A new flange whose free end meets an existing flange across a bend
  # stops the Corner Gap short of its wall, never cutting it (mitcad#1877).
  add_test(NAME cli.sheet_flange_edges_existing COMMAND mitcad-cli run "${scripts}/sheet_flange_edges_existing.json")
  # Edges whose ends face each other across a rip or a corner gap the sheet
  # records are one corner (mitcad#2098): a converted tray's rim and the rim
  # of a tray whose walls are a flange on several edges, both ways, every
  # Position.
  add_test(NAME cli.sheet_flange_edges_gap COMMAND mitcad-cli run "${scripts}/sheet_flange_edges_gap.json")
  # A face joined to a sheet in its panel's plane (mitcad#242).
  add_test(NAME cli.sheet_face_join COMMAND mitcad-cli run "${scripts}/sheet_face_join.json")
  # The sheet-domain adapter of ordinary features (mitcad#242).
  add_test(NAME cli.sheet_adapter COMMAND mitcad-cli run "${scripts}/sheet_adapter.json")
  # Mirrors and patterns of sheet features (mitcad#242).
  add_test(NAME cli.sheet_mirror COMMAND mitcad-cli run "${scripts}/sheet_mirror.json")
  add_test(NAME cli.sheet_mirror_flange COMMAND mitcad-cli run "${scripts}/sheet_mirror_flange.json")
  add_test(NAME cli.sheet_corner_whole COMMAND mitcad-cli run "${scripts}/sheet_corner_whole.json")
  # Ordinary fillets and chamfers on a sheet kept as overlays (mitcad#242).
  add_test(NAME cli.sheet_dressup_overlay COMMAND mitcad-cli run "${scripts}/sheet_dressup_overlay.json")
  # Coplanar panels of one face meeting along an arc (mitcad#242).
  add_test(NAME cli.sheet_curved_seam COMMAND mitcad-cli run "${scripts}/sheet_curved_seam.json")
  # A Face with a filled round hole and a Flange unfolds (mitcad#1942).
  add_test(NAME cli.sheet_unfold_disc COMMAND mitcad-cli run "${scripts}/sheet_unfold_disc.json")
  # Patterns and mirrors of features kept as sheet overlays (mitcad#242).
  add_test(NAME cli.sheet_pattern_straight_cut COMMAND mitcad-cli run "${scripts}/sheet_pattern_straight_cut.json")
  add_test(NAME cli.sheet_mirror_dressup COMMAND mitcad-cli run "${scripts}/sheet_mirror_dressup.json")
  # Straight sheet cuts, through a bend kept as an overlay (mitcad#242).
  set(sheet_file "${CMAKE_CURRENT_BINARY_DIR}/sheet_cut_straight.mitcad")
  add_test(NAME cli.sheet_cut_straight
    COMMAND mitcad-cli run "${scripts}/sheet_cut_straight.json" --save "${sheet_file}")
  set_tests_properties(cli.sheet_cut_straight PROPERTIES FIXTURES_SETUP cli_sheet_cut_straight)
  add_test(NAME cli.sheet_cut_straight_reopen
    COMMAND mitcad-cli run "${scripts}/sheet_cut_straight_reopen.json" --open "${sheet_file}")
  set_tests_properties(cli.sheet_cut_straight_reopen PROPERTIES FIXTURES_REQUIRED cli_sheet_cut_straight)
  # Overhangs of a flange wider than its boundary from the bend's tangent
  # line (the .ipt flanges', mitcad#242).
  add_test(NAME cli.sheet_flange_overhang COMMAND mitcad-cli run "${scripts}/sheet_flange_overhang.json")
  # Double bends between parallel panels, and mirrors of faces that make
  # new sheet bodies (mitcad#280).
  set(sheet_file "${CMAKE_CURRENT_BINARY_DIR}/sheet_double_bend.mitcad")
  add_test(NAME cli.sheet_double_bend
    COMMAND mitcad-cli run "${scripts}/sheet_double_bend.json" --save "${sheet_file}")
  set_tests_properties(cli.sheet_double_bend PROPERTIES FIXTURES_SETUP cli_sheet_double_bend)
  add_test(NAME cli.sheet_double_bend_reopen
    COMMAND mitcad-cli run "${scripts}/sheet_double_bend_reopen.json" --open "${sheet_file}")
  set_tests_properties(cli.sheet_double_bend_reopen PROPERTIES FIXTURES_REQUIRED cli_sheet_double_bend)
  add_test(NAME cli.sheet_double_bend_mirror COMMAND mitcad-cli run "${scripts}/sheet_double_bend_mirror.json")
  # A round past a short side, a fold line on the back surface and a cut
  # ending on the seam of a folded bend (mitcad#280).
  add_test(NAME cli.sheet_corner_round_past COMMAND mitcad-cli run "${scripts}/sheet_corner_round_past.json")
  add_test(NAME cli.sheet_fold_back COMMAND mitcad-cli run "${scripts}/sheet_fold_back.json")
  add_test(NAME cli.sheet_cut_on_seam COMMAND mitcad-cli run "${scripts}/sheet_cut_on_seam.json")
  # A fold whose line crosses a cut window (mitcad#288).
  add_test(NAME cli.sheet_fold_window COMMAND mitcad-cli run "${scripts}/sheet_fold_window.json")
  # Folds across edges oblique to their lines (mitcad#1424).
  add_test(NAME cli.sheet_fold_oblique COMMAND mitcad-cli run "${scripts}/sheet_fold_oblique.json")
  add_test(NAME cli.sheet_fold_oblique_polygon COMMAND mitcad-cli run "${scripts}/sheet_fold_oblique_polygon.json")
  # Flanges on edges whose sides meet them at other angles than 90 degrees (mitcad#1576).
  add_test(NAME cli.sheet_flange_oblique COMMAND mitcad-cli run "${scripts}/sheet_flange_oblique.json")
  # A fold whose sides an earlier fold's bend joins too, refused naming it (mitcad#1442).
  add_test(NAME cli.sheet_fold_loop COMMAND mitcad-cli run "${scripts}/sheet_fold_loop.json")
  # A pattern of a straight sheet cut with many copies, cut at once (mitcad#288).
  add_test(NAME cli.sheet_pattern_holes COMMAND mitcad-cli run "${scripts}/sheet_pattern_holes.json")
  # Ordinary cuts (Extrude, Hole) across a bend keep the sheet (mitcad#1628).
  add_test(NAME cli.sheet_cut_across_bend COMMAND mitcad-cli run "${scripts}/sheet_cut_across_bend.json")
  # Contour Flange, Convert to Sheet Metal and Perforate (mitcad#461).
  set(perforation_fixture "${CMAKE_CURRENT_BINARY_DIR}/sheet_perforate_outline.mitcad")
  add_test(NAME cli.sheet_perforate_outline_setup
    COMMAND mitcad-cli run "${PROJECT_SOURCE_DIR}/tools/ui-scripts/sheet-perforate.json" --save "${perforation_fixture}")
  set_tests_properties(cli.sheet_perforate_outline_setup PROPERTIES FIXTURES_SETUP cli_sheet_perforate_outline)
  add_test(NAME cli.sheet_perforate_outline
    COMMAND mitcad-cli run "${scripts}/sheet_perforate_outline.json" --open "${perforation_fixture}")
  set_tests_properties(cli.sheet_perforate_outline PROPERTIES FIXTURES_REQUIRED cli_sheet_perforate_outline)
  foreach(sheet_case sheet_contour sheet_perforate sheet_convert)
    set(sheet_file "${CMAKE_CURRENT_BINARY_DIR}/${sheet_case}.mitcad")
    add_test(NAME cli.${sheet_case}
      COMMAND mitcad-cli run "${scripts}/${sheet_case}.json" --save "${sheet_file}")
    set_tests_properties(cli.${sheet_case} PROPERTIES FIXTURES_SETUP cli_${sheet_case})
    add_test(NAME cli.${sheet_case}_reopen
      COMMAND mitcad-cli run "${scripts}/${sheet_case}_reopen.json" --open "${sheet_file}")
    set_tests_properties(cli.${sheet_case}_reopen PROPERTIES FIXTURES_REQUIRED cli_${sheet_case})
  endforeach()
  # Convert to Sheet Metal of a level and an inclined tray, its corners
  # ripped (mitcad#1949).
  add_test(NAME cli.sheet_convert_tray COMMAND mitcad-cli run "${scripts}/sheet_convert_tray.json")
  # Construction planes, axes and points on the edges and vertices of sheet
  # bodies, whose straight edges are B-spline curves (mitcad#1537).
  add_test(NAME cli.sheet_datums COMMAND mitcad-cli run "${scripts}/sheet_datums.json")
  # Flat faces of sheet bodies (planar B-spline walls among them) as the
  # planes of Mirror, Split Body, Align, sketches and construction planes
  # (mitcad#1554).
  add_test(NAME cli.sheet_face_planes COMMAND mitcad-cli run "${scripts}/sheet_face_planes.json")
  # Convert to Sheet Metal of cylindrical and conical faces, opened at their
  # seams, a hole developed, their Flat Patterns and DXFs; faces that cannot
  # be laid flat refused (mitcad#2435).
  add_test(NAME cli.sheet_convert_curved COMMAND mitcad-cli run "${scripts}/sheet_convert_curved.json")
  # Convert to Sheet Metal by triangulation: a rectangle-to-round
  # transition with an offset and a square-to-round one laid flat
  # approximately, their Flat Patterns stating how, a DXF with the fold
  # lines; refusals; a tube asked to be triangulated developed exactly
  # (mitcad#2442); a transition with a round hole through two faces
  # (mitcad#2558); a tapered duct of planes and a cone in one strip
  # (mitcad#2574). Fans are tested in the model only (mitcad#2585).
  add_test(NAME cli.sheet_convert_triangulated COMMAND mitcad-cli run "${scripts}/sheet_convert_triangulated.json")
endif()

# Sheet Unfold, Refold and Flat Pattern (mitcad#208): actual L, U and Z
# developments, partial opening, flat outlines, overlap refusal and persistence.
if(BUILD_TESTING)
  foreach(sheet_case sheet_unfold_l sheet_unfold_u sheet_unfold_z sheet_flat_overlap sheet_flat_components
                     sheet_cut_proof sheet_cut_partial)
    set(sheet_file "${CMAKE_CURRENT_BINARY_DIR}/${sheet_case}.mitcad")
    add_test(NAME cli.${sheet_case}
      COMMAND mitcad-cli run "${scripts}/${sheet_case}.json" --save "${sheet_file}")
    set_tests_properties(cli.${sheet_case} PROPERTIES FIXTURES_SETUP cli_${sheet_case})
    add_test(NAME cli.${sheet_case}_reopen
      COMMAND mitcad-cli run "${scripts}/${sheet_case}_reopen.json" --open "${sheet_file}")
    set_tests_properties(cli.${sheet_case}_reopen PROPERTIES FIXTURES_REQUIRED cli_${sheet_case})
  endforeach()
endif()

# Production sheet Cut and corner reliefs (mitcad#209): several sketches and
# contours across one and two bends, adjacency and rule edits, split bodies,
# removed domains, relief shapes and their refusals, each with a reopen pass.
if(BUILD_TESTING)
  foreach(sheet_case sheet_cut_multi sheet_cut_split sheet_corner_relief)
    set(sheet_file "${CMAKE_CURRENT_BINARY_DIR}/${sheet_case}.mitcad")
    add_test(NAME cli.${sheet_case}
      COMMAND mitcad-cli run "${scripts}/${sheet_case}.json" --save "${sheet_file}")
    set_tests_properties(cli.${sheet_case} PROPERTIES FIXTURES_SETUP cli_${sheet_case})
    add_test(NAME cli.${sheet_case}_reopen
      COMMAND mitcad-cli run "${scripts}/${sheet_case}_reopen.json" --open "${sheet_file}")
    set_tests_properties(cli.${sheet_case}_reopen PROPERTIES FIXTURES_REQUIRED cli_${sheet_case})
  endforeach()
endif()

# Flat Pattern DXF export (mitcad#210): contours, bend lines, layers and units
# read back from the files, rule edits, reopening, and the export-flat command
# (refused for an invalid pattern).
if(BUILD_TESTING)
  set(sheet_dxf "${CMAKE_CURRENT_BINARY_DIR}/sheet_flat_dxf")
  file(MAKE_DIRECTORY "${sheet_dxf}")
  add_test(NAME cli.sheet_flat_dxf
    COMMAND mitcad-cli run "${scripts}/sheet_flat_dxf.json" --save "${sheet_dxf}/sheet_flat_dxf.mitcad")
  set_tests_properties(cli.sheet_flat_dxf PROPERTIES WORKING_DIRECTORY "${sheet_dxf}"
    FIXTURES_SETUP cli_sheet_flat_dxf)
  add_test(NAME cli.sheet_flat_dxf_reopen
    COMMAND mitcad-cli run "${scripts}/sheet_flat_dxf_reopen.json" --open "${sheet_dxf}/sheet_flat_dxf.mitcad")
  set_tests_properties(cli.sheet_flat_dxf_reopen PROPERTIES WORKING_DIRECTORY "${sheet_dxf}"
    FIXTURES_REQUIRED cli_sheet_flat_dxf)
  add_test(NAME cli.export_flat
    COMMAND mitcad-cli export-flat "${sheet_dxf}/sheet_flat_dxf.mitcad" F3.b0 "${sheet_dxf}/flat-in.dxf"
            --unit in --tangents --json)
  set_tests_properties(cli.export_flat PROPERTIES FIXTURES_REQUIRED cli_sheet_flat_dxf
    PASS_REGULAR_EXPRESSION "\"entities\":8.*\"unit\":\"in\"")
  add_test(NAME cli.export_flat_invalid
    COMMAND mitcad-cli export-flat "${CMAKE_CURRENT_BINARY_DIR}/sheet_flat_overlap.mitcad" F3.b0
            "${sheet_dxf}/overlap.dxf")
  set_tests_properties(cli.export_flat_invalid PROPERTIES FIXTURES_REQUIRED cli_sheet_flat_overlap
    WILL_FAIL TRUE)
endif()

# Sheet-metal leftovers of mitcad#125: corner reliefs of bends without a common
# panel and of non-perpendicular bends, and Paste New of split pieces with their
# Flat Patterns, each with a reopen pass.
if(BUILD_TESTING)
  foreach(sheet_case sheet_corner_relief_paths sheet_corner_relief_angled sheet_copy_pieces)
    set(sheet_file "${CMAKE_CURRENT_BINARY_DIR}/${sheet_case}.mitcad")
    add_test(NAME cli.${sheet_case}
      COMMAND mitcad-cli run "${scripts}/${sheet_case}.json" --save "${sheet_file}")
    set_tests_properties(cli.${sheet_case} PROPERTIES FIXTURES_SETUP cli_${sheet_case})
    add_test(NAME cli.${sheet_case}_reopen
      COMMAND mitcad-cli run "${scripts}/${sheet_case}_reopen.json" --open "${sheet_file}")
    set_tests_properties(cli.${sheet_case}_reopen PROPERTIES FIXTURES_REQUIRED cli_${sheet_case})
  endforeach()
endif()

# References that find faces, edges and vertices a sketch change renamed
# (mitcad#272), through the OCCT kernel.
if(BUILD_TESTING)
  add_test(NAME cli.renamed_face_refs COMMAND mitcad-cli run "${scripts}/renamed_face_refs.json")
endif()

# Bounding solids (mitcad#460): the box of exact geometry, following its
# bodies' and its margin's edits, through the OCCT kernel.
if(BUILD_TESTING)
  add_test(NAME cli.bounding_solid COMMAND mitcad-cli run "${scripts}/bounding_solid.json")
endif()

# Convert Mesh (mitcad#462): a plate written to STL, read back as a mesh body
# and rebuilt as planes; a solid and a torus's mesh refused; the design saved
# and opened again.
if(BUILD_TESTING)
  set(mesh_convert "${CMAKE_CURRENT_BINARY_DIR}/mesh-convert")
  file(MAKE_DIRECTORY "${mesh_convert}")
  add_test(NAME cli.mesh_convert
    COMMAND mitcad-cli run "${scripts}/mesh_convert.json" --save "${mesh_convert}/mesh_convert.mitcad")
  set_tests_properties(cli.mesh_convert PROPERTIES WORKING_DIRECTORY "${mesh_convert}"
    FIXTURES_SETUP cli_mesh_convert)
  add_test(NAME cli.mesh_convert_reopen
    COMMAND mitcad-cli run "${scripts}/mesh_convert_reopen.json" --open "${mesh_convert}/mesh_convert.mitcad")
  set_tests_properties(cli.mesh_convert_reopen PROPERTIES FIXTURES_REQUIRED cli_mesh_convert)
endif()

# Convert Mesh's Faceted solid (mitcad#1082): the plate's STL mesh welded and
# merged into a new solid of 10 planar faces, the mesh body hidden; a
# torus's mesh made a faceted solid too.
if(BUILD_TESTING)
  set(mesh_convert_faceted "${CMAKE_CURRENT_BINARY_DIR}/mesh-convert-faceted")
  file(MAKE_DIRECTORY "${mesh_convert_faceted}")
  add_test(NAME cli.mesh_convert_faceted COMMAND mitcad-cli run "${scripts}/mesh_convert_faceted.json")
  set_tests_properties(cli.mesh_convert_faceted PROPERTIES WORKING_DIRECTORY "${mesh_convert_faceted}")
endif()

# Mesh tools for reverse engineering (mitcad#1871): a cylinder's and a
# box's STL meshes sectioned into sketches, repaired, decimated, cut by a
# lasso, segmented and their regions fitted with surfaces.
if(BUILD_TESTING)
  set(mesh_tools "${CMAKE_CURRENT_BINARY_DIR}/mesh-tools")
  file(MAKE_DIRECTORY "${mesh_tools}")
  add_test(NAME cli.mesh_tools COMMAND mitcad-cli run "${scripts}/mesh_tools.json")
  set_tests_properties(cli.mesh_tools PROPERTIES WORKING_DIRECTORY "${mesh_tools}")
endif()

# Wrap (mitcad#473): Extrude's wrap onto a rod as an emboss, raised and
# engraved, and profiles developed onto a cone by Emboss and Extrude.
if(BUILD_TESTING)
  add_test(NAME cli.wrap COMMAND mitcad-cli run "${scripts}/wrap.json")
endif()

# Sketch Move/Copy (mitcad#1563): Point to Point from a rectangle's corner to
# a circle's center, and a constrained line turned 90 degrees about its middle
# without a pivot keeps its length.
if(BUILD_TESTING)
  add_test(NAME cli.sketch_move_point_to_point COMMAND mitcad-cli run "${scripts}/sketch_move_point_to_point.json")
endif()

# Headless MCP stdio server (mitcad#124), and the real CLI transport test.
target_sources(mitcad-cli PRIVATE mcp.cpp mcp.hpp mcp-connect.cpp mcp-connect.hpp
  "${app}/mcp/LocalEndpoint.cpp" "${app}/mcp/LocalEndpoint.hpp")
find_package(Threads REQUIRED)
target_link_libraries(mitcad-cli PRIVATE Qt6::Network Threads::Threads)
if(WIN32)
  target_sources(mitcad-cli PRIVATE "${app}/mcp/WindowsEndpointSecurity.cpp" "${app}/mcp/WindowsEndpointSecurity.hpp")
  target_link_libraries(mitcad-cli PRIVATE advapi32)
endif()
if(BUILD_TESTING)
  # model_command's isError and failed_features, and add_feature after a
  # feature, through the stdio transport (mitcad#401, mitcad#403).
  add_test(NAME cli.mcp_results
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/mcp-results"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/mcp-results-test.cmake")
  if(WIN32)
    set_property(TEST cli.mcp_results APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
  # Selections by geometry and the edges of a failed fillet (mitcad#1587).
  add_test(NAME cli.mcp_selections
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/mcp-selections"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/mcp-selections-test.cmake")
  if(WIN32)
    set_property(TEST cli.mcp_selections APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
  # References between the entries of a command array (mitcad#1897).
  add_test(NAME cli.mcp_array_refs
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/mcp-array-refs"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/mcp-array-refs-test.cmake")
  if(WIN32)
    set_property(TEST cli.mcp_array_refs APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
  # The memory guard of model commands with a lowered limit (mitcad#1480):
  # a refused command, the document as it was, the next calls answered.
  add_test(NAME cli.mcp_memory
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/mcp-memory"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/mcp-memory-test.cmake")
  if(WIN32)
    set_property(TEST cli.mcp_memory APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
  # The guard on the join of a plate and 38 flattened spheres, whose
  # memory grows by gigabytes a second (mitcad#1493): refused in time.
  add_test(NAME cli.mcp_memory_boolean
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/mcp-memory-boolean"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/mcp-memory-boolean-test.cmake")
  set_tests_properties(cli.mcp_memory_boolean PROPERTIES TIMEOUT 300)
  if(WIN32)
    set_property(TEST cli.mcp_memory_boolean APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
  # The same join under a limit of 4 GiB (mitcad#1529): one valid body.
  add_test(NAME cli.mcp_boolean_flattened_spheres
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DBUILT=ON"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/mcp-boolean-flattened-spheres"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/mcp-memory-boolean-test.cmake")
  set_tests_properties(cli.mcp_boolean_flattened_spheres PROPERTIES TIMEOUT 300)
  if(WIN32)
    set_property(TEST cli.mcp_boolean_flattened_spheres APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.mcp
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/mcp-test.py"
              "$<TARGET_FILE:mitcad-cli>" "${CMAKE_CURRENT_BINARY_DIR}/mcp")
    set_tests_properties(cli.mcp PROPERTIES TIMEOUT 180
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
    if(WIN32)
      set_property(TEST cli.mcp APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
    # The MCP evaluation's metric extractor (mitcad#1507, tools/mcp-eval):
    # a small design with known values saved through the headless server
    # and read back, and the agents' transcripts.
    add_test(NAME cli.mcp-eval
      COMMAND "${Python3_EXECUTABLE}" -I "${PROJECT_SOURCE_DIR}/tools/mcp-eval/test_metrics.py"
              --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/mcp-eval")
    set_tests_properties(cli.mcp-eval PROPERTIES TIMEOUT 180
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
    if(WIN32)
      set_property(TEST cli.mcp-eval APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
  endif()
endif()

# model_render's ray-traced picture on the headless server (mitcad#1489):
# the scene and the job of mitcad-cli render through the render worker.
target_sources(mitcad-cli PRIVATE mcp-raytrace.cpp mcp-raytrace.hpp render-scene.hpp)
if(BUILD_TESTING AND Python3_Interpreter_FOUND)
  # A picture of the asked size from the worker within its time limit, the
  # fast mode's camera, and the error codes without a worker or with one
  # that fails.
  add_test(NAME cli.mcp_raytrace
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/mcp-raytrace-test.py"
            "$<TARGET_FILE:mitcad-cli>" "$<TARGET_FILE:mitcad-render>" "${CMAKE_CURRENT_BINARY_DIR}/mcp-raytrace")
  # Seconds normally; a hung GPU fails it in a few minutes (mitcad#146).
  set_tests_properties(cli.mcp_raytrace PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.mcp_raytrace APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Drawings with views, dimensions and a hole table (mitcad#471): the design
# tests/drawing.json makes, written as SVG, PDF and DXF by export-drawing
# and read back (drawing-test.cmake).
if(BUILD_TESTING)
  set(drawing "${CMAKE_CURRENT_BINARY_DIR}/drawing")
  file(MAKE_DIRECTORY "${drawing}")
  add_test(NAME cli.drawing_design
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/drawing.json" --save "${drawing}/drawing.mitcad")
  set_tests_properties(cli.drawing_design PROPERTIES FIXTURES_SETUP cli_drawing)
  add_test(NAME cli.export_drawing
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DDESIGN=${drawing}/drawing.mitcad"
            "-DWORK=${drawing}/out" -P "${CMAKE_CURRENT_SOURCE_DIR}/drawing-test.cmake")
  set_tests_properties(cli.export_drawing PROPERTIES FIXTURES_REQUIRED cli_drawing)
  # A view's automatic centre marks only on the holes it draws, not on
  # cross holes hidden inside a bar (mitcad#1286).
  add_test(NAME cli.drawing_hidden_holes
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPT=${CMAKE_CURRENT_SOURCE_DIR}/tests/drawing_cross_holes.json"
            "-DWORK=${drawing}/hidden-holes" -P "${CMAKE_CURRENT_SOURCE_DIR}/drawing-hidden-holes-test.cmake")
  # A drawing keeps what was put into it: neither visibility in the 3D view
  # nor a new placement changes a view, a deleted one is named, an older
  # file's view is pinned to what it showed (mitcad#1293).
  add_test(NAME cli.drawing_keeps_content
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPT=${CMAKE_CURRENT_SOURCE_DIR}/tests/drawing_keeps_content.json"
            "-DWORK=${drawing}/keeps-content" -P "${CMAKE_CURRENT_SOURCE_DIR}/drawing-keeps-content-test.cmake")
  if(WIN32)
    set_property(TEST cli.drawing_design cli.export_drawing cli.drawing_hidden_holes cli.drawing_keeps_content
      APPEND PROPERTY ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# A laid-out drawing of an imported assembly (mitcad#2147): every shown
# placement of a component placed four times drawn, a hidden one left out,
# and the placements counted in export-drawing's line.
if(BUILD_TESTING)
  add_test(NAME cli.drawing_assembly
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DDESIGN=${CMAKE_CURRENT_SOURCE_DIR}/tests/drawing_assembly.solidcraft.json"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/drawing/assembly" -P "${CMAKE_CURRENT_SOURCE_DIR}/drawing-assembly-test.cmake")
  if(WIN32)
    set_property(TEST cli.drawing_assembly
      APPEND PROPERTY ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Reorient Design (mitcad#502): a design with a sketch on XY, a plane offset
# from XZ, a fillet, a hole and an imported body turned by quarter turns
# about each axis and back by undo (the imported body's file is written to
# the working directory).
if(BUILD_TESTING)
  set(reorient "${CMAKE_CURRENT_BINARY_DIR}/reorient")
  file(MAKE_DIRECTORY "${reorient}")
  add_test(NAME cli.reorient_design COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/reorient_design.json")
  set_tests_properties(cli.reorient_design PROPERTIES WORKING_DIRECTORY "${reorient}")
  if(WIN32)
    # Added after the block that gives every earlier cli test Qt's DLLs.
    set_property(TEST cli.reorient_design APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
  # The pieces of a split face renumbered by turns, also of a turned design
  # (mitcad#537).
  add_test(NAME cli.reorient_pieces COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/reorient_pieces.json")
  set_tests_properties(cli.reorient_pieces PROPERTIES WORKING_DIRECTORY "${reorient}")
  if(WIN32)
    set_property(TEST cli.reorient_pieces APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Modern scoped Cut tools replay in their owning component (mitcad#569).
if(BUILD_TESTING)
  set(scoped_cut_replay "${CMAKE_CURRENT_BINARY_DIR}/scoped-cut-replay.mitcad")
  add_test(NAME cli.scoped_cut_replay
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/scoped_cut_replay.json" --save "${scoped_cut_replay}")
  set_tests_properties(cli.scoped_cut_replay PROPERTIES FIXTURES_SETUP cli_scoped_cut_replay)
  add_test(NAME cli.scoped_cut_replay_reopened
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/scoped_cut_replay_reopened.json" --open "${scoped_cut_replay}")
  set_tests_properties(cli.scoped_cut_replay_reopened PROPERTIES FIXTURES_REQUIRED cli_scoped_cut_replay)
  if(WIN32)
    set_property(TEST cli.scoped_cut_replay cli.scoped_cut_replay_reopened APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Measure with axes on the OCCT kernel (mitcad#647): parallel, skew and
# meeting cylinder axes, a cone's axis against an edge, a circle against a
# construction axis, a part placed as an occurrence.
if(BUILD_TESTING)
  add_test(NAME cli.measure_axes COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/measure_axes.json")
  if(WIN32)
    set_property(TEST cli.measure_axes APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Display meshings compared face by face (mitcad#644): the holed block's
# seven faces meshed with planes by the default insertion and through
# Delabella, then the totals over that report.
if(BUILD_TESTING)
  set(mesh_compare "${CMAKE_CURRENT_BINARY_DIR}/mesh-compare")
  file(MAKE_DIRECTORY "${mesh_compare}")
  add_test(NAME cli.mesh_compare COMMAND mitcad-cli mesh-compare "${CMAKE_CURRENT_SOURCE_DIR}/tests/holed_block.json"
    --report "${mesh_compare}/holed_block.json")
  set_tests_properties(cli.mesh_compare PROPERTIES FIXTURES_SETUP cli_mesh_compare PASS_REGULAR_EXPRESSION
    "1 bodies, 7 faces \\(6 planes\\), without a triangulation a 0 b 0")
  add_test(NAME cli.mesh_compare_summary COMMAND mitcad-cli mesh-compare --summary "${mesh_compare}")
  set_tests_properties(cli.mesh_compare_summary PROPERTIES FIXTURES_REQUIRED cli_mesh_compare
    PASS_REGULAR_EXPRESSION "designs compared \\| 1 / 1 \\|.*faces triangulated \\(b\\) \\| 7 / 7 \\|.*planes with as many triangles in \\(b\\) \\| 6 / 6 \\|.*planes whose area differs between \\(a\\) and \\(b\\) \\| 0 / 6 \\|")
  # The final tier as switched (Delabella checked) against the default: the
  # holed block's planes need no second triangulation.
  add_test(NAME cli.mesh_compare_checked COMMAND mitcad-cli mesh-compare
    "${CMAKE_CURRENT_SOURCE_DIR}/tests/holed_block.json" --b checked)
  set_tests_properties(cli.mesh_compare_checked PROPERTIES PASS_REGULAR_EXPRESSION
    "1 bodies, 7 faces \\(6 planes\\), without a triangulation a 0 b 0..*planes redone a 0 b 0 \\(a default, b checked\\)")
  if(WIN32)
    set_property(TEST cli.mesh_compare_checked APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    set_property(TEST cli.mesh_compare cli.mesh_compare_summary APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
  # The display meshes of the blocks whose end is rounded to a half round,
  # in one fillet and in two (mitcad#821): every face triangulated.
  add_test(NAME cli.mesh_compare_meeting_roundings COMMAND mitcad-cli mesh-compare
    "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_meeting_roundings.json")
  set_tests_properties(cli.mesh_compare_meeting_roundings PROPERTIES PASS_REGULAR_EXPRESSION
    "2 bodies, 12 faces \\([0-9]+ planes\\), without a triangulation a 0 b 0")
  if(WIN32)
    set_property(TEST cli.mesh_compare_meeting_roundings APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Cut sheets (mitcad#853): a plate with two holes and a slot through OCCT,
# each of its parts one outer and three inner loops at 1:1.
if(BUILD_TESTING)
  add_test(NAME cli.cut_sheet COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/cut_sheet.json")
  if(WIN32)
    set_property(TEST cli.cut_sheet APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Dogbones (mitcad#1011): relief cuts at a pocket's inside corners with
# analytic volumes, diagonal and along a side, picked by the body, a face
# and edges; outside and round edges refused.
if(BUILD_TESTING)
  add_test(NAME cli.dogbone COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/dogbone.json")
  if(WIN32)
    set_property(TEST cli.dogbone APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Fillets and chamfers that take a face away (mitcad#1106): a tray whose
# walls are as high and thick as the chamfer of their inner top edges, built
# at its size without a note, then rounded where the chamfer meets the
# outer wall.
if(BUILD_TESTING)
  add_test(NAME cli.dressup_takes_face COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/dressup_takes_face.json")
  if(WIN32)
    set_property(TEST cli.dressup_takes_face APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# A chamfer as wide as the face beside it (mitcad#1783): an octagon prism's
# feet on a disc whose rim runs through its corners, bevelled as wide as
# the segments of the disc's top beside them, a little wider and narrower:
# the segments taken away, the volumes the exact shapes'.
if(BUILD_TESTING)
  add_test(NAME cli.chamfer_takes_segment COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_takes_segment.json")
  if(WIN32)
    set_property(TEST cli.chamfer_takes_segment APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Parallel planes: the main plane gap and the separate closest-point
# minimum, including a synthetic stepped shell (mitcad#1161).
if(BUILD_TESTING)
  add_test(NAME cli.measure_planar COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/measure_planar.json")
  add_test(NAME cli.measure_planar_text
    COMMAND mitcad-cli measure "${CMAKE_CURRENT_SOURCE_DIR}/tests/measure_planar.json"
            "F1.b0/F1:top" "F1.b0/F4:top")
  set_tests_properties(cli.measure_planar_text PROPERTIES PASS_REGULAR_EXPRESSION
    "Distance: 16\\.000000 mm \\(main: offset\\).*Minimum distance: 21\\.931712 mm")
  if(WIN32)
    set_property(TEST cli.measure_planar cli.measure_planar_text APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# A design in inches for the lengths shown in its unit (mitcad#1165): the
# fixture of tools/ui-units-inch-test.sh and its Windows twin, its bodies'
# volumes and the 1 in between the blocks' tops.
if(BUILD_TESTING)
  add_test(NAME cli.units_inch COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/units_inch.json")
  if(WIN32)
    set_property(TEST cli.units_inch APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Emboss wrap offsets (mitcad#1259): a rectangle wrapped onto a rod moved
# along the axis by a parameter, around it and turned on the face, its
# volume kept and its centre of mass where the offsets put it; refused on
# a planar face.
if(BUILD_TESTING)
  add_test(NAME cli.emboss_wrap_offsets COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/emboss_wrap_offsets.json")
  if(WIN32)
    set_property(TEST cli.emboss_wrap_offsets APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# A thread's fit to its face (mitcad#1262): M80x2 modelled on a Ø87.1 ring
# with a Ø80.1 bore warns of the size and of the 3.5 mm wall it cut
# through, the thread made all the same; on a Ø80 cup with a Ø70 bore it
# does not warn.
if(BUILD_TESTING)
  add_test(NAME cli.thread_fit COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/thread_fit.json")
  if(WIN32)
    set_property(TEST cli.thread_fit APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Envelopes (mitcad#1271): a U frame's envelope keeps its tunnel open and
# closes its 5 mm holes with few triangles and follows the frame, a hollow
# box's has no cavity, an occurrence's lies where it is placed, through the
# OCCT kernel.
if(BUILD_TESTING)
  add_test(NAME cli.envelope COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/envelope.json")
  if(WIN32)
    set_property(TEST cli.envelope APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Geometry cases reported with a false warning (mitcad#1327) under
# MITCAD_GEOMETRY_CASES: the features listed in the script build without a
# warning (a three-fillet corner's 0.057 mm on R3, a ring that runs
# smoothly onto a rounded face); skipped without the cases.
if(BUILD_TESTING)
  add_test(NAME cli.geometry_cases
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" -P "${CMAKE_CURRENT_SOURCE_DIR}/geometry-cases-test.cmake")
  set_tests_properties(cli.geometry_cases PROPERTIES SKIP_REGULAR_EXPRESSION "geometry cases: skipped")
  if(WIN32)
    set_property(TEST cli.geometry_cases APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# A design holding a linked design changed after it was saved, from an
# issue report (mitcad#1416) under MITCAD_MITCAD_REPORTED: opened, it takes
# the changed file's bodies with a load warning naming the file; skipped
# without the report's files.
if(BUILD_TESTING)
  add_test(NAME cli.linked_design_update_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/linked-design-update"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/linked-design-update-test.cmake")
  set_tests_properties(cli.linked_design_update_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "linked design update: skipped" TIMEOUT 900)
  if(WIN32)
    set_property(TEST cli.linked_design_update_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# A drawing's views without the tangent edges of fillets while their
# Tangent Edges is off (mitcad#1438), on the reported design of GitHub #177
# under MITCAD_MITCAD_REPORTED: its drawing written, its body projected by
# the drawing test of test_geometry_surfaces; skipped without the report's
# file.
if(BUILD_TESTING)
  add_test(NAME cli.drawing_tangent_edges_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DTEST=$<TARGET_FILE:test_geometry_surfaces>"
            -DTEST_NAME=drawing "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/drawing/tangent-edges"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/drawing-tangent-edges-test.cmake")
  set_tests_properties(cli.drawing_tangent_edges_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "drawing tangent edges: skipped" TIMEOUT 600)
  if(WIN32)
    set_property(TEST cli.drawing_tangent_edges_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Sheet faces whose base sketch's outline was edited (mitcad#1444): a face
# with a fold on it finds its changed profile as Extrude does, warns and
# keeps its panel's slot, so the fold and its face names stay; a joined
# face likewise, and fails naming its sketch when its profile is gone. The
# reported design of GitHub #183 under MITCAD_MITCAD_REPORTED opens without
# a failed feature; skipped without the report's file.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_profile_found COMMAND mitcad-cli run "${scripts}/sheet_profile_found.json")
  add_test(NAME cli.sheet_profile_found_join COMMAND mitcad-cli run "${scripts}/sheet_profile_found_join.json")
  add_test(NAME cli.sheet_profile_found_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sheet-profile-found"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/sheet-profile-found-test.cmake")
  set_tests_properties(cli.sheet_profile_found_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "sheet profile found: skipped" TIMEOUT 600)
  if(WIN32)
    set_property(TEST cli.sheet_profile_found cli.sheet_profile_found_join cli.sheet_profile_found_reported
      APPEND PROPERTY ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Mirrors and patterns of sheet metal bodies (mitcad#1450): copies as new
# sheet bodies that take sheet tools, and a mirror joined to its original as
# one sheet; then the reported design of GitHub #188 under
# MITCAD_MITCAD_REPORTED, as saved and with its mirror joined (skipped without
# the report's file).
if(BUILD_TESTING)
  foreach(script sheet_mirror_body sheet_mirror_body_join)
    add_test(NAME cli.${script} COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/${script}.json")
  endforeach()
  add_test(NAME cli.sheet_mirror_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sheet-mirror-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/sheet-mirror-reported-test.cmake")
  set_tests_properties(cli.sheet_mirror_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "sheet mirror reported: skipped" TIMEOUT 600)
  if(WIN32)
    foreach(test cli.sheet_mirror_body cli.sheet_mirror_body_join cli.sheet_mirror_reported)
      set_property(TEST ${test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endforeach()
  endif()
endif()

# The rest of the copies of sheet metal bodies (mitcad#1462): joined copies'
# domains named stably across upstream edits, sheets holding a fillet or
# chamfer overlay, scaled copies (a warning), patterns of patterns of bodies
# and combine_any.
if(BUILD_TESTING)
  foreach(script sheet_copy_stable_slots sheet_copy_overlay sheet_copy_scaled
                 sheet_copy_patterns sheet_copy_join_any)
    add_test(NAME cli.${script} COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/${script}.json")
    if(WIN32)
      set_property(TEST cli.${script} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
  endforeach()
endif()

# A sheet joined with its mirror image where a bend crosses the mirror plane
# (mitcad#1558): a folded Face mirrored with Join about its wall the bend
# crosses, and the same pair joined with Combine, one valid sheet each with
# its Flat Pattern; overlaps refused. Then the reported design of GitHub
# #209 under MITCAD_MITCAD_REPORTED (skipped without the report's file).
if(BUILD_TESTING)
  add_test(NAME cli.sheet_mirror_bend_join
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_mirror_bend_join.json")
  add_test(NAME cli.sheet_mirror_bend_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sheet-mirror-bend-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/sheet-mirror-bend-reported-test.cmake")
  set_tests_properties(cli.sheet_mirror_bend_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "sheet mirror bend reported: skipped" TIMEOUT 600)
  if(WIN32)
    foreach(test cli.sheet_mirror_bend_join cli.sheet_mirror_bend_reported)
      set_property(TEST ${test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endforeach()
  endif()
endif()

# Emboss's Taper Angle (mitcad#1547): a 10 x 10 square wrapped 45 deep onto
# a rod of diameter 50, untapered, widened 10 degrees and narrowed 5, its
# top's widths and volumes; -10 degrees collapses it; on a block's top 5
# degrees as an extrusion with that taper.
if(BUILD_TESTING)
  add_test(NAME cli.emboss_taper COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/emboss_taper.json")
  if(WIN32)
    set_property(TEST cli.emboss_taper APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# 3D sketches through their JSON commands (mitcad#1522): the bent route of
# lines and tangent arcs (W11) made from the ids the commands give out,
# edited, undone and redone, saved and opened again (W8).
if(BUILD_TESTING)
  set(sketch3d_route "${CMAKE_CURRENT_BINARY_DIR}/sketch3d-route")
  file(MAKE_DIRECTORY "${sketch3d_route}")
  add_test(NAME cli.sketch3d_route
    COMMAND mitcad-cli run "${scripts}/sketch3d_route.json" --save "${sketch3d_route}/sketch3d_route.mitcad")
  set_tests_properties(cli.sketch3d_route PROPERTIES WORKING_DIRECTORY "${sketch3d_route}"
    FIXTURES_SETUP cli_sketch3d_route)
  add_test(NAME cli.sketch3d_route_reopen
    COMMAND mitcad-cli run "${scripts}/sketch3d_route_reopen.json" --open "${sketch3d_route}/sketch3d_route.mitcad")
  set_tests_properties(cli.sketch3d_route_reopen PROPERTIES FIXTURES_REQUIRED cli_sketch3d_route)
  # Linked reference geometry (mitcad#1543, W12): a box's edge middle and a
  # point on its edge follow its resize; Replace Reference, Detach and a
  # lost source.
  add_test(NAME cli.sketch3d_links COMMAND mitcad-cli run "${scripts}/sketch3d_links.json")
  # Pipe and Sweep along a line, a tangent arc and a spline of a 3D sketch
  # (mitcad#1523): their volumes, either way, after an edit of the route.
  add_test(NAME cli.sketch3d_pipe COMMAND mitcad-cli run "${scripts}/sketch3d_pipe.json")
  # The commands the drawing tools send (mitcad#1525): typed Offsets with
  # an explicit zero, Axis and Length, a free end, a Midpoint snap, a
  # Point on Curve merged into its point's undo step, Keep Plane.
  add_test(NAME cli.sketch3d_tools COMMAND mitcad-cli run "${scripts}/sketch3d_tools.json")
  if(WIN32)
    foreach(test cli.sketch3d_route cli.sketch3d_route_reopen cli.sketch3d_links
                 cli.sketch3d_pipe cli.sketch3d_tools)
      set_property(TEST ${test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endforeach()
  endif()
endif()
# Editing a 3D sketch (mitcad#1526): a dimension edited and removed, a
# free line's true length, Fix and Unfix, a drag and a spline's tangent
# handle dragged as the editing context sends them.
if(BUILD_TESTING)
  add_test(NAME cli.sketch3d_edit COMMAND mitcad-cli run "${scripts}/sketch3d_edit.json")
  if(WIN32)
    set_property(TEST cli.sketch3d_edit APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
# A planar sketch turned into a 3D sketch in place (mitcad#1544): a fully
# constrained rectangle kept fully constrained with its ids and in-plane
# dimensions, undone and redone, and a Pipe's path rewritten.
if(BUILD_TESTING)
  add_test(NAME cli.sketch3d_convert COMMAND mitcad-cli run "${scripts}/sketch3d_convert.json")
  if(WIN32)
    set_property(TEST cli.sketch3d_convert APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
# The plane-bound drawing tools of a 3D sketch (mitcad#1550): a rectangle,
# an ellipse with its minor radius solved, a polygon, a circle and a text
# on the frame planes, one undo step each.
if(BUILD_TESTING)
  add_test(NAME cli.sketch3d_shapes COMMAND mitcad-cli run "${scripts}/sketch3d_shapes.json")
  if(WIN32)
    set_property(TEST cli.sketch3d_shapes APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
# A 3D sketch's profiles and a 3D sketch back to 2D (mitcad#1550): an
# Extrude of a converted rectangle's region that follows its width, the
# sketch turned back into 2D keeping the profile, undone.
if(BUILD_TESTING)
  add_test(NAME cli.sketch3d_to_2d COMMAND mitcad-cli run "${scripts}/sketch3d_to_2d.json")
  if(WIN32)
    set_property(TEST cli.sketch3d_to_2d APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
# A 3D sketch's Fillet (mitcad#1548): a three-segment route rounded at both
# corners and piped, the pipe's volume; the radius edited; undone.
if(BUILD_TESTING)
  add_test(NAME cli.sketch3d_fillet COMMAND mitcad-cli run "${scripts}/sketch3d_fillet.json")
  if(WIN32)
    set_property(TEST cli.sketch3d_fillet APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
# A 3D sketch's point on a curved face of another body (mitcad#1549): a
# line end on a cylinder's side, piped; the cylinder widened, the end and
# the pipe follow; its lost face fails the sketch.
if(BUILD_TESTING)
  add_test(NAME cli.sketch3d_faces COMMAND mitcad-cli run "${scripts}/sketch3d_faces.json")
  if(WIN32)
    set_property(TEST cli.sketch3d_faces APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
# The 3D route workflow as the Pipe and Sweep panels write it (mitcad#1527):
# a filleted route piped by one chained pick, reversed, and swept, the
# route's listing, BC edited, undone and redone, saved and opened again.
if(BUILD_TESTING)
  set(sketch3d_workflow "${CMAKE_CURRENT_BINARY_DIR}/sketch3d-workflow")
  file(MAKE_DIRECTORY "${sketch3d_workflow}")
  add_test(NAME cli.sketch3d_workflow
    COMMAND mitcad-cli run "${scripts}/sketch3d_workflow.json" --save "${sketch3d_workflow}/sketch3d_workflow.mitcad")
  set_tests_properties(cli.sketch3d_workflow PROPERTIES WORKING_DIRECTORY "${sketch3d_workflow}"
    FIXTURES_SETUP cli_sketch3d_workflow)
  add_test(NAME cli.sketch3d_workflow_reopen
    COMMAND mitcad-cli run "${scripts}/sketch3d_workflow_reopen.json" --open "${sketch3d_workflow}/sketch3d_workflow.mitcad")
  set_tests_properties(cli.sketch3d_workflow_reopen PROPERTIES FIXTURES_REQUIRED cli_sketch3d_workflow)
  if(WIN32)
    foreach(test cli.sketch3d_workflow cli.sketch3d_workflow_reopen)
      set_property(TEST ${test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endforeach()
  endif()
endif()
# The other inputs that take a 3D sketch's curves (mitcad#1550): a plane and
# a point along its route, an axis through its line and a point at its
# point, a path pattern along it, all following an edit; a Pipe round its
# circle, a closed path.
if(BUILD_TESTING)
  add_test(NAME cli.sketch3d_consumers COMMAND mitcad-cli run "${scripts}/sketch3d_consumers.json")
  if(WIN32)
    set_property(TEST cli.sketch3d_consumers APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
# Ribs, webs, thin walls and surfaces of a 3D sketch's curves in its sketch
# plane (mitcad#1550): a web and thin walls along a route's curves in the
# plane following an edit, a surface extrusion of them, a rib along the
# curve out of the plane refused naming the sketch.
if(BUILD_TESTING)
  add_test(NAME cli.sketch3d_plane_curves COMMAND mitcad-cli run "${scripts}/sketch3d_plane_curves.json")
  if(WIN32)
    set_property(TEST cli.sketch3d_plane_curves APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Circular Pattern about two axes and copies that add nothing (mitcad#1588):
# a cube's copies at every product of the turns about Z and X; a ball's rod
# patterned about X and Z, whose turns about its own axis and products on
# one place are left out; a cubic lattice of one revolve (corner balls,
# centre ball and diagonal), one pipe, one pattern about two axes and a
# fillet at all 40 joints. Then the reported cubic lattice under
# MITCAD_MITCAD_REPORTED, as saved and as one pattern of Revolve1 (with its
# centre ball) and Pipe1 with Fillet1 on all its joints (skipped without
# the report's file).
if(BUILD_TESTING)
  add_test(NAME cli.f4_pattern_two_axes
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/f4_pattern_two_axes.json")
  add_test(NAME cli.f4_pattern_lattice
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/f4_pattern_lattice.json")
  add_test(NAME cli.pattern_two_axes_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/pattern-two-axes-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/pattern-two-axes-reported-test.cmake")
  set_tests_properties(cli.f4_pattern_lattice PROPERTIES TIMEOUT 600)
  set_tests_properties(cli.pattern_two_axes_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "pattern two axes reported: skipped" TIMEOUT 600)
  if(WIN32)
    foreach(test cli.f4_pattern_two_axes cli.f4_pattern_lattice cli.pattern_two_axes_reported)
      set_property(TEST ${test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endforeach()
  endif()
endif()

# Auto Fix of a thread on a hole too small for it (mitcad#1632) on the
# reported design under MITCAD_MITCAD_REPORTED: the bore's radius dimension
# 72/2 becomes 73.835/2, the wall stays 3 mm, nothing newly fails (skipped
# without the report's design).
if(BUILD_TESTING)
  add_test(NAME cli.thread_fit_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/thread-fit-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/thread-fit-reported-test.cmake")
  set_tests_properties(cli.thread_fit_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "thread fit reported: skipped" TIMEOUT 900)
  if(WIN32)
    set_property(TEST cli.thread_fit_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# A Flange whose wall is its profile sketch (mitcad#1648): the sketch made
# on the wall, the same volume as the rectangular flange, and a tapered
# profile's volume.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_flange_profile
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_flange_profile.json")
  if(WIN32)
    # After the shared PATH block above: Qt's DLLs for mitcad-cli.
    set_property(TEST cli.sheet_flange_profile APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# A contour corner where a flange's bend starts (mitcad#1765): Corner Round
# and Corner Chamfer in the developed outline, through the bend and into the
# panel's side beyond it, with the Flat Pattern's area; the edge between
# the wall's and the bend's sides picked as that corner, and an ordinary
# Fillet and Chamfer on it keeping the sheet; the edge `sheet_corner_edges`
# gives for the stored corner (mitcad#1766).
if(BUILD_TESTING)
  foreach(name sheet_corner_beside_bend sheet_corner_beside_bend_fillet)
    add_test(NAME cli.${name}
      COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/${name}.json")
    if(WIN32)
      set_property(TEST cli.${name} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
  endforeach()
endif()

# The body geometry in sketch planes (mitcad#1656): two sketches'
# plane_geometry answers, in the plane and out of it, over bodies of many
# kinds, as the listing before mitcad#1656 gave them (enclosing boxes first,
# edges by index: the same answers). The spline where two cylinders cross
# is compared by where it runs, not by the kernel's approximation, which
# differs by platform (mitcad#1669).
if(BUILD_TESTING)
  add_test(NAME cli.plane_geometry_bodies
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/plane_geometry_bodies.json")
  if(WIN32)
    # After the shared PATH block above: Qt's DLLs for mitcad-cli.
    set_property(TEST cli.plane_geometry_bodies APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Occurrence placements kept rigid (mitcad#1664) on the reported jointed
# mechanism of GitHub #253 under MITCAD_MITCAD_REPORTED (two archives,
# unpacked into the build folder): as sent first it opens with every
# placement a rotation and a translation; the design older builds' drift
# made unopenable opens with six placements straightened; saved, each opens
# again without one to straighten (skipped without the report's archives).
if(BUILD_TESTING)
  add_test(NAME cli.placements_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/placements-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/placements-reported-test.cmake")
  set_tests_properties(cli.placements_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "placements reported: skipped" TIMEOUT 900)
  if(WIN32)
    set_property(TEST cli.placements_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Automatic assembly cuts leave alone what moves against them through
# joints (mitcad#1667), on the reported jointed mechanism of GitHub #253
# under MITCAD_MITCAD_REPORTED (an archive, unpacked into the build folder):
# Joint12 and Joint13 resolve and the link bodies keep their volume and
# faces through drags (skipped without the report's archive).
if(BUILD_TESTING)
  add_test(NAME cli.assembly_context_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/assembly-context-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/assembly-context-reported-test.cmake")
  set_tests_properties(cli.assembly_context_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "assembly context reported: skipped" TIMEOUT 900)
  if(WIN32)
    set_property(TEST cli.assembly_context_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Isolate leaves the components it hides out of a sketch's body geometry
# (mitcad#1702), on the reported design of GitHub #254 under
# MITCAD_MITCAD_REPORTED (an archive, unpacked into the build folder): the
# plane_geometry answer of a sketch in the isolated component lists none of
# the other components' edges, and lists them again after Unisolate
# (skipped without the report's archive).
if(BUILD_TESTING)
  add_test(NAME cli.isolated_sketch_geometry_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/isolated-sketch-geometry-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/isolated-sketch-geometry-reported-test.cmake")
  set_tests_properties(cli.isolated_sketch_geometry_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "isolated sketch geometry reported: skipped" TIMEOUT 900)
  if(WIN32)
    set_property(TEST cli.isolated_sketch_geometry_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# A flat cable laid onto a thin wire's seam at its bend, as
# app.ui-windows-flex lays it in the Floating layout (mitcad#1713): its route
# runs past the node and back, and its solid is still built.
if(BUILD_TESTING)
  add_test(NAME cli.flex_cable_onto_wire COMMAND mitcad-cli run "${scripts}/flex_cable_onto_wire.json")
  if(WIN32)
    set_property(TEST cli.flex_cable_onto_wire APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Tapers on curves the draft cannot lean (mitcad#1749): an ellipse extruded
# at +5 and -20 degrees with the volumes of its offsets (Steiner), and a
# closed spline cut through it with a taper, its wall one face; lines and a
# spline meeting at sharp corners, mitred or trimmed, with their volumes.
if(BUILD_TESTING)
  add_test(NAME cli.f1_taper_curves COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/f1_taper_curves.json")
  if(WIN32)
    set_property(TEST cli.f1_taper_curves APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Annotations rolled back with the timeline (mitcad#1756), on the owner's
# reported design under MITCAD_MITCAD_REPORTED (sketch-mode-overlays/,
# copied into the build folder): with the marker right after the edited
# sketch its material labels on later features' bodies are rolled back and
# none is a warning; at the end none is rolled back (skipped without the
# report's folder).
if(BUILD_TESTING)
  add_test(NAME cli.annotations_rolled_back_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/annotations-rolled-back-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/annotations-rolled-back-reported-test.cmake")
  set_tests_properties(cli.annotations_rolled_back_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "annotations rolled back reported: skipped" TIMEOUT 900)
  if(WIN32)
    set_property(TEST cli.annotations_rolled_back_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Form (mitcad#1757): a box cage edited into a smooth solid and written to
# STEP; a creased one rounded along its crease and drilled; a symmetric one
# extruded with its mirror image, through the OCCT kernel. Files go to the
# test's working directory.
if(BUILD_TESTING)
  set(form_work "${CMAKE_CURRENT_BINARY_DIR}/form")
  file(MAKE_DIRECTORY "${form_work}")
  add_test(NAME cli.form COMMAND mitcad-cli run "${scripts}/form.json")
  set_tests_properties(cli.form PROPERTIES WORKING_DIRECTORY "${form_work}")
  if(WIN32)
    set_property(TEST cli.form APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
# A pipe along a helix whose turns lie closer than its section is wide
# (mitcad#1788): the default 8 mm along four turns rising 5 a turn refused
# at once, before the geometry; 2 mm built with the volume of its length.
if(BUILD_TESTING)
  add_test(NAME cli.pipe_helix_turns COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/pipe_helix_turns.json")
  set_tests_properties(cli.pipe_helix_turns PROPERTIES TIMEOUT 120)
  if(WIN32)
    set_property(TEST cli.pipe_helix_turns APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
endif()
# (A large reported .f3d design imported whole, mitcad#1802, is no ctest
# since mitcad#2845: f3d-reported-house-test.py is a diagnosis script, and
# the facts it checks have narrow tests, listed in its docstring.)

# Fill Cavity (mitcad#1818) on the geometry kernel: a block with a blind V
# slit along a wall's foot and a pocket, filled up to a construction plane
# with analytic volumes; seeds that pick one, the cap moved and offset, and
# a tunnel open below the cap refused in words.
if(BUILD_TESTING)
  add_test(NAME cli.fill_cavity COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fill_cavity.json")
  if(WIN32)
    set_property(TEST cli.fill_cavity APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Sketches on cylindrical and conical faces (mitcad#1768): a dimensioned
# rectangle raised and a text sunk on a rod's side in its developed
# coordinates, the sketch following the rod's diameter, the side split by a
# line around it, the curves' lengths on the face; a rectangle raised on a
# cone's development and the cone's face split by a square.
if(BUILD_TESTING)
  add_test(NAME cli.face_sketch COMMAND mitcad-cli run "${scripts}/face_sketch.json")
  if(WIN32)
    set_property(TEST cli.face_sketch APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Round faces whatever their stored surface (mitcad#1855): Axis Through
# Cylinder, Point at Center and Cylindrical joints on the wall of a hole cut
# from a sketch circle, in a plate and in a sheet body's flange, whose walls
# are B-spline cylinders.
if(BUILD_TESTING)
  add_test(NAME cli.round_faces_recognised
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/round_faces_recognised.json")
  if(WIN32)
    set_property(TEST cli.round_faces_recognised APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Rib Extend Ends from a boss's top edge (mitcad#1857, GitHub #345): an end
# whose continuation passes over the boss's top fills up to the wall below
# the edge, with no warning (f3_rib_extend_rim: two cylinders on a base,
# analytic volumes); the reported rib on its design (skipped without the
# report's archive under MITCAD_MITCAD_REPORTED).
if(BUILD_TESTING)
  add_test(NAME cli.f3_rib_extend_rim COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/f3_rib_extend_rim.json")
  add_test(NAME cli.rib_extend_rim_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/rib-extend-rim-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/rib-extend-rim-reported-test.cmake")
  set_tests_properties(cli.rib_extend_rim_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "rib extend rim reported: skipped" TIMEOUT 900)
  if(WIN32)
    foreach(test cli.f3_rib_extend_rim cli.rib_extend_rim_reported)
      set_property(TEST ${test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endforeach()
  endif()
endif()

# Assembly paths (mitcad#1737): a peg slid through a hole 0.2 mm larger, a
# peg whose lug rests on the rim, a keyed shaft turned in its keyway, on
# the OCCT kernel.
if(BUILD_TESTING)
  add_test(NAME cli.assembly_path COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/assembly_path.json")
  if(WIN32)
    set_property(TEST cli.assembly_path APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# A rounding as large as the side faces beside its edges (GitHub #353,
# mitcad#1819) or whose rounded corners meet (GitHub #403, mitcad#1954, and
# GitHub #536's four upright edges as one feature and as two, mitcad#2312),
# and an edge of such a body rounded or bevelled past the flat faces at its
# ends (GitHub #566, mitcad#2229), and a handle's hole corner rounded past a
# narrow stretch onto the hole's round end (GitHub #667, mitcad#2419;
# geometry.fillet_narrow_face_hole_wall), and a fin's root rounded over a
# slight crease of its wall onto the tip's root (GitHub #845, mitcad#2768;
# geometry.port.2768): the reported designs' dressups are built
# at their size, with no warning or
# information, the side faces taken away, or refused in words (skipped
# without the report's archives under MITCAD_MITCAD_REPORTED; the synthetic
# cases are geometry.suite.dressup_takes_face's blocks and stepped block).
if(BUILD_TESTING)
  add_test(NAME cli.fillet_exact_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-exact-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fillet-exact-reported-test.cmake")
  set_tests_properties(cli.fillet_exact_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "fillet exact reported: skipped" TIMEOUT 900)
  if(WIN32)
    set_property(TEST cli.fillet_exact_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# A chamfer whose chain ends against a shelf's end wall (mitcad#1819): the
# owner's rebuilt case (skipped without `ip65-1819-chamfer/` under
# MITCAD_MITCAD_REPORTED; the synthetic cases are
# geometry.suite.dressup_takes_face's tube with a shelf in its bore).
if(BUILD_TESTING)
  add_test(NAME cli.chamfer_end_wall_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/chamfer-end-wall-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/chamfer-end-wall-reported-test.cmake")
  set_tests_properties(cli.chamfer_end_wall_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "chamfer end wall reported: skipped" TIMEOUT 900)
  if(WIN32)
    set_property(TEST cli.chamfer_end_wall_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Extrude of a sketch on a cylinder's side with Join and Cut and their
# bodies (mitcad#1908, GitHub mitcad/Mitcad#362): a rectangle and a circle
# raised as a Join with its participant and the panel's dormant cut
# targets, sunk as a Cut with its cut_scope, thin walls refused in words.
if(BUILD_TESTING)
  add_test(NAME cli.face_sketch_operations COMMAND mitcad-cli run "${scripts}/face_sketch_operations.json")
  if(WIN32)
    set_property(TEST cli.face_sketch_operations APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# STEP files keep the design's components (mitcad#1915): a design whose
# Arm sub-assembly (placing a Pin twice) is placed twice, the second turned,
# written to STEP (cli.step_tree_export) and read back into a new design
# (cli.step_tree_import): the same tree of occurrences, both Arms one
# component, every placed copy where the design had it within 1e-6 mm.
if(BUILD_TESTING)
  set(step_tree_dir "${CMAKE_CURRENT_BINARY_DIR}/step-tree")
  file(MAKE_DIRECTORY "${step_tree_dir}")
  add_test(NAME cli.step_tree_export
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/step_tree_export.json")
  set_tests_properties(cli.step_tree_export PROPERTIES WORKING_DIRECTORY "${step_tree_dir}"
    FIXTURES_SETUP cli_step_tree)
  add_test(NAME cli.step_tree_import
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/step_tree_import.json")
  set_tests_properties(cli.step_tree_import PROPERTIES WORKING_DIRECTORY "${step_tree_dir}"
    FIXTURES_REQUIRED cli_step_tree)
  if(WIN32)
    foreach(test cli.step_tree_export cli.step_tree_import)
      set_property(TEST ${test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endforeach()
  endif()
endif()

# A FreeCAD document's bend radius changed after the import (mitcad#1930)
# on the reported bent guide of GitHub #372 under MITCAD_MITCAD_REPORTED
# (unpacked into the build folder): the profile sketch on a coordinate
# system that the radius moves follows it, nothing that rebuilt fails, and
# the body reaches 5 mm further (skipped without the report's archive);
# with the radius 13 mm smaller every feature rebuilds and the body stays
# within its pads (mitcad#2009, OCCT port patch 1800); so too at 30, 25, 24
# and 20 mm, the volume on the line through 32 and 45 mm (mitcad#2018,
# OCCT port patches 1801 and 1802), and at 16.8 mm, near its smallest
# radius; at 15 mm the Fillet is refused in words (mitcad#2038, GitHub
# #456). Three imports; the other radii and the STL exports in one opening
# of the saved design.
if(BUILD_TESTING)
  add_test(NAME cli.fcstd_bend_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fcstd-bend-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fcstd-bend-reported-test.cmake")
  set_tests_properties(cli.fcstd_bend_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "fcstd bend reported: skipped" TIMEOUT 900)
  if(WIN32)
    set_property(TEST cli.fcstd_bend_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# Edits of an imported .f3d design recompute (mitcad#1904, GitHub #371):
# the reported design imported, a cut that starts on a construction plane
# parametric, and the tower's height and two other dimensions edited
# (skipped without the report's archive under MITCAD_MITCAD_REPORTED).
# Labelled node-only (mitcad#4946, mitcad#5268): on the machine of the check
# runs it took 312 to 418 s beside the next bundle's build, against 162 to
# 285 s on a node, so in a run with cluster nodes it waits for a node.
if(BUILD_TESTING)
  add_test(NAME cli.f3d_edit_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-edit-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-edit-reported-test.cmake")
  set_tests_properties(cli.f3d_edit_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "f3d edit reported: skipped" TIMEOUT 900
    LABELS node-only)
endif()

# Offset Face on two pieces of split faces at a corner (mitcad#1947,
# GitHub #396): the reported design's pieces by -1 and -4.5 mm (skipped
# without the report's archive under MITCAD_MITCAD_REPORTED).
if(BUILD_TESTING)
  add_test(NAME cli.offset_split_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/offset-split-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/offset-split-reported-test.cmake")
  set_tests_properties(cli.offset_split_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "offset split reported: skipped" TIMEOUT 900)
endif()

# A fillet on a knife edge, where a wall and a circle's cylinder meet
# tangentially (GitHub #415, mitcad#1984): the reported sketch extruded and
# rounded at the cusp, the tip beyond the ball taken away.
if(BUILD_TESTING)
  add_test(NAME cli.fillet_knife_edge COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_knife_edge.json")
endif()

# A knife edge running on into a square edge on its line, a bite cut part of
# the way along a wall (mitcad#1988): the chain rounded, the knife edge
# first, the square edge on its result.
if(BUILD_TESTING)
  add_test(NAME cli.fillet_knife_chain COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_knife_chain.json")
endif()

# Sheet parts by material and process (mitcad#1939): process profiles and
# their allowance methods, laser sheet's finger joints and T-nut slots, a
# kerf bend's slit lattice, the flat-pack generator and board's standard
# boxes, with OCCT's volumes and flat patterns.
if(BUILD_TESTING)
  foreach(script sheet_process_allowances sheet_laser_joints sheet_kerf_bend sheet_flat_pack sheet_board_box sheet_board_polypropylene sheet_glue_flap
                 sheet_board_0203 sheet_board_0206 sheet_board_0421 sheet_board_0426 sheet_board_0427
                 sheet_board_0470 sheet_board_0471 sheet_fold_beside_port sheet_board_0427_polypropylene)
    add_test(NAME cli.${script} COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/${script}.json")
  endforeach()
  # A work cap (mitcad#6782): planes keep the walls of these boxes apart at
  # every Fold, so OCCT's self-interference check, most of a box's time where
  # it runs, runs at none. The line that fails says which walls were not
  # shown apart.
  foreach(script sheet_board_box sheet_board_0203 sheet_board_0421 sheet_board_0427 sheet_board_0427_polypropylene)
    set_tests_properties(cli.${script} PROPERTIES ENVIRONMENT "MITCAD_LOG_TIMING=1"
      FAIL_REGULAR_EXPRESSION "checked for collisions [1-9]")
  endforeach()
endif()

# The reported nut design's two roundings that left pieces between their own
# blend faces (mitcad#1858), found by its content id under
# MITCAD_MITCAD_REPORTED and recomputed in a copy: both ok, no warning, each
# under 10 s (skipped without the design).
if(BUILD_TESTING)
  add_test(NAME cli.dressup_blend_remnants_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/dressup-blend-remnants-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/dressup-blend-remnants-reported-test.cmake")
  set_tests_properties(cli.dressup_blend_remnants_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "dressup blend remnants reported: skipped" TIMEOUT 1800)
  if(WIN32)
    set_property(TEST cli.dressup_blend_remnants_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# A crash inside OCCT's STEP reader while a STEP file is opened (mitcad#2028,
# MITCAD_TEST_OCCT_CRASH=step): the import fails with the error that the
# STEP file could not be read, OCCT's message in its detail (what
# mitcad-cli prints), not a crash.
if(BUILD_TESTING)
  if(WIN32)
    set(step_crash_error "step: ACCESS VIOLATION")
  elseif(APPLE)
    set(step_crash_error "step: SIG(SEGV|BUS)")
  else()
    set(step_crash_error "step: SIGSEGV")
  endif()
  add_test(NAME cli.occt_crash_step COMMAND mitcad-cli import "${CMAKE_CURRENT_BINARY_DIR}/holed-block.step")
  set_tests_properties(cli.occt_crash_step PROPERTIES ENVIRONMENT "MITCAD_TEST_OCCT_CRASH=step"
    FIXTURES_REQUIRED cli_step PASS_REGULAR_EXPRESSION "mitcad-cli: .*cannot read STEP file .*${step_crash_error}")
endif()

# GitHub #449's design (mitcad#2039, port patch 1830), found by its content
# id under MITCAD_MITCAD_REPORTED and opened in a copy: the concave edge
# whose ends meet a wall's side running on tangentially into two curved
# faces rounded and chamfered with 1 mm, each one valid solid without a note
# (skipped without the design).
if(BUILD_TESTING)
  add_test(NAME cli.fillet_tangent_seam_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-tangent-seam-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fillet-tangent-seam-reported-test.cmake")
  set_tests_properties(cli.fillet_tangent_seam_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "fillet tangent seam reported: skipped" TIMEOUT 900)
endif()

# The bent guide of GitHub #372 near its smallest bend radius (mitcad#2038,
# GitHub #456): at 16.8 mm through the import and set_parameter every
# feature rebuilds within the pads; at 15 mm the Fillet is refused in words
# (skipped without the report's archive under MITCAD_MITCAD_REPORTED).
if(BUILD_TESTING)
  add_test(NAME cli.fcstd_bend_limit_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fcstd-bend-limit-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fcstd-bend-limit-reported-test.cmake")
  set_tests_properties(cli.fcstd_bend_limit_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "fcstd bend limit reported: skipped" TIMEOUT 1800)
endif()

# The reported nut design's Chamfer8, which left 16 pieces of the end face
# at the corners of a chain rounded more tightly than it reaches without a
# word (mitcad#1821), found by its content id under MITCAD_MITCAD_REPORTED
# and opened in a copy: its bevels meet at a mitre there, no piece left and
# no warning (skipped without the design).
if(BUILD_TESTING)
  add_test(NAME cli.chamfer_remnants_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/chamfer-remnants-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/chamfer-remnants-reported-test.cmake")
  set_tests_properties(cli.chamfer_remnants_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "chamfer remnants reported: skipped" TIMEOUT 1800)
endif()

# GitHub #466's Shell (mitcad#2050): the reporter's plate with a cylinder on
# a rounded corner, its foot rounded, shelled 2 mm inside with the
# cylinder's top and the plate's bottom open, builds into one solid with
# 2 mm walls; GitHub #829's two equal pipes joined (mitcad#2850), the three
# ends open, 2 mm inside Sharp and Rounded, one body each (skipped without
# the report's archive under MITCAD_MITCAD_REPORTED; the synthetic shells
# are geometry.shell_*).
if(BUILD_TESTING)
  add_test(NAME cli.shell_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/shell-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/shell-reported-test.cmake")
  set_tests_properties(cli.shell_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "shell reported: skipped" TIMEOUT 900)
endif()

# The owner's loft from a circle to a slot (mitcad#2141, mitcad#2143),
# found by its content ids under MITCAD_MITCAD_REPORTED and opened in a
# copy: the solid loft shells 2 mm inside with the slot's end removed, the
# surface loft thickens 1 mm to each side and symmetric (skipped without the
# designs).
if(BUILD_TESTING)
  add_test(NAME cli.loft_circle_slot_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/loft-circle-slot-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/loft-circle-slot-reported-test.cmake")
  set_tests_properties(cli.loft_circle_slot_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "loft circle slot reported: skipped" TIMEOUT 900)
endif()

# Extend of a planar surface body's slanted edge (mitcad#2056, GitHub #462):
# the reported design, found by its content id under MITCAD_MITCAD_REPORTED,
# its slanted edge extended by 26 along the long edges continued, the new
# end edge parallel to it (skipped without the design).
if(BUILD_TESTING)
  add_test(NAME cli.extend_slanted_plane_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/extend-slanted-plane-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/extend-slanted-plane-reported-test.cmake")
  set_tests_properties(cli.extend_slanted_plane_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "extend slanted plane reported: skipped" TIMEOUT 600)
endif()

# The reported design's sketch pattern with its spacing set to a driven
# length of its own sketch (mitcad#2057, GitHub #470), found by its content
# id under MITCAD_MITCAD_REPORTED and unpacked into a folder of its own:
# accepted, the copies that far and following a new measure (skipped
# without the design).
if(BUILD_TESTING)
  add_test(NAME cli.pattern_spacing_driven_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/pattern-spacing-driven-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/pattern-spacing-driven-reported-test.cmake")
  set_tests_properties(cli.pattern_spacing_driven_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "pattern spacing driven reported: skipped" TIMEOUT 300)
endif()

# A reported sheet-metal design keeps its sheet (mitcad#2117, GitHub #497),
# found by its content id under MITCAD_MITCAD_REPORTED: its edge flanges,
# Unfold and Refold parametric and verified, its bodies the file's by
# volume, and a valid sheet with a flat pattern at the end (skipped without
# the design).
if(BUILD_TESTING)
  add_test(NAME cli.f3d_sheet_unfold_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-sheet-unfold-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-sheet-unfold-reported-test.cmake")
  set_tests_properties(cli.f3d_sheet_unfold_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "f3d sheet unfold reported: skipped" TIMEOUT 1800)
endif()

# An Extrude Cut up to a face behind its profiles (mitcad#2118) on the
# reported design of GitHub mitcad/Mitcad#492, unpacked from its report's
# zip: the cut turns round to reach the face and cuts its slots (skipped
# without the design).
if(BUILD_TESTING)
  add_test(NAME cli.extrude_cut_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/extrude-cut-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/extrude-cut-reported-test.cmake")
  set_tests_properties(cli.extrude_cut_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "extrude cut reported: skipped" TIMEOUT 600)
endif()

# Mirror and patterns of a scoped Extrude Cut beside another component's
# body it does not reach (mitcad#2126, GitHub #495), on the reported design
# found by its content id under MITCAD_MITCAD_REPORTED and unpacked into a
# work folder: both repeat the pocket in its own component (skipped without
# the design).
if(BUILD_TESTING)
  add_test(NAME cli.scoped_cut_mirror_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/scoped-cut-mirror-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/scoped-cut-mirror-reported-test.cmake")
  set_tests_properties(cli.scoped_cut_mirror_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "scoped cut mirror reported: skipped" TIMEOUT 600)
endif()

# GitHub #517's Y tube (mitcad#2140, port patch 2140), found by its content
# id under MITCAD_MITCAD_REPORTED and opened in a copy: the crotch's Fillet1
# at 6 and 50 mm and the reporter's Shell (the three ends open, 2 mm inside,
# Sharp) after each, one valid solid without a note (skipped without the
# design).
if(BUILD_TESTING)
  add_test(NAME cli.y_tube_crotch_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/y-tube-crotch-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/y-tube-crotch-reported-test.cmake")
  set_tests_properties(cli.y_tube_crotch_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "y tube crotch reported: skipped" TIMEOUT 900)
endif()

# GitHub #527's design (mitcad#2174), found by its content id under
# MITCAD_MITCAD_REPORTED and copied: export-drawing's top view as the
# reporter wrote it draws each of the six placements of its component at
# its place and prints "1 bodies in 6 placements"; a hidden occurrence is
# left out (skipped without the design).
if(BUILD_TESTING)
  add_test(NAME cli.drawing_placements_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/drawing-placements-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/drawing-placements-reported-test.cmake")
  set_tests_properties(cli.drawing_placements_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "drawing placements reported: skipped" TIMEOUT 300)
endif()

# GitHub #526's reduced pipe network (mitcad#2175), a format-63 .sc design
# found by its content id under MITCAD_MITCAD_REPORTED: no newer-design
# warning, its three sketches 3D sketches, one Pipe per line of each round
# tube member with the file's diameter and wall, every feature parametric
# and every body valid (skipped without the file).
if(BUILD_TESTING)
  add_test(NAME cli.solidcraft_pipe_network_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/solidcraft-pipe-network-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/solidcraft-pipe-network-reported-test.cmake")
  set_tests_properties(cli.solidcraft_pipe_network_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "solidcraft pipe network reported: skipped" TIMEOUT 600)
endif()

# An extrude edited from Join to New Component takes its fillets along
# (mitcad#2185), on the reported design found by its content id in
# extrude-new-component-fillets/ under MITCAD_MITCAD_REPORTED: the fillets
# compute in the component it makes, on its body; undone, and edited back
# to Join, as saved; New Body puts them on its body without a move
# (skipped without the design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.extrude_new_component_fillets_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/extrude-new-component-fillets-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/extrude-new-component-fillets-reported")
    set_tests_properties(cli.extrude_new_component_fillets_reported PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "extrude new component fillets reported: skipped")
  endif()
endif()

# GitHub #560's design (mitcad#2208), found by its content id under
# MITCAD_MITCAD_REPORTED and opened in a copy: the rounding wider than the
# riser beside its edge, which goes on tangentially into a half disc, takes
# the riser away and rolls on over the disc at its exact size, before the
# design's other fillet (its own order), alone and after it: one valid
# solid without a note, the
# volume exact, within the body's box (skipped without the design).
if(BUILD_TESTING)
  add_test(NAME cli.fillet_narrow_face_tangent_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-narrow-face-tangent-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fillet-narrow-face-tangent-reported-test.cmake")
  set_tests_properties(cli.fillet_narrow_face_tangent_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "fillet narrow face tangent reported: skipped" TIMEOUT 900)
endif()

# mitcad-cli export to .glb and .gltf (mitcad#2210, gltf.cpp): File >
# Export's glTF writer (app/web/GltfExport.hpp) with the web page's bodies
# (app/web/WebBodies.cpp), reading the model as the main window answers it
# (app/web/DocumentContext.hpp); with the render sources above (the
# appearances, the meshes), not the page's viewer. test_gltf_export builds
# the same sources.
set(mitcad_cli_gltf_sources
  "${app}/framework/Command.cpp" "${app}/framework/Command.hpp"
  "${app}/web/DocumentContext.hpp" "${app}/web/GltfExport.cpp" "${app}/web/GltfExport.hpp"
  "${app}/web/WebBodies.cpp" "${app}/web/WebGlb.cpp" "${app}/web/WebGlb.hpp" "${app}/web/WebPage.hpp")
target_sources(mitcad-cli PRIVATE gltf.cpp gltf.hpp ${mitcad_cli_gltf_sources})
if(BUILD_TESTING)
  # mitcad-cli's .glb and .gltf files of a component placed three times
  # checked, and compared with the application's writer called as File >
  # Export calls it, without a window (gltf-export-test.cmake).
  add_executable(test_gltf_export test-gltf-export.cpp ${mitcad_cli_gltf_sources}
    "${app}/framework/Appearances.cpp" "${app}/framework/Appearances.hpp"
    "${app}/render/DocumentScene.cpp" "${app}/render/DocumentScene.hpp"
  "${app}/render/RenderBatch.cpp" "${app}/render/RenderBatch.hpp"
    "${app}/render/RenderDevice.cpp" "${app}/render/RenderDevice.hpp"
    "${app}/render/RenderMesh.cpp" "${app}/render/RenderMesh.hpp"
    "${app}/render/RenderScene.cpp" "${app}/render/RenderScene.hpp")
  mitcad_utf8_code_page(test_gltf_export)
  set_target_properties(test_gltf_export PROPERTIES AUTOMOC ON)
  target_include_directories(test_gltf_export PRIVATE "${app}")
  target_include_directories(test_gltf_export SYSTEM PRIVATE "${MITCAD_CGLTF_INCLUDE_DIR}")
  target_link_libraries(test_gltf_export PRIVATE mitcad_ffi mitcad_geometry mitcad_geometry_io Qt6::Gui TKMesh
    TKFillet TKPrim TKTopAlgo TKGeomBase TKG3d TKBRep mitcad_warnings)
  if(APPLE)
    target_link_libraries(test_gltf_export PRIVATE mitcad_mac_work)
  endif()
  add_test(NAME cli.export_gltf
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DTEST=$<TARGET_FILE:test_gltf_export>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/export-gltf"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/gltf-export-test.cmake")
  set_tests_properties(cli.export_gltf PROPERTIES TIMEOUT 300)
endif()

# Cell Grid (mitcad#2238): hexagons and circles cut from a plate with
# analytic volumes, whole, snapped and trimmed edge cells, through all, a
# circle keep-out, and a fillet on a cell's edge through a change of the
# plate's size.
if(BUILD_TESTING)
  add_test(NAME cli.cell_grid COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/cell_grid.json")
endif()

# Every script's design exported as a script and replayed (mitcad#2245).
if(BUILD_TESTING)
  include("${CMAKE_CURRENT_SOURCE_DIR}/script-round-trip-tests.cmake")
endif()

# GitHub #553's design (mitcad#2193), found by its content id under
# MITCAD_MITCAD_REPORTED and opened in a copy: a lip's edge rounded with 2,
# Tangent Chain off, where it runs smoothly into a pocket wall's rounding of
# radius 2: the rounding ends against that rounding, one valid solid without
# a note (skipped without the design).
if(BUILD_TESTING)
  add_test(NAME cli.fillet_face_end_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-face-end-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fillet-face-end-reported-test.cmake")
  set_tests_properties(cli.fillet_face_end_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "fillet face end reported: skipped" TIMEOUT 600)
endif()

# The reported wave-shaped model and the other program's result of it
# (mitcad#2228), found by their content ids in wavy-fillet/ under
# MITCAD_MITCAD_REPORTED: each top edge along the waves rounded at 2.5, 3,
# 5, 8.5 and 8.7 mm, one valid solid each; the .f3d's fillet (8.7 mm)
# built, parametric with its bodies as the file's within 0.1 % with as
# many faces, or within the difference the test names (skipped without
# the files).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.wavy_fillet_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wavy-fillet-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/wavy-fillet-reported")
    set_tests_properties(cli.wavy_fillet_reported PROPERTIES TIMEOUT 1800
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "wavy fillet reported: skipped")
  endif()
endif()

# GitHub #592's design (mitcad#2291), found by its content id under
# MITCAD_MITCAD_REPORTED and opened in a copy: the top's edge rounded with 3
# past a cut-out's rim rounded with 2, the cut-out's axis in the top's
# plane: the roundings join at the rim's own ball (the port's patch 2291),
# one valid solid without a warning and no face under 0.01 mm2; with 2 for
# both as clean as before (skipped without the design; the synthetic case
# is geometry.port.2291).
if(BUILD_TESTING)
  add_test(NAME cli.fillet_tight_rim_corner_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-tight-rim-corner-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fillet-tight-rim-corner-reported-test.cmake")
  set_tests_properties(cli.fillet_tight_rim_corner_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "fillet tight rim corner reported: skipped" TIMEOUT 600)
endif()

# GitHub #582's design (mitcad#2272), found by its content id under
# MITCAD_MITCAD_REPORTED and opened in a copy: a nozzle's foot that crosses
# the line where a dome runs on tangentially into a tube, rounded with 1.5
# on the original nozzle (picked by either edge of its chain), on a pattern
# copy, and in the rounding the pattern repeats together with the flange's
# chamfer, every copy rounded and chamfered (mitcad#2372): one valid solid
# at the exact size without a note each (skipped without the design; the synthetic
# case is geometry.fillet_nozzle_dome_junction).
if(BUILD_TESTING)
  add_test(NAME cli.fillet_nozzle_dome_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-nozzle-dome-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fillet-nozzle-dome-reported-test.cmake")
  set_tests_properties(cli.fillet_nozzle_dome_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "fillet nozzle dome reported: skipped" TIMEOUT 900)
endif()

# Simulation studies (mitcad#1335): set up, checked against the design,
# changed and undone on the real kernel, then read back from the saved file.
if(BUILD_TESTING)
  set(simulation_design "${CMAKE_CURRENT_BINARY_DIR}/simulation-study.mitcad")
  add_test(NAME cli.simulation_study
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_study.json" --save "${simulation_design}")
  set_tests_properties(cli.simulation_study PROPERTIES FIXTURES_SETUP cli_simulation_study)
  add_test(NAME cli.simulation_study_reopened
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_study_reopened.json"
            --open "${simulation_design}")
  set_tests_properties(cli.simulation_study_reopened PROPERTIES FIXTURES_REQUIRED cli_simulation_study)
  # mitcad-cli simulate on the saved design (mitcad#2630): the cantilever
  # (100 x 10 x 10 steel, 100 N at its tip, its load case Service with 1.5
  # times its weight) meshed by the analysis mesher and solved; the tip's
  # largest displacement is Timoshenko's 0.192 mm (bending 0.1905 mm, shear
  # 0.0015 mm, the weight's under 0.0001 mm), which the regular expression
  # reads to 0.18 to 0.20 mm (the case's keys sorted: max_displacement's
  # value just before max_von_mises).
  add_test(NAME cli.simulate_cantilever
    COMMAND mitcad-cli simulate "${simulation_design}" Cantilever
            --cache "${CMAKE_CURRENT_BINARY_DIR}/simulation-cache")
  set_tests_properties(cli.simulate_cantilever PROPERTIES FIXTURES_REQUIRED cli_simulation_study
    PASS_REGULAR_EXPRESSION "\"value\":0[.]1[89][0-9]*},\"max_von_mises\"")
endif()

# Modal and buckling studies (mitcad#3276): set up and checked on the real
# kernel (a free body's modal study is ready without supports; a prestress
# or a buckling study needs them).
if(BUILD_TESTING)
  add_test(NAME cli.simulation_modal_study
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_modal_study.json")
endif()

# Thermal and thermal stress studies (mitcad#3277): set up and checked
# against the design on the real kernel (conductivity, expansion, faces,
# the thermal study a thermal stress study takes its temperatures from).
if(BUILD_TESTING)
  add_test(NAME cli.simulation_thermal_study
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_thermal_study.json")
endif()

# Nonlinear studies (mitcad#3279): a bar on the real kernel, meshed by the
# analysis mesher, stretched past yield in load steps (bilinear hardening),
# its last step on the bilinear law; an edit makes the results out of date.
if(BUILD_TESTING)
  add_test(NAME cli.simulation_nonlinear_study
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_nonlinear_study.json")
endif()

# Show Mesh and the study's report (mitcad#3352): simulation_mesh and
# simulation_report on a cantilever meshed and solved on the real kernel;
# mitcad-cli simulate --report on the saved cantilever of
# cli.simulation_study, its HTML page read; an owner's design of the private
# test files (MITCAD_DESIGN_CORPUS, found by its content id and copied into
# the test's folder) set up, meshed, solved, its results and report read,
# then taken from the results folder by mitcad-cli simulate for the saved
# study (skipped without the design).
if(BUILD_TESTING)
  add_test(NAME cli.simulation_views
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_views.json")
  add_test(NAME cli.simulate_report
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DDESIGN=${CMAKE_CURRENT_BINARY_DIR}/simulation-study.mitcad" "-DSTUDY=Cantilever"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/simulate-report"
            "-DEXPECT=Shop steel|<h3>Reactions: Service</h3>|<h3>Load cases</h3>"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/simulate-report-test.cmake")
  set_tests_properties(cli.simulate_report PROPERTIES FIXTURES_REQUIRED cli_simulation_study)
  add_test(NAME cli.simulate_owner_design
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/simulate-owner-design"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/simulate-owner-design-test.cmake")
  set_tests_properties(cli.simulate_owner_design PROPERTIES
    SKIP_REGULAR_EXPRESSION "simulate owner design: skipped" TIMEOUT 900)
endif()

# Bolts found on the design (mitcad#3355): a bolt body with a modelled
# thread through two plates (one bolt, its section in the upper plate's
# middle, kept when found again, gone through one plate), and an inserted
# library screw made by the fastener generator through two plates (its
# size from the library item; needs Python).
if(BUILD_TESTING)
  add_test(NAME cli.simulation_bolts_thread
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_bolts_thread.json")
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(GIT_FOUND AND Python3_Interpreter_FOUND)
    add_test(NAME cli.simulation_bolts_library
      COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DPYTHON=${Python3_EXECUTABLE}"
              "-DGENERATOR=${PROJECT_SOURCE_DIR}/tools/libraries/make-fastener-library.py"
              "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/simulation-bolts-library"
              -P "${CMAKE_CURRENT_SOURCE_DIR}/simulation-bolts-library-test.cmake")
  endif()
endif()

# Topology studies (mitcad#3281): a block on the real kernel optimised on a
# voxel grid to a target volume, its shape checked by a static analysis and
# made a body of the design (Convert Mesh, Faceted solid) in one undo step;
# an edit makes the results out of date.
if(BUILD_TESTING)
  add_test(NAME cli.simulation_topology_study
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_topology_study.json")
endif()

# A test's PASS_REGULAR_EXPRESSION is a list: a ';' in its text splits it
# into alternatives of which any one passes, so that the test no longer
# checks what it says (mitcad#1913). Write '.' for a ';' of the output.
if(BUILD_TESTING)
  get_property(cli_tests DIRECTORY PROPERTY TESTS)
  foreach(test IN LISTS cli_tests)
    get_test_property(${test} PASS_REGULAR_EXPRESSION pass)
    list(LENGTH pass alternatives)
    if(alternatives GREATER 1)
      message(SEND_ERROR "${test}: its PASS_REGULAR_EXPRESSION holds a ';', which makes it ${alternatives} alternatives of which any one passes: write '.' for it")
    endif()
  endforeach()
endif()

# MitCad Cloud projects (mitcad#1957): mitcad-cli cloud command and the
# stand-in service of the UI tests (cloud test-server). The client's own
# tests are core/cloud's (cargo test, against the same stand-in).
target_sources(mitcad-cli PRIVATE cloud.cpp cloud.hpp)

# A base view of a sheet-metal body's Flat Pattern (mitcad#2280): its blank,
# its bend lines in their two line types with their notes, dimensions on it,
# the flange and the pattern's side followed, the view kept while the
# pattern cannot be made.
if(BUILD_TESTING)
  add_test(NAME cli.drawing_flat_pattern_view
           COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/drawing_flat_pattern_view.json")
endif()

# URDF export for ROS 2 (mitcad#2100): a small mechanism exported to a
# package folder, its files and structure checked (check_urdf too where it
# is installed).
if(BUILD_TESTING)
  add_test(NAME cli.export_urdf
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPT=${CMAKE_CURRENT_SOURCE_DIR}/tests/urdf_export.json"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/urdf-export"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/urdf-export-test.cmake")
endif()

# Split Body with a face of another component's body as the Splitting Tool
# (mitcad#2318, follow-up of mitcad#2299), on GitHub #588's design found by
# its content id under MITCAD_MITCAD_REPORTED, with the real kernel: the
# body the reporter split, cut by the other component's face picked through
# its occurrence (tool_links, as the panel writes it), gives two solids of
# its volume at the face's height, and the other component stays as it was
# (skipped without the design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.split_body_other_component_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/split-body-other-component-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/split-body-other-component-reported")
    set_tests_properties(cli.split_body_other_component_reported PROPERTIES TIMEOUT 1200
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "split body other component reported: skipped")
  endif()
endif()

# GitHub #608's design (mitcad#2330, fillet-full-round-order-reported-test.cmake,
# skipped without it): the rounding wider than the riser (Fillet2) and a
# rounding of a corner of the bottom it touches (Fillet1, at 11 and as a
# Full Round) in both orders: each ok without a note, no sliver face, no lip
# of Fillet2's rounding past Fillet1's, the same volume in both orders.
if(BUILD_TESTING)
  add_test(NAME cli.fillet_full_round_order_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-full-round-order-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fillet-full-round-order-reported-test.cmake")
  set_tests_properties(cli.fillet_full_round_order_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "fillet full round order reported: skipped" TIMEOUT 900)
endif()

# Boundary Surface's Network whose curves run on past the outer crossing
# curves (mitcad#2333, GitHub #609): the reported network rebuilt as a
# design, found by its content id under MITCAD_MITCAD_REPORTED, builds one
# face through all five curves between the outer crossings (skipped
# without the design).
if(BUILD_TESTING)
  add_test(NAME cli.boundary_network_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/boundary-network-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/boundary-network-reported-test.cmake")
  set_tests_properties(cli.boundary_network_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "boundary network reported: skipped" TIMEOUT 600)
endif()

# Lofts along two rails (mitcad#2373, follow-up of mitcad#2320,
# loft-rails-reported-test.py): the forum's four-section bottle built by
# tests/loft_rails_four_sections.json, and GitHub #607's and #610's designs
# found by their content ids under MITCAD_MITCAD_REPORTED (skipped without
# them): each loft builds, both rails lie on it within 1e-4 mm, and the
# mirrored cases are their own mirror images in x within 1e-6 mm with each
# rail the side's outermost line at and between all sections within
# 1e-4 mm (mitcad#2374, mitcad#2533, test_probe_loft_outermost on the body
# exported as .brep). --verbose prints each run's time and its steps of a
# second or more into the test's output (mitcad#2534: where the time goes is
# then in every check's log).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.loft_rails_four_sections
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/loft-rails-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>" --case forum --verbose
              --probe "$<TARGET_FILE:test_probe_loft_outermost>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/loft-rails-four-sections")
    set_tests_properties(cli.loft_rails_four_sections PROPERTIES TIMEOUT 600
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
    # The reported designs one ctest each (mitcad#4858: #607, #610 as saved
    # and its 15 mm variant one after another took over five minutes).
    foreach(loft_part IN ITEMS 607 610-as-saved 610-15mm)
      string(REPLACE "-" "_" loft_test "${loft_part}")
      add_test(NAME cli.loft_rails_reported.${loft_test}
        COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/loft-rails-reported-test.py"
                --cli "$<TARGET_FILE:mitcad-cli>" --case reported --part ${loft_part} --verbose
                --probe "$<TARGET_FILE:test_probe_loft_outermost>"
                --work "${CMAKE_CURRENT_BINARY_DIR}/loft-rails-reported-${loft_part}")
      set_tests_properties(cli.loft_rails_reported.${loft_test} PROPERTIES TIMEOUT 1200
        ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
        SKIP_REGULAR_EXPRESSION "loft rails reported: skipped")
    endforeach()
  endif()
endif()

# Replace Face of a cylinder's round top onto a slanted planar face
# (mitcad#2382, GitHub #643): the reported design, found by its content id
# under MITCAD_MITCAD_REPORTED, two cylinder tops replaced by a slanted
# surface strip's plane, each an ellipse on it (skipped without the design).
if(BUILD_TESTING)
  add_test(NAME cli.replace_face_tilted_round_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/replace-face-tilted-round-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/replace-face-tilted-round-reported-test.cmake")
  set_tests_properties(cli.replace_face_tilted_round_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "replace face tilted round reported: skipped" TIMEOUT 600)
endif()

# Shells with Sharp corners on reporters' designs (GitHub #642 and #645,
# mitcad#2383, mitcad#2415), found by their content ids under
# MITCAD_MITCAD_REPORTED and opened in a copy: the revolved cone with five
# notches through its wall shells 2 mm inside, Sharp (OCCT port patch
# 2383); the disk with an arm tangent to it, its seam on the tangent line,
# 2, 1 and 5 mm, and #645's loft cut to a slot, closed, 2 mm (patch 2415),
# with its top open, 2 and 1 mm, Sharp and Rounded (patch 2462); the cone
# shelled again with the step's top at 3 mm, a wall of its own
# (mitcad#2443); #645's loft with its top open at 3 mm, Sharp, and with its
# top rounding suppressed, 1 to 3 mm, Sharp and Rounded (patch 2494);
# GitHub #720's disk with ball-ended grooves on its flat sides, its round
# ends open, 2 and 3 mm, Sharp (patch 2542); GitHub #800's flange top at a
# wall of its own of 7.99 and exactly 8 mm, the flange's height, its bottom
# open (patch 2698); GitHub #974's stepped tapered body, its top and bottom
# open, 3 mm, Sharp (mitcad#2952); skipped without the designs.
if(BUILD_TESTING)
  add_test(NAME cli.shell_sharp_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/shell-sharp-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/shell-sharp-reported-test.cmake")
  set_tests_properties(cli.shell_sharp_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "shell sharp reported: skipped" TIMEOUT 900)
endif()

# The rules' corner relief at flange corners (mitcad#2342): Flanges on two
# adjacent edges and a flange on several edges, Rectangular, Round and Tear,
# a width inside the bends' crossing zone, the version flag, a flange's own
# relief and a Corner Relief feature that overrides the rules'.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_flange_corner_relief
    COMMAND mitcad-cli run "${scripts}/sheet_flange_corner_relief.json")
  add_test(NAME cli.sheet_flange_edges_corner_relief
    COMMAND mitcad-cli run "${scripts}/sheet_flange_edges_corner_relief.json")
endif()

# The three Corner Relief types at the corners of a flange on four edges,
# with the reported rules (mitcad#2411): Rectangular, Round and Tear give
# three different corners, measured from the tangent lines' inner corner.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_flange_corner_relief_types
    COMMAND mitcad-cli run "${scripts}/sheet_flange_corner_relief_types.json")
endif()

# The same on the reported design of GitHub #614 under MITCAD_MITCAD_REPORTED
# (mitcad#2424): as saved, then Rectangular, Round and Tear 1 mm, three
# different corners and a valid flat pattern each; skipped without the file.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_flange_corner_relief_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sheet-flange-corner-relief-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/sheet-flange-corner-relief-reported-test.cmake")
  set_tests_properties(cli.sheet_flange_corner_relief_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "sheet flange corner relief reported: skipped" TIMEOUT 600)
endif()

# A sketch on a drafted face after the Draft's fixed plane changes
# (mitcad#2408, follow-up of mitcad#2351, GitHub #622): the reported design,
# found by its content id under MITCAD_MITCAD_REPORTED, recomputes with the
# Draft about the offset plane, its sketch on the drafted face; the sketch
# follows the face through plane edits and is redefined onto it (skipped
# without the design).
if(BUILD_TESTING)
  add_test(NAME cli.draft_neutral_plane_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/draft-neutral-plane-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/draft-neutral-plane-reported-test.cmake")
  set_tests_properties(cli.draft_neutral_plane_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "draft neutral plane reported: skipped" TIMEOUT 600)
endif()

# Convert to Sheet Metal on the reported rectangle-to-round transition
# (mitcad#2435): its loft's sides refused as bending two ways, its neck's
# split cylinder made a sheet with an exact blank (skipped without
# `github-684/` under MITCAD_MITCAD_REPORTED; the synthetic cases are
# cli.sheet_convert_curved).
if(BUILD_TESTING)
  add_test(NAME cli.sheet_convert_curved_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sheet-convert-curved-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/sheet-convert-curved-reported-test.cmake")
  set_tests_properties(cli.sheet_convert_curved_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "sheet convert curved reported: skipped" TIMEOUT 600)
endif()

# GitHub #635's design (mitcad#2365), found by its content id under
# MITCAD_MITCAD_REPORTED and opened in a copy: the block's end edges rounded
# where a counterbore's rim comes 1 mm from each end face, each counterbore's
# wall cutting its rounding alike at both ends (OCCT port patch 2365): one
# valid solid without a note, the volumes and the faces beside the
# counterbores the mirror image's (skipped without the design).
if(BUILD_TESTING)
  add_test(NAME cli.fillet_counterbore_seam_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-counterbore-seam-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fillet-counterbore-seam-reported-test.cmake")
  set_tests_properties(cli.fillet_counterbore_seam_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "fillet counterbore seam reported: skipped" TIMEOUT 900)
endif()

# Turn Roughing along a concave R15 shoulder fillet (mitcad#2420, GitHub
# #668): the reported shaft, found by its content id under
# MITCAD_MITCAD_REPORTED, opened through mitcad-cli mcp; its turning profile,
# the roughing's arc, the program's G2 and the simulated stock against the
# CAD fillet (skipped without the design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.turn_fillet_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/turn-fillet-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/turn-fillet-reported")
    set_tests_properties(cli.turn_fillet_reported PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "turn fillet reported: skipped")
  endif()
endif()

# GitHub #577's design (mitcad#2380), found by its content id under
# MITCAD_MITCAD_REPORTED and opened in a copy: the benchmark's last step, a
# circular pattern of the nozzle's features with its chamfers and roundings,
# one valid solid without a note, every copy chamfered and rounded (skipped
# without the design; GitHub #582's design is cli.fillet_nozzle_dome_reported).
if(BUILD_TESTING)
  add_test(NAME cli.fillet_dome_pattern_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-dome-pattern-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fillet-dome-pattern-reported-test.cmake")
  set_tests_properties(cli.fillet_dome_pattern_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "fillet dome pattern reported: skipped" TIMEOUT 900)
  # A circular pattern of a boss and a hole through all in it (mitcad#2380):
  # each copy of the hole reaches through the boss's copy before it, also
  # where the bodies before the pattern end short of the copy.
  add_test(NAME cli.pattern_through_all_copied_boss
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/pattern_through_all_copied_boss.json")
endif()

# GitHub #620's design (mitcad#2352), found by its content id under
# MITCAD_MITCAD_REPORTED and opened in a copy: three tangent-chained edges
# round a pocket's rim rounded with 1.5 (the design's suppressed Fillet14),
# which 0.71.0 refused at a corner past a narrow face: one closed solid
# without a note, the rounding at 1.5, the volume pinned; Fillet15 after it
# as well (skipped without the design; the synthetic ledge case is
# geometry.fillet_ledge_rising_face).
if(BUILD_TESTING)
  add_test(NAME cli.fillet_rim_corner_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-rim-corner-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fillet-rim-corner-reported-test.cmake")
  set_tests_properties(cli.fillet_rim_corner_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "fillet rim corner reported: skipped" TIMEOUT 900)
endif()

# A mirror of a boss extruded to the next face (mitcad#2430): Adjust builds
# the image again, ending on the lower face on its side; Identical reflects
# the finished boss, which reaches nothing there.
if(BUILD_TESTING)
  add_test(NAME cli.mirror_to_next COMMAND mitcad-cli run "${scripts}/mirror_to_next.json")
endif()

# GitHub #640's design (mitcad#2430), found by its content id under
# MITCAD_MITCAD_REPORTED and unpacked into a work folder: its mirror, saved
# without a compute option, keeps its result; edited to Adjust, the mirrored
# extrusions are built again at the image (skipped without the design).
if(BUILD_TESTING)
  add_test(NAME cli.mirror_to_next_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/mirror-to-next-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/mirror-to-next-reported-test.cmake")
  set_tests_properties(cli.mirror_to_next_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "mirror to next reported: skipped" TIMEOUT 600)
endif()

# A mirror of a rib and of a web To Next (mitcad#2431): Adjust builds each
# again at the image, down to the lower face on its side, its thickness on
# the image's side; Identical reflects the finished rib, which reaches
# nothing there.
if(BUILD_TESTING)
  add_test(NAME cli.mirror_rib_to_next COMMAND mitcad-cli run "${scripts}/mirror_rib_to_next.json")
endif()

# A pattern of a mirror of a boss extruded to the next face (mitcad#2432):
# with Adjust the mirrored boss is built again at each copy and ends on the
# lower face there; a mirror with Identical gives the pattern its reflected
# finished tool, whose copy reaches nothing.
if(BUILD_TESTING)
  add_test(NAME cli.mirror_pattern_to_next
    COMMAND mitcad-cli run "${scripts}/mirror_pattern_to_next.json")
endif()

# A lip on the top edge of a tray's wall (mitcad#2445): folded in, its ends
# keep the Corner Gap short of the tray's end walls; folded out, on a long
# and a short wall, as before; the flat patterns valid; a lip that crosses
# the tray refused naming itself and the wall it hits.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_flange_lip
    COMMAND mitcad-cli run "${scripts}/sheet_flange_lip.json")
endif()

# Shell with faces of their own wall thickness (mitcad#2443, GitHub #642's
# second request): a block's bottom at its own thickness Inside, Outside,
# Both, closed and Rounded inside, a cylinder's side, the thicknesses
# edited; the walls measured and the volumes exact; Rounded outside, its
# rounding from the bottom's thickness to the sides' (mitcad#2488).
if(BUILD_TESTING)
  add_test(NAME cli.shell_own_thickness COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_own_thickness.json")
endif()

# A reported .f3z assembly package (mitcad#2449), found by its content id
# under MITCAD_F3D_REPORTED (else the f3d-reported folder beside
# MITCAD_F3D_CORPUS) with its STEP export: the copies of its documents show
# and hide their sketches as the documents do, its bodies are where the
# STEP file has them, no more items fall back than the fixed state, and
# its joints come in as joints where their sides hold (mitcad#2530: no
# more of the top design's joints kept as as-built joints than the fixed
# state, no fewer joints of the package as joints; skipped without the
# files). Imported with four threads (its documents side by side) and again
# with one: both give the same design.
# The reported Zero package (f3d-reported-package-test.py) is a diagnosis
# script run by hand, not a ctest: owner 29.11.2026, mitcad#2738.

# GitHub #695's design (mitcad#2477): its drawing's sheet as File > Print
# prints it draws every hidden edge with the hidden pen (0.18 mm, 3 mm
# dashes 1 mm apart), no dashed circle element, the visible outlines
# continuous, and no hidden edge with the base view's Hidden Edges cleared
# (skipped without the design).
if(BUILD_TESTING)
  add_test(NAME cli.drawing_hidden_dashes_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/drawing-hidden-dashes-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/drawing-hidden-dashes-reported-test.cmake")
  set_tests_properties(cli.drawing_hidden_dashes_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "drawing hidden dashes reported: skipped" TIMEOUT 300)
endif()

# Flange on a plain plate (mitcad#2444): a 200 x 100 Face, Flange's previews
# as its edges are picked and its length changes, its OK, a second Flange, a
# Flat Pattern and an edit's preview, each step's time printed (run
# --timings; ctest -V). Timed alone; the limit only catches a large
# slowdown.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_flange_plate_timing
    COMMAND mitcad-cli run "${scripts}/sheet_flange_plate_timing.json" --timings)
  set_tests_properties(cli.sheet_flange_plate_timing PROPERTIES TIMEOUT 120 RUN_SERIAL TRUE
    LABELS timing
    PASS_REGULAR_EXPRESSION "Timing steps\\[[0-9]+\\] preview sheet_flange: [0-9.]+ ms")
endif()

# GitHub #686's drawing of a filleted tube (mitcad#2447) under
# MITCAD_MITCAD_REPORTED: its drawing written, its body's edges listed and
# projected by the drawing test of test_geometry_surfaces (tangent edges,
# seams, hidden edges); skipped without the report's archive. The same
# body's tangent edges without their stored continuity are a test of their
# own (mitcad#6056).
if(BUILD_TESTING)
  add_test(NAME cli.drawing_tube_bare_edges_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DTEST=$<TARGET_FILE:test_geometry_surfaces>"
            -DTEST_NAME=drawing "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/drawing/tube-bare-edges-reported"
            -DPART=bare -P "${CMAKE_CURRENT_SOURCE_DIR}/drawing-tube-reported-test.cmake")
  set_tests_properties(cli.drawing_tube_bare_edges_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "drawing tube reported: skipped" TIMEOUT 900)
  add_test(NAME cli.drawing_tube_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DTEST=$<TARGET_FILE:test_geometry_surfaces>"
            -DTEST_NAME=drawing "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/drawing/tube-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/drawing-tube-reported-test.cmake")
  set_tests_properties(cli.drawing_tube_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "drawing tube reported: skipped" TIMEOUT 900)
endif()

# Curvature continuous (G2) fillet corners (mitcad#2332, GitHub #611): a
# block's three edges at a corner rounded 4 mm G2 through the command with
# Rolling Ball and Setback corners, and every edge of a block rounded G2.
if(BUILD_TESTING)
  add_test(NAME cli.fillet_g2_corner COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_g2_corner.json")
endif()

# Offset Face on the inner roundings of a shelled block (GitHub #678,
# mitcad#2457) on the reporter's design, found by its content id under
# MITCAD_MITCAD_REPORTED and opened in a copy: one rounding at a time and
# three faces together build, and all four, which the report's application
# crashed on (OCCT port patches 2418 and 2457); skipped without the design.
if(BUILD_TESTING)
  add_test(NAME cli.offset_face_shell_roundings_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/offset-face-shell-roundings-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/offset-face-shell-roundings-reported-test.cmake")
  set_tests_properties(cli.offset_face_shell_roundings_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "offset face shell roundings reported: skipped" TIMEOUT 900)
endif()

# Shell with the top open where the wall is exactly as thick as the top's
# rounding (mitcad#2494): the kernel's failure worded, the body less a cavity
# with the roundings left solid (a note); 1 and 3 mm build.
if(BUILD_TESTING)
  add_test(NAME cli.shell_rim_of_no_width COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_rim_of_no_width.json")
endif()

# Extrude To Next (GitHub mitcad/Mitcad#674): up to the first face of the
# bodies ahead without a pick, over a block and a plate at different
# heights (complete coverage), after the block's change, with a part of
# the profile beyond the bodies (partial coverage), with no body ahead, and
# a Join up to a body's underside.
if(BUILD_TESTING)
  add_test(NAME cli.extrude_to_next COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/extrude_to_next.json")
endif()

# The whole outside of the reported lathe design of GitHub #704 (mitcad#2531,
# after mitcad#2499): the spear, found by its content id under
# MITCAD_MITCAD_REPORTED, opened through mitcad-cli mcp; Setup 1's turning
# profile runs from work Z 0 to -255 in one chain through the finely sampled
# spline, and Turn Roughing 1 cuts over that whole span (skipped without the
# design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.turn_outline_chain_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/turn-outline-chain-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/turn-outline-chain-reported")
    set_tests_properties(cli.turn_outline_chain_reported PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "turn outline chain reported: skipped")
  endif()
endif()

# Convert to Sheet Metal of the gores of a mitred 90-degree elbow (their
# oblique cuts developed at the neutral surface) and of an eccentric cone
# frustum, half and whole, with their Flat Patterns; a twisted loft side
# refused (mitcad#2491).
if(BUILD_TESTING)
  add_test(NAME cli.sheet_convert_mitred
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_convert_mitred.json")
  set_tests_properties(cli.sheet_convert_mitred PROPERTIES TIMEOUT 600)
endif()

# Lofted Flange (mitcad#2512): a rectangle to an offset rectangle, a
# rectangle to a circle press brake (4 and 8 facets a corner) and die
# formed, eccentric circles die formed, profiles on angled planes
# triangulated and open profiles: blanks against their exact areas, folded
# volumes against t times the middle surface's area, bend and facet lines,
# DXFs; refusals in words.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_lofted_flange COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_lofted_flange.json")
endif()

# Mesh tools that change a mesh's shape (mitcad#2515): two boxes' and a
# cylinder's STL meshes combined, cut by a plane, offset, shelled, aligned
# and smoothed, the volumes measured.
if(BUILD_TESTING)
  set(mesh_shape_tools "${CMAKE_CURRENT_BINARY_DIR}/mesh-shape-tools")
  file(MAKE_DIRECTORY "${mesh_shape_tools}")
  add_test(NAME cli.mesh_shape_tools COMMAND mitcad-cli run "${scripts}/mesh_shape_tools.json")
  set_tests_properties(cli.mesh_shape_tools PROPERTIES WORKING_DIRECTORY "${mesh_shape_tools}")
endif()

# compare_step's booleans_above reaches the kernel (mitcad#2534): a block
# against its own STEP export, the volume booleans left out with it and run
# without it.
if(BUILD_TESTING)
  set(compare_step_booleans "${CMAKE_CURRENT_BINARY_DIR}/compare-step-booleans-above")
  file(MAKE_DIRECTORY "${compare_step_booleans}")
  add_test(NAME cli.compare_step_booleans_above
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/compare_step_booleans_above.json")
  set_tests_properties(cli.compare_step_booleans_above PROPERTIES WORKING_DIRECTORY "${compare_step_booleans}")
endif()

# Replace Face between a shelled body's inner ceiling and its rim, 3 mm
# apart (mitcad#2541, GitHub #717): the reported design, found by its
# content id under MITCAD_MITCAD_REPORTED, the ceiling onto the rim and the
# rim onto the ceiling, the wall between gone (skipped without the design).
if(BUILD_TESTING)
  add_test(NAME cli.replace_face_shell_rim_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/replace-face-shell-rim-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/replace-face-shell-rim-reported-test.cmake")
  set_tests_properties(cli.replace_face_shell_rim_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "replace face shell rim reported: skipped" TIMEOUT 600)
endif()

# Natural Extend around the rounded outer rim of the reported offset shell
# of GitHub #689 (mitcad#2525): the design, found by its content id under
# MITCAD_MITCAD_REPORTED, rolled to the end of OffsetSurface1 and extended
# 5 mm by mitcad-cli run (previewed, then committed): the whole rim, one
# curved corner edge alone and one straight side alone, each one surface of
# the same faces with its strips joined and the unselected rim edges in
# place, checked through mitcad-cli mcp (skipped without the design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.extend_rounded_rim_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/extend-rounded-rim-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/extend-rounded-rim-reported")
    set_tests_properties(cli.extend_rounded_rim_reported PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "extend rounded rim reported: skipped")
  endif()
endif()

# Move Face, Offset Face and Press Pull across a step (mitcad#2548, GitHub
# mitcad/Mitcad#731): a raised block's end moved short of the base's side,
# flush with it (also by a distance a fraction of a micrometre off) and
# past it, previewed, committed and edited; Move Face up to a face, a body
# and a point, the stop following an edit of the object's feature, and an
# object that gives no stop.
if(BUILD_TESTING)
  add_test(NAME cli.move_face_step COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/move_face_step.json")
endif()

# Flat Patterns nested on a cut sheet and cut with a plasma torch on grbl
# 1.1 (mitcad#2553): an L with a hole and a bend twice and a plate with a
# hole, each hole cut before its outer boundary, the bend lines left out,
# the program written; a kerf wider than a hole refused in words.
if(BUILD_TESTING)
  set(cut_sheet_cutting "${CMAKE_CURRENT_BINARY_DIR}/cut-sheet-cutting")
  file(MAKE_DIRECTORY "${cut_sheet_cutting}")
  add_test(NAME cli.cut_sheet_cutting COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/cut_sheet_cutting.json")
  set_tests_properties(cli.cut_sheet_cutting PROPERTIES WORKING_DIRECTORY "${cut_sheet_cutting}")
endif()

# Lofted Flange follow-ups (mitcad#2560): a hole cut through a press brake
# rectangle-to-circle kept in its Flat Pattern, press brake folds as bends
# of the rules' radius (blanks against the facets less their setbacks and
# the bends' arcs, volumes t times the middle surface), corner reliefs where
# folds meet in a point (mitcad#2576: the rules' relief too small, refused
# with the least size; 8 mm: the blank against the facets' and bends'
# exact areas less the reliefs, worked out apart from the model), a die
# formed transition on angled planes laid flat
# by triangulation and refused without it.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_lofted_flange_cuts_bends COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_lofted_flange_cuts_bends.json")
endif()

# Extrude and Replace Face on the reported design of GitHub #674
# (mitcad#2538), found by its content id under MITCAD_MITCAD_REPORTED and
# opened in a copy: rib ends replaced by the rounding they stick out of merge
# with it; To Next, up to the body and To Adjacent Faces name the part of
# the profile without an end in words; the reporter's Join up to the body
# builds with its faces merged (mitcad#2623; skipped without the design).
if(BUILD_TESTING)
  add_test(NAME cli.extrude_replace_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/extrude-replace-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/extrude-replace-reported-test.cmake")
  set_tests_properties(cli.extrude_replace_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "extrude replace reported: skipped" TIMEOUT 900)
endif()

# Move Face sliding a joined, tapered and chamfered round boss along its
# plate (GitHub mitcad/Mitcad#714, mitcad#2543), farther than it is wide,
# both ways along x: one body of the same volume, its faces by their
# names; partly over the plate's edge it overhangs it (mitcad#2632:
# previewed, committed, recomputed), wholly past it it is refused with the
# reason in words.
if(BUILD_TESTING)
  add_test(NAME cli.move_face_boss_slides COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/move_face_boss_slides.json")
endif()

# Boundary Surface's Fill a Loop through guide curves (mitcad#2526) on the
# reported design of GitHub #711, found by its content id under
# MITCAD_MITCAD_REPORTED: the rim of seven arcs filled flat without guides
# and through the four depth curves inside it with them, one face whose
# edges are the rim's, made again when a guide's sketch changes; a guide
# outside the rim refused (skipped without the design).
if(BUILD_TESTING)
  add_test(NAME cli.boundary_guides_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/boundary-guides-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/boundary-guides-reported-test.cmake")
  set_tests_properties(cli.boundary_guides_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "boundary guides reported: skipped" TIMEOUT 600)
endif()

# Move Face, Offset Face and Press Pull on the reported designs of GitHub
# mitcad/Mitcad#714, #727, #731 and #769 (mitcad#2568, mitcad#2667), found by
# their content ids under MITCAD_MITCAD_REPORTED and opened in copies: the
# bosses slid and turned on their plates, the raised block's end moved short
# of, flush with and past the plate's side and up to it, a boss's arc end
# moved alone out and past the plate's side; each case previewed and committed
# into one valid body of the expected volume with its moved faces in place
# and named (skipped without the designs).
if(BUILD_TESTING)
  add_test(NAME cli.move_face_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/move-face-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/move-face-reported-test.cmake")
  set_tests_properties(cli.move_face_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "move face reported: skipped" TIMEOUT 900)
endif()

# The CAM fixes of mitcad#2588 and mitcad#2591 on the reported designs of
# GitHub mitcad/Mitcad#745 and #749 (mitcad#2592), found by their content ids
# under MITCAD_MITCAD_REPORTED and opened through mitcad-cli mcp: a sketch
# text refused as a Contour outline with Explode Text named, the exploded
# letters engraved; the bull nose pocket's setups A to D (B and C's 5.5 mm
# refused, C with 4 mm and a flat floor, A and D unchanged, D's moves the
# reporter's program's) (skipped without the designs).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.cam_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/cam-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/cam-reported")
    set_tests_properties(cli.cam_reported PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "cam reported: skipped")
  endif()
endif()

# Gear Drive (mitcad#2608): a planetary set with its contact set made in one
# step and driven by its carrier without contact, the sun and the planets
# at the ratios its teeth give.
if(BUILD_TESTING)
  add_test(NAME cli.gear_drive
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/gear_drive.json")
  set_tests_properties(cli.gear_drive PROPERTIES TIMEOUT 600)
endif()

# Wood Joint (mitcad#2604): a dado (edited deeper), a tongue and groove, a
# bridle, a box joint, a loose tenon and dowels on pairs of boards, the
# holes the pieces grown by the clearance; refusals in words.
if(BUILD_TESTING)
  add_test(NAME cli.wood_joint COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/wood_joint.json")
  # The shaped kinds: through, half-blind and sliding dovetails, a half lap,
  # a cross lap, a biscuit, a miter spline and key, a pocket hole, a scarf;
  # refusals.
  add_test(NAME cli.wood_joint_shapes COMMAND mitcad-cli run
           "${CMAKE_CURRENT_SOURCE_DIR}/tests/wood_joint_shapes.json")
endif()

# Midsurface (mitcad#2643): a shelled box, a ribbed plate and an L bracket
# give their walls' mid-surfaces (areas and boxes within 1e-6) and
# thicknesses; the shell thickened by a parameter; picked pairs; a block
# with no thin wall refused.
if(BUILD_TESTING)
  add_test(NAME cli.midsurface COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/midsurface.json")
endif()

# Weld (mitcad#2644): a fillet found on a tee's joint and edited to
# intermittent welds on both sides, a stake weld, a cosmetic fillet, a groove
# cutting its preparation from a butt joint's plates, spots on a lap joint
# and a square tube's ends welded all round to two posts, with analytic
# volumes and the welds query; a refusal in words; a fillet along a spline
# edge, its length within 0.001 mm, solid, cosmetic and intermittent
# (mitcad#2745); a fillet by its two legs and penetration, a groove by its two
# bevel angles, and the beads' names (mitcad#6571).
if(BUILD_TESTING)
  add_test(NAME cli.weld COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/weld.json")
endif()

# Offset Face on the outer wall of a hollow loft from a slot to a circle
# (GitHub mitcad/Mitcad#723, mitcad#2546): the reported design rebuilt from
# its features (a slot to a circle lofted with square ends and merged
# tangent edges, shelled 2 mm with both ends removed), the outer wall moved
# 2 mm out with Tangent Chain, previewed and committed.
if(BUILD_TESTING)
  add_test(NAME cli.offset_face_loft_slot_circle COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/offset_face_loft_slot_circle.json")
endif()

# Profile Boundary on the reported design of GitHub mitcad/Mitcad#712
# (mitcad#2596, after mitcad#2551), found by its content id under
# MITCAD_MITCAD_REPORTED and opened in copies through mitcad-cli mcp: the
# four bosses' circles of Sketch3's automatic outline chosen, the 2 mm inset
# has four holes and its Extrude, previewed and committed by mitcad-cli run,
# leaves the footprints clear; saved and opened again the choice holds and
# the holes follow a boss's diameter and place; two circles leave two
# footprints clear; without the Offset the face-bounded area stays one
# profile; without a choice saved Extrude profiles keep their areas
# (skipped without the design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.profile_boundary_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/profile-boundary-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/profile-boundary-reported")
    set_tests_properties(cli.profile_boundary_reported PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "profile boundary reported: skipped")
  endif()
endif()

# Sheet features on a Lofted Flange's sheet (mitcad#2575): on a press brake
# rectangle-to-circle, a developed Sheet Cut through a facet, a notch at the
# rectangle's edge and a straight Sheet Cut shown in its Flat Pattern (the
# blank the facets less the cut-outs), a Flange and a Hem on straight edges
# of flat facets (the blank plus the wall and the bend's arc), a cut on no
# facet refused in words.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_lofted_flange_sheet_features COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_lofted_flange_sheet_features.json")
endif()

# Whole circular rims rounded with a radius that closes a cap to a pole or
# takes every face away (mitcad#2582, GitHub mitcad/Mitcad#741, port patch
# 2582), GitHub #741's three designs made from commands: a cylinder's rim
# rounded into a hemisphere, its other end's face into a ball, an annulus's
# four rims into a torus; each at its size, without a note.
if(BUILD_TESTING)
  add_test(NAME cli.fillet_whole_rims COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_whole_rims.json")
  # The same on the reporter's three designs, found by their content ids
  # under MITCAD_MITCAD_REPORTED (skipped without them).
  add_test(NAME cli.fillet_whole_rims_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-whole-rims-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fillet-whole-rims-reported-test.cmake")
  set_tests_properties(cli.fillet_whole_rims_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "fillet whole rims reported: skipped" TIMEOUT 600)
endif()

# Circular Pattern of bodies with Join (mitcad#2617): four quarter blocks
# about Z one body, previewed and committed, New Body four bodies again,
# copies that do not touch kept; a flat sheet sector one sheet with its
# Flat Pattern; sheets whose copies do not touch or overlap refused.
if(BUILD_TESTING)
  add_test(NAME cli.circular_pattern_join
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/circular_pattern_join.json")
  set_tests_properties(cli.circular_pattern_join PROPERTIES TIMEOUT 300)
endif()

# GitHub mitcad/Mitcad#765's subassembly drawing (mitcad#2539, also #729)
# under MITCAD_MITCAD_REPORTED: its front view at 1:1, 1:2, 1:5 and 1:10, as
# set and with hidden edges, written with the drawing's stroke trace; the
# shafts' outline lines left of the left upright are drawn seen without a
# gap (they lost one or both at 1:2 and 1:5), hidden and tangent edges as the
# view sets them. Then the drawing made as the reporter made it from the
# Browser (mitcad#2676, GitHub #729): the design a component of a new one,
# isolated, Create Drawing of it on ISO A3, a front Base View and its
# Projected Views to the right and below, placed at the four scales (hidden
# and tangent edges on too) and placed at 1:1 then rescaled to 1:2 and 1:5:
# the component's bodies kept, the lines drawn seen at 1:1 drawn at every
# scale without a gap, a rescaled view the same as one placed at its scale
# (skipped without the design). One ctest per part (mitcad#5868: the whole
# took 423-668 s): each scale as set and with hidden edges; browser-setup
# makes the Browser drawing and browser-1 its 1:1 control, both fixtures of
# the parts after them; 1:1 with hidden edges and the rescaled views run
# twice a day (tools/test-categories.tsv, mitcad#6056).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    foreach(part scale-1 scale-2 scale-5 scale-10 browser-setup browser-1 browser-2 browser-5 browser-10
        browser-1-hidden browser-rescaled-2 browser-rescaled-5)
      add_test(NAME cli.drawing_shaft_outlines_reported.${part}
        COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-shaft-outlines-reported-test.py"
                --cli "$<TARGET_FILE:mitcad-cli>"
                --work "${CMAKE_CURRENT_BINARY_DIR}/drawing-shaft-outlines-reported"
                --part ${part})
      set_tests_properties(cli.drawing_shaft_outlines_reported.${part} PROPERTIES TIMEOUT 1800
        ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
        SKIP_REGULAR_EXPRESSION "drawing shaft outlines reported: skipped")
      if(part STREQUAL "browser-setup")
        set_tests_properties(cli.drawing_shaft_outlines_reported.${part} PROPERTIES
          FIXTURES_SETUP cli_drawing_shaft_outlines_browser)
      elseif(part STREQUAL "browser-1")
        set_tests_properties(cli.drawing_shaft_outlines_reported.${part} PROPERTIES
          FIXTURES_REQUIRED cli_drawing_shaft_outlines_browser
          FIXTURES_SETUP cli_drawing_shaft_outlines_control)
      elseif(part MATCHES "^browser-")
        set_tests_properties(cli.drawing_shaft_outlines_reported.${part} PROPERTIES
          FIXTURES_REQUIRED "cli_drawing_shaft_outlines_browser;cli_drawing_shaft_outlines_control")
      endif()
    endforeach()
  endif()
endif()

# Bead (mitcad#2645): a straight round bead, an arc trapezoid bead and an
# L-shaped U bead on a plate, each a thickness thick across (its crown and
# the surface under it measured), their volumes, a thickness edit, the Flat
# Pattern's beads, a flange that rebuilds the sheet and a cut refused; a
# bead across a bracket's 90-degree bend (mitcad#2748), a thickness thick in
# the plate, the bend and the flange, its path on the Flat Pattern, and one
# pressed towards the bend's inside refused where the radius cannot take its
# depth.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_bead COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_bead.json")
endif()

# Shaft Spline (mitcad#2646): ISO 4156, DIN 5480 and ISO 14 splines on shafts
# and their mates in bores, which do not clash; a run-out; a shaft too thin
# for its spline refused in words.
if(BUILD_TESTING)
  add_test(NAME cli.shaft_splines COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shaft_splines.json")
endif()

# The Gridfinity designs of the component library (mitcad#2691), command
# scripts in tools/libraries/gridfinity: built into a library by
# script_designs.py with every row, checked, configured (a 7 x 6 baseplate
# within a recompute time limit, mitcad#2866), bins seated in a
# baseplate's sockets, stacked on lip notches and placed on its grid, a
# kit exported as one 3MF with a print plate per component, and a bin edited
# (gridfinity-library-test.cmake, tests/gridfinity).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.gridfinity_library
      COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DPYTHON=${Python3_EXECUTABLE}"
              "-DLIBRARIES=${PROJECT_SOURCE_DIR}/tools/libraries"
              "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests/gridfinity"
              "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/gridfinity-library"
              -P "${CMAKE_CURRENT_SOURCE_DIR}/gridfinity-library-test.cmake")
    set_tests_properties(cli.gridfinity_library PROPERTIES TIMEOUT 1800)
  endif()
endif()

# Offset Face on a drafted ribbed boss on the reported design (mitcad#2631,
# GitHub mitcad/Mitcad#767): the boss's wall 0.6 mm out, which the
# report's application refused (OCCT port patch 2631), and 0.6 mm in, each
# against the design with the boss as wide as the moved wall; skipped
# without the design.
if(BUILD_TESTING)
  add_test(NAME cli.offset_face_boss_ribs_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/offset-face-boss-ribs-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/offset-face-boss-ribs-reported-test.cmake")
  set_tests_properties(cli.offset_face_boss_ribs_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "offset face boss ribs reported: skipped" TIMEOUT 900)
endif()

# Offset Face on the reported design of GitHub mitcad/Mitcad#723
# (mitcad#2637, after mitcad#2546), found by its content id under
# MITCAD_MITCAD_REPORTED and opened in a copy: Body1's broad outer wall
# +2 mm with Tangent Chain, previewed and committed into one valid body,
# open at both ends, the inner wall where it was (skipped without the
# design).
if(BUILD_TESTING)
  add_test(NAME cli.offset_face_loft_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/offset-face-loft-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/offset-face-loft-reported-test.cmake")
  set_tests_properties(cli.offset_face_loft_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "offset face loft reported: skipped" TIMEOUT 600)
endif()

# Sheet Cut to a plane (mitcad#2675, GitHub mitcad/Mitcad#771): four
# flanges at 70 degrees trimmed to z = 30 by one cut, each cut face at
# right angles to its wall with its inner edge on the plane and its outer
# edge cos 70 lower, the Flat Pattern with the cuts, the plane moved, a
# 90-degree flange, and the refusals of a plane that takes the bends or a
# whole face.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_cut_plane COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_cut_plane.json")
endif()

# GitHub #799's design (mitcad#2697), found by its content id under
# MITCAD_MITCAD_REPORTED and opened in a copy: the slot floor's inside
# roundings past the height of the walls where the slot meets a lower
# pocket (5, 6 and 7 on the right edge, 7 on either side alone, 7 on both as
# two features and as one): one solid each time, checked by sections across
# the slot and through the low walls (a 7 quarter-round on each side with 1
# straight between, no lip above the pocket's floor), and a rounding of 16
# that does not fit refused in words, in the preview and on OK, the body as
# before the edit (skipped without the design).
if(BUILD_TESTING)
  add_test(NAME cli.fillet_slot_notch_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-slot-notch-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fillet-slot-notch-reported-test.cmake")
  set_tests_properties(cli.fillet_slot_notch_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "fillet slot notch reported: skipped" TIMEOUT 1800)
endif()

# A three-lobed body (GitHub #803, mitcad#2699): a valley rounded up to where
# it runs into the third dome, and the flat end shelled 2 mm inside, refused
# in words with Sharp where the domes meet, built with Rounded and, after the
# valleys are rounded, both ways (skipped without `github-803/` under
# MITCAD_MITCAD_REPORTED; the synthetic cases are
# geometry.fillet_valley_into_dome and geometry.shell_three_lobes).
if(BUILD_TESTING)
  add_test(NAME cli.three_lobes_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/three-lobes-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/three-lobes-reported-test.cmake")
  set_tests_properties(cli.three_lobes_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "three lobes reported: skipped" TIMEOUT 600)
endif()

# Section Analysis on the reported design of GitHub mitcad/Mitcad#764
# (mitcad#2668, after mitcad#2633), found by its content id under
# MITCAD_MITCAD_REPORTED and checked through mitcad-cli info and mitcad-cli
# mcp: the shelled bottle's box without an error and at its own sides, the
# reporter's plane (YZ at 48 mm), YZ itself and XY at 114 mm cut it with an
# area and an outline, YZ at 114 mm passes it by (skipped without the
# design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.section_bounds_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/section-bounds-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/section-bounds-reported")
    set_tests_properties(cli.section_bounds_reported PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "section bounds reported: skipped")
  endif()
endif()

# Auto Bottom of milling Contour and Drill on the geometry kernel
# (mitcad#2792, follow-up of mitcad#2702): a 60 x 40 x 10 plate with a pocket
# 4 mm deep and a blind hole 5 mm deep (tests/cam_auto_bottom.json); the
# cam_auto_bottom query before each operation is added, then Pocket and an
# Inside Contour on the floor face, Drill on the hole's wall and an Outside
# Contour on the top face with Bottom empty, their deepest posted Z -4, -4,
# -5 and -10, and an explicit Drill Bottom of -10 through the plate. Contours
# on picked edges only (mitcad#3064, follow-up of mitcad#3015): the pocket's,
# a through-slot's and the plate's outside edges, edges at two depths and On
# the Line refused, and a body in a moved occurrence in a setup of its own.
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.cam_auto_bottom
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/cam-auto-bottom-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --script "${CMAKE_CURRENT_SOURCE_DIR}/tests/cam_auto_bottom.json"
              --work "${CMAKE_CURRENT_BINARY_DIR}/cam-auto-bottom")
    set_tests_properties(cli.cam_auto_bottom PROPERTIES TIMEOUT 600
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  endif()
endif()

# The one-face offset of a document of the reported .f3z package (mitcad#2716;
# the package of cli.f3d_reported_package, found by its content id): the
# document imported alone, its offset parametric, checked against the file's
# own state after it, its inputs read, and no item of the document falling
# back (skipped without the package).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.f3d_reported_offset_face
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-offset-face-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-offset-face")
    set_tests_properties(cli.f3d_reported_offset_face PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1" SKIP_REGULAR_EXPRESSION "f3d reported offset face: skipped")
  endif()
endif()

# A knurl of two crossing coil cuts repeated by a Circular Pattern (GitHub
# mitcad/Mitcad#848, mitcad#2756): Adjust, Identical and Optimized each
# remove what the same cutters applied one by one as coil cuts remove.
if(BUILD_TESTING)
  add_test(NAME cli.circular_pattern_crossing_coils
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/circular_pattern_crossing_coils.json")
  set_tests_properties(cli.circular_pattern_crossing_coils PROPERTIES TIMEOUT 600)
endif()

# Two pipes of 25.4 mm joined, the second ending on the first's path, shelled
# 2 mm inside, Sharp, with the three ends open (GitHub #829, mitcad#2770; OCCT
# port patch 2770): previewed and committed, the outside as it was, the wall
# 2 mm thick and the volume of the pipes less the bore; and with the branch
# 25.146 mm, the reporter's control.
if(BUILD_TESTING)
  add_test(NAME cli.shell_equal_pipes_joined
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_equal_pipes_joined.json")
  set_tests_properties(cli.shell_equal_pipes_joined PROPERTIES TIMEOUT 300)
endif()

# The hollow rounded part of GitHub #849 (mitcad#2780, follow-up of
# mitcad#2772), recreated from the report's picture by
# tests/drawing_hollow_hidden_runs.json: its front view on A3 at 1:1 with
# Hidden Edges, Tangent Edges and the section A-A, written as SVG and PDF
# with the stroke trace, exactly, triangulated and with Hidden Edges off: the
# void's front and back edges, one over the other, drawn as one hidden line
# each, no hidden line on another or on a seen one, the outline continuous,
# the hidden and chain pens kept in SVG and PDF, no hidden line with Hidden
# Edges off.
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.drawing_hollow_hidden_runs
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-hollow-hidden-runs-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/drawing-hollow-hidden-runs")
    set_tests_properties(cli.drawing_hollow_hidden_runs PROPERTIES TIMEOUT 600
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  endif()
endif()

# Square pipes round a closed 3D spline (GitHub #911, mitcad#2863) on the
# reporter's design, found by its content ids in github-911/ under
# MITCAD_MITCAD_REPORTED and opened in a copy: a 2 mm and a 3 mm square, the
# 3 mm one hollow, and the circular control each close into one solid round
# the loop (the design is filed with the reported designs; skipped only
# where they are not there; the synthetic case is in
# tests/sketch3d_pipe.json).
if(BUILD_TESTING)
  add_test(NAME cli.pipe_closed_square_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/pipe-closed-square-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/pipe-closed-square-reported-test.cmake")
  set_tests_properties(cli.pipe_closed_square_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "pipe closed square reported: skipped" TIMEOUT 600)
endif()

# GitHub #923's railing (mitcad#2871): its Front view, along the posts,
# where the handrail's notch edges lie on each other on the posts' circles,
# on the quick path within the kernel's 300 s limit (the TIMEOUT), drawn
# with lines and arcs. Skipped without the reporter's file.
if(BUILD_TESTING)
  add_test(NAME cli.drawing_railing_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/drawing/railing-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/drawing-railing-reported-test.cmake")
  set_tests_properties(cli.drawing_railing_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "drawing railing reported: skipped" TIMEOUT 300)
endif()

# The .sldprt and .sldasm import (mitcad#2929) on the reader's test files:
# a 10 mm cube of the record container (its volume, valid, its box holding
# its geometry), a pin in its two configurations of a compound file (the
# active one and one named), a cube an imported feature keeps, and an
# assembly of them: four part files, three imported and one missing, a
# sub-assembly, five occurrences placed (the suppressed one left out), each
# part within the box the assembly stores for it; --list-files names the
# missing file without importing. The assembly with mates is saved and
# opened: its joints and its placed bodies.
if(BUILD_TESTING)
  set(dir_sldprt "${CMAKE_CURRENT_BINARY_DIR}/sldprt")
  add_test(NAME cli.sldprt_files COMMAND mitcad-cli import-sldprt --write-test "${dir_sldprt}")
  set_tests_properties(cli.sldprt_files PROPERTIES FIXTURES_SETUP cli_sldprt)
  add_test(NAME cli.import_sldprt_part
    COMMAND mitcad-cli import-sldprt "${dir_sldprt}/Block.SLDPRT" --check)
  set_tests_properties(cli.import_sldprt_part PROPERTIES FIXTURES_REQUIRED cli_sldprt PASS_REGULAR_EXPRESSION
    "Imported Block\\.SLDPRT \\(record container, configuration Default, from its partition\\): 1 bodies.*Block: valid solid, 6 faces, volume 1000\\.000.*holds its own geometry: pass.*pass")
  add_test(NAME cli.import_sldprt_configurations
    COMMAND mitcad-cli import-sldprt "${dir_sldprt}/Pin.sldprt" --check)
  set_tests_properties(cli.import_sldprt_configurations PROPERTIES FIXTURES_REQUIRED cli_sldprt PASS_REGULAR_EXPRESSION
    "Imported Pin\\.sldprt \\(compound file, configuration Long, from its partition\\): 1 bodies.*Pin: valid solid, 3 faces, volume 3141\\.59.*holds its own geometry: pass.*pass")
  add_test(NAME cli.import_sldprt_configuration_named
    COMMAND mitcad-cli import-sldprt "${dir_sldprt}/Pin.sldprt" --configuration Short --check)
  set_tests_properties(cli.import_sldprt_configuration_named PROPERTIES FIXTURES_REQUIRED cli_sldprt PASS_REGULAR_EXPRESSION
    "configuration Short, from its partition.*volume 785\\.39.*holds its own geometry: pass.*pass")
  add_test(NAME cli.import_sldprt_imported_feature
    COMMAND mitcad-cli import-sldprt "${dir_sldprt}/Imported.sldprt" --check)
  set_tests_properties(cli.import_sldprt_imported_feature PROPERTIES FIXTURES_REQUIRED cli_sldprt PASS_REGULAR_EXPRESSION
    "from its imported features\\): 1 bodies.*volume 8000\\.000.*holds its own geometry: pass.*pass")
  add_test(NAME cli.import_sldprt_assembly
    COMMAND mitcad-cli import-sldprt "${dir_sldprt}/Top.SLDASM")
  set_tests_properties(cli.import_sldprt_assembly PROPERTIES FIXTURES_REQUIRED cli_sldprt PASS_REGULAR_EXPRESSION
    "Imported Top\\.SLDASM \\(record container\\): 4 part files \\(3 imported, 1 missing, 0 failed\\), 1 sub-assemblies, 5 occurrences placed.*Gone\\.sldprt: missing \\(not found\\).*boxes: 3 of 3 parts within their stored boxes")
  add_test(NAME cli.import_sldprt_list_files
    COMMAND mitcad-cli import-sldprt "${dir_sldprt}/Top.SLDASM" --list-files)
  # The listing's keys come in alphabetical order: found_by before name.
  set_tests_properties(cli.import_sldprt_list_files PROPERTIES FIXTURES_REQUIRED cli_sldprt PASS_REGULAR_EXPRESSION
    "\"found_by\": \"missing\",[^}]*\"name\": \"Gone\\.sldprt\".*\"missing\": 1")
  # The mates as joints (mitcad#2930): a coincident mate a planar joint (its
  # frame on the cube's face), a concentric and a coincident mate between
  # the same parts a revolute one, a distance mate between the cubes' faces
  # a planar joint on both faces, each holding where the file places the
  # parts; a mate that does not hold there and a tangent mate are listed.
  add_test(NAME cli.import_sldprt_mates
    COMMAND mitcad-cli import-sldprt "${dir_sldprt}/Mated.SLDASM" --save "${dir_sldprt}/Mated.mitcad")
  set_tests_properties(cli.import_sldprt_mates PROPERTIES FIXTURES_REQUIRED cli_sldprt
    FIXTURES_SETUP cli_sldprt_saved PASS_REGULAR_EXPRESSION
    "Imported Mated\\.SLDASM \\(compound file\\): 2 part files \\(2 imported, 0 missing, 0 failed\\), 0 sub-assemblies, 4 occurrences placed.*mates: 6 read, 4 in 3 joints \\(planar, revolute, planar\\), 2 not mapped. frames on faces: 3 of 6 sides.*Coincident3 \\(coincident\\): the mate does not hold where the file places its components.*Tangent1 \\(tangent\\): a tangent mate has no joint counterpart yet.*pass")
  add_test(NAME cli.info_sldprt_mates COMMAND mitcad-cli info "${dir_sldprt}/Mated.mitcad")
  set_tests_properties(cli.info_sldprt_mates PROPERTIES FIXTURES_REQUIRED cli_sldprt_saved PASS_REGULAR_EXPRESSION
    "F4 Coincident1 \\(joint\\): ok.*F5 Concentric1 \\+ Coincident2 \\(joint\\): ok.*F6 Distance1 \\(joint\\): ok.*Bodies: 3.*C1 Block: 1 features, 2 occurrences.*Block:2/Block \\(F1\\.b0\\): volume 1000\\.000 mm3, center of mass \\[25\\.000, 5\\.000, 10\\.000\\]")
  # The parts under MITCAD_SLDPRT_CORPUS (sldprt-corpus.cmake), counted by
  # outcome: skipped without it. In tests that run beside each other, each
  # part's file under its own time limit (about 1600 parts, 1350 contents).
  # The parts are dealt by their known times (sldprt-corpus-times.txt,
  # sldprt-corpus-deal.cmake, which has the number of sldprt.corpus.* tests;
  # mitcad#6059): those of 30 s or more to sldprt.corpus_slow.*, which run
  # twice a day (tools/test-categories.tsv), two each, so that each takes
  # about its longest part's time (no such part, no such test:
  # mitcad#6195); the others to sldprt.corpus.*, 24 to 40 s of imports each,
  # two or more at once.
  include("${CMAKE_CURRENT_SOURCE_DIR}/sldprt-corpus-deal.cmake")
  set(sldprt_times "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-corpus-times.txt")
  set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${sldprt_times}")
  # Single parts of the corpus with their expected outcomes, by content id
  # (sldprt-corpus-expected.txt): checked by the test that imports the part.
  set(sldprt_expected "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-corpus-expected.txt")
  set(sldprt_shards ${SLDPRT_CORPUS_TESTS})
  # (The least number of files each imports, for the test runner: it then
  # plans the test by its newest run, not by every file an earlier deal
  # gave it, `corpus::current` in tools/testrun.)
  foreach(sldprt_test RANGE 1 ${sldprt_shards})
    add_test(NAME sldprt.corpus.${sldprt_test}
      COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DRUNNER=$<TARGET_FILE:mitcad_run_parallel>"
              "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sldprt-corpus" "-DSHARD=${sldprt_test}" "-DSHARDS=${sldprt_shards}"
              "-DTIMES=${sldprt_times}" "-DEXPECTED=${sldprt_expected}"
              -P "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-corpus.cmake")
    set_tests_properties(sldprt.corpus.${sldprt_test} PROPERTIES SKIP_REGULAR_EXPRESSION "sldprt corpus: skipped"
      ENVIRONMENT "MITCAD_CORPUS_COUNT=25")
  endforeach()
  # (The slow ones' files are known here: the runner plans each by them.)
  sldprt_corpus_times_read("${sldprt_times}")
  sldprt_corpus_slow_tests(sldprt_slow_shards ${sldprt_timed_slow})
  if(sldprt_slow_shards GREATER 0)
    sldprt_corpus_deal(${sldprt_slow_shards} ${sldprt_timed_slow})
    foreach(sldprt_test RANGE 1 ${sldprt_slow_shards})
      list(LENGTH sldprt_dealt_${sldprt_test} sldprt_count)
      list(JOIN sldprt_dealt_${sldprt_test} "," sldprt_keys)
      add_test(NAME sldprt.corpus_slow.${sldprt_test}
        COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DRUNNER=$<TARGET_FILE:mitcad_run_parallel>"
                "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sldprt-corpus" "-DSHARD=${sldprt_test}" "-DSHARDS=${sldprt_slow_shards}"
                "-DTIMES=${sldprt_times}" "-DEXPECTED=${sldprt_expected}" -DSLOW=ON
                -P "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-corpus.cmake")
      set_tests_properties(sldprt.corpus_slow.${sldprt_test} PROPERTIES SKIP_REGULAR_EXPRESSION "sldprt corpus: skipped"
        ENVIRONMENT "MITCAD_CORPUS_COUNT=${sldprt_count};MITCAD_CORPUS_KEYS=${sldprt_keys}")
    endforeach()
  endif()
endif()

# Gear Drive's worm drive (mitcad#2827): a worm and a wheel of 30 teeth in a
# housing, changed in place to 40 teeth keeping their ids, the worm driven a
# quarter turn turning the wheel by the ratio of its teeth to the starts.
if(BUILD_TESTING)
  add_test(NAME cli.worm_drive
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/worm_drive.json")
  set_tests_properties(cli.worm_drive PROPERTIES TIMEOUT 600)
endif()

# A start-face chamfer of 1 with its tangent chain on the extrusion of two
# adjoining regions, a disc and the area beside it (GitHub mitcad/Mitcad#912,
# mitcad#2858): valid, and the same volume as on the one-region extrusion of
# that outline.
if(BUILD_TESTING)
  add_test(NAME cli.chamfer_two_region_extrude
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_two_region_extrude.json")
  set_tests_properties(cli.chamfer_two_region_extrude PROPERTIES TIMEOUT 120)
endif()

# Combine of two spline revolves on perpendicular axes (GitHub #914,
# mitcad#2860): the reported design's two bowls before Combine1 are those
# geometry.perpendicular_revolve_combine builds and combines alone (skipped
# without `github-914/` under MITCAD_MITCAD_REPORTED).
if(BUILD_TESTING)
  add_test(NAME cli.perpendicular_revolve_combine_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/perpendicular-revolve-combine-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/perpendicular-revolve-combine-reported-test.cmake")
  set_tests_properties(cli.perpendicular_revolve_combine_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "perpendicular revolve combine reported: skipped" TIMEOUT 600)
endif()

# Gear Drive's crown drive (mitcad#2932): a spur pinion on a crown gear in a
# housing, no interference; the pinion driven a quarter turn turning the
# crown gear half as far; changed in place to more crown teeth keeping its
# ids and the pinion's driven value.
if(BUILD_TESTING)
  add_test(NAME cli.crown_drive
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/crown_drive.json")
  set_tests_properties(cli.crown_drive PROPERTIES TIMEOUT 600)
endif()

# Shell with Sharp corners on a stepped tapered body (mitcad#2952, GitHub
# #974): a plate whose sides run on up into an octagon's tapered sides beside
# a step round each corner, the top and the bottom open, 3 mm inside: four
# faces meet at each end of those edges; one solid, the steps solid, the
# volume and the sections exact.
if(BUILD_TESTING)
  add_test(NAME cli.shell_stepped_taper_sharp
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_stepped_taper_sharp.json")
  set_tests_properties(cli.shell_stepped_taper_sharp PROPERTIES TIMEOUT 300)
endif()

# Save as Mesh at High on the reported design of GitHub mitcad/Mitcad#977
# (mitcad#2954), found by its content id under MITCAD_MITCAD_REPORTED: the
# body whose plane could not be triangulated at High written as a binary
# STL in mm at High and at Medium and as a 3MF at Medium, each closed with
# each edge met once each way, the body's box and volume, High finer than
# Medium (skipped without the design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.mesh_high_plane_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/mesh-high-plane-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/mesh-high-plane-reported")
    set_tests_properties(cli.mesh_high_plane_reported PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "mesh high plane reported: skipped")
  endif()
endif()

# Non-uniform Scale of extruded lettering (GitHub #925, mitcad#2963): the
# reported design's four letter bodies scaled 0.9, 1, 1 preview and commit,
# valid, their volumes and boxes scaled (skipped without `github-925/` under
# MITCAD_MITCAD_REPORTED).
if(BUILD_TESTING)
  add_test(NAME cli.scale_non_uniform_lettering_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/scale-non-uniform-lettering-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/scale-non-uniform-lettering-reported-test.cmake")
  set_tests_properties(cli.scale_non_uniform_lettering_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "non-uniform scale lettering reported: skipped" TIMEOUT 600)
endif()

# Cuts and joins where a closed spline outline closes (mitcad#2979,
# mitcad#2980, port patch 2979): a notch at a plate's closing point, the same
# notch and a boss on the plate hollowed, a pad whose corner is 0.00001 mm
# inside the outline there, and a boss tangent to it 0.000001 mm inside.
if(BUILD_TESTING)
  add_test(NAME cli.closing_point_notch_boss
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/closing_point_notch_boss.json")
  add_test(NAME cli.closing_point_pad_boss_join
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/closing_point_pad_boss_join.json")
  set_tests_properties(cli.closing_point_notch_boss cli.closing_point_pad_boss_join PROPERTIES TIMEOUT 600)
endif()

# The side of a spline plate drafted with a notch 0.0001 and 0.00001 mm
# clear of the side's seam, also on the plate hollowed (mitcad#3171, port
# patch 3171): one valid body each, the notch kept.
if(BUILD_TESTING)
  add_test(NAME cli.closing_point_draft_seam
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/closing_point_draft_seam.json")
  set_tests_properties(cli.closing_point_draft_seam PROPERTIES TIMEOUT 600)
endif()

# Both loops of a half ring's flat face rounded, the outer one broken by a
# notch narrower than the ball (mitcad#2970, OCCT port patch 2970): one
# fillet, ok, the volume the two rims take less what the notch had taken.
if(BUILD_TESTING)
  add_test(NAME cli.fillet_notched_ring_rim
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_notched_ring_rim.json")
  set_tests_properties(cli.fillet_notched_ring_rim PROPERTIES TIMEOUT 600)
endif()

# GitHub #982's drawing of the Y tube of GitHub #686 at 1:2 (mitcad#2976):
# the design under MITCAD_MITCAD_REPORTED/github-686 given the report's views
# (its base views at 1:2, Hidden Edges and Tangent Edges in the view from
# above, Tangent Edges in the isometric one), then Hidden Edges off and
# Tangent Edges off in every view, written as SVG and PDF with the stroke
# trace: every seen line the projection gives the sheet is drawn (a fillet's
# tangent edges beside hidden circles, the outer contour over the crotch),
# tangent and hidden edges as the views set them; the reporter's own design
# under MITCAD_MITCAD_REPORTED/github-982 (the same body) with its drawing
# written as saved, checked the same way (mitcad#3271; skipped without
# either design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.drawing_tube_sheet_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-tube-sheet-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/drawing-tube-sheet-reported")
    set_tests_properties(cli.drawing_tube_sheet_reported PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "drawing tube sheet reported: skipped")
  endif()
endif()

# Convert to Sheet Metal of a body whose bend is formed as two concentric
# cylindrical faces, picked on either side with no Bend Edges: the sheet
# keeps the body's radius, its hole and notch, its blank developed with the
# rules' K-factor; an own radius or rules of another thickness refused
# naming the body's (mitcad#2962).
if(BUILD_TESTING)
  add_test(NAME cli.sheet_convert_formed
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_convert_formed.json")
endif()

# Trace Image (mitcad#2674): an image reference (a 1-bit BMP of a dark
# plate on white paper, in the script) traced through the commands into a
# sketch's closed profile of the plate's size, one undo step, the image
# unchanged; the previews of the whole image and of a closed magnetic path.
if(BUILD_TESTING)
  add_test(NAME cli.trace_image_profile
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/trace_image_profile.json")
endif()

# Casework (mitcad#2604, step 3): a cabinet with a shelf in dados and a back
# in rabbets, its width changed, and a box with rabbeted corners, its bottom
# in a groove and a sliding lid, with exact volumes; one undo step.
if(BUILD_TESTING)
  add_test(NAME cli.casework COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/casework.json")
endif()

# Router Edge (mitcad#2604, step 6): a chamfer, a roundover and an ogee along
# an edge of a board, a chamfer all round its top, a straight and a dovetail
# groove along a sketch line stopped with the bit's round end, with exact
# volumes; a size edit; a cut deeper than the bit refused.
if(BUILD_TESTING)
  add_test(NAME cli.router_edge COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/router_edge.json")
endif()

# A chamfer across the tangent edge between a rounding and the face it runs
# into (mitcad#3038, OCCT port patch 3038): a cylinder's rounded top rim
# chamfered over the rounding, and a sphere cap's rounded rim chamfered past
# the rounding onto the sphere; each ok, with the exact volumes.
if(BUILD_TESTING)
  add_test(NAME cli.chamfer_across_rounding
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_across_rounding.json")
  set_tests_properties(cli.chamfer_across_rounding PROPERTIES TIMEOUT 600)
endif()

# A spline outline's top loop rounded with 90 over a square notch of 150
# centred on its edge (mitcad#3305, OCCT port patch 3305; mitcad#3038
# refused it at once as an open shell): the notch's edges are rounded too,
# its corners mitred; ok, with the volume (11170595.17 taken).
if(BUILD_TESTING)
  add_test(NAME cli.fillet_square_notch_spline_past_its_walls
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_square_notch_spline_past_its_walls.json")
  set_tests_properties(cli.fillet_square_notch_spline_past_its_walls PROPERTIES TIMEOUT 300)
endif()

# Four items of documents of the reported .f3z package that fell back to the
# file's bodies (mitcad#3002; the package of cli.f3d_reported_package, found
# by its content id): each document imported alone, its item parametric
# (a mirror of a cut that changed nothing, a pattern of a notch's walls, an
# electronics board, a component mirror) and no item of it falling back
# (skipped without the package).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    foreach(mitcad_package_case mirror-held-tool face-pattern-notch board component-mirror)
      string(REPLACE "-" "_" mitcad_package_test "${mitcad_package_case}")
      add_test(NAME cli.f3d_reported_package_${mitcad_package_test}
        COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-package-items-test.py"
                --case ${mitcad_package_case} --cli "$<TARGET_FILE:mitcad-cli>"
                --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-package-${mitcad_package_case}")
      set_tests_properties(cli.f3d_reported_package_${mitcad_package_test} PROPERTIES TIMEOUT 900
        ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
        SKIP_REGULAR_EXPRESSION "f3d reported package items: skipped")
    endforeach()
  endif()
endif()

# Split Body through a shelled drum with radial holes (mitcad#3040, the CAD
# acid tests' acid-8 stages 5 to 7): the Shell leaves the cavity hollow, the
# plane through a row of holes splits it into two valid pieces whose volumes
# add up to the drum's, and the upper one mirrors into a third body.
if(BUILD_TESTING)
  add_test(NAME cli.split_shelled_drum_reported
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/split_shelled_drum_reported.json")
  set_tests_properties(cli.split_shelled_drum_reported PROPERTIES TIMEOUT 300)
endif()

# Interference where the occurrences place the bodies, on the OCCT kernel
# (mitcad#2973, the check of mitcad#2685): cubes held apart and placed
# overlapping, and held on each other and placed apart.
if(BUILD_TESTING)
  add_test(NAME cli.interference_placements
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/interference_placements.json")
endif()

# The Fillet preview of the reported capital A (GitHub #1066, mitcad#3031,
# mitcad#3066, mitcad#3479): its top rounded with 0.2 mm, built, and with
# the reported preview's 0.25 mm and the default 2 mm, each refused in
# words with no stand-in result (the 0.25 mm also as the panel previews
# it); the neighbouring B and the plain I rounded with 0.2 mm, each
# previewed and built; each rounded letter valid and meshed by the
# view's meshing face by face without a face that does not end (skipped
# without `github-1066/` under MITCAD_MITCAD_REPORTED).
if(BUILD_TESTING)
  add_test(NAME cli.fillet_letter_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DPROBE=$<TARGET_FILE:test_probe_face_meshing>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-letter-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fillet-letter-reported-test.cmake")
  set_tests_properties(cli.fillet_letter_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "fillet letter reported: skipped" TIMEOUT 1800)
endif()

# A toroidal face's ring in the measure query (mitcad#3101): a ring torus's
# inner and outer diameters and tube radius, a rim rounding's whole ring,
# a cylinder's circle as before, on the OCCT kernel.
if(BUILD_TESTING)
  add_test(NAME cli.measure_torus
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/measure_torus.json")
endif()

# A plate's start face chamfered by 0.3 with its tangent chain, the outline
# and a rounded elliptical opening's rim (GitHub #978's sketch rebuilt), and
# the same chamfer edited to 1 and back: one body of eighteen faces, the
# plate less the bevels (port patch 2993, mitcad#2993).
if(BUILD_TESTING)
  add_test(NAME cli.chamfer_elliptic_opening
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_elliptic_opening.json")
  set_tests_properties(cli.chamfer_elliptic_opening PROPERTIES TIMEOUT 120)
endif()

# Update Link keeps joints on the faces of a linked part that gains faces
# (mitcad#3087, GitHub mitcad/Mitcad#1055), on a reported sheet metal
# bracket under MITCAD_MITCAD_REPORTED: blocks joined to a renumbered face,
# a changed but kept face and a face that is gone of the grounded bracket,
# then a third flange taken by Update Link; the first two stay where they
# were, the third joint is marked (skipped without the design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.link_flange_faces_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/link-flange-faces-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/link-flange-faces-reported")
    set_tests_properties(cli.link_flange_faces_reported PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "link flange faces reported: skipped")
  endif()
endif()

# Kerf Cuts (mitcad/Mitcad#964): blocklayer's kerf layout cut into a board
# and a 90° V-fold, with analytic volumes; a bend past the board's end
# refused.
if(BUILD_TESTING)
  add_test(NAME cli.kerf_cuts COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/kerf_cuts.json")
endif()

# Bend Board: boards cut by Kerf Cuts bent around their kerfs, with analytic
# volumes and boxes (a V-fold at 100, 50 and 0 %, blocklayer's pivot on the
# outside face, a U in one and in two Bend Boards, a Z, a bounded split of a
# bent board, a hole made flat, a helix, a curled board's lip); a board cut
# apart under the kerfs and a Kerf Cuts bent twice refused; the design saved
# and opened again.
if(BUILD_TESTING)
  set(bend_board "${CMAKE_CURRENT_BINARY_DIR}/bend-board.mitcad")
  add_test(NAME cli.bend_board COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/bend_board.json"
           --save "${bend_board}")
  set_tests_properties(cli.bend_board PROPERTIES FIXTURES_SETUP cli_bend_board)
  add_test(NAME cli.bend_board_reopened
           COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/bend_board_reopened.json" --open "${bend_board}")
  set_tests_properties(cli.bend_board_reopened PROPERTIES FIXTURES_REQUIRED cli_bend_board)
endif()

# Flatten Board: bent boards laid flat with what changed while they were
# bent, with volumes and boxes derived by hand (a V-fold, holes through a leg
# and along the bend's bisector, two chained Bend Boards, a turned copy of a
# curled board, blocks joined to one leg, islands that only a plate holds, a
# block flush with the board's side: no name on two faces); a board cut
# through under its kerf, also with wood joined to it, a block across the
# bend and one cut off the board refused, a cut in the stretched wood and
# wood that overlaps once flat told. Bend Again: boards bent back with what
# changed while they were flat (nothing, holes and grooves through one and two
# hinges, a cleat over the fold, new kerfs, changes on both sides, a board
# moved between, blocklayer's pivot, wood that overlaps once bent), a bridge
# over two bends refused. Then whole boards there and back: a Z, half a
# fold, a helix of 54 kerfs with its end cut off, trimmed legs, notches and
# holes made behind the timeline marker, moved boards, copies of copies, a
# mirrored board, a batten over several kerfs, the switch command, and a
# toolpath that is up to date again on the flat board; folds of 45°, 60°,
# 120° in two kerfs, 30° up and 60° down, and a slanted one, with holes made
# in both shapes; a switch that a feature behind the marker uses. The design
# saved and opened again.
if(BUILD_TESTING)
  set(flatten_board "${CMAKE_CURRENT_BINARY_DIR}/flatten-board.mitcad")
  add_test(NAME cli.flatten_board
           COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/flatten_board.json" --save "${flatten_board}")
  set_tests_properties(cli.flatten_board PROPERTIES FIXTURES_SETUP cli_flatten_board)
  add_test(NAME cli.flatten_board_reopened
           COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/flatten_board_reopened.json" --open "${flatten_board}")
  set_tests_properties(cli.flatten_board_reopened PROPERTIES FIXTURES_REQUIRED cli_flatten_board)
endif()

# Chamfers across the tangent edge between a rounding and its face on the
# stress corpus' remaining shapes (mitcad#3140, after port patch 3038):
# both rims of a half torus' flat face, a spline extrusion's rounded top rim
# and a large cone frustum's; each ok with its volume (the torus' exact).
if(BUILD_TESTING)
  add_test(NAME cli.chamfer_across_rounding_rims
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_across_rounding_rims.json")
  set_tests_properties(cli.chamfer_across_rounding_rims PROPERTIES TIMEOUT 600)
endif()

# Contour Roll (mitcad#3126): a line running on into an arc turned a
# quarter turn about a sketch line, its body by Pappus and its box; its
# blank for the K-factor, a developed length and a neutral radius, the arc
# a bend line, a DXF; the angle edited; a full turn of the line opened by
# its seam gap; the sketch's profile moved; the material on the other side.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_contour_roll
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_roll.json")
endif()

# Show Surrounding Bodies' bodies (mitcad#3114, GitHub mitcad/Mitcad#989):
# the surrounding_bodies query on the OCCT kernel lists the bodies whose true
# shortest distance to a placed cube is at most 1 mm (a touching one, a hidden
# one 0.8 mm away, a hidden occurrence's plate but not its far sibling), not
# one 1.5 mm away nor a long tilted bar whose box holds the cube, each where
# the clicked occurrence places it.
if(BUILD_TESTING)
  add_test(NAME cli.surrounding_bodies
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/surrounding_bodies.json")
  set_tests_properties(cli.surrounding_bodies PROPERTIES TIMEOUT 120)
endif()

# The four edges between a block's top and the roundings of its top loop
# chamfered across the tangent edge (mitcad#3163, OCCT port patch 3163): the
# corner of two such chamfers, on a block, a shim and a long plate; each ok
# with its exact volume.
if(BUILD_TESTING)
  add_test(NAME cli.chamfer_rounded_top_loop
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_rounded_top_loop.json")
  set_tests_properties(cli.chamfer_rounded_top_loop PROPERTIES TIMEOUT 600)
endif()

# A notch's edge on a sphere's flat cap rounded beside the sphere's seam
# (mitcad#3165, OCCT port patch 3165): the rounding's end cut across the
# seam keeps the right part of the seam; ok, with the volumes the rounding
# takes with the notch away from the seam (a rounding wider than the notch
# too).
if(BUILD_TESTING)
  add_test(NAME cli.fillet_notch_beside_sphere_seam
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_notch_beside_sphere_seam.json")
  set_tests_properties(cli.fillet_notch_beside_sphere_seam PROPERTIES TIMEOUT 300)
endif()

# Extend of a sheet's edge and Extrude Joins that stay sheet or say why
# (mitcad#3117, GitHub #1057): an edge of a flat sheet and of a flange's
# wall extended, a flange on the new edge, the Flat Pattern and a distance
# edit; a curved edge, an edge where a bend starts and an edge that would run
# into the sheet's own material refused; the reported sketch on the sheet's
# face extruded by its thickness into it, flanged, and one extruded out of it
# with its remark.
if(BUILD_TESTING)
  foreach(sheet_case sheet_extend sheet_extend_folded sheet_extend_overlap sheet_extrude_join)
    add_test(NAME cli.${sheet_case} COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/${sheet_case}.json")
  endforeach()
endif()

# Blend Curve from the ends of model edges (mitcad#3118, GitHub
# mitcad/Mitcad#1087): two boxes joined by a Tangent and by a Curvature
# blend between their edges' ends, a loft along each as a rail between the
# boxes' facing faces (volume and box), both following the first box made
# longer, and a blend to an edge of a box in a placed component.
if(BUILD_TESTING)
  add_test(NAME cli.blend_curve_edges COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/blend_curve_edges.json")
endif()

# Punch (mitcad#3121): louvers and dimples at four points of plates and of
# their 90-degree flanges, each form a thickness thick, the Flat Pattern's
# forms, a size and a point edited, a later cut that rebuilds the sheet, the
# DXF's form layer drawn formed, as footprints and as marks, and a form near
# a bend and one off its face refused in words.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_punch COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_punch.json")
endif()

# Bend tables and unfold equations as allowance methods (mitcad#3122): a
# row's own allowance, linear between rows, a table of deductions, the
# shipped steel table, a fold outside the table refused in words, and an
# equation equal to the K-factor formula giving the K-factor's flat pattern.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_bend_table_equation COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_bend_table_equation.json")
endif()

# Sheet Parts options (mitcad#3125): a Flange's length To a plane, angle
# from a plane and width Between two planes, each following its pick when
# it moves, and their refusals; the Trim to Bend and Weld Gap corners of a
# flange on several edges; Corner Chamfer by distance and angle; a double
# bend's 45 Degrees, 90 Degrees, Full Radius and Fix Edges shapes.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_flange_picks COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_flange_picks.json")
  add_test(NAME cli.sheet_double_bend_shapes
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_double_bend_shapes.json")
endif()

# Pattern on Path's dots on the reported design (mitcad#3152, the
# after-check of mitcad#3050 and mitcad#3144), found by its content id in
# pattern-on-path-dots/ under MITCAD_MITCAD_REPORTED, with the real kernel:
# the pattern's edit previewed (mitcad-cli run --preview) reports a point
# for each of its 40 elements, each at its copy along the straight and the
# rounded parts of the wall, the suppressed 16, 32 and 38 apart from their
# neighbours and where their copies come back (skipped without the design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.pattern_on_path_dots_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/pattern-on-path-dots-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/pattern-on-path-dots-reported")
    set_tests_properties(cli.pattern_on_path_dots_reported PROPERTIES TIMEOUT 600
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "pattern on path dots reported: skipped")
  endif()
endif()

# Surface Loft between two circles on perpendicular planes on the reported
# design of GitHub mitcad/Mitcad#1058 (mitcad#3154, after mitcad#3051),
# found by its content id under MITCAD_MITCAD_REPORTED
# (surface-loft-circles-reported-test.py): its Loft1 with Merge, Keep and
# Merge again, and the same loft made anew with Merge and Keep, without and
# with the reporter's two rails, each previewed, committed and recomputed:
# through both whole circles, untwisted (the middles of the lines across on
# it) or through the rails (skipped without the design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.surface_loft_circles_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/surface-loft-circles-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/surface-loft-circles-reported")
    set_tests_properties(cli.surface_loft_circles_reported PROPERTIES TIMEOUT 600
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "surface loft circles reported: skipped")
  endif()
endif()

# A chamfer whose band on a block's top runs into two pins standing on it,
# 1e-6 and 1e-4 apart on the bevel's contact line (mitcad#3164, two scripts
# of the stress corpus): refused in words at once, the pins kept whole
# (never cut down to slivers by the bevel's plane), the rounding after it
# failing at once; a pin standing clear of the band chamfered as before,
# with its exact volume.
if(BUILD_TESTING)
  add_test(NAME cli.chamfer_protrusion_in_band_refused
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_protrusion_in_band_refused.json")
  set_tests_properties(cli.chamfer_protrusion_in_band_refused PROPERTIES TIMEOUT 60)
endif()

# STL and 3MF of the visible bodies on the reported design of GitHub
# mitcad/Mitcad#886 (mitcad#3191, mitcad#3371), found by its content id under
# MITCAD_MITCAD_REPORTED: with two hidden bodies overlapping the shown one,
# which the cut bevels (smaller than with the cut suppressed), `export` with
# `visible` writes the shown body alone (closed,
# its volume, as it is written alone), All bodies the hidden ones too, and
# nothing shown is refused in words without a file (skipped without the
# design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.visible_export_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/visible-export-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/visible-export-reported")
    set_tests_properties(cli.visible_export_reported PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "visible export reported: skipped")
  endif()
endif()

# Contour Flange on an edge (mitcad#3127, GitHub mitcad/Mitcad#877): a 3 mm
# plate and a two-line cross-section at one end of a free straight edge, two
# bends and two walls on the same body over the whole edge, between two
# unequal offsets, from a width and between a point and a plane, with
# analytic volumes, centres and Flat Pattern areas; the section edited, the
# refusals (no width left, a line apart, a section off the edge) leaving the
# plate as it was; saved and opened again.
if(BUILD_TESTING)
  set(contour_flange_file "${CMAKE_CURRENT_BINARY_DIR}/sheet_contour_flange.mitcad")
  add_test(NAME cli.sheet_contour_flange
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_flange.json"
            --save "${contour_flange_file}")
  set_tests_properties(cli.sheet_contour_flange PROPERTIES FIXTURES_SETUP cli_sheet_contour_flange)
  add_test(NAME cli.sheet_contour_flange_reopen
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_flange_reopen.json"
            --open "${contour_flange_file}")
  set_tests_properties(cli.sheet_contour_flange_reopen PROPERTIES FIXTURES_REQUIRED cli_sheet_contour_flange)
endif()

# Bend Order (mitcad#3124): a bracket with four bends in its automatic order
# (from the outside in), then in orders set by picks; the bend_table query,
# the flat_pattern query and a drawing's Flat Pattern view (bend line
# numbers and notes, a bend table) list them so; a bend deleted and one
# added keep the others' numbers in order.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_bend_order COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_bend_order.json")
endif()

# The Face's options (mitcad#3128, GitHub #985): two flush tabs joined to a
# panel in one feature, Bend Edges joining an upright face to the panel's
# edge by a bend of the rules' radius (edited to the flipped side and back),
# a block and a sheet of other rules refused as targets, and a new face
# symmetric about its sketch plane, on the OCCT kernel.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_face_options
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_face_options.json")
endif()

# Extrude cuts in folded sheet metal with walls square to the sheet
# (mitcad#3088, GitHub mitcad/Mitcad#1014): straight and arc-profile cuts of
# flanges at 70 degrees and a circle through a face, its bend and its flange,
# rebuilt square with a valid Flat Pattern (the straight one as Sheet Cut to
# a plane makes it); the cutter's own walls and a cut saved before the
# choice, no sheet.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_cut_square_walls
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_cut_square_walls.json")
endif()

# Corner Seam and Rip on an existing sheet (mitcad#3123): a box of four
# Flanges with open corners takes each seam type at one corner (Symmetric,
# Overlap, Reverse Overlap, Miter, with Extend Corner; the facing ends'
# places, the volumes and the Flat Pattern areas), and a closed section
# (a lid with an Open corner) is ripped free of the wall it ends on, the
# lid gets a slot from
# point to point, a converted plate is ripped, and rips across a bend or
# cutting the sheet in two are refused.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_corner_seam COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_corner_seam.json")
  add_test(NAME cli.sheet_rip COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_rip.json")
endif()

# One Combine Cut across the components of an assembly (mitcad#3176): two
# sheet components at different angles and a fillet weld's bead cut by one
# closed Form, each sheet rebuilt with walls square to its own faces and
# flattened; the cutter's walls, a cosmetic bead, and a fused weldment whose
# sheet is gone cut with the tool's walls and a warning, on the OCCT kernel.
if(BUILD_TESTING)
  add_test(NAME cli.combine_sheet_assembly_cut
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/combine_sheet_assembly_cut.json")
endif()

# A block's top loop rounded over a square notch centred on its edge, the
# notch's side walls shorter than the radius (mitcad#3305, OCCT port patch
# 3305): each edge is rounded, the notch's corners mitred; ok, with the
# mitred rounding's exact volume (two of the stress corpus' block sizes).
if(BUILD_TESTING)
  add_test(NAME cli.fillet_square_notch_past_its_walls
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_square_notch_past_its_walls.json")
  set_tests_properties(cli.fillet_square_notch_past_its_walls PROPERTIES TIMEOUT 300)
endif()

# A rim rounded beside the seam of the curved face it runs on, a notch in
# the rim there (mitcad#3304, OCCT port patch 3304): a sphere's flat cap
# with its rim and the notch's edge rounded, and a half torus with the
# notch's edge rounded alone and with both rims; ok, with the volumes the
# roundings take with the notch away from the seam.
if(BUILD_TESTING)
  add_test(NAME cli.fillet_rim_beside_sphere_and_torus_seam
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_rim_beside_sphere_and_torus_seam.json")
  set_tests_properties(cli.fillet_rim_beside_sphere_and_torus_seam PROPERTIES TIMEOUT 300)
endif()

# Contour Roll joined to a sheet's edge (mitcad#3216): a plate and a quarter
# roll drawn on its edge, joined by a bend of 90 degrees from the edge as one
# sheet body (the volume and box analytic), its Flat Pattern one blank of the
# plate, the bend allowance and the roll's developed length, a DXF; the
# contour_roll_join query; the angle and the sketch edited; refusals in words
# (rules of another thickness, a profile off the edge, the material on the
# other side); the same profile as a new body; saved and opened again.
if(BUILD_TESTING)
  set(contour_roll_join_file "${CMAKE_CURRENT_BINARY_DIR}/sheet_contour_roll_join.mitcad")
  add_test(NAME cli.sheet_contour_roll_join
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_roll_join.json"
            --save "${contour_roll_join_file}")
  set_tests_properties(cli.sheet_contour_roll_join PROPERTIES FIXTURES_SETUP cli_sheet_contour_roll_join)
  add_test(NAME cli.sheet_contour_roll_join_reopen
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_roll_join_reopen.json"
            --open "${contour_roll_join_file}")
  set_tests_properties(cli.sheet_contour_roll_join_reopen PROPERTIES FIXTURES_REQUIRED cli_sheet_contour_roll_join)
endif()

# User parameters with comments drive a reported design (mitcad#3357;
# f3d-reported-commented-parameters-test.py): every parameter of the file
# read, the commented ones and the dimensions that use them as expressions,
# and the main parameters' changes moving the geometry within the file's
# clamps (skipped without the design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.f3d_reported_commented_parameters
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-commented-parameters-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-commented-parameters")
    set_tests_properties(cli.f3d_reported_commented_parameters PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "f3d reported commented parameters: skipped")
  endif()
endif()

# The top loop of a 1 mm spline plate with a notch on its edge, far from the
# outline's closing point, rounded with 0.28 and chamfered 0.4 x 0.2
# (mitcad#3172, port patch 3172): the rim's walk ended on the side's seam
# with its guide parameter a run of the rim on, and both failed. The
# rounding runs on over the notch (the volume of the plate rounded first
# and notched after); the chamfer builds.
if(BUILD_TESTING)
  add_test(NAME cli.notched_plate_top_loop_dressups
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/notched_plate_top_loop_dressups.json")
  set_tests_properties(cli.notched_plate_top_loop_dressups PROPERTIES TIMEOUT 600)
endif()

# One Combine Cut of Target Bodies picked one by one (mitcad#3230): a closed
# Form cuts two folded sheets at different angles and a solid, each in its
# own occurrence; square walls keep both Flat Patterns, the solid gets the
# ordinary cut in either mode, an unpicked body stays, on the OCCT kernel.
if(BUILD_TESTING)
  add_test(NAME cli.combine_target_bodies_cut
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/combine_target_bodies_cut.json")
endif()

# Extrusions whose sketches the file no longer has, and a honeycomb sketch
# pattern with suppressed instances, in a reported design (mitcad#3359;
# f3d-reported-deleted-sketches-test.py): the extrusions parametric with
# their profiles read from the history, the pattern imported, a Move Face's
# face found by the history, the two face edits that change the topology
# replayed (mitcad#3469), no fallback, and dimension changes rebuilding, the
# thicker plate's offset of a slanted wall past a small notch too (skipped
# without the design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.f3d_reported_deleted_sketches
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-deleted-sketches-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-deleted-sketches")
    set_tests_properties(cli.f3d_reported_deleted_sketches PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "f3d reported deleted sketches: skipped")
  endif()
endif()

# Contour Flange's options (mitcad#3317): a centred wall, Side 2, Two Sides,
# Symmetric, two chains as two bodies, an own bend radius and a new
# component, each with its Flat Pattern; saved and opened again.
if(BUILD_TESTING)
  set(contour_options_file "${CMAKE_CURRENT_BINARY_DIR}/sheet_contour_options.mitcad")
  add_test(NAME cli.sheet_contour_options
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_options.json"
            --save "${contour_options_file}")
  set_tests_properties(cli.sheet_contour_options PROPERTIES FIXTURES_SETUP cli_sheet_contour_options)
  add_test(NAME cli.sheet_contour_options_reopen
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_options_reopen.json"
            --open "${contour_options_file}")
  set_tests_properties(cli.sheet_contour_options_reopen PROPERTIES FIXTURES_REQUIRED cli_sheet_contour_options)
endif()

# Punch's forms of the user's own (mitcad#3265): a component's round boss and
# pin pressed at four points of a plate a thickness thick, the pin cut through,
# the forms following the boss's height, the Flat Pattern's form.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_punch_form COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_punch_form.json")
endif()

# Convert Mesh's Faceted solid at a weld of 0.1 mm on six STL files of
# OCCT's published test data (mitcad#3229, mesh-convert-corpus-test.py,
# MITCAD_OCCT_TEST_DATA, skipped without it): each imported, converted and
# exported to STEP, or refused by the conversion in words (no ids, no
# numbered faces); one result line per file.
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.mesh_convert_corpus
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/mesh-convert-corpus-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/mesh-convert-corpus")
    set_tests_properties(cli.mesh_convert_corpus PROPERTIES TIMEOUT 7200
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "mesh convert corpus: skipped")
  endif()
endif()

# A double bend's Extend (mitcad#3266): edges of different lengths along the
# bend, the shorter face extended Perpendicular and Aligned (with the OCCT
# kernel: analytic volumes and flat areas as the faces' widths change, each
# face short at one end, the refusals in words).
if(BUILD_TESTING)
  add_test(NAME cli.sheet_double_bend_extend
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_double_bend_extend.json")
endif()

# Chamfers and roundings whose band reaches material standing on a face
# beside their edge (mitcad#3267, after mitcad#3164): a block standing out of
# a cylinder's side within the bevel of its rim and a pin with a rounded foot
# within a block's top bevel, both refused in words at once with the body
# kept whole (a block clear of the band chamfered as before, with its exact
# volume); a pin within a rounding's band rounded over, the pin joined again
# whole and grown down to the rounding (exact volume), a pin clear of the
# band rounded as before.
if(BUILD_TESTING)
  add_test(NAME cli.chamfer_protrusion_on_curved_face_refused
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_protrusion_on_curved_face_refused.json")
  set_tests_properties(cli.chamfer_protrusion_on_curved_face_refused PROPERTIES TIMEOUT 60)
  add_test(NAME cli.chamfer_protrusion_rounded_foot_refused
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_protrusion_rounded_foot_refused.json")
  set_tests_properties(cli.chamfer_protrusion_rounded_foot_refused PROPERTIES TIMEOUT 60)
  add_test(NAME cli.fillet_over_protrusion_in_band
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_over_protrusion_in_band.json")
  set_tests_properties(cli.fillet_over_protrusion_in_band PROPERTIES TIMEOUT 60)
endif()

# Convert to Sheet Metal across a chain of two formed bends (mitcad#2962,
# GitHub #824): the reported bracket's section, a C channel 1.6 thick with
# bends of inside radius 1.6, holes and a notch, picked on the base's inner
# and outer faces with the file's rules (K 0.47): one sheet of the body's
# volume, both bends of the body's radius, the exact blank; rules of another
# thickness refused naming the wall's.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_convert_formed_channel
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_convert_formed_channel.json")
endif()

# The reported .ipt bracket itself (mitcad#2962, GitHub #824;
# sheet-convert-formed-reported-test.py): its stored body imported, picked on
# either side of its base, converts with the file's rules into the sheet of
# its volume, and its Flat Pattern is the measured blank (skipped without the
# reported archive).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.sheet_convert_formed_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-convert-formed-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-convert-formed-reported")
    set_tests_properties(cli.sheet_convert_formed_reported PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "sheet convert formed reported: skipped")
  endif()
endif()

# GitHub #929's case rebuilt (mitcad#2946, mitcad#3272; the report had no
# design): a parent with a grounded Frame and seven linked subassemblies of
# one design (a Key sliding on a grounded Base, a joint of its own), five
# of them on rails of the Frame, a Rigid Group made before the rails and
# one made last. Saved in github929/ (the copy kept under
# MITCAD_MITCAD_REPORTED in github-929/ is made from it) and opened again:
# a rail driven moves the members of the group made last together, and the
# older group still works.
if(BUILD_TESTING)
  set(github929 "${CMAKE_CURRENT_BINARY_DIR}/github929")
  file(MAKE_DIRECTORY "${github929}")
  add_test(NAME cli.github929_slide
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/github929_slide.json"
            --save "${github929}/slide.mitcad")
  set_tests_properties(cli.github929_slide PROPERTIES FIXTURES_SETUP cli_github929_slide)
  add_test(NAME cli.github929_rigid_group
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/github929_rigid_group.json"
            --save "${github929}/rigid-group-seven-linked.mitcad")
  set_tests_properties(cli.github929_rigid_group PROPERTIES WORKING_DIRECTORY "${github929}"
    FIXTURES_REQUIRED cli_github929_slide FIXTURES_SETUP cli_github929_parent)
  add_test(NAME cli.github929_rigid_group_reopened
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/github929_rigid_group_reopened.json"
            --open "${github929}/rigid-group-seven-linked.mitcad")
  set_tests_properties(cli.github929_rigid_group_reopened PROPERTIES
    FIXTURES_REQUIRED cli_github929_parent)
endif()

# Assembly drags start where the components are shown and their releases
# keep the preview (mitcad#3345, GitHub mitcad/Mitcad#1126): the reporter's
# three cylinders, whose plane alignments leave the slider not holding,
# refuse the preview and the release by name and move nothing; with
# alignments that agree, a release recomputes to its preview with one undo
# step, and the slide's limit stops it.
if(BUILD_TESTING)
  foreach(script drag_start_conflict_reported drag_release_kept)
    add_test(NAME cli.${script} COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/${script}.json")
  endforeach()
endif()

# mitcad-cli tests in files of their own (mitcad#3439): each file of
# tools/cli/ctests/ registers its tests (add_test and its properties, with
# the comment that says what they check), included here in sorted order, so
# a new test adds files and edits no list. Paths in them are relative to
# this folder (CMAKE_CURRENT_SOURCE_DIR is tools/cli).
if(BUILD_TESTING)
  file(GLOB mitcad_cli_test_files CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/ctests/*.cmake")
  list(SORT mitcad_cli_test_files)
  foreach(mitcad_cli_test_file IN LISTS mitcad_cli_test_files)
    include("${mitcad_cli_test_file}")
  endforeach()
endif()

# Insert Mesh with Convert to solid on the five reported STL files of GitHub
# mitcad/Mitcad#1119 (mitcad#3339), found by their content ids under
# MITCAD_MITCAD_REPORTED, each closed and manifold as read: imported in mm,
# Faceted solid at 0.01 and 0.1 mm (0.001 mm where one is refused) and
# 0.5 degrees, one undo step; the two files of the weld failure valid
# solids of their volume and box at the defaults, no file refused by the
# weld, any other refusal in words with its stage; one of them with a hole
# or an extra edge refused by the weld in words (skipped without the
# archive).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.mesh_weld_closed_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/mesh-weld-closed-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/mesh-weld-closed-reported")
    set_tests_properties(cli.mesh_weld_closed_reported PROPERTIES TIMEOUT 7200
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "mesh weld closed reported: skipped")
  endif()
endif()

# Rectangular Pattern's Two Sides on the reported design of GitHub
# mitcad/Mitcad#927 (mitcad#3446, after mitcad#3209), found by its content
# id under MITCAD_MITCAD_REPORTED in rectangular-pattern-two-sides/
# (rectangular-pattern-two-sides-reported-test.py): the notch's pattern as
# saved stays a grid of nine; switched to Two Sides it previews and rebuilds
# copies at 25 and 50 mm one way and 30 and 60 mm the other, none of the
# mixed ones, one valid solid; each side's quantity and spacing changed
# alone; saved and opened again the same (skipped without the design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.rectangular_pattern_two_sides_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/rectangular-pattern-two-sides-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/rectangular-pattern-two-sides-reported")
    set_tests_properties(cli.rectangular_pattern_two_sides_reported PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "rectangular pattern two sides reported: skipped")
  endif()
endif()

# A sphere cap's flat rim and a notch beside the sphere's seam chamfered
# (mitcad#3304, the stress items traced in mitcad#3305): the corner of the
# rim's and the notch's bevels at the notch's vertex beside the seam; ok,
# with the volume the chamfer takes with the notch away from the seam.
if(BUILD_TESTING)
  add_test(NAME cli.chamfer_rim_beside_sphere_seam
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_rim_beside_sphere_seam.json")
  set_tests_properties(cli.chamfer_rim_beside_sphere_seam PROPERTIES TIMEOUT 300)
endif()

# A spline outline's top loop chamfered over a square notch centred on its
# edge, wider across the top than the notch's side walls are long
# (mitcad#3428, the stress corpus' square-notch chamfer group): a large
# outline (90 x 45 over walls of 76; the corpus' 128 x 64 is still refused)
# and a 1 mm plate (0.4 x 0.2 over walls of 0.24), each one body with the
# volume of the bevel swept round the rim.
if(BUILD_TESTING)
  add_test(NAME cli.chamfer_square_notch_spline_past_its_walls
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_square_notch_spline_past_its_walls.json")
  set_tests_properties(cli.chamfer_square_notch_spline_past_its_walls PROPERTIES TIMEOUT 600)
endif()

# Reference Geometry and Reference Edges on the real kernel (mitcad#3444,
# follow-up of mitcad#3200; GitHub mitcad/Mitcad#907's case): the tops of
# two touching blocks of two components as one unsewn surface body named
# BC_PORT, written alone to STEP and read back as one body of that name; a
# chain of an edge of each block as a pipe's path; edits of either source
# followed; detached, the shapes and the pipe kept while the sources change;
# linked again, the updates resume; undo and redo of each link change; saved
# linked and saved detached, each reopened; a detached reference's source
# deleted, Link to Source refused with what to select again.
if(BUILD_TESTING)
  set(reference_geometry "${CMAKE_CURRENT_BINARY_DIR}/reference-geometry")
  file(MAKE_DIRECTORY "${reference_geometry}")
  add_test(NAME cli.reference_geometry
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/reference_geometry.json"
            --save "${reference_geometry}/linked.mitcad")
  set_tests_properties(cli.reference_geometry PROPERTIES WORKING_DIRECTORY "${reference_geometry}"
    FIXTURES_SETUP cli_reference_geometry)
  add_test(NAME cli.reference_geometry_step_read
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/reference_geometry_step_read.json")
  set_tests_properties(cli.reference_geometry_step_read PROPERTIES WORKING_DIRECTORY "${reference_geometry}"
    FIXTURES_REQUIRED cli_reference_geometry)
  add_test(NAME cli.reference_geometry_reopened
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/reference_geometry_reopened.json"
            --open "${reference_geometry}/linked.mitcad" --save "${reference_geometry}/detached.mitcad")
  set_tests_properties(cli.reference_geometry_reopened PROPERTIES
    FIXTURES_REQUIRED cli_reference_geometry FIXTURES_SETUP cli_reference_geometry_detached)
  add_test(NAME cli.reference_geometry_detached_reopened
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/reference_geometry_detached_reopened.json"
            --open "${reference_geometry}/detached.mitcad")
  set_tests_properties(cli.reference_geometry_detached_reopened PROPERTIES
    FIXTURES_REQUIRED cli_reference_geometry_detached)
  # Its last step is refused: the test passes on the refusal as mitcad-cli
  # prints it, the agents' detail naming the reference and its lost source
  # (the words for a person, "... select its geometry again", are checked in
  # the message band by tools/ui-scripts/reference-geometry.mitcad-ui).
  add_test(NAME cli.reference_geometry_source_deleted
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/reference_geometry_source_deleted.json"
            --open "${reference_geometry}/detached.mitcad")
  set_tests_properties(cli.reference_geometry_source_deleted PROPERTIES
    FIXTURES_REQUIRED cli_reference_geometry_detached
    PASS_REGULAR_EXPRESSION
    "steps\\[7\\]: ReferenceFaces1: source 1 \\(body F2\\.b0\\): feature F2 does not exist")
endif()

# A block of 4 x 3 x 2 with a square notch of 0.36 centred on its top's
# edge (side walls 0.18 long), the top's loop rounded with a variable radius
# from 0.21 at each edge's ends to 0.42 at its middle (mitcad#3425, port
# patch 3425): the notch's roundings run on past its reflex corners with
# the radius at their ends; ok, with the volume (0.335371 taken).
if(BUILD_TESTING)
  add_test(NAME cli.fillet_square_notch_variable_past_its_walls
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_square_notch_variable_past_its_walls.json")
  set_tests_properties(cli.fillet_square_notch_variable_past_its_walls PROPERTIES TIMEOUT 300)
endif()

# The Base View of GitHub #658's stairs (mitcad#3296;
# drawing-base-view-reported-test.py): placed with the Base View tool's
# settings in the reporter's drawing and in one made of its component, it
# ends normally, gives a view with a scale and draws its Front view's lines
# (skipped without the reporter's file).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    # Each drawing a ctest of its own (mitcad#4858: both one after another
    # took five minutes), its own work folder.
    foreach(base_view_drawing IN ITEMS reporter component)
      add_test(NAME cli.drawing_base_view_reported.${base_view_drawing}
        COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-base-view-reported-test.py"
                --cli "$<TARGET_FILE:mitcad-cli>" --drawing ${base_view_drawing}
                --work "${CMAKE_CURRENT_BINARY_DIR}/drawing/base-view-reported-${base_view_drawing}")
      set_tests_properties(cli.drawing_base_view_reported.${base_view_drawing} PROPERTIES TIMEOUT 3600
        ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
        SKIP_REGULAR_EXPRESSION "drawing base view reported: skipped")
    endforeach()
  endif()
endif()

# mitcad-cli pack (mitcad#3493, pack.cpp): Export Drawing Pack without a
# window, with the application's reading of the designs and writing of the
# files (app/files/DrawingPack.*); its test is ctests/drawing-pack.cmake.
target_sources(mitcad-cli PRIVATE pack.cpp pack.hpp "${app}/files/DrawingPack.cpp" "${app}/files/DrawingPack.hpp"
               "${app}/files/DrawingPackItems.cpp" "${app}/files/DrawingPackItems.hpp")

# 3D Equation Curve (mitcad#3222, GitHub mitcad/Mitcad#1087): a helical
# spring with flat ends written as one curve of the parameters, a 2 mm
# Pipe along it a valid solid of the spring's length, both made again when
# the pitch parameter changes.
if(BUILD_TESTING)
  add_test(NAME cli.equation_curve COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/equation_curve.json")
endif()

# Drawing picks on a folded sheet metal support and its mirrored copy
# (mitcad#3387, the follow-up of mitcad#3178, GitHub mitcad/Mitcad#1115;
# drawing-sheet-picks-reported-test.py): the reported 3 mm U-shaped
# support rebuilt over MCP (a sheet_face of lines, arcs, circles, slots and
# a free-form cut-out, two 105 degree folds), its front, top, right and
# Flat Pattern views at 1:7.5: diameters, radii and angles on the model's
# own geometry on the support and the copy, the near edges picked over
# those behind them, the free-form edge refused for an angle, all kept after
# saving and opening again and after an edit of the folds.
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.drawing_sheet_picks_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-sheet-picks-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/drawing-sheet-picks-reported")
    set_tests_properties(cli.drawing_sheet_picks_reported PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  endif()
endif()

# What a sheet that lost its sheet metal says (mitcad#3407;
# sheet-stored-body-reason-test.py): an import's stored body that took it
# away says so, in words, and that Convert to Sheet Metal unfolds the part
# (which it then does); a cut keeping the cutter's walls points to Sheet Cut,
# material joined across a bend to Face, Flange or Extend. The reported .ipt
# brackets with their history (sheet-ipt-brackets-reported-test.py, the three
# of GitHub #824 and cloud report #1153, mitcad#3520): every sheet-metal item
# a sheet feature but the test's known ones, and a valid Flat Pattern where
# none is left (skipped without the reported archives).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.sheet_stored_body_reason
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-stored-body-reason-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-stored-body-reason")
    set_tests_properties(cli.sheet_stored_body_reason PROPERTIES TIMEOUT 600
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
    add_test(NAME cli.sheet_ipt_brackets_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-ipt-brackets-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-ipt-brackets-reported")
    set_tests_properties(cli.sheet_ipt_brackets_reported PROPERTIES TIMEOUT 3600
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "sheet ipt brackets reported: skipped")
  endif()
endif()

# Hole and Revolve cuts in folded sheet metal with walls square to the sheet
# (mitcad#3377, the follow-up of mitcad#3088): a through hole and a Revolve
# Cut (a solid cylinder about z) square to a face, across its bend and
# through a flange at 70 degrees, where the bend's back surface loses more
# than its front: square, a valid sheet with the hole in its Flat Pattern
# and no material left inside the cutter (no interference with the cutter
# as a body of its own); the cutter's walls, no sheet and the Flat Pattern
# refused; saved before the choice, no sheet.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_cut_square_walls_hole_revolve
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_cut_square_walls_hole_revolve.json")
endif()

# Router Edge milling (mitcad#2604, step 7): a roundover along a board's edge
# and a stopped dovetail groove along a sketch line run with their own router
# bits, the moves exact (the bearing's radius out from the edge, run on until
# the bit is clear, at the Router Edge's depth; passes for the roundover, one
# for the dovetail), the stock simulation's floor; another bit, a feature
# that is no Router Edge, picks and a Bottom refused in words.
if(BUILD_TESTING)
  add_test(NAME cli.router_edge_cam COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/router_edge_cam.json")
endif()

# Panel joints between BUILD parts (mitcad#2604, step 2): a sheet standing on
# a joist set into the sheet on the joists by a dado and by a tongue and
# groove, with exact volumes (the panel grown by the depth, the other sheet's
# cut), undone in one step; a rabbet away from the sheet's edge refused. On
# the synthetic board and sheet of build_panels.mitcad.
if(BUILD_TESTING)
  add_test(NAME cli.build_panel_joint
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_panel_joint.json"
            --open "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_panels.mitcad")
endif()

# Holes 0.00001 and 0.000001 mm inside a plate's closing point and a notch
# 0.0001 mm clear of it (the stress items of mitcad#2979 run end to end in
# mitcad#3153): each cut keeps one body with the hole or notch cut.
if(BUILD_TESTING)
  add_test(NAME cli.closing_point_hole_seam
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/closing_point_hole_seam.json")
  set_tests_properties(cli.closing_point_hole_seam PROPERTIES TIMEOUT 600)
endif()

# Section hatching per body on the real kernel (mitcad#3228, follow-up of
# mitcad#3135): a sheet-metal housing with a deep groove ball bearing
# (tests/section_hatch_bearing.json: the outer ring, the inner ring and each
# ball a body of its own) drawn through `mitcad-cli mcp` with two sections
# through the bearing's axis: touching bodies hatched apart, the housing and
# the rings alike in both sections, a ring's own pattern picked on the
# sheet, the balls set not sectioned drawn whole in their outline without
# hatching while the rings stay cut (and not drawn in a section that takes
# away the side they lie on), the choices kept after saving and
# opening again, and the SVG and DXF exports drawing the drawing query's
# hatch lines.
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.section_hatch_bearing
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/section-hatch-bearing-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/section-hatch-bearing")
    set_tests_properties(cli.section_hatch_bearing PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  endif()
endif()

# A drag along a Planar joint of a block sketched on a face of the other
# block keeps where it leaves it (mitcad#3596), on the reported two blocks
# of GitHub #1218 under MITCAD_MITCAD_REPORTED (an archive, unpacked into
# the build folder; skipped without it).
if(BUILD_TESTING)
  add_test(NAME cli.planar_drag_linked_sketch_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/planar-drag-linked-sketch-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/planar-drag-linked-sketch-reported-test.cmake")
  set_tests_properties(cli.planar_drag_linked_sketch_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "planar drag linked sketch reported: skipped" TIMEOUT 300)
endif()

# Raised lettering wrapped around a cylinder (mitcad#2992, GitHub #995;
# mitcad#3680, MitCad Cloud report #1324): in GitHub #995's design the w's
# and each t's end face, in report #1324's each t's, rounded with 0.25 one by
# one in one opening of the design (mitcad#6052), previewed and committed,
# each result one valid closed body with the saved fillets of the other
# letters intact, then all of them together and saved, and the new Fillets
# evaluated when the saved design is opened again (each design read from
# its report's archive in `github-995/` or `cloud-1324/` under
# MITCAD_MITCAD_REPORTED, left out without it, skipped without both). Port
# patch 3680 rounds the t's and port patch 3749 the w at 0.25; port patch
# 3814 the t at text height 20 from 0.35 (geometry.port.3814); the w's
# notch flats keep their circles when an earlier Fillet makes their edges
# analytic (mitcad#3885, geometry.canonical_short_arc). A rounding
# that fails writes the body it started from into the test's folder, and
# MITCAD_FILLET_WRAPPED_BODIES (a folder) has each design's body written
# there first, for the OCCT lab (mitcad#3885). The reopened designs are
# recomputed once, by their open (mitcad#4854), which takes the saved
# letters' results from the first opening's store; the two reports' designs
# run side by side, two processes of a core and a half each (PROCESSORS;
# mitcad#6576).
if(BUILD_TESTING)
  add_test(NAME cli.fillet_wrapped_text_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-wrapped-text-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/fillet-wrapped-text-reported-test.cmake")
  set_tests_properties(cli.fillet_wrapped_text_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "fillet wrapped text reported: skipped" TIMEOUT 900 PROCESSORS 3)
endif()

# A cut whose profiles the file takes from two sketches, in a reported design
# (mitcad#3770; f3d-reported-sketches-profile-test.py): the cut parametric as
# one profile of both sketches' curves, no fallback, and its depth raised by
# 20 % rebuilding (skipped without the design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.f3d_reported_sketches_profile
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-sketches-profile-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-sketches-profile")
    set_tests_properties(cli.f3d_reported_sketches_profile PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "f3d reported sketches profile: skipped")
  endif()
endif()

# Blend Curve and Blend Surface between open edges of two simple surfaces
# (mitcad#4096, GitHub mitcad/Mitcad#1389): two Extrudes of open sketch
# lines apart, a Tangent and a Curvature blend between their top open edges
# (a pipe along each), both following the surfaces made higher, and Blend
# Surface between their facing open side edges in both orders.
if(BUILD_TESTING)
  add_test(NAME cli.blend_open_edges_4096
           COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/blend_open_edges_4096.json")
endif()

# Every mitcad-cli test (mitcad-cli loads Qt's DLLs, mitcad-cli render): on
# Windows they find them through PATH, as app.unit does. Last in the file, so
# that tests added below the old place get it too (0.66.0-rc1: the knife edge
# tests failed with 0xc0000135, a DLL not found).
# Boundary Surface's Network through arcs and straight lines (mitcad#3898)
# on the reported design of GitHub #1347, found by its content id under
# MITCAD_MITCAD_REPORTED: the reporter's three curves each way preview and
# build one face through all six, made again when the saved design is
# opened (skipped without the design).
if(BUILD_TESTING)
  add_test(NAME cli.boundary_network_arcs_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/boundary-network-arcs-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/boundary-network-arcs-reported-test.cmake")
  set_tests_properties(cli.boundary_network_arcs_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "boundary network arcs reported: skipped" TIMEOUT 600)
endif()

# The .sldprt feature history on single corpus parts (mitcad#2930): fillets
# and chamfers on circular edges, a mirror of features
# (sldprt-history-files-test.cmake); skipped without MITCAD_SLDPRT_CORPUS.
# Its parts in children, several at once, as a corpus test's (the label: the
# test runner gives it children from its files' history, mitcad#4853).
if(BUILD_TESTING)
  add_test(NAME sldprt.history_files
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DRUNNER=$<TARGET_FILE:mitcad_run_parallel>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sldprt-history-files"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-history-files-test.cmake")
  set_tests_properties(sldprt.history_files PROPERTIES
    SKIP_REGULAR_EXPRESSION "sldprt history files: skipped" TIMEOUT 900 LABELS corpus)
endif()

# A dimension to where a frame's edge meets a pipe's rim on the reporter's
# drawing (mitcad#4626, cloud report #1827; MITCAD_MITCAD_REPORTED,
# drawing-edge-crossing-reported-test.py): a held press lists the crossing,
# a linear and an ordinate dimension to it measure the sheet's distance
# without a replaced value, kept when saved and opened again and in the
# export (skipped without the design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.drawing_edge_crossing_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-edge-crossing-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/drawing/edge-crossing-reported")
    set_tests_properties(cli.drawing_edge_crossing_reported PROPERTIES TIMEOUT 1800
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "drawing edge crossing reported: skipped")
  endif()
endif()

# Mesh exports of the reporter's design of about 10,000 bodies (mitcad#5116,
# cloud report #1971; MITCAD_MITCAD_REPORTED,
# export-large-design-reported-test.py): opened alone, then 3MF with each
# refinement, on the bed, for a slicer, and STL, each in a run of its own,
# must finish; each run's export time, peak memory and triangles printed
# (skipped without the report's archive). Extra slow (about 20 minutes;
# mitcad#5264): labelled extra-slow, so no check runs it of its own accord;
# check-all --extra-slow or --only-extra-slow, or
# ctest --test-dir build/dev -L extra-slow, runs it.
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.export_large_design_reported
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/export-large-design-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/export-large-design-reported")
    set_tests_properties(cli.export_large_design_reported PROPERTIES TIMEOUT 10800
      LABELS extra-slow
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "export large design reported: skipped")
  endif()
endif()

# The feature history of the reporter's sheet metal part of GitHub #1529
# (mitcad#4797; MITCAD_MITCAD_REPORTED, sldprt-history-reported-test.cmake):
# its "feature history:" line and its report's counts, every feature
# translated (mitcad#5234: the second cut's depth linked to the sheet's
# thickness) and the history replayed to the stored bodies (skipped
# without the part).
if(BUILD_TESTING)
  add_test(NAME cli.sldprt_history_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sldprt-history-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-history-reported-test.cmake")
  # The import's traces (standard error, printed on a failure): after each
  # item, the stored body's material the replay lacks, so that a replay
  # that differs at its end names where it first deviates (the part keeps
  # no history state after each feature).
  set_tests_properties(cli.sldprt_history_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "sldprt history reported: skipped" TIMEOUT 900
    ENVIRONMENT "MITCAD_IMPORT_TRACE=1;MITCAD_IMPORT_TRACE_LACK=1")
endif()

# A text along a path of ten characters in GitHub #1731's design
# (mitcad#5379; MITCAD_MITCAD_REPORTED, f3d-reported-text-path-label-test.py):
# both labels' texts on their paths, their engraving cuts parametric and
# verified, nothing partial or falling back, and the main extrude made
# longer grows the bodies (skipped without the design).
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.f3d_reported_text_path_label
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-text-path-label-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-text-path-label")
    set_tests_properties(cli.f3d_reported_text_path_label PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "f3d reported text path label: skipped")
  endif()
endif()

# The insert bends of a curved wall in the .sldprt feature history on two
# corpus cones (mitcad#5444; sldprt-insert-bends-test.cmake): read, replayed
# to the stored body as a conversion to sheet metal; skipped without
# MITCAD_SLDPRT_CORPUS.
if(BUILD_TESTING)
  add_test(NAME sldprt.insert_bends
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sldprt-insert-bends"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-insert-bends-test.cmake")
  set_tests_properties(sldprt.insert_bends PROPERTIES
    SKIP_REGULAR_EXPRESSION "sldprt insert bends: skipped" TIMEOUT 600 LABELS corpus)
endif()

# The feature history of GitHub #1734's part of 2006, the block of GitHub
# #1657 (mitcad#5441; MITCAD_MITCAD_REPORTED,
# sldprt-history-older-reported-test.cmake): its tree read from its model
# stream, its sketches, extrusion and cut translated and the history
# replayed to the stored body (skipped without the part).
if(BUILD_TESTING)
  add_test(NAME cli.sldprt_history_older_reported
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sldprt-history-older-reported"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-history-older-reported-test.cmake")
  set_tests_properties(cli.sldprt_history_older_reported PROPERTIES
    SKIP_REGULAR_EXPRESSION "sldprt history older reported: skipped" TIMEOUT 900
    ENVIRONMENT "MITCAD_IMPORT_TRACE=1;MITCAD_IMPORT_TRACE_LACK=1")
  # The same part's "feature history:" line (every feature translated, the
  # history replayed to the stored body; the import's traces, standard error,
  # printed on a failure), and its square made wider by its imported
  # dimension (sldprt-older-reported-dimension-test.py): the sketch solves
  # and the block rebuilds with its hole.
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.sldprt_older_reported_dimension
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-older-reported-dimension-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/sldprt-older-reported-dimension")
    set_tests_properties(cli.sldprt_older_reported_dimension PROPERTIES TIMEOUT 900
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;MITCAD_IMPORT_TRACE=1;MITCAD_IMPORT_TRACE_LACK=1"
      SKIP_REGULAR_EXPRESSION "sldprt older reported dimension: skipped")
  endif()
endif()

# Contour Flange with an arc in its chain (mitcad#5489;
# tests/sheet_contour_arc.json): a tangent arc between two lines is the bend
# at their corner, of the arc's radius, material on either side or centred,
# with a corner of two lines after it; an arc ending the chain refused.
# The .sldprt base flanges of an open profile on two corpus parts
# (sldprt-base-flange-test.cmake): a plate of one line whose width its body
# shows, replayed; a chain with an arc read. Skipped without
# MITCAD_SLDPRT_CORPUS.
if(BUILD_TESTING)
  add_test(NAME cli.sheet_contour_arc
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_arc.json")
  add_test(NAME sldprt.base_flange
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sldprt-base-flange"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/sldprt-base-flange-test.cmake")
  set_tests_properties(sldprt.base_flange PROPERTIES
    SKIP_REGULAR_EXPRESSION "sldprt base flange: skipped" TIMEOUT 600 LABELS corpus)
endif()

# Measure's Maximum distance (mitcad#5531, GitHub mitcad/Mitcad#1761): two
# parallel holes' walls, their top rims and a wall against a rim, the
# farthest points across the axes on the OCCT kernel.
if(BUILD_TESTING)
  add_test(NAME cli.measure_maximum
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/measure_maximum.json")
endif()

# No design open in a running MitCad replaced (mitcad#5703, GitHub
# mitcad/Mitcad#1789): the lock file MitCad keeps beside a design it has
# open read right before every design write (write-guard.hpp), with the
# application's reading of it (app/files/DesignOwner.cpp, Qt Core only).
target_sources(mitcad-cli PRIVATE write-guard.cpp write-guard.hpp
  "${app}/files/DesignOwner.cpp" "${app}/files/DesignOwner.hpp"
  "${app}/files/OpenToRead.cpp" "${app}/files/OpenToRead.hpp"
  "${app}/files/ProcessStart.cpp" "${app}/files/ProcessStart.hpp")
# Every writer against a live owner, an alias, a lock taken during a long
# operation, an unlocked copy, stale, unreadable and remote owners, --force,
# a project's restore and edit lock, and the headless MCP server.
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  find_package(Git QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME cli.design_write_guard
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/design-write-guard-test.py"
              "$<TARGET_FILE:mitcad-cli>" "${CMAKE_CURRENT_BINARY_DIR}/design-write-guard" "${GIT_EXECUTABLE}")
    set_tests_properties(cli.design_write_guard PROPERTIES TIMEOUT 300
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  endif()
endif()

# What AI assistants may read of a design, reviewed at a terminal
# (mitcad#6100); its test in ctests/ai-content-6100.cmake.
target_sources(mitcad-cli PRIVATE ai-content.cpp ai-content.hpp)

# A hung MitCad's dump written from outside it (mitcad#6553, Windows).
target_sources(mitcad-cli PRIVATE hang-dump.cpp hang-dump.hpp "${app}/framework/HangDumpHelper.hpp")
if(WIN32)
  target_link_libraries(mitcad-cli PRIVATE dbghelp)
endif()

# A study's load cases with factors, a force into a face that a parameter
# slants, a rotation, the mesh made and shown before the solve, and each
# case's reactions beside its loads (mitcad#6149).
if(BUILD_TESTING)
  add_test(NAME cli.simulation_loads_6149
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_loads_6149.json")
endif()

if(BUILD_TESTING AND WIN32)
  get_property(mitcad_cli_tests DIRECTORY PROPERTY TESTS)
  set_property(TEST ${mitcad_cli_tests} APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
