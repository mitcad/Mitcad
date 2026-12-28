# SPDX-License-Identifier: MIT
# User coordinate systems on the Model tab (mitcad#4902): the shared steps
# of tools/ui-drafting-ucs-test.sh in the Qt frontend: the world's UCS icon,
# UCS by two points and the icon turned, UCS back to the world's, the grid
# in a UCS turned 30 degrees.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-ucs
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-ucs-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-ucs")
  set_tests_properties(app.ui-macos-drafting-ucs PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
