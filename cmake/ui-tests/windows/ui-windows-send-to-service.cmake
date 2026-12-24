# SPDX-License-Identifier: MIT
# Send to a manufacturing service (mitcad#2043): the Linux test's shared
# input script (tools/ui-send-to-service-test.sh,
# tools/ui-scripts/send-to-service.mitcad-ui): selected bodies packed into a
# Zip with their drawings or Flat Patterns, and the quote page opened.
add_test(NAME app.ui-windows-send-to-service
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-send-to-service-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-send-to-service"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-send-to-service PROPERTIES TIMEOUT 240)
