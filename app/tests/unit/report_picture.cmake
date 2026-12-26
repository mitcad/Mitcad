# SPDX-License-Identifier: MIT
# The pictures of a simulation study's report (mitcad#6974): what they include,
# the color bar's values and card, the lines the shape hides, and a picture as a
# PDF and an SVG: Qt Gui and Svg on the offscreen platform. The results and the
# labels' places it uses are in test_app already (simulation_results.cmake,
# view_label_place.cmake).
target_sources(test_app PRIVATE tests/report_picture.cpp simulate/ReportPicture.cpp simulate/ReportPicture.hpp)
