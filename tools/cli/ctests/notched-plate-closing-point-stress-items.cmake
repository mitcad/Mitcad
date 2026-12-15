# SPDX-License-Identifier: MIT
# The stress corpus' five notched spline plate items at the closing point of
# the outline, the side's seam (mitcad#4077, port patches 3739, 4043, 4044,
# 4066 and 4171), with the real kernel, one test each: the top's outline
# rounded 0.28 with the notch 2e-5 (S0535) and 1e-4 (S5996) from the seam,
# chamfered 0.4 across, 0.2 down at 1e-4 (S7772): one body each, the plate's
# dressup less the notch in volume; the plate hollowed 0.2 with its top
# removed and its rim's two edges rounded 0.1 at 1e-4 (S8631): one body. The
# chamfer at 2e-5 (S7922) is a known failure (mitcad#4923): its test expects
# the chamfer's refusal and fails once it builds.
foreach(script
    notched_plate_closing_point_rounded_2e5
    notched_plate_closing_point_rounded_1e4
    notched_plate_closing_point_chamfered_1e4
    notched_plate_closing_point_chamfered_2e5
    notched_plate_closing_point_hollow_rim_rounded)
  add_test(NAME cli.${script} COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/${script}.json")
  set_tests_properties(cli.${script} PROPERTIES TIMEOUT 600)
endforeach()
