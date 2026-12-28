# SPDX-License-Identifier: MIT
# The chat panel (mitcad#947) with its scripted test agent in place of Claude
# Code, through the real live MCP server and bridge. Linux runs the same
# script as tools/ui-chat-test.sh and tools/ui-chat-agents-test.sh among
# check-all's UI tests; Windows and macOS run its two halves here:
# app.ui-windows-chat and app.ui-macos-chat (--parts=panel),
# app.ui-windows-chat-agents and app.ui-macos-chat-agents (--parts=agents).
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND TARGET test_chat_agent
   AND Python3_Interpreter_FOUND AND selection_ui_platform AND NOT selection_ui_platform STREQUAL "linux")
  selection_ui_command_prefix(280)
  foreach(chat_ui_half IN ITEMS panel agents)
    set(chat_ui_test "ui-${selection_ui_platform}-chat")
    if(NOT chat_ui_half STREQUAL "panel")
      string(APPEND chat_ui_test "-${chat_ui_half}")
    endif()
    add_test(NAME "app.${chat_ui_test}"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-chat-test.py" "--parts=${chat_ui_half}"
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:test_chat_agent>"
              "${CMAKE_BINARY_DIR}/${chat_ui_test}"
              "$<TARGET_FILE_DIR:Qt6::Core>")
    set_tests_properties("app.${chat_ui_test}" PROPERTIES TIMEOUT 600 ${selection_ui_alone}
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  endforeach()
endif()
