# SPDX-License-Identifier: MIT
# The reported design of MitCad Cloud report #1997 (mitcad#5206), found in
# cloud-1997/ under MITCAD_MITCAD_REPORTED, imported as its reporter did
# with --no-verify --no-fallback (f3d-reported-no-verify-test.py): the
# report says the file's history was not used (its JSON, the replay message
# and the text's history line), no item falls back, and each skipped item
# has its reason; every item's outcome is printed (skipped without the
# design). The default import of the design is its row in f3d-designs/.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_reported_no_verify
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-reported-no-verify-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-reported-no-verify")
  set_tests_properties(cli.f3d_reported_no_verify PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d reported no verify: skipped")
endif()
