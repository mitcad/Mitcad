# SPDX-License-Identifier: MIT
# The design's form in Edit Parameters (mitcad#2691): the shared steps of
# tools/ui-parameter-form-test.sh in the Qt frontend, the Form tab of a
# shelf bracket's published parameters, Width typed, Holes hiding and
# showing Hole_D, Hole_D's reset button, Finish chosen and Form Properties…
# giving Hole_D a label.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-parameter-form
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-parameter-form-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-parameter-form")
  set_tests_properties(app.ui-macos-parameter-form PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
