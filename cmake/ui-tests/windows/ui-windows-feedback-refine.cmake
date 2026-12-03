# SPDX-License-Identifier: MIT
# Refine with AI in Help › Send Feedback (mitcad#2626): the shared steps of
# tools/ui-feedback-refine-test.sh: no Refine with AI without a chat agent,
# the form not modal, live MCP's feedback_refine filling the form with its
# note, the kind Bug refused, an edit taking the note away, and the
# preview holding the filled text and "Pre-triaged by an AI agent".
add_test(NAME app.ui-windows-feedback-refine
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-feedback-refine-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-feedback-refine"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-feedback-refine PROPERTIES TIMEOUT 300)
