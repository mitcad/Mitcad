# SPDX-License-Identifier: MIT
# Publish to Library to MitCad Cloud (mitcad#2907): the shared steps of
# tools/ui-publish-library-cloud-test.sh against mitcad-cli's stand-in
# service: the design published to a new library made in the documents
# folder and sent for review, the git section closed until opened, a second
# publication raising the library's version by itself.
add_test(NAME app.ui-windows-publish-library-cloud
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-publish-library-cloud-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-publish-library-cloud"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-publish-library-cloud PROPERTIES TIMEOUT 360)
