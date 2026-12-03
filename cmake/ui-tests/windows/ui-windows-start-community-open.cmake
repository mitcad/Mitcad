# SPDX-License-Identifier: MIT
# The Start page's Community found and opened without copying (mitcad#2978):
# the shared steps of tools/ui-start-community-open-test.sh against
# mitcad-cli's stand-in service: Browse Community, a publication's Open
# read-only from the cache, an edit refused, Open Project's Browse
# Community.
add_test(NAME app.ui-windows-start-community-open
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-start-community-open-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-start-community-open"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-start-community-open PROPERTIES TIMEOUT 300)
