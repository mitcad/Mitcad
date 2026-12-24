# SPDX-License-Identifier: MIT
# Thread Milling on the geometry kernel: a Hole feature's own thread, a size
# chosen for a plain hole and one outside on a boss, drilled and cut free
# first; Simulate finds no rapid cut and no gouge
# (tests/cam_thread_mill.json).
add_test(NAME cli.cam_thread_mill
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/cam_thread_mill.json"
          --save "${CMAKE_CURRENT_BINARY_DIR}/cam-thread-mill.mitcad")
set_tests_properties(cli.cam_thread_mill PROPERTIES TIMEOUT 120)
