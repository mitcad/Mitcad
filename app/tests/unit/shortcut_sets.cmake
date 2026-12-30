# SPDX-License-Identifier: MIT
# Named shortcut sets (mitcad#7316, GitHub mitcad/Mitcad#2006): their names,
# the keys of an upgrade, an import and a sync taken into them, the
# organization's locks, and the Keyboard Shortcuts window itself (switching,
# Save As…, cancelled edits, conflicts, the keys of the actions after OK).
# Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/shortcut_sets.cpp
               framework/ShortcutSets.cpp framework/ShortcutSets.hpp
               framework/ShortcutSetNameDialog.cpp framework/ShortcutSetNameDialog.hpp
               framework/ShortcutDialog.cpp framework/ShortcutDialog.hpp
               framework/SortHeader.cpp framework/SortHeader.hpp
               framework/FlowLayout.cpp framework/FlowLayout.hpp
               framework/Dialogs.cpp framework/NoticeLevel.cpp framework/NoticeLevel.hpp
               framework/CommandRegistry.cpp framework/Command.cpp framework/CommandSearchRank.cpp
               framework/CommandLayout.cpp view/ShortcutOverview.cpp view/ShortcutOverview.hpp)
