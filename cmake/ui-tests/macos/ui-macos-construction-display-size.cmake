# SPDX-License-Identifier: MIT
# A construction plane's and axis's Display Size and Keep Screen Size
# (mitcad#4634): the shared steps of tools/ui-construction-display-size-test.sh
# in the Qt frontend, an edit's size set and cleared, Keep Screen Size on a
# plane and an axis.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-construction-display-size
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-construction-display-size-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-construction-display-size")
  set_tests_properties(app.ui-macos-construction-display-size PROPERTIES
    TIMEOUT 420 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
