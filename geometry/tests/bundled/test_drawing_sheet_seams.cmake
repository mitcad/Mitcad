# SPDX-License-Identifier: MIT
# Drawing views of a sheet metal L whose cut crosses its bend's tangent
# lines at a slant (mitcad#5431, GitHub #1724): the edges across the
# thickness where the cut's walls cross a tangent line are tangent edges
# (none with Tangent Edges off, tangent lines with it on), in exact,
# polygonal and section views; the cut's corners stay sharp.
target_sources(test_geometry_sheet PRIVATE tests/test_drawing_sheet_seams.cpp)
add_test(NAME geometry.drawing_sheet_seams COMMAND test_geometry_sheet drawing_sheet_seams)
set_tests_properties(geometry.drawing_sheet_seams PROPERTIES TIMEOUT 300)
