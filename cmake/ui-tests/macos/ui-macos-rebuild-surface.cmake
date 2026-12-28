# SPDX-License-Identifier: MIT
# Rebuild Surface (mitcad#6976): a dense blend with fewer control points, the
# readout before OK, a chosen net, added and reopened: the shared steps of
# tools/ui-rebuild-surface-test.sh in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-rebuild-surface
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-rebuild-surface-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-rebuild-surface")
  set_tests_properties(app.ui-macos-rebuild-surface PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
