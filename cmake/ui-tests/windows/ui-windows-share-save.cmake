# SPDX-License-Identifier: MIT
# Save and Save As on a network share (mitcad#4218): a design opened through
# the drive's loopback share (\\localhost\C$\...) is saved and saved as
# while a stand-in for a sync client holds the file it just wrote; a
# refused save names its step with the share's path in Windows' form, and a
# feedback report sent after it carries the failure. The driver script
# tools/ui-scripts/share-save.mitcad-ui (Windows only).
add_test(NAME app.ui-windows-share-save
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-share-save-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-share-save"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-share-save PROPERTIES TIMEOUT 400)
