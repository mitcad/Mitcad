# SPDX-License-Identifier: MIT
# Fractional inches on drawings (mitcad#5022): the Length Display, Fraction
# Precision and alternate units the panels send, and the architectural
# scales the scale fields offer and read; plain Qt Core.
target_sources(test_app PRIVATE tests/drawing_fractions.cpp drawings/DrawingTools.cpp drawings/DrawingTools.hpp
                                framework/LengthUnits.cpp framework/LengthUnits.hpp
                                drawings/DrawingTemplates.cpp drawings/DrawingTemplates.hpp)
