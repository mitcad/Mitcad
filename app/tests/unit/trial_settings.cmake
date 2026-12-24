# SPDX-License-Identifier: MIT
# A trial version's preferences, copied from the release's once
# (mitcad#5973): plain Qt Core (SettingsTransfer.cpp is in test_app already,
# settings_transfer.cmake).
target_sources(test_app PRIVATE tests/trial_settings.cpp framework/TrialSettings.cpp framework/TrialSettings.hpp)
