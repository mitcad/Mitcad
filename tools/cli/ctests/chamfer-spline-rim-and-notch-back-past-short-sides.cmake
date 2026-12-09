# SPDX-License-Identifier: MIT
# A fitted-spline outline's rounded rim and a notch's back chamfered, the
# notch's sides on the top far shorter than the bevel is wide (mitcad#3781,
# port patch 3781, a stress corpus item): ok
# (tests/chamfer_spline_rim_and_notch_back_past_short_sides.json). The
# items at a fifteenth of the size are not fixed yet (see the patch's
# section in third_party/vcpkg-ports/docs/opencascade-patch-tests.md).
add_test(NAME cli.chamfer_spline_rim_and_notch_back_past_short_sides
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_spline_rim_and_notch_back_past_short_sides.json")
set_tests_properties(cli.chamfer_spline_rim_and_notch_back_past_short_sides PROPERTIES TIMEOUT 300)
