# SPDX-License-Identifier: MIT
# 2D drafting Quick Select and Select Similar on a large model space
# (mitcad#5315): the shared steps of
# tools/ui-drafting-quick-select-large-test.sh in the Qt frontend: on
# 100 000 lines on five layers, Quick Select of the lines on one layer and
# Select Similar from one line each select 20 000 lines within the test's
# frame limit.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-quick-select-large
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-quick-select-large-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-quick-select-large")
  set_tests_properties(app.ui-macos-drafting-quick-select-large PROPERTIES
    TIMEOUT 360 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
