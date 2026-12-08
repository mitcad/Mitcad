# SPDX-License-Identifier: MIT
# Wood Joint between members of two sibling components (mitcad#2825,
# mitcad#3737): the shared steps of tools/ui-wood-joint-members-test.sh
# (tools/ui-scripts/wood-joint-members.mitcad-ui) in the Qt frontend, run by
# tools/ui-macos-wood-test.sh.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-wood-joint-members
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-wood-test.sh" wood-joint-members
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-wood-joint-members")
  set_tests_properties(app.ui-macos-wood-joint-members PROPERTIES
    TIMEOUT 720 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
