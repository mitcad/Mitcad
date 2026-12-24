# SPDX-License-Identifier: MIT
# A body of the open design as the orientation cube (mitcad#5825,
# mitcad#5886): the shared steps of tools/ui-cube-body-test.sh in the Qt
# frontend, in the Floating and the Docked layout (orthographic and
# perspective, 150 % and 75 %, a body of a turned component, another
# design's window showing it too, mitcad#6379).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-cube-body
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-cube-body-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-cube-body")
  set_tests_properties(app.ui-macos-cube-body PROPERTIES
    TIMEOUT 900 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
