# SPDX-License-Identifier: MIT
# The XT import of a text-form file of the version-13 schema, whose header
# has no user field size, on the reported file of MitCad Cloud report #2452
# (mitcad#6693), in cloud-2452/ under MITCAD_MITCAD_REPORTED
# (import-xt-version-13-text-reported-test.py): all 12426 nodes read, one
# component placed once, its body a valid solid of 305 faces (skipped without
# the file).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.import_xt_version_13_text_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/import-xt-version-13-text-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/import-xt-version-13-text-reported")
  set_tests_properties(cli.import_xt_version_13_text_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "import xt version 13 text reported: skipped")
endif()
