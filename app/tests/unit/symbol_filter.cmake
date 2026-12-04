# SPDX-License-Identifier: MIT
# The Sketch Palette's filter of constraint symbols and projected geometry
# (mitcad#3239): its state, the A to Z list and the projected geometry on the
# sketch model's data, plain Qt Core.
target_sources(test_app PRIVATE tests/symbol_filter.cpp sketch/SymbolFilter.cpp)
