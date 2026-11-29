# SPDX-License-Identifier: MIT
# Move/Copy of an .f3d imported into an open design (mitcad#2724).
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli
   AND TARGET test_exchange AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-move-imported-component
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-move-imported-component-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "$<TARGET_FILE:test_exchange>"
            "${CMAKE_BINARY_DIR}/ui-macos-move-imported-component")
  set_tests_properties(app.ui-macos-move-imported-component PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
