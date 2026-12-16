# SPDX-License-Identifier: MIT
# The text of a chat row of the user's own (mitcad#4958): the message, the
# pictures line and the delivery state on lines of their own, with real line
# breaks: tests/chat_row_text.cpp. Plain Qt Core.
target_sources(test_app PRIVATE tests/chat_row_text.cpp agent/ChatRowText.cpp agent/ChatRowText.hpp)
