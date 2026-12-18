# SPDX-License-Identifier: MIT
# Korean in the chat panel (mitcad#4011): the shared Qt UI with the same
# script as the Linux test (tools/ui-chat-hangul-test.sh) and the Windows
# one (app.ui-windows-chat-hangul).
if(Python3_Interpreter_FOUND AND TARGET mitcad AND TARGET mitcad-cli AND TARGET test_chat_agent)
  add_test(NAME app.ui-macos-chat-hangul
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-chat-hangul-test.py"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:test_chat_agent>"
            "${CMAKE_BINARY_DIR}/ui-macos-chat-hangul"
            "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties(app.ui-macos-chat-hangul PROPERTIES TIMEOUT 900 RESOURCE_LOCK macos_desktop
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
