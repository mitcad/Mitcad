# SPDX-License-Identifier: MIT
# The Simulate workspace's contacts that open and slide and bolt preload
# (mitcad#3278): a study of two bodies with a friction contact and a bolt
# connector made, checked, solved and read; the Linux test's shared input
# script.
add_test(NAME app.ui-windows-simulate-contact
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-contact-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-contact"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-contact PROPERTIES TIMEOUT 600)
