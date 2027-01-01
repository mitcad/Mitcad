# SPDX-License-Identifier: MIT
# Fillet's sets of picked faces (mitcad#8064): the outside edges, the inside
# edges or both of a plate's top round one and two bosses, and a variable
# radius tapering along a block's top from either end.
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_face_sets.cpp)
add_test(NAME geometry.fillet_face_sets COMMAND test_geometry_fillet_f_n fillet_face_sets)
set_tests_properties(geometry.fillet_face_sets PROPERTIES TIMEOUT 300)
# The four edges of a thin wing's end between free-form sides, rounded wider than
# the end is high.
add_test(NAME geometry.fillet_wing_end COMMAND test_geometry_fillet_f_n fillet_wing_end)
set_tests_properties(geometry.fillet_wing_end PROPERTIES TIMEOUT 300)
# The same end with a constant radius far larger than the bend of its trailing
# edge: roundings that meet in a ridge (W-379).
add_test(NAME geometry.fillet_wing_ridge COMMAND test_geometry_fillet_f_n fillet_wing_ridge)
set_tests_properties(geometry.fillet_wing_ridge PROPERTIES TIMEOUT 300)
