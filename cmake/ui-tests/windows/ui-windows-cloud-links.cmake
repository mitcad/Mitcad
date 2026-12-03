# SPDX-License-Identifier: MIT
# MitCad links (mitcad#2403): the shared steps of tools/ui-cloud-links-test.sh
# against mitcad-cli's stand-in service: a fresh MitCad's link cancelled,
# then opened; a later start's link handed to the running MitCad; a hostile
# link refused; links off and MitCad Cloud off.
add_test(NAME app.ui-windows-cloud-links
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cloud-links-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cloud-links"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cloud-links PROPERTIES TIMEOUT 420)
