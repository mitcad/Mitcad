# SPDX-License-Identifier: MIT
# Shop drawings of the wooden parts (mitcad#2604, mitcad#3737): the shared
# steps of tools/ui-wood-shop-drawings-test.sh
# (tools/ui-scripts/wood-shop-drawings.mitcad-ui) in the Qt frontend, run by
# tools/ui-macos-wood-test.sh.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-wood-shop-drawings
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-wood-test.sh" wood-shop-drawings
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-wood-shop-drawings")
  set_tests_properties(app.ui-macos-wood-shop-drawings PROPERTIES
    TIMEOUT 720 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
