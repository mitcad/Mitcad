# SPDX-License-Identifier: MIT
# A command panel's Help button (mitcad#4943): a User Guide heading's
# anchor, the address the button opens and the commands' sections by id;
# plain Qt Core.
target_sources(test_app PRIVATE tests/guide_sections.cpp commands/GuideSections.cpp commands/GuideSections.hpp
               framework/UserGuide.hpp)
