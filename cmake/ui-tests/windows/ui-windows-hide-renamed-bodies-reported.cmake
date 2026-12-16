# SPDX-License-Identifier: MIT
# Hiding and showing the bodies of an imported assembly whose items are
# renamed (mitcad#4110, GitHub mitcad/Mitcad#1430: 0.85.0 ended with
# std::bad_alloc at the first eye): each body by its feature's eye in the
# History list, the log naming each feature as it is named, the committed
# memory flat over more rounds; on the reported design of the private test
# files (MITCAD_MITCAD_REPORTED); skipped without it. The Linux test's
# shared input script (tools/ui-hide-renamed-bodies-reported-test.sh).
add_test(NAME app.ui-windows-hide-renamed-bodies-reported
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-hide-renamed-bodies-reported-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-hide-renamed-bodies-reported"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-hide-renamed-bodies-reported PROPERTIES
  TIMEOUT 400 SKIP_RETURN_CODE 77)
