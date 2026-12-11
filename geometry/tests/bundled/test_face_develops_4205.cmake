# SPDX-License-Identifier: MIT
# Which faces face_development lays flat by their surface (mitcad#4205,
# what Export Face as DXF… offers): an oblique cone's side (a ruled loft
# between circles off one axis), a cylinder's and a cone's, and not a
# plane's, a sphere's, a torus's or an extruded free-form curve's.
target_sources(test_geometry_sheet PRIVATE tests/test_face_develops_4205.cpp)
add_test(NAME geometry.face_develops_4205 COMMAND test_geometry_sheet face_develops_4205)
set_tests_properties(geometry.face_develops_4205 PROPERTIES TIMEOUT 300)
