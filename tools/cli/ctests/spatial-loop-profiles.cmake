# SPDX-License-Identifier: MIT
# The closed flat loops of a 3D sketch out of its sketch plane as profiles
# (mitcad#7383) with the kernel. tests/spatial_loop_profiles.json: the
# spatial_profiles query beside the sketch plane's own region and an outline
# that lacks a side; a leaning triangle extruded along its own normal, as
# thin walls, revolved, swept and lofted to a second one of the same sketch,
# with their volumes. Saved and opened again
# (tests/spatial_loop_profiles_reopened.json).
set(spatial_loop_profiles_design "${CMAKE_CURRENT_BINARY_DIR}/spatial-loop-profiles.mitcad")
add_test(NAME cli.spatial_loop_profiles
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/spatial_loop_profiles.json"
          --save "${spatial_loop_profiles_design}")
set_tests_properties(cli.spatial_loop_profiles PROPERTIES TIMEOUT 100 FIXTURES_SETUP cli_spatial_loop_profiles)
add_test(NAME cli.spatial_loop_profiles_reopened
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/spatial_loop_profiles_reopened.json"
          --open "${spatial_loop_profiles_design}")
set_tests_properties(cli.spatial_loop_profiles_reopened PROPERTIES TIMEOUT 100
  FIXTURES_REQUIRED cli_spatial_loop_profiles)
