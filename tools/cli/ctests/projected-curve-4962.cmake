# SPDX-License-Identifier: MIT
# Projected Curve with the real kernel (mitcad#4962, GitHub
# mitcad/Mitcad#1669): a sketch circle projected onto a cylinder's side one
# way, flipped, along a picked direction and both ways (two loops, one kept
# by a keep point, mitcad#6788),
# a pipe along it following the sketch and the face; a spline projected
# onto a half cylinder both ways and one way, points along it where the
# projection puts them, and its refusals in words
# (tests/projected_curve_4962.json, saved); reopened, the curves, the pipe
# and the points as saved, and the sketch changed again
# (tests/projected_curve_4962_reopened.json).
set(mitcad_projected_curve "${CMAKE_CURRENT_BINARY_DIR}/projected-curve-4962")
file(MAKE_DIRECTORY "${mitcad_projected_curve}")
add_test(NAME cli.projected_curve_4962
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/projected_curve_4962.json"
          --save "${mitcad_projected_curve}/curves.mitcad")
set_tests_properties(cli.projected_curve_4962 PROPERTIES
  WORKING_DIRECTORY "${mitcad_projected_curve}"
  FIXTURES_SETUP cli_projected_curve_4962)
add_test(NAME cli.projected_curve_4962_reopened
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/projected_curve_4962_reopened.json"
          --open "${mitcad_projected_curve}/curves.mitcad")
set_tests_properties(cli.projected_curve_4962_reopened PROPERTIES
  WORKING_DIRECTORY "${mitcad_projected_curve}"
  FIXTURES_REQUIRED cli_projected_curve_4962)
