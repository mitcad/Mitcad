# SPDX-License-Identifier: MIT
# Chamfer's Type Vertex in the panel (mitcad#4022): the shared steps of
# tools/ui-vertex-chamfer-panel-test.sh in the Qt frontend: a corner with
# Equal Distance and a corner with Three Distances added from the panel,
# each reopened for an edit, save and reopen keeping them.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-vertex-chamfer-panel
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-vertex-chamfer-panel-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-vertex-chamfer-panel")
  set_tests_properties(app.ui-macos-vertex-chamfer-panel PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
