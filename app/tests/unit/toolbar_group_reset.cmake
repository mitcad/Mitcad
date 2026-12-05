# SPDX-License-Identifier: MIT
# Reset This Group of a toolbar group (mitcad#3291): one group's changes and
# pins dropped, its place and the other groups' changes and pins kept, also
# after a restart, on the shipped layout (its resource from
# command_layout.cmake); plain Qt Core.
target_sources(test_app PRIVATE tests/toolbar_group_reset.cpp framework/ToolbarPins.cpp framework/ToolbarPins.hpp
               framework/CommandLayout.cpp framework/CommandLayout.hpp)
