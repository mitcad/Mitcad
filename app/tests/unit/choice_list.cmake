# SPDX-License-Identifier: MIT
# The choices of Preferences › Sync read again while a list of them is open:
# the open list keeps its rows, a changed one waits until it closes.
target_sources(test_app PRIVATE tests/choice_list.cpp
               cloud/ChoiceList.cpp cloud/ChoiceList.hpp)
