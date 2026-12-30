# SPDX-License-Identifier: MIT
# CLI scripts' designs exported as scripts and replayed (mitcad#2245):
# cli.script_round_trip.<script> runs `mitcad-cli export-script <script>
# --check`, which builds the design with the script, exports its timeline
# (export_script), replays the export on a new document and compares the
# two: the features (uids, names, types, suppression, status), the
# parameters, the bodies (uids, names, volumes within 1e-6 relative) and
# every body's face names, and the settings of the simulation studies the
# export makes (mitcad#7197).
#
# Every script's design is exported and replayed on the mock kernel in
# core.model.api (script_export_tests.rs). These ctests add the geometry
# kernel, whose face names and pieces could depend on more than the replayed
# steps: one script or more for each feature type, the quickest that do it.
# A new feature type adds its own, in the script's file in ctests/:
# mitcad_script_round_trip(<script>); a new script of a feature type that has
# one needs none.
# A design that cannot be replayed by itself (the export leaves imported
# bodies out or refuses the design in words, or the script needs a file or an
# option its own test gives it) is skipped with exit status 5, and the output
# says why.
# A script's simulation studies are not solved for it: the design is built
# without the solves, the use of their results and the expectations, which
# the script's own test checks (script_export::unsolved_script). Only a
# script that makes a feature of a result is run whole.
#
# Included from tools/cli/CMakeLists.txt inside its BUILD_TESTING block.

# The command itself: a file written and replayed, the script printed,
# --upto, usage errors.
add_test(NAME cli.export_script
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPT=${CMAKE_CURRENT_SOURCE_DIR}/tests/block_fillet_chamfer.json" "-DUPTO=Fillet1"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/export-script" -P "${CMAKE_CURRENT_SOURCE_DIR}/export-script-test.cmake")
set_tests_properties(cli.export_script PROPERTIES TIMEOUT 300)

# One time limit for the whole family, 400 s times MITCAD_TEST_TIME_SCALE, with
# no exceptions: no round trip that passes takes that long (the slowest pass
# of a week of checks took 338 s), so one that runs into it has become slower
# or hangs. A script whose round trip needs more gets a smaller design, not a
# higher limit.
#
# A round trip runs its script's commands, file exports too, in the same
# folder as the script's own test cli.<script> (this build folder): run
# beside each other, one read back the file the other was writing under
# the same name (cli.sheet_flange_corner's DXF read with no entities,
# mitcad#2930). The script's lock keeps the two apart; the script's own test
# gets it at the end of the folder, when every cli.<script> test exists.
function(mitcad_script_round_trip script)
  add_test(NAME cli.script_round_trip.${script}
    COMMAND mitcad-cli export-script "${CMAKE_CURRENT_SOURCE_DIR}/tests/${script}.json" --check)
  set_tests_properties(cli.script_round_trip.${script} PROPERTIES
    SKIP_RETURN_CODE 5 TIMEOUT 400 LABELS script_round_trip RESOURCE_LOCK cli_script_${script})
  set_property(GLOBAL APPEND PROPERTY mitcad_round_trip_scripts ${script})
endfunction()

foreach(script
    airfoil_file bearings blend_open_edges_4096 boundary_fill boundary_loop_feature_curves
    bounding_solid cell_grid circular_pattern_crossing_coils coordinate_system_point_normal
    curve_runs_6788 curve_tools dogbone draft_move_parting_line drawing_angle_free_form_edge
    envelope equation_curve f2_face_ops f3_failures f4_align_scale f4_mirror_threaded_boss
    f4_pattern_scaled f6_derive feature_appearance_emboss fill_cavity gears_lantern
    joint_start kerf_cuts knurls measure_open_edges_6374 measured_parameter midsurface
    move_face_boss_over_edge pattern_at_points plane_geometry_bodies plastic primitive_tube
    pulleys reference_geometry router_edge_cam shaft_grooves shaft_splines sheet_bead
    sheet_bump_bend_corner sheet_corner_relief_angled sheet_corner_seam_sloped_wall
    sheet_developed_corners sheet_extend_folded sheet_face_planes sheet_flat_pack
    sheet_laser_joints sheet_punch_form sheet_relief_corner_cases sheet_rip
    sheet_swept_flange_curved sheet_unfold_curved shell_loft_direction_end
    sketch3d_consumers surface_curves_3532 thicken_closes_face_reported weld_seam wood_joint
    wrap_body)
  mitcad_script_round_trip(${script})
endforeach()

function(mitcad_script_round_trip_locks)
  get_property(round_trip_scripts GLOBAL PROPERTY mitcad_round_trip_scripts)
  foreach(script IN LISTS round_trip_scripts)
    if(TEST cli.${script})
      set_property(TEST cli.${script} APPEND PROPERTY RESOURCE_LOCK cli_script_${script})
    endif()
  endforeach()
endfunction()
cmake_language(DEFER CALL mitcad_script_round_trip_locks)
