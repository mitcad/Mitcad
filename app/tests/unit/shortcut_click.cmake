# SPDX-License-Identifier: MIT
# Ctrl-click on a command's button or menu row, and what tells a command
# started by its key from one that was clicked (mitcad#7828). Qt Widgets on
# the offscreen platform.
target_sources(test_app PRIVATE tests/shortcut_click.cpp framework/ShortcutClick.cpp framework/ShortcutClick.hpp
               framework/CommandRegistry.cpp framework/Command.cpp framework/CommandSearchRank.cpp
               framework/CommandLayout.cpp framework/ShortcutSets.cpp framework/ShortcutSets.hpp)
