# SPDX-License-Identifier: MIT
# The chamfer on a nozzle bore's rim inside a domed tube, picked on one of
# the two pieces the tube's seam cuts the rim into, repeated by a Circular
# Pattern of the nozzle's features (GitHub mitcad/Mitcad#1633, mitcad#4715),
# on the reporter's design found by its content id in github-1633/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (pattern-rim-pieces-reported-test.py): as saved and with Adjust, Identical
# and Optimized, each in preview and on OK, the pattern builds without a
# warning and every copy's whole rim is chamfered as the original's (the
# chamfer's area alike, no sharp rim edge left); without the chamfer among
# the features the copies' rims stay sharp; a Mirror of the features about
# YZ chamfers its image's rim alike (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.pattern_rim_pieces_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/pattern-rim-pieces-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/pattern-rim-pieces-reported")
  set_tests_properties(cli.pattern_rim_pieces_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "pattern rim pieces reported: skipped")
endif()
