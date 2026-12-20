# SPDX-License-Identifier: MIT
# The 2D drafting layers and the Properties palette (mitcad#4743): the
# shared steps of tools/ui-drafting-layers-test.sh in the Qt frontend: the
# sheet panel's New Layer, a model space viewport's VP Freeze in that
# viewport only, and a sheet line's Layer and Line Type changed in the
# Properties palette, each one undo step.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-drafting-layers
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-drafting-layers-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-drafting-layers")
  set_tests_properties(app.ui-macos-drafting-layers PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
