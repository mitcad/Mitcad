# SPDX-License-Identifier: MIT
# Printing to PDF files through QPrinter: a two-sheet drawing's pages at
# their sizes, a 1:1 sketch's tiles and a line's length on them, fit to
# page on one page; lists as pages (mitcad#2095); a drawing's hidden edges
# printed with their dashes (mitcad#2477); a Tangent's symbol beside each
# of its two curves (mitcad#5894, sketch/SymbolHover.cpp's
# tangentPairCurves); plain Qt Widgets, Svg and PrintSupport.
target_sources(test_app PRIVATE tests/paper_print.cpp printing/PaperPrint.cpp printing/PaperPrint.hpp
               printing/SketchPicture.cpp printing/SketchPicture.hpp build/ListPages.cpp build/ListPages.hpp
               sketch/SymbolHover.cpp sketch/SymbolHover.hpp)
target_link_libraries(test_app PRIVATE Qt6::PrintSupport)
