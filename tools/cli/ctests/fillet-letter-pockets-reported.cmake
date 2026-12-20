# SPDX-License-Identifier: MIT
# Fillet and Chamfer on the rims of the reported letter pockets (mitcad#5169),
# the reporter's STEP model and SVG drawing (inserted into a sketch, its
# frame and letters extruded as a plate with letter pockets) found by their
# content ids in cloud-1994/ under MITCAD_MITCAD_REPORTED, with the real
# kernel (fillet-letter-pockets-reported-test.py): each letter's whole rim
# rounded with 0.4 mm and chamfered with 0.4 mm, built round the narrow
# strip where an outline ends short of its start; 1, 2 and 4 mm built where
# they fit, a radius past a rim's tightest bend refused in words with the
# radius that fits (skipped without both files).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fillet_letter_pockets_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-letter-pockets-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-letter-pockets-reported")
  set_tests_properties(cli.fillet_letter_pockets_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "fillet letter pockets reported: skipped")
endif()
