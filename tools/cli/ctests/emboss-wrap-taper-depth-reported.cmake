# SPDX-License-Identifier: MIT
# The reported wrapped Emboss with a narrowing Taper Angle of GitHub
# mitcad/Mitcad#1341 (mitcad#3868), found by its content id in github-1341/
# under MITCAD_MITCAD_REPORTED, with the real kernel
# (emboss-wrap-taper-depth-reported-test.py): a 15 mm triangle on a 100 mm
# cylinder raised with Taper Angle -45 degrees builds to 4.5 and 4.51 mm,
# its top on the radius 50 + Depth, and -30 degrees to 5 and 8 mm; 4.52 and
# 4.55 mm at -45 degrees and 8.1 mm at -30 degrees, where the taper closes
# the whole triangle before the Depth, are refused in preview and on OK
# with the message asking for a smaller Depth or a Taper Angle closer to
# zero (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.emboss_wrap_taper_depth_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/emboss-wrap-taper-depth-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/emboss-wrap-taper-depth-reported")
  set_tests_properties(cli.emboss_wrap_taper_depth_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "emboss wrap taper depth reported: skipped")
endif()
