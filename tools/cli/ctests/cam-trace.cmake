# SPDX-License-Identifier: MIT
# Trace on the geometry kernel: a whole sketch (an open line and a circle)
# engraved by its Line Width, and the depths Auto gives; Simulate finds no
# rapid cut and the depth the V-bit's cone needs (tests/cam_trace.json).
add_test(NAME cli.cam_trace
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/cam_trace.json"
          --save "${CMAKE_CURRENT_BINARY_DIR}/cam-trace.mitcad")
set_tests_properties(cli.cam_trace PROPERTIES TIMEOUT 120)
