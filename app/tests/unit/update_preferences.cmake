# SPDX-License-Identifier: MIT
# Check for Updates… on the Updates page of Preferences (mitcad#3838): Qt
# Widgets on the offscreen platform. The saved settings are the test's own
# (tests/update_preferences.cpp), so update/UpdateSettings.cpp is not added;
# the row and its notice are update_row.cmake's sources too (a source named
# twice is built once).
target_sources(test_app PRIVATE tests/update_preferences.cpp update/UpdatePreferences.cpp
               update/UpdatePreferences.hpp update/UpdateRow.cpp update/UpdateRow.hpp update/UpdateNotice.cpp
               update/UpdateNotice.hpp)
