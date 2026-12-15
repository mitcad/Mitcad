# SPDX-License-Identifier: MIT
# Preferences › Display › Anti-aliasing (mitcad#5002): the default, saving,
# the windows' notifier and its preview, and that the settings transfer
# does not carry it (view/ViewportAntialiasingPreference.hpp). Qt Core.
target_sources(test_app PRIVATE tests/viewport_antialiasing_preference.cpp view/ViewportAntialiasingPreference.cpp
               view/ViewportAntialiasingPreference.hpp framework/SettingsTransfer.cpp framework/SettingsTransfer.hpp)
