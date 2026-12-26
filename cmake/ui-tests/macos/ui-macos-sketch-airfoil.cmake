# SPDX-License-Identifier: MIT
# Airfoil and Edit Airfoil (mitcad#6184), Floating and Docked: the steps
# tools/ui-scripts/sketch-airfoil.mitcad-ui shares with the Linux test and
# app.ui-windows-sketch-airfoil, in the Qt frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-sketch-airfoil
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-sketch-airfoil-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-macos-sketch-airfoil")
  set_tests_properties(app.ui-macos-sketch-airfoil PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
