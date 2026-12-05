# SPDX-License-Identifier: MIT
# Accessibility Analysis (mitcad#2638): the definition, the query, the
# result's rows with their swatches, places and links, the result area's
# words, the log line and the overlay's three classes: plain Qt Core and Gui.
target_sources(test_app PRIVATE tests/accessibility_analysis.cpp commands/AccessibilityAnalysis.cpp
               commands/AccessibilityAnalysis.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp)
