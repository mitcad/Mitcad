# SPDX-License-Identifier: MIT
# The pictures attached to a chat message (mitcad#3312): their media types,
# sizes and limits as the chat's Rust logic reads them through the bridge,
# with pictures Qt wrote.
target_sources(test_app_services PRIVATE tests/chat_pictures.cpp agent/ChatLogic.hpp)
target_link_libraries(test_app_services PRIVATE mitcad_ffi Qt6::Core Qt6::Gui)
add_test(NAME app.chat_pictures COMMAND test_app_services chat_pictures)
set_tests_properties(app.chat_pictures PROPERTIES
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
