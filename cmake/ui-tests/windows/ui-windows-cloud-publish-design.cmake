# SPDX-License-Identifier: MIT
# Publish Design to MitCad Cloud... (mitcad#2470, mitcad#2480): the shared
# steps of tools/ui-cloud-publish-design-test.sh against mitcad-cli's
# stand-in service: one design of a project published as a project of its
# own through the Start page's add card, with tags, the stand-in holding it
# alone with the tags, the local project unchanged.
add_test(NAME app.ui-windows-cloud-publish-design
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cloud-publish-design-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cloud-publish-design"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cloud-publish-design PROPERTIES TIMEOUT 360)
