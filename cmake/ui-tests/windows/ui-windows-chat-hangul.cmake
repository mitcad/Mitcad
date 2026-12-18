# SPDX-License-Identifier: MIT
# Korean in the chat panel (mitcad#4011): Korean messages typed and composed
# through the input method reach Claude Code, Codex and a custom command
# (the scripted test agent) and a scripted Anthropic API and local model
# service byte for byte, and their streamed Hangul answers show byte for
# byte with a glyph for every character. The Linux test runs the same script
# (tools/ui-chat-hangul-test.sh).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND AND TARGET mitcad-cli AND TARGET test_chat_agent)
  add_test(NAME app.ui-windows-chat-hangul
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-chat-hangul-test.py"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:test_chat_agent>"
            "${CMAKE_BINARY_DIR}/ui-windows-chat-hangul"
            "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties(app.ui-windows-chat-hangul PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
