# SPDX-License-Identifier: MIT
# Preferences › Display › High-contrast pointer (mitcad#3368): the setting's
# default, saving and the windows' notifier, the 3D view's cursor choice
# and the high-contrast pictures at ratio 1 and 2 (framework/Cursors.cpp
# and Theme.cpp, already in test_app).
target_sources(test_app PRIVATE tests/high_contrast_pointer.cpp view/PointerPreference.cpp
               view/PointerPreference.hpp)
