# SPDX-License-Identifier: MIT
# Split Body's pieces keep their ids across large parameter edits on GitHub
# mitcad/Mitcad#1340's design (mitcad#3846, split-body-sides-reported-test.py),
# found by its content id in github-1340/ under MITCAD_MITCAD_REPORTED, with
# the real kernel: the box split by the xy plane made 20 mm long and 50 mm
# again, saved, reopened and resized again: each piece alone on its side of
# the plane keeps its id, Shell1 and every feature on the pieces build, and
# the saved design's lost upper piece takes its first id back (skipped
# without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.split_body_sides_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/split-body-sides-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/split-body-sides-reported")
  set_tests_properties(cli.split_body_sides_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "split body sides reported: skipped")
endif()
