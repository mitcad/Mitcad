# SPDX-License-Identifier: MIT
# MitCad Cloud projects (mitcad#1957): the shared steps of
# tools/ui-cloud-mitcad-test.sh against mitcad-cli's stand-in service:
# sign in, open, save, someone else's edit lock, Rights….
add_test(NAME app.ui-windows-cloud-mitcad
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cloud-mitcad-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cloud-mitcad"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cloud-mitcad PROPERTIES TIMEOUT 300)
