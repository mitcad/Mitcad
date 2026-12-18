# SPDX-License-Identifier: MIT
# A base view's Shows list with its Hidden and Tangent columns at the
# drawing panel's narrowest (mitcad#5377): the shared steps of
# tools/ui-drawing-shows-columns-test.sh in the Qt frontend, in the
# Floating and the Docked layout.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drawing-shows-columns
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drawing-shows-columns-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drawing-shows-columns")
  set_tests_properties(app.ui-macos-drawing-shows-columns PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
