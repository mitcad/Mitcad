# SPDX-License-Identifier: MIT
# A disabled shortcut pressed says why (mitcad#3804, GitHub
# mitcad/Mitcad#1282): the conflicts that disable a key where it would
# work, their words, the registry's warning gone once one key is cleared,
# and the key watcher from synthetic key events.
target_sources(test_app PRIVATE tests/disabled_shortcut_notice.cpp framework/DisabledShortcutNotice.cpp
               framework/DisabledShortcutNotice.hpp framework/PreviewHold.cpp framework/PreviewHold.hpp
               framework/CommandRegistry.cpp framework/Command.cpp framework/CommandSearchRank.cpp
               framework/CommandLayout.cpp framework/KeyPosition.cpp framework/KeyPosition.hpp)
