# SPDX-License-Identifier: MIT
# Missing files of an .iam import (mitcad#2658): test_exchange's test
# project, whose part is missing, opened with --open and its empty component
# filled by Locate Missing File...; File > Import with the Missing Files
# dialog's Skip, Browse..., Search Folder... and Import; File > Import again,
# the searched folder remembered. The Linux test's shared input scripts
# (tools/ui-iam-missing-files-test.sh).
if(TARGET test_exchange)
  add_test(NAME app.ui-windows-iam-missing-files
    COMMAND powershell -NoProfile -ExecutionPolicy Bypass
            -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-iam-missing-files-test.ps1"
            -App "$<TARGET_FILE:mitcad>" -TestExchange "$<TARGET_FILE:test_exchange>"
            -Out "${CMAKE_BINARY_DIR}/ui-windows-iam-missing-files"
            -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties(app.ui-windows-iam-missing-files PROPERTIES TIMEOUT 1800)
endif()
