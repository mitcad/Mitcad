# SPDX-License-Identifier: MIT
# Symmetry Check (mitcad#3867): the definition, the query, the result area's
# words, the log line, the overlay's three classes and legend and the
# hover's pick: plain Qt Core and Gui (the theme's colors from Theme.cpp,
# already in test_app; the hover's ray test from ThicknessAnalysis.cpp).
target_sources(test_app PRIVATE tests/symmetry_check.cpp commands/SymmetryCheck.cpp commands/SymmetryCheck.hpp
               commands/ThicknessAnalysis.cpp commands/ThicknessAnalysis.hpp
               commands/PrintAnalysis.cpp commands/PrintAnalysis.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp)
