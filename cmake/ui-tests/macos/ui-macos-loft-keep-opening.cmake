# SPDX-License-Identifier: MIT
# The Loft panel's Keep Opening (mitcad#5928): offered for a loft between
# two faces, kept through edits, the loft hollow while ticked and filled
# again when cleared: the shared steps of tools/ui-loft-keep-opening-test.sh
# in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-loft-keep-opening
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-loft-keep-opening-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-loft-keep-opening")
  set_tests_properties(app.ui-macos-loft-keep-opening PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
