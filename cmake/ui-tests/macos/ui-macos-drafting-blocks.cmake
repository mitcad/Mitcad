# SPDX-License-Identifier: MIT
# 2D drafting blocks in a drawing's model space (mitcad#4747): the shared
# steps of tools/ui-drafting-blocks-test.sh in the Qt frontend: a block
# with an attribute defined, inserted and edited in place; Insert Block's
# chooser; the rest of the sheet faded during an edit in place there.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-blocks
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-blocks-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-blocks")
  set_tests_properties(app.ui-macos-drafting-blocks PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
