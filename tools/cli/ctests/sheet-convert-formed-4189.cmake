# SPDX-License-Identifier: MIT
# Convert to Sheet Metal across formed bends of a body with a nut fused into
# it (mitcad#4189, follow-up of mitcad#4088, cloud report 1473), whose shank
# fills its mounting hole only in part: the sheet keeps the mounting hole,
# larger than the bore (a shank flush with the outer face leaves no trace of
# it: cli.sheet_convert_formed_aside).
add_test(NAME cli.sheet_convert_formed_nut_mounting_hole
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_convert_formed_nut_mounting_hole.json")
