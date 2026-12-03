# SPDX-License-Identifier: MIT
# Refine with AI in Help › Send Feedback (mitcad#2626): the shared steps of
# tools/ui-feedback-refine-test.sh in the Qt frontend: no Refine with AI
# without a chat agent, the form not modal, live MCP's feedback_refine
# filling the form with its note, the kind Bug refused, an edit
# taking the note away, and the preview holding the filled text and
# "Pre-triaged by an AI agent".
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-feedback-refine
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-feedback-refine-test.sh"
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-feedback-refine")
  set_tests_properties(app.ui-macos-feedback-refine PROPERTIES
    TIMEOUT 300 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop)
endif()
