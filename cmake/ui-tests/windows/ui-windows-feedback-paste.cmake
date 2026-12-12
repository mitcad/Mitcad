# SPDX-License-Identifier: MIT
# Send Feedback with a picture pasted from the clipboard (mitcad#4354):
# Paste Image disabled without a picture, Ctrl+V in a text field pastes
# text, Ctrl+V and Paste Image take a picture as the screenshot, cropped and
# in the preview. The Linux test's shared input script
# (tools/ui-feedback-paste-test.sh).
add_test(NAME app.ui-windows-feedback-paste
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-feedback-paste-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-feedback-paste"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-feedback-paste PROPERTIES TIMEOUT 300)
