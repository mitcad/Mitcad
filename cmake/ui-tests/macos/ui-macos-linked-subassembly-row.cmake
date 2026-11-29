# SPDX-License-Identifier: MIT
# A design linked with its components in a configuration row (mitcad#2695):
# the shared steps of tools/ui-linked-subassembly-row-test.sh in the Qt
# frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-linked-subassembly-row
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-linked-subassembly-row-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-linked-subassembly-row")
  set_tests_properties(app.ui-macos-linked-subassembly-row PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
