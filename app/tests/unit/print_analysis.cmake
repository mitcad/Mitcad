# SPDX-License-Identifier: MIT
# Settings, definition, queries, log line, words and overlay data: plain
# Qt Core and Gui.
target_sources(test_app PRIVATE tests/print_analysis.cpp commands/PrintAnalysis.cpp
               commands/PrintAnalysis.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp)
