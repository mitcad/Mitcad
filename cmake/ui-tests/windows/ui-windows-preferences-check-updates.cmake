# SPDX-License-Identifier: MIT
# Check for Updates… on the Updates page of Preferences (mitcad#3838): with
# the update tests' fake offer, the button checks on the channel the page
# shows, the offer, Install and "downloaded" show on the page while
# Preferences stays open, Escape saves nothing. The fake offer is the test
# driver's step update-fake-offer, so the dev preset runs it all. The Linux
# test's shared input script (tools/ui-preferences-check-updates-test.sh).
add_test(NAME app.ui-windows-preferences-check-updates
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-preferences-check-updates-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-preferences-check-updates"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-preferences-check-updates PROPERTIES TIMEOUT 300)
