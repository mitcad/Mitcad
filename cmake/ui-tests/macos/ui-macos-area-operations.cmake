# SPDX-License-Identifier: MIT
# New Bodies and New Components of Extrude and Revolve (mitcad#7513): the
# shared steps of tools/ui-area-operations-test.sh in the Qt frontend, Docked
# and Floating.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-area-operations
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-area-operations-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-area-operations")
  set_tests_properties(app.ui-macos-area-operations PROPERTIES
    TIMEOUT 330 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
