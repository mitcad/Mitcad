# SPDX-License-Identifier: MIT
# A whole sheet-cutting job through OCCT (mitcad#7222,
# nest-flat-patterns-job-test.py): three bent parts nested on a cut sheet
# and written as DXF with the kerf of their Sheet Rules, a small plate in
# the window of a frame, and the DXF, SVG and plasma files of cut sheets
# with a kerf of their own and with none, byte for byte as MitCad wrote
# them before (tests/cut_sheet_saved/; the plasma file's kerf note in the
# words of mitcad#7381).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.nest_flat_patterns_job
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/nest-flat-patterns-job-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/nest-flat-patterns-job")
  set_tests_properties(cli.nest_flat_patterns_job PROPERTIES TIMEOUT 120
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
