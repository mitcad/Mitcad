# SPDX-License-Identifier: MIT
# A design outside projects that another MitCad edits or changes
# (mitcad#5170, GitHub mitcad/Mitcad#1660): the warning when its file
# changes on the disk, the question before Save writes over it, the owner
# file with two MitCads, a killed one's and another computer's, and the
# setting: the shared steps of tools/ui-design-file-lock-test.sh in the Qt
# frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-design-file-lock
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-design-file-lock-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-design-file-lock")
  set_tests_properties(app.ui-macos-design-file-lock PROPERTIES
    TIMEOUT 1200 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
