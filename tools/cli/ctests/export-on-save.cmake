# SPDX-License-Identifier: MIT
# Export on Save with the kernel (mitcad#7241; export-on-save-test.py): the
# files `run --save --export-on-save` writes are those the export command
# writes of the saved design's visible bodies with the same options; a save
# that does not ask writes none; a file already there stays unless replaced.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.export_on_save
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/export-on-save-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/export-on-save")
  set_tests_properties(cli.export_on_save PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
