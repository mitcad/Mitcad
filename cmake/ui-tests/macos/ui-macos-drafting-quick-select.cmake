# SPDX-License-Identifier: MIT
# 2D drafting Quick Select and Select Similar (mitcad#5216): the shared
# steps of tools/ui-drafting-quick-select-test.sh in the Qt frontend: the
# circles on one layer selected by Quick Select and one block's references
# by Select Similar, Erase taking them each time.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-quick-select
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-quick-select-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-quick-select")
  set_tests_properties(app.ui-macos-drafting-quick-select PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
