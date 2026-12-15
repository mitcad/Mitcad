# SPDX-License-Identifier: MIT
# Emboss by projection onto several faces of a body (mitcad#4633).
target_sources(test_geometry_sheet PRIVATE tests/test_emboss_faces.cpp)
add_test(NAME geometry.emboss_faces COMMAND test_geometry_sheet emboss_faces)
