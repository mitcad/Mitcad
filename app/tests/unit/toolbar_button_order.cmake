# SPDX-License-Identifier: MIT
# The order of a toolbar group's buttons (mitcad#3396): Move Button Left
# and Move Button Right in the command layout's user layer, kept across
# restarts and dropped by the resets, on the shipped layout (its resource
# from command_layout.cmake); plain Qt Core.
target_sources(test_app PRIVATE tests/toolbar_button_order.cpp framework/CommandLayout.cpp framework/CommandLayout.hpp)
