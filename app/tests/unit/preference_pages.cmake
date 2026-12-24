# SPDX-License-Identifier: MIT
# The pages of Preferences (mitcad#5812): the groups, pages, sections and
# the placement table are whole and agree, old page ids open the pages that
# hold their settings, and the rows of test forms land on their pages and in
# their sections, a row with several settings split between them; no text of
# the sources, read from the source tree, names the General page for a
# setting of another page (mitcad#6454). Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE tests/preference_pages.cpp view/PreferencePages.cpp view/PreferencePages.hpp
               framework/PreferencesPageList.hpp)
set_source_files_properties(tests/preference_pages.cpp PROPERTIES
  COMPILE_DEFINITIONS "MITCAD_TEST_PREFERENCE_TEXT_SOURCES=\"${CMAKE_CURRENT_SOURCE_DIR}\"")
