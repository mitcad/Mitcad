# SPDX-License-Identifier: MIT
# Deburr on the geometry kernel: a block with a ramp and two holes, every
# sharp edge, without the small hole, and the outside alone; Simulate finds
# no rapid cut (tests/cam_deburr.json).
add_test(NAME cli.cam_deburr
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/cam_deburr.json"
          --save "${CMAKE_CURRENT_BINARY_DIR}/cam-deburr.mitcad")
set_tests_properties(cli.cam_deburr PROPERTIES TIMEOUT 120)

# From below: a lollipop and a back chamfer mill on a finished plate, and on
# a block whose hole an earlier operation drills (tests/cam_deburr_below.json).
add_test(NAME cli.cam_deburr_below
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/cam_deburr_below.json"
          --save "${CMAKE_CURRENT_BINARY_DIR}/cam-deburr-below.mitcad")
set_tests_properties(cli.cam_deburr_below PROPERTIES TIMEOUT 120)
