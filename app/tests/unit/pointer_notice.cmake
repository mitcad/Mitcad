# SPDX-License-Identifier: MIT
# Warnings at the pointer (mitcad#4510, GitHub mitcad/Mitcad#1576): where
# the notice goes beside the pointer, Close and Auto, at the display's edges
# and on a second display, and the preference's ids; Qt Widgets
# (framework/NoticeLevel.cpp is in test_app already, notice_level.cmake).
target_sources(test_app PRIVATE tests/pointer_notice.cpp framework/PointerNotice.cpp framework/PointerNotice.hpp)
