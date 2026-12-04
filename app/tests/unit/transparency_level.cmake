# SPDX-License-Identifier: MIT
# Preferences › Display › Default transparency (mitcad#3250): the level's
# range, default, saving, bounding and the windows' notifier. Qt Core only.
target_sources(test_app PRIVATE tests/transparency_level.cpp view/TransparencyPreference.cpp
               view/TransparencyPreference.hpp)
