# SPDX-License-Identifier: MIT
# View › Turntable while an assembly plays (mitcad#3568): the Linux test's
# shared input script (tools/ui-turntable-playback-test.sh,
# tools/ui-scripts/turntable-playback.mitcad-ui) in the Floating and the
# Docked layout: Animate Joint, a Joint panel's Animate, a Motion Study's and
# an exploded view's playback with the view turning on through their frames
# and the pose shown again after them, each stopped by its own control while
# the other goes on, the design's revision unchanged.
add_test(NAME app.ui-windows-turntable-playback
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-turntable-playback-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-turntable-playback"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-turntable-playback PROPERTIES TIMEOUT 600)
