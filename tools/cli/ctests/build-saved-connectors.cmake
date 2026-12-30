# SPDX-License-Identifier: MIT
# A design with connectors saved before profiles had connections
# (mitcad#7472): every connector, nut, screw and hole of a frame of four
# synthetic profiles where it was saved.
add_test(NAME cli.build_saved_connectors
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_saved_connectors.json"
          --open "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_saved_connectors.mitcad")
