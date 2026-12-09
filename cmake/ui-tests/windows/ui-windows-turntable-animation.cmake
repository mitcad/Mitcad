# SPDX-License-Identifier: MIT
# Export Turntable of an exploded view and a motion study (mitcad#3840): the
# Linux test's shared input script (tools/ui-turntable-animation-test.sh,
# tools/ui-scripts/turntable-animation.mitcad-ui): a 3-step exploded view
# from assembled to exploded in the view's style and rendered (the camera
# turning, the framing following the parts), a motion study from its first
# to its last step in both styles, the design as it was after each, and with
# FFmpeg on the PATH the MP4 videos' frame counts and sizes.
add_test(NAME app.ui-windows-turntable-animation
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-turntable-animation-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-turntable-animation"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-turntable-animation PROPERTIES TIMEOUT 720)
