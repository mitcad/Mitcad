# SPDX-License-Identifier: MIT
# Rendered restarts on CPU after the Automatic worker exits (mitcad#2686).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-render AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-render-cpu-restart
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-render-cpu-restart-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-render>" "${CMAKE_BINARY_DIR}/ui-macos-render-cpu-restart")
  set_tests_properties(app.ui-macos-render-cpu-restart PROPERTIES
    TIMEOUT 240 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
