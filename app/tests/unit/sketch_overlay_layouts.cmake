# SPDX-License-Identifier: MIT
# The sketch overlay's laid out dimensions and symbols, kept while nothing
# they depend on changes (mitcad#6625): the counter of layouts on a stand-in
# of the overlay, plain Qt Core (Selection.cpp and SymbolFilter.cpp are in
# test_app already).
target_sources(test_app PRIVATE tests/sketch_overlay_layouts.cpp sketch/OverlayLayouts.hpp)
