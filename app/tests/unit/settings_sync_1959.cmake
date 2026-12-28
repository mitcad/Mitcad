# SPDX-License-Identifier: MIT
# Settings sync in the app (mitcad#1959): which controls of Preferences an
# organization's locks disable and how the page says so.
target_sources(test_app PRIVATE tests/settings_sync_1959.cpp
               cloud/SettingLocks.cpp cloud/SettingLocks.hpp
               cloud/SettingNames.cpp cloud/SettingNames.hpp)
