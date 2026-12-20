# SPDX-License-Identifier: MIT
# Plot to the system's printer (mitcad#4756): where a sheet goes on a page,
# a plot fitted to its paper within the printer's printable area, and
# plotted sheets printed through QPrinter into a PDF file; plain Qt Widgets,
# Svg and PrintSupport.
target_sources(test_app PRIVATE tests/drafting_print.cpp printing/PaperPrint.cpp printing/PaperPrint.hpp)
target_link_libraries(test_app PRIVATE Qt6::PrintSupport)
