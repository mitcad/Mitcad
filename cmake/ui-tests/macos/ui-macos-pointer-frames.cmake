# SPDX-License-Identifier: MIT
# The view and sketch mode follow a pointer that moves faster than the frames
# are presented (mitcad#8159, GitHub mitcad/Mitcad#2161: graphics lag on macOS,
# in sketches too): orbits, the hover, a line's preview and a point's drag with
# every frame held back.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-pointer-frames
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-pointer-frames-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-pointer-frames")
  set_tests_properties(app.ui-macos-pointer-frames PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
