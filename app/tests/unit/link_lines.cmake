# SPDX-License-Identifier: MIT
# The lines of linked designs read again (mitcad#4253): Update Link's
# `messages` and the `link_messages` of Edit Options' and a parameter
# edit's answers, in words with their levels for the message area.
# framework/NoticeLevel.cpp (notice_level.cmake) is in test_app already.
target_sources(test_app PRIVATE tests/link_lines.cpp files/LinkLines.cpp files/LinkLines.hpp)
