# SPDX-License-Identifier: MIT
# Symmetric extrusions up to an object (mitcad#6958): as long behind the
# start as from it to the object, up to parallel and slanting planes, curved
# faces and bodies on either side, with offsets, tapers, a start of their own
# and a body face as the profile.
target_sources(test_geometry_booleans PRIVATE tests/test_extrude_symmetric_to_object.cpp)
add_test(NAME geometry.extrude_symmetric_to_object COMMAND test_geometry_booleans extrude_symmetric_to_object)
set_tests_properties(geometry.extrude_symmetric_to_object PROPERTIES TIMEOUT 100)
