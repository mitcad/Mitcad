# SPDX-License-Identifier: MIT
# The pages of Preferences (mitcad#5812): the groups, pages, sections and
# the placement table are whole and agree, old page ids open the pages that
# hold their settings, and the rows of test forms land on their pages and in
# their sections, a row with several settings split between them. Qt Widgets
# on the offscreen platform.
target_sources(test_app PRIVATE tests/preference_pages.cpp view/PreferencePages.cpp view/PreferencePages.hpp
               framework/PreferencesPageList.hpp framework/PreferencesRowLayout.cpp
               framework/PreferencesRowLayout.hpp commands/JointNaming.cpp commands/JointNaming.hpp
               view/NavigationPreferences.hpp)
