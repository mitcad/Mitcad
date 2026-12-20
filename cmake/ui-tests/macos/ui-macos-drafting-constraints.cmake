# SPDX-License-Identifier: MIT
# 2D drafting constraints (mitcad#4753): the shared steps of
# tools/ui-drafting-constraints-test.sh in the Qt frontend: Horizontal
# leveling a line, an aligned dimensional constraint making it 80 long.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-constraints
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-constraints-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-constraints")
  set_tests_properties(app.ui-macos-drafting-constraints PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
