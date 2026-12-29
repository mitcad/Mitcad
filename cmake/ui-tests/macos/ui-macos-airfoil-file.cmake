# SPDX-License-Identifier: MIT
# Airfoils from files (mitcad#6186): a sketch's airfoil and a wing's root
# from a coordinate file, replaced and refused, in the Floating and the
# Docked layout; the shared steps of tools/ui-airfoil-file-test.sh in the Qt
# frontend.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-airfoil-file
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-airfoil-file-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-airfoil-file")
  # Allow two 60 s layout runs, startup and the GUI watchdog margin.
  set_tests_properties(app.ui-macos-airfoil-file PROPERTIES
    TIMEOUT 180 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
