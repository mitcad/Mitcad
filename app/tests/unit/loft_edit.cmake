# SPDX-License-Identifier: MIT
# Saved Loft and Surface Loft features edited in their panels (mitcad#4625,
# GitHub mitcad/Mitcad#1608): rails chained differently written as saved
# until their picks or Chain Selection change, a planar path's direction
# kept, two saved sections of curves on one plane kept apart while curves
# added to one join it, and the notice naming the input that still blocks
# an edit; inputs the panel cannot show kept as saved picks (mitcad#4669).
# Plain Qt Core (framework/Selection.cpp is in test_app already).
target_sources(test_app PRIVATE tests/loft_edit.cpp commands/LoftEdit.cpp commands/LoftEdit.hpp)
