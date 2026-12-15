# SPDX-License-Identifier: MIT
# Cycling the sketch tool families (mitcad#4711, GitHub mitcad/Mitcad#1606):
# the family commands and their submenus in the shipped layout, the presses
# through each family in the menu's order with the wrap, Next and Previous
# Sketch Tool, the remembered entry and the variants that do not apply.
target_sources(test_app PRIVATE tests/sketch_tool_cycle.cpp sketch/SketchToolCycle.cpp sketch/SketchToolCycle.hpp
               framework/CommandLayout.cpp framework/CommandLayout.hpp)
