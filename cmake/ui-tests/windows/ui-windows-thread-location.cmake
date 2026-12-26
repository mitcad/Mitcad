# SPDX-License-Identifier: MIT
# Thread Location on a thread over the whole face (mitcad#6672): Low End
# stays with Full Length on, on a shaft and in a through bore, in the
# preview, after OK, saved, opened again and edited. The Linux test's shared
# input script (tools/ui-thread-location-test.sh).
add_test(NAME app.ui-windows-thread-location
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-thread-location-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-thread-location"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-thread-location PROPERTIES TIMEOUT 300)
