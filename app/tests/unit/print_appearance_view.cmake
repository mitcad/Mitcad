# SPDX-License-Identifier: MIT
# The Print Appearance card (mitcad#6169): its picks, the settings, queries
# and commands made from them, the answers' words and log line, and the
# relief as the view draws it: plain Qt Core and Gui (the selection from
# Selection.cpp, already in test_app).
target_sources(test_app PRIVATE tests/print_appearance_view.cpp commands/PrintAppearanceView.cpp
               commands/PrintAppearanceView.hpp commands/PrintAnalysis.cpp commands/PrintAnalysis.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp)
