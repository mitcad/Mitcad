# SPDX-License-Identifier: MIT
# Paper Units of Drawing settings (mitcad#4580): which unit the paper
# lengths are shown in, their texts and captions in mm, in, cm and mils, and
# what is typed read back to paper mm at the same physical length; plain Qt
# Core (framework/Numbers.cpp is in test_app already).
target_sources(test_app PRIVATE tests/drawing_paper_units.cpp drawings/PaperUnits.cpp drawings/PaperUnits.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp drawings/DrawingTools.cpp drawings/DrawingTools.hpp
               drawings/DrawingTemplates.cpp drawings/DrawingTemplates.hpp)
