# SPDX-License-Identifier: MIT
# A design's chat history when it is moved, renamed or copied outside
# MitCad (mitcad#3206): the history files and their index with the chat's
# Rust decision through the bridge.
target_sources(test_app_services PRIVATE tests/chat_history_match.cpp agent/ChatHistoryStore.cpp
               agent/ChatHistoryStore.hpp agent/ChatLogic.hpp)
target_link_libraries(test_app_services PRIVATE mitcad_ffi Qt6::Core)
add_test(NAME app.chat_history_match COMMAND test_app_services chat_history_match)
set_tests_properties(app.chat_history_match PROPERTIES
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
