# SPDX-License-Identifier: MIT
# The Annotations window's Color cell (mitcad#5575): a swatch of the
# colour, or of both automatic inks for Auto, never the kind's mark; plain
# Qt Widgets items, the annotations' drawing and the role table
# (framework/Theme.cpp, in test_app already) for both themes' cells (mitcad#5603).
target_sources(test_app PRIVATE tests/annotation_colour_cell.cpp view/AnnotationColourCell.cpp
               view/AnnotationColourCell.hpp view/MeasurementDrawing.cpp view/MeasurementDrawing.hpp)
