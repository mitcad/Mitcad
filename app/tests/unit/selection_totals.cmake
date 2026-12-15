# SPDX-License-Identifier: MIT
# The selection card's totals, Mass and Material and Preferences › Display ›
# Selection card (mitcad#4624): what the card adds up and how it names it,
# the lines it leaves out, the preference and its settings transfer group;
# plain Qt Core. framework/Selection.cpp is in test_app already, the
# settings transfer with tests/unit/settings_transfer.cmake.
target_sources(test_app PRIVATE tests/selection_totals.cpp framework/SelectionTotals.cpp
               framework/SelectionTotals.hpp framework/SelectionCardFields.cpp framework/SelectionCardFields.hpp)
