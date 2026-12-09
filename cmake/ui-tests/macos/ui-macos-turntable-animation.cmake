# SPDX-License-Identifier: MIT
# Export Turntable of an exploded view and a motion study (mitcad#3840): the
# shared steps of tools/ui-turntable-animation-test.sh in the Qt frontend: a
# 3-step exploded view from assembled to exploded in the view's style and
# rendered (the camera turning, the framing following the parts), a motion
# study from its first to its last step in both styles, the design as it was
# after each, and with FFmpeg the MP4 videos' frame counts and sizes.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-turntable-animation
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-turntable-animation-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-turntable-animation")
  set_tests_properties(app.ui-macos-turntable-animation PROPERTIES
    TIMEOUT 720 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
