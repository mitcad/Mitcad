# SPDX-License-Identifier: MIT
# The Undo and Redo keys over a sketch's value field nothing is typed into
# (mitcad#7294), from synthetic key events: plain Qt Widgets.
target_sources(test_app PRIVATE tests/history_keys.cpp framework/HistoryKeys.cpp framework/HistoryKeys.hpp
               framework/KeyPosition.cpp framework/KeyPosition.hpp)
