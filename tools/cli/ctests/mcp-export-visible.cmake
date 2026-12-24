# SPDX-License-Identifier: MIT
# model_export without bodies writes the bodies the design shows
# (mitcad#5702, GitHub #1788; mcp-export-visible-test.py), through
# mitcad-cli mcp on the real kernel: the reported two boxes with one hidden
# give the shown box alone in a plain 3MF, a 3MF for Bambu Studio and an
# STL (and on the print bed), the files checked; bodies [] writes both and
# a hidden body listed is written; Print Regions' painted mesh (with PLA) goes into a
# slicer's 3MF without its hidden source, filaments [1, 2]; a hidden
# occurrence, a repeated placement and Isolate leave out what they hide;
# nothing shown is refused with no file made or replaced; a print plate
# still writes the hidden body it holds. A Display State chosen
# (mitcad#6142, GitHub #1871) writes the bodies it shows with the design's
# display and undo history as they were; an unknown one, and one with
# bodies or print plates, is refused.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.mcp_export_visible
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/mcp-export-visible-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/mcp-export-visible")
  set_tests_properties(cli.mcp_export_visible PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
