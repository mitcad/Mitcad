# SPDX-License-Identifier: MIT
# A chamfer that keeps the strips its exact size leaves of the narrow faces
# it goes past, as an importer's replay asks for it (mitcad#5849): an
# octagon's feet on a disc chamfered 0.001 mm narrower than the segments
# beside them keep their slivers, which chamfer() takes away (mitcad#1783).
target_sources(test_geometry_chamfer PRIVATE tests/test_chamfer_keeping_strips.cpp)
add_test(NAME geometry.chamfer_keeping_strips COMMAND test_geometry_chamfer chamfer_keeping_strips)
set_tests_properties(geometry.chamfer_keeping_strips PROPERTIES TIMEOUT 300)
