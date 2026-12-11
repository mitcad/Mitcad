# SPDX-License-Identifier: MIT
# Faces laid flat at their own size for Export Face as DXF (mitcad#4131):
# a cylinder's half strip across its seam and full wrap (2 pi R wide, opened at its
# seam), a hole across the seam (a notch at each side), a cone frustum
# (its arcs as long as its circles), a whole cone and three quarters of one
# to their apex (a sector about the chart's origin), a sphere refused.
target_sources(test_geometry_sheet PRIVATE tests/test_face_development.cpp)
add_test(NAME geometry.face_development COMMAND test_geometry_sheet face_development)
set_tests_properties(geometry.face_development PROPERTIES TIMEOUT 300)
