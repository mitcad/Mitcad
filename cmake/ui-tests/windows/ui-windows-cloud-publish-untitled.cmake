# SPDX-License-Identifier: MIT
# Publish Design to MitCad Cloud... of an untitled design (owner
# 26.11.2026): the shared steps of tools/ui-cloud-publish-untitled-test.sh
# against mitcad-cli's stand-in service: no Save question, the design
# published as the project Hook and saved there.
add_test(NAME app.ui-windows-cloud-publish-untitled
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cloud-publish-untitled-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cloud-publish-untitled"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cloud-publish-untitled PROPERTIES TIMEOUT 360)
