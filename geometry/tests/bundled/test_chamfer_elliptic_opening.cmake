# SPDX-License-Identifier: MIT
# A plate's start face chamfered by 0.3 and 1 with its tangent chain, the
# outline and a rounded elliptical opening's rim, through MitCad's extrusion
# and chamfer: both boundaries at the distance, the opening intact, the
# volume (port patch 2993, mitcad#2993).
target_sources(test_geometry_chamfer PRIVATE tests/test_chamfer_elliptic_opening.cpp)
add_test(NAME geometry.chamfer_elliptic_opening COMMAND test_geometry_chamfer chamfer_elliptic_opening)
set_tests_properties(geometry.chamfer_elliptic_opening PROPERTIES TIMEOUT 120)
