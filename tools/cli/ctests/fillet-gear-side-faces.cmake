# SPDX-License-Identifier: MIT
# Fillet and Chamfer on both side faces of a spur gear (mitcad#5380): every
# edge of the two side faces' outlines (a few hundred: the tooth tips, flanks,
# root roundings and the bore) rounded with 0.75 (cli.fillet_gear_side_faces)
# and bevelled with 0.4 (cli.chamfer_gear_side_faces), the faces given as the
# set; each builds as one closed body with no warning
# (tests/gear-side-faces/*_gear_side_faces_reported.json). A reported
# design with this gear and rounding stalled its open in the fillet: each
# script runs watched (fillet-gear-side-faces-test.py, hang_watch.py) and
# fails after 120 s (times MITCAD_TEST_TIME_SCALE) with a stack sample and the
# dressup's trace. Two tests (mitcad#6753), so that the limit watches one
# operation each: a busy machine takes three times as long for both.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(operation fillet chamfer)
    add_test(NAME cli.${operation}_gear_side_faces
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-gear-side-faces-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --script "${CMAKE_CURRENT_SOURCE_DIR}/tests/gear-side-faces/${operation}_gear_side_faces_reported.json")
    set_tests_properties(cli.${operation}_gear_side_faces PROPERTIES TIMEOUT 300
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  endforeach()
endif()
# The round trip through a script (script-round-trip-tests.cmake) runs a gear
# of 20 teeth instead, tests/fillet_gear_side_faces.json (mitcad#6052: the
# reported gear built twice took over 100 s), with the model's feature times
# (MITCAD_LOG_TIMING) in every check's log.
if(TEST cli.script_round_trip.fillet_gear_side_faces)
  set_property(TEST cli.script_round_trip.fillet_gear_side_faces APPEND PROPERTY
    ENVIRONMENT "MITCAD_LOG_TIMING=1")
endif()
