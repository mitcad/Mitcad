# SPDX-License-Identifier: MIT
# The active component's origin (mitcad#3322): the shared steps of
# tools/ui-component-origin-test.sh in the Qt frontend, Floating and
# Docked: drawn and picked where the component's occurrence places it, a
# sketch and an offset plane on its XZ where XZ is drawn, the root's origin
# as before while the root is active.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-component-origin
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-component-origin-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-component-origin")
  set_tests_properties(app.ui-macos-component-origin PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
