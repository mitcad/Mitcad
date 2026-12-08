# SPDX-License-Identifier: MIT
# Chat in the Drawing and Render workspaces (mitcad#3645, GitHub
# mitcad/Mitcad#1239), Floating and Docked: the top bar's Chat, its
# shortcut, the dock's close button and View > Panels > Chat show and hide
# the one Chat panel there, its check agreeing with what shows, the last
# choice kept across the workspaces. The Linux test's shared input scripts
# (tools/ui-chat-workspaces-test.sh).
add_test(NAME app.ui-windows-chat-workspaces
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-chat-workspaces-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-chat-workspaces"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-chat-workspaces PROPERTIES TIMEOUT 900)
