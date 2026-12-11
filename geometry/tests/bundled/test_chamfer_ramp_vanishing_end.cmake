# SPDX-License-Identifier: MIT
# A chamfer, Tangent Chain off, of a ramp's two side edges, a line and an
# ellipse running on from it tangentially to where the ramp's face narrows
# to nothing: the bevel ends flat in the plane normal to the edge there
# (mitcad#4087, MitCad Cloud report #1463's corner rebuilt); each edge alone
# ends flat where it meets the other too (mitcad#4156).
target_sources(test_geometry_chamfer PRIVATE tests/test_chamfer_ramp_vanishing_end.cpp)
add_test(NAME geometry.chamfer_ramp_vanishing_end COMMAND test_geometry_chamfer chamfer_ramp_vanishing_end)
set_tests_properties(geometry.chamfer_ramp_vanishing_end PROPERTIES TIMEOUT 300)
