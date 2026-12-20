# SPDX-License-Identifier: MIT
# 2D drafting selection and grips (mitcad#4739): the shared steps of
# tools/ui-drafting-selection-test.sh in the Qt frontend: a window, a
# crossing and a grip stretched by a typed distance in the Model tab's
# drawing area.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-selection
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-selection-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-selection")
  set_tests_properties(app.ui-macos-drafting-selection PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
