# SPDX-License-Identifier: MIT
# The contrast of Preferences' page note, group headings and selected page's
# icon in the light and the dark theme (mitcad#6407). Qt Widgets on the
# offscreen platform; PreferencePages.cpp, Icons.cpp, Theme.cpp and the icons
# are in test_app already.
target_sources(test_app PRIVATE tests/preference_contrast.cpp)
