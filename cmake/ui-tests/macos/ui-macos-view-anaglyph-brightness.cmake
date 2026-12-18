# SPDX-License-Identifier: MIT
# Anaglyph 3D keeps the mono picture's brightness (mitcad#5172): the shared
# steps of tools/ui-view-anaglyph-brightness-test.sh in the Qt frontend,
# the background and the front face as bright with View › Anaglyph 3D on
# as off, in the Dark theme's visual styles and in the Light theme.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-view-anaglyph-brightness
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-view-anaglyph-brightness-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-view-anaglyph-brightness")
  set_tests_properties(app.ui-macos-view-anaglyph-brightness PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
