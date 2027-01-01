# SPDX-License-Identifier: MIT
# Extrude of Sketch Text whose letters' curves cross again a hair beyond the
# corner they meet at (mitcad#8065, GitHub #2132), with the real kernel
# (sketch-text-corner-crossings-reported-test.py): synthetic letters always,
# and the reporter's phrase on one line and on three and the alphabet in both
# cases where the reported font is (MITCAD_MITCAD_REPORTED, `github-2132/`).
# Valid 10 mm bodies of the letters' area, recomputed and opened again.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sketch_text_corner_crossings_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sketch-text-corner-crossings-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sketch-text-corner-crossings-reported")
  set_tests_properties(cli.sketch_text_corner_crossings_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
