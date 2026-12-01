# SPDX-License-Identifier: MIT
# Surface Sweep's Path takes a surface body's free edges (mitcad#2820): the
# shared steps of tools/ui-surface-sweep-free-edge-test.sh in the Qt
# frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-surface-sweep-free-edge
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-surface-sweep-free-edge-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-surface-sweep-free-edge")
  set_tests_properties(app.ui-macos-surface-sweep-free-edge PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
