# SPDX-License-Identifier: MIT
# The selection card's totals, Mass and Material and Preferences › Display ›
# Selection card (mitcad#4624): what the card adds up and how it names it,
# the lines it leaves out; plain Qt Core. framework/Selection.cpp is in
# test_app already.
target_sources(test_app PRIVATE tests/selection_totals.cpp framework/SelectionTotals.cpp
               framework/SelectionTotals.hpp framework/SelectionCardFields.cpp framework/SelectionCardFields.hpp)
