# SPDX-License-Identifier: MIT
# What is drawn on a drawing's sheet picked and snapped to (mitcad#5553):
# the tools that take it, the hover's words, the nearer snap and the
# Dimension tool's command of drawn picks; plain Qt Core.
target_sources(test_app PRIVATE tests/sheet_drawn_picks.cpp drawings/SheetDrawnPicks.cpp drawings/SheetDrawnPicks.hpp
                                drawings/DrawingTools.cpp drawings/DrawingTools.hpp framework/LengthUnits.cpp
                                framework/LengthUnits.hpp drawings/DrawingTemplates.cpp drawings/DrawingTemplates.hpp)
