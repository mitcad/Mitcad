# SPDX-License-Identifier: MIT
# Hide All and Show All in the Browser's root menu (mitcad#3090): the
# shared steps of tools/ui-root-show-hide-all-test.sh in the Qt frontend,
# the top level hidden and shown in one undo step each, nested light bulbs,
# Show When, sketches, construction and the origin left as they are.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-root-show-hide-all
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-root-show-hide-all-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-root-show-hide-all")
  set_tests_properties(app.ui-macos-root-show-hide-all PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
