# SPDX-License-Identifier: MIT
# A two-key shortcut that starts a three-key one waits for the third key
# (mitcad#2900), from synthetic key events: plain Qt Widgets.
target_sources(test_app PRIVATE tests/shortcut_sequence_wait.cpp framework/ShortcutSequenceWait.cpp
               framework/ShortcutSequenceWait.hpp framework/PreviewHold.cpp framework/PreviewHold.hpp
               framework/KeyPosition.cpp framework/KeyPosition.hpp)
