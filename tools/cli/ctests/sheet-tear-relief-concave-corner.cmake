# SPDX-License-Identifier: MIT
# A Tear bend relief at a concave corner (relieve_ends, mitcad#4446), with
# the real kernel: the flange set in from the corner by the relief's width,
# the slit at its end and the material up to the corner flat; the analytic
# volume and Flat Pattern area, one tear, and a Rectangular relief of the
# same width on the same span
# (tests/sheet_tear_relief_concave_corner.json).
add_test(NAME cli.sheet_tear_relief_concave_corner
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_tear_relief_concave_corner.json")
set_tests_properties(cli.sheet_tear_relief_concave_corner PROPERTIES TIMEOUT 180)
