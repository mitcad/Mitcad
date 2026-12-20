# SPDX-License-Identifier: MIT
# WebP, SVG and PDF references of a chat message turned into pictures
# (mitcad#3550): the kinds told apart, the sizes, an SVG drawing with its
# dimension text and a PDF file's pages rendered (with Qt PDF where the
# build has it), a WebP decoded (where Qt's WebP plugin is there), and
# what cannot be read or does not fit refused with the reason:
# tests/chat_references.cpp. Plain Qt (Gui, Svg, Pdf). A build configured
# with Qt PDF and the WebP plugin must read both (mitcad#5480,
# cmake/ChatReferenceFormats.cmake).
include("${PROJECT_SOURCE_DIR}/cmake/ChatReferenceFormats.cmake")
target_sources(test_app PRIVATE tests/chat_references.cpp agent/ChatReferences.cpp agent/ChatReferences.hpp)
mitcad_chat_reference_formats(test_app)
