# SPDX-License-Identifier: MIT
# The points and curves a hovered constraint symbol highlights (mitcad#5820):
# on the sketch model's data, plain Qt Core.
target_sources(test_app PRIVATE tests/sketch_symbol_hover.cpp sketch/SymbolHover.cpp)
