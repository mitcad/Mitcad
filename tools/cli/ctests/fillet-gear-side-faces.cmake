# SPDX-License-Identifier: MIT
# Fillet on both side faces of a spur gear (mitcad#5380): every edge of the
# two side faces' outlines (a few hundred: the tooth tips, flanks, root
# roundings and the bore) rounded with 0.75, the faces given as the set; it
# builds as one closed body with no warning
# (tests/gear-side-faces/fillet_gear_side_faces_reported.json). A reported
# design with this gear and rounding stalled its open in the fillet: the
# script runs watched (fillet-gear-side-faces-test.py, hang_watch.py) and
# fails after 120 s (times MITCAD_TEST_TIME_SCALE) with a stack sample and
# the dressup's trace.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fillet_gear_side_faces
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-gear-side-faces-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --script "${CMAKE_CURRENT_SOURCE_DIR}/tests/gear-side-faces/fillet_gear_side_faces_reported.json")
  set_tests_properties(cli.fillet_gear_side_faces PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
