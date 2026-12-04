# SPDX-License-Identifier: MIT
# A submenu's toolbar button hidden and shown again (mitcad#3198): the
# user layer's submenu button choices read back, kept across restarts and
# dropped by Reset Toolbar, on the shipped layout (its resource from
# command_layout.cmake); plain Qt Core.
target_sources(test_app PRIVATE tests/submenu_buttons.cpp framework/CommandLayout.cpp framework/CommandLayout.hpp)
