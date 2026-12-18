# SPDX-License-Identifier: MIT
# Sketch text on a path with Vertical Alignment Middle extrudes as it is
# drawn (mitcad#5260) with the real kernel
# (tests/sketch_text_path_middle_extrude_5260.json): on a straight
# construction line and on a construction arc, with and without
# cap_height, the extruded letters are valid solids of the volume of the
# same text without a path (Center, Middle) within 0.001 %, and with
# cap_height their boxes lie centered across the curve within 0.001 mm.
add_test(NAME cli.sketch_text_path_middle_extrude_5260
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sketch_text_path_middle_extrude_5260.json")
