# SPDX-License-Identifier: MIT
# The drawing Dimension tool's Type list with Tangent Near and Tangent Far
# (mitcad#5674): their order, picks and command; plain Qt Core.
target_sources(test_app PRIVATE tests/drawing_dimension_types.cpp drawings/DrawingTools.cpp drawings/DrawingTools.hpp
                                framework/LengthUnits.cpp framework/LengthUnits.hpp drawings/DrawingTemplates.cpp
                                drawings/DrawingTemplates.hpp)
