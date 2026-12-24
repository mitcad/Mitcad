# SPDX-License-Identifier: MIT
# The left button and Esc while a sketch tool's own handler computes
# (mitcad#6161): plain Qt Core.
target_sources(test_app PRIVATE tests/sketch_tool_turn.cpp sketch/ToolTurn.hpp)
