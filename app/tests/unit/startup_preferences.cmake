# SPDX-License-Identifier: MIT
# The preferences read only at a start (mitcad#3008): which differ and when a
# commit asks to restart; plain Qt Core.
target_sources(test_app PRIVATE tests/startup_preferences.cpp framework/StartupPreferences.cpp
                                framework/StartupPreferences.hpp)
