# SPDX-License-Identifier: MIT
# Insert from Community (mitcad#2360): the shared steps of
# tools/ui-insert-community-test.sh against mitcad-cli's stand-in service:
# Browse Components' MitCad Cloud tab while MitCad Cloud is on, Show drafts,
# the search, Insert with the part's license and attribution in its
# properties, again from the cache.
add_test(NAME app.ui-windows-insert-community
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-insert-community-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-insert-community"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-insert-community PROPERTIES TIMEOUT 300)
