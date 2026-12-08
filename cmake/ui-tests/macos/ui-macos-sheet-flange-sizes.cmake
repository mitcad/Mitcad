# SPDX-License-Identifier: MIT
# Flange's sizes as dimensions in the view (mitcad#3717): the shared steps
# of tools/ui-sheet-flange-sizes-test.sh in the Qt frontend, the flange's
# six sizes shown where each is measured and following the panel's values.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sheet-flange-sizes
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sheet-flange-sizes-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-sheet-flange-sizes")
  set_tests_properties(app.ui-macos-sheet-flange-sizes PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
