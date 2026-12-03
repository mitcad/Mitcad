# SPDX-License-Identifier: MIT
# Surface Revolve's and Surface Helix's Axis take a straight free edge of a
# surface body (mitcad#2889): the shared steps of
# tools/ui-surface-revolve-free-edge-test.sh in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-surface-revolve-free-edge
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-surface-revolve-free-edge-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-surface-revolve-free-edge")
  set_tests_properties(app.ui-macos-surface-revolve-free-edge PROPERTIES
    TIMEOUT 480 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
