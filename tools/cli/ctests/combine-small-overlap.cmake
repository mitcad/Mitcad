# SPDX-License-Identifier: MIT
# A small common volume between large faces (a 2 x 2 post through a
# 1000 x 1000 x 2 slab, mitcad#4660; combine-small-overlap-test.py):
# Combine › Intersect keeps it, a scoped Combine › Cut (Target Bodies picked
# and found) and an Extrude Cut (plain and scoped) remove it, in the preview
# and on OK, also after a recompute and undone; the post on the slab's face
# and apart from it gives each operation's outcome for a genuine miss.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.combine_small_overlap
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/combine-small-overlap-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/combine-small-overlap")
  set_tests_properties(cli.combine_small_overlap PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
