# SPDX-License-Identifier: MIT
# The Build tab's Place group (mitcad#4609): the shipped default layout
# (its resource from command_layout.cmake) with PROFILE renamed PLACE and
# Mount Component in it, and a user's layer saved before upgraded once;
# plain Qt Core.
target_sources(test_app PRIVATE tests/build_place_group.cpp framework/CommandLayout.cpp
               framework/CommandLayout.hpp)
