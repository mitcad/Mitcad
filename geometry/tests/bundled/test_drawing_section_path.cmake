# SPDX-License-Identifier: MIT
# Offset and angled sections (mitcad#3954): an offset section through four
# staggered holes shows all four in one cut without lines at its jogs; an
# angled section shows its inclined leg's hole turned into the first leg's
# plane in its true place and size, without a line at the bend.
target_sources(test_geometry_surfaces PRIVATE tests/test_drawing_section_path.cpp)
add_test(NAME geometry.drawing_section_path COMMAND test_geometry_surfaces drawing_section_path)
