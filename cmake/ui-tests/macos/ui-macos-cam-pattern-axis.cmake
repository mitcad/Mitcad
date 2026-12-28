# SPDX-License-Identifier: MIT
# Toolpath patterns by picks in the view (mitcad#7227): the shared steps of
# tools/ui-cam-pattern-axis-test.sh in the Qt frontend, a row along a picked
# edge, its quantity a parameter, and copies turned about a pin's axis.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-cam-pattern-axis
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-cam-pattern-axis-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-cam-pattern-axis")
  set_tests_properties(app.ui-macos-cam-pattern-axis PROPERTIES
    TIMEOUT 480 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
