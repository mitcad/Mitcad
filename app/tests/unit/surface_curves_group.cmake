# SPDX-License-Identifier: MIT
# The Surface tab's Curves group (mitcad#3532): the shipped default layout
# (its resource from command_layout.cmake) with Curve on Face and Offset
# Curve at home there and the Solid tab's curve commands as repeats, Solid ›
# Create › Curves unchanged; plain Qt Core.
target_sources(test_app PRIVATE tests/surface_curves_group.cpp framework/CommandLayout.cpp
               framework/CommandLayout.hpp)
