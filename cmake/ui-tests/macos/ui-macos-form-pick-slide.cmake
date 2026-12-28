# SPDX-License-Identifier: MIT
# Edit Form's boxes over the cage, loops and strips by double-clicks, Slide
# Edge and Tab for Display (mitcad#7440): the shared steps of
# tools/ui-form-pick-slide-test.sh and
# tools/ui-windows-form-pick-slide-test.ps1 in the Qt frontend, Floating and
# Docked.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-form-pick-slide
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-form-pick-slide-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-form-pick-slide")
  set_tests_properties(app.ui-macos-form-pick-slide PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
