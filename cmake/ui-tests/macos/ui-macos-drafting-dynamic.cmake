# SPDX-License-Identifier: MIT
# 2D drafting dynamic block values (mitcad#5191): the shared steps of
# tools/ui-drafting-dynamic-test.sh in the Qt frontend: a door read from a
# DXF file made 36 wide with Dynamic Value, then shown closed with the
# width kept.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-dynamic
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-dynamic-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-dynamic")
  set_tests_properties(app.ui-macos-drafting-dynamic PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
