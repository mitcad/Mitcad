# SPDX-License-Identifier: MIT
# Bold, Italic and Underline and Custom Table (mitcad#5430): the style's
# form, the Text, Note and Custom Table tools' commands and a title block
# field's styles. Plain Qt Core; the tools' and the editor's sources come
# with drawing_tools.cmake and title_block_editor.cmake.
target_sources(test_app PRIVATE tests/drawing_text_style.cpp)
