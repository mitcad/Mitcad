# SPDX-License-Identifier: MIT
# Profiles joined as they are placed (mitcad#7472): a crossbar with a
# connection at both ends, changed at both in Connector, the ends' codes in
# the Cut List. The Linux test's shared input script
# (tools/ui-build-connections-test.sh).
add_test(NAME app.ui-windows-build-connections
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-build-connections-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-build-connections"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-build-connections PROPERTIES TIMEOUT 300)
