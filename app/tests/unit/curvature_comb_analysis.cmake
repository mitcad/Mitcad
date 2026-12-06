# SPDX-License-Identifier: MIT
# Curvature Comb kept as an analysis (mitcad#3636): the definition, its
# query, the answer's tightest bends, portions under the limit and reading,
# the log line and the overlay's curves, markers and legend: plain Qt Core
# and Gui.
target_sources(test_app PRIVATE tests/curvature_comb_analysis.cpp commands/CurvatureCombAnalysis.cpp
               commands/CurvatureCombAnalysis.hpp commands/CurvatureComb.cpp commands/CurvatureComb.hpp
               commands/PrintAnalysis.cpp commands/PrintAnalysis.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp)
