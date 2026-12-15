# SPDX-License-Identifier: MIT
# Emboss onto several faces of one body, New Body and New Component
# (mitcad#4694): the shared steps of tools/ui-scripts/emboss-faces.mitcad-ui
# in the Qt frontend, Floating and Docked: a rectangle projected across the
# two side faces of a rod, both faces back in the edits, the rod unchanged
# by New Body and New Component.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-emboss-faces
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-emboss-faces-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-emboss-faces")
  set_tests_properties(app.ui-macos-emboss-faces PROPERTIES
    TIMEOUT 600 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
