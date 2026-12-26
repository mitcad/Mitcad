# SPDX-License-Identifier: MIT
# Whose shortcuts count as shown (mitcad#6770): two designs' pages in one
# frame, their actions, QShortcuts and menus. Plain Qt Widgets.
target_sources(test_app PRIVATE tests/shortcut_shown.cpp framework/ShortcutShown.hpp)
