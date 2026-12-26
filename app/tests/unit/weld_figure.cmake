# SPDX-License-Identifier: MIT
# The Weld panel's figure and reference values (mitcad#6571): which sizes
# each type's figure shows and which are only for reference, their places,
# the figure painted in light and dark colours, what follows from a fillet's
# and a groove's sizes and its rows in the design's unit, an included angle
# halved, and the Welds list's two legs. NoteTable.cpp comes with
# flow_study.cmake, LengthUnits.cpp with length_units.cmake, CutListTables.cpp
# is in test_app already.
target_sources(test_app PRIVATE tests/weld_figure.cpp commands/WeldFigure.cpp commands/WeldFigure.hpp
               framework/NoteFigure.cpp framework/NoteFigure.hpp)
