# SPDX-License-Identifier: MIT
# Send Feedback with the file the open design was imported from
# (mitcad#4670): test_exchange's part (no errors: the toggle off) and its
# test assembly with a missing file (errors: the design and the file on),
# the file in the design's zip byte for byte; a MitCad design without the
# toggle; the file sent to the stand-in for MitCad Cloud privately. A file
# between the issue's limit and MitCad Cloud's (mitcad#5115): refused on the
# e-mail route, sent to MitCad Cloud, signed in and without an account
# (mitcad#5149). The Linux test's shared input scripts
# (tools/ui-feedback-imported-test.sh).
if(TARGET test_exchange)
  add_test(NAME app.ui-windows-feedback-imported
    COMMAND powershell -NoProfile -ExecutionPolicy Bypass
            -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-feedback-imported-test.ps1"
            -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
            -TestExchange "$<TARGET_FILE:test_exchange>"
            -Out "${CMAKE_BINARY_DIR}/ui-windows-feedback-imported"
            -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties(app.ui-windows-feedback-imported PROPERTIES TIMEOUT 1200)
endif()
