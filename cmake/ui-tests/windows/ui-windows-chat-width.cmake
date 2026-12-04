# SPDX-License-Identifier: MIT
# The Floating Chat card's width (mitcad#3197, GitHub mitcad/Mitcad#947):
# its left edge dragged widens and narrows it within its least width and two
# thirds of the view, and the width comes back after a restart. The Linux
# test's shared input scripts (tools/ui-chat-width-test.sh).
add_test(NAME app.ui-windows-chat-width
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-chat-width-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-chat-width"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-chat-width PROPERTIES TIMEOUT 420)
