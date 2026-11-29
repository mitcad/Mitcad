# SPDX-License-Identifier: MIT
# Missing files of an .iam import (mitcad#2658): the shared steps of
# tools/ui-iam-missing-files-test.sh in the Qt frontend: test_exchange's
# test project, whose part is missing, opened with --open and its empty
# component filled by Locate Missing File...; File > Import with the Missing
# Files dialog's Skip, Browse..., Search Folder... and Import; File > Import
# again, the searched folder remembered.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET test_exchange AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-iam-missing-files
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-iam-missing-files-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:test_exchange>" "${CMAKE_BINARY_DIR}/ui-macos-iam-missing-files")
  set_tests_properties(app.ui-macos-iam-missing-files PROPERTIES
    TIMEOUT 1800 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
