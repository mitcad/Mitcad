# SPDX-License-Identifier: MIT
# WebP, SVG and PDF references of a chat message turned into pictures
# (mitcad#3550): the kinds told apart, the sizes, an SVG drawing with its
# dimension text and a PDF file's pages rendered (with Qt PDF where the
# build has it), a WebP decoded (where Qt's WebP plugin is there), and
# what cannot be read or does not fit refused with the reason:
# tests/chat_references.cpp. Plain Qt (Gui, Svg, Pdf).
find_package(Qt6 QUIET OPTIONAL_COMPONENTS Pdf)
target_sources(test_app PRIVATE tests/chat_references.cpp agent/ChatReferences.cpp agent/ChatReferences.hpp)
if(TARGET Qt6::Pdf)
  target_link_libraries(test_app PRIVATE Qt6::Pdf)
  target_compile_definitions(test_app PRIVATE MITCAD_QT_PDF)
endif()
