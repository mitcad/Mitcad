# SPDX-License-Identifier: MIT
# Suggest with AI in MitCad Cloud's publish form (mitcad#2609): the shared
# steps of tools/ui-cloud-publish-suggest-test.sh against mitcad-cli's
# stand-in service: no Suggest with AI without a chat agent, live MCP's
# cloud_publish_suggest filling the add card's publish form with its note,
# an unknown category refused, and Publish publishing what was filled.
add_test(NAME app.ui-windows-cloud-publish-suggest
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cloud-publish-suggest-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cloud-publish-suggest"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cloud-publish-suggest PROPERTIES TIMEOUT 360)
