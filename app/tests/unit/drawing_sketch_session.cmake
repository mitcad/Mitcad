# SPDX-License-Identifier: MIT
# The open drawing sketch's own commands and undo steps (mitcad#6820):
# plain Qt Core.
target_sources(test_app PRIVATE tests/drawing_sketch_session.cpp drawings/SketchSession.cpp
                                drawings/DrawingTools.cpp drawings/DrawingTools.hpp
                                framework/LengthUnits.cpp framework/LengthUnits.hpp
                                drawings/DrawingTemplates.cpp drawings/DrawingTemplates.hpp)
