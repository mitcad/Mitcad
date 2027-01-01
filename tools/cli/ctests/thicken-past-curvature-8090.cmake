# SPDX-License-Identifier: MIT
# Thicken past a face's center of curvature (mitcad#8090, GitHub
# mitcad/Mitcad#2136), the reporter's half cone from an empty design: 200
# symmetric, 100 toward the axis and Offset Surface by as much are refused
# naming the face, where a solid mirrored past the axis was returned as ok. A
# loft through three sections is refused where a part of it folds and built
# where none does, and a half cylinder thickened within its radius is built
# (tests/thicken_past_curvature_8090.json).
add_test(NAME cli.thicken_past_curvature_8090
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/thicken_past_curvature_8090.json")
