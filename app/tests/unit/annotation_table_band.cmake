# SPDX-License-Identifier: MIT
# The Annotations window's selected row as the accent's band (mitcad#5620):
# its table (framework/BandTable.hpp, header only) with a row selected whose
# colour is Auto, on a palette whose highlight is pure red, on a style
# with its own selection colours and, focused, on a style that frames the
# current cell square in red (mitcad#5691), and its Space on the selected
# rows in every column (mitcad#5853); Qt Widgets on the offscreen platform.
# The band's painter (WindowStyle, browser_roles.cmake), the application's style
# (icon_size_style.cmake), the Color cell (AnnotationColourCell,
# annotation_colour_cell.cmake) and the theme's colours are in test_app
# already.
target_sources(test_app PRIVATE tests/annotation_table_band.cpp framework/BandTable.hpp)
