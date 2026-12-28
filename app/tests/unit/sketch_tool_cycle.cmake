# SPDX-License-Identifier: MIT
# Cycling the sketch tool families (mitcad#4711, GitHub mitcad/Mitcad#1606):
# the presses through Rectangles in the shipped layout's menu order with the
# wrap, Next and Previous Sketch Tool, the remembered entry and the variants
# that do not apply.
target_sources(test_app PRIVATE tests/sketch_tool_cycle.cpp sketch/SketchToolCycle.cpp sketch/SketchToolCycle.hpp
               framework/CommandLayout.cpp framework/CommandLayout.hpp)
