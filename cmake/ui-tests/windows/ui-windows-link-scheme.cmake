# SPDX-License-Identifier: MIT
# Whether MitCad Cloud links reach this MitCad (mitcad#2450): the shared
# steps of tools/ui-link-scheme-test.sh in a scratch registry key under
# HKEY_CURRENT_USER\Software\MitcadTest: the start's question with links
# elsewhere, Don't ask again over a restart, Preferences › Links' status
# line and button, Register with nothing registered, MitCad Cloud off; and
# a later start handing its link to the running MitCad (mitcad#2403).
add_test(NAME app.ui-windows-link-scheme
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-link-scheme-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-link-scheme"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-link-scheme PROPERTIES TIMEOUT 480)
