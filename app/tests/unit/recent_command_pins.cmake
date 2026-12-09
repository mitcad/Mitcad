# SPDX-License-Identifier: MIT
# Recent Commands' Pinned and Recent grids (mitcad#3803): the pins, their
# order and restart, the Recent grid's orders, the starts counted, the rows
# shown and the popup's place; plain Qt Core.
target_sources(test_app PRIVATE tests/recent_command_pins.cpp framework/RecentCommandGrid.cpp
               framework/RecentCommandGrid.hpp)
