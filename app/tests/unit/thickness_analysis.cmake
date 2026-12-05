# SPDX-License-Identifier: MIT
# Thickness Analysis (mitcad#2639): the definition, the query, the result
# area's words, the log line, the scale's colors, the overlay's pieces,
# markers and legend and the hover's pick: plain Qt Core and Gui (the
# theme's colors from Theme.cpp, already in test_app).
target_sources(test_app PRIVATE tests/thickness_analysis.cpp commands/ThicknessAnalysis.cpp
               commands/ThicknessAnalysis.hpp commands/PrintAnalysis.cpp commands/PrintAnalysis.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp)
