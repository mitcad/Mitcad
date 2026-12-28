# SPDX-License-Identifier: MIT
# The Jog panel's figure (mitcad#7240): the offset between the surfaces each
# way of measuring says, everything inside its room, painted in light and
# dark colours. NoteFigure.cpp comes with weld_figure.cmake.
target_sources(test_app PRIVATE tests/jog_figure.cpp commands/JogFigure.cpp commands/JogFigure.hpp)
