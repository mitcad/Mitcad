# SPDX-License-Identifier: MIT
# 2D drafting dimensions (mitcad#4745): the shared steps of
# tools/ui-drafting-dimensions-test.sh in the Qt frontend: Linear on a
# line's ends making a dimension of 100, and Aligned on the line clicked
# away from its ends.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-dimensions
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-dimensions-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-dimensions")
  set_tests_properties(app.ui-macos-drafting-dimensions PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
