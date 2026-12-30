# SPDX-License-Identifier: MIT
# Keyboard Shortcuts sorted, grouped as the toolbar and filtered by having a
# shortcut (mitcad#7315), on the window itself, offscreen. framework/Dialogs.cpp,
# Theme.cpp and Icons.cpp are in test_app already (app/CMakeLists.txt), the
# shipped layout too (command_layout.cmake).
target_sources(test_app PRIVATE tests/shortcut_dialog.cpp framework/ShortcutDialog.cpp framework/ShortcutDialog.hpp
               framework/ShortcutGroups.cpp framework/ShortcutGroups.hpp framework/CommandRegistry.cpp
               framework/Command.cpp framework/CommandSearchRank.cpp framework/CommandLayout.cpp framework/CommandLayout.hpp
               framework/MenuSort.cpp framework/MenuSort.hpp framework/Language.cpp framework/Language.hpp
               framework/NoticeLevel.cpp framework/NoticeLevel.hpp framework/ShortcutSets.cpp framework/ShortcutSets.hpp
               framework/ShortcutSetNameDialog.cpp framework/ShortcutSetNameDialog.hpp
               framework/SortHeader.cpp framework/SortHeader.hpp
               framework/FlowLayout.cpp framework/FlowLayout.hpp)
