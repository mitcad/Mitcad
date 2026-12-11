# SPDX-License-Identifier: MIT
# The panel side of the lugs bridged in GitHub mitcad/Mitcad#1321
# (mitcad#3822), on a command state: Blend Surface's sides each one body's
# edges (the field to correct named, two bodies' edges selected before the
# command split a side each in pick order), and Surface Loft's end
# conditions at a chain of edges (Free and Perpendicular to Face, no point
# conditions; a point's Point Tangent set back to Free); an open edge of
# each of two one-face surfaces selected before Blend Surface, in either
# order, a side each (mitcad#4096).
target_sources(test_app PRIVATE tests/blend_sides.cpp commands/BlendSides.cpp commands/BlendSides.hpp
               commands/LoftEnds.cpp commands/LoftEnds.hpp framework/Command.cpp framework/Command.hpp)
