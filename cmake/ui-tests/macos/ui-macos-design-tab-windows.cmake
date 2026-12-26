# SPDX-License-Identifier: MIT
# A design's modeless windows go and come with its tab, and an open
# Parameters window shows the design in sight, in the Floating and the
# Docked layout (mitcad#6691, GitHub mitcad/Mitcad#1932): the shared steps
# of tools/ui-design-tab-windows-test.sh in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-design-tab-windows
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-design-tab-windows-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-design-tab-windows")
  set_tests_properties(app.ui-macos-design-tab-windows PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
