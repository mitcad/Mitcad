# SPDX-License-Identifier: MIT
# An open drawing as a shortcut context of its own (mitcad#6800): which keys
# clash, which are saved and which the actions install (no sequence of a
# command that would leave the drawing, mitcad#7189), and a drawing's command
# named apart from another of the same name.
target_sources(test_app PRIVATE tests/drawing_shortcuts.cpp framework/CommandRegistry.cpp framework/Command.cpp
               framework/CommandSearchRank.cpp framework/CommandLayout.cpp)
