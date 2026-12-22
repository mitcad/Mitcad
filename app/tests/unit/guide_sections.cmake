# SPDX-License-Identifier: MIT
# A command panel's Help button (mitcad#4943): a User Guide heading's
# anchor, the address the button opens and the commands' sections by id,
# with each section's chapter file from the build's table of the guide's
# headings (mitcad#5699, the target mitcad_guide_chapters in
# app/CMakeLists.txt); plain Qt Core.
target_sources(test_app PRIVATE tests/guide_sections.cpp commands/GuideSections.cpp commands/GuideSections.hpp
               framework/UserGuide.hpp)
add_dependencies(test_app mitcad_guide_chapters)
target_include_directories(test_app PRIVATE "${CMAKE_CURRENT_BINARY_DIR}/guide-chapters")
