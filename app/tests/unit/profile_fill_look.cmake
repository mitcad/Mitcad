# SPDX-License-Identifier: MIT
# Preferences › Sketch › Profile fill (mitcad#4496): the settings' load and
# save and the transparencies the view takes from them; Qt Core and Gui (the
# ProfileFill role's colour, framework/Theme.cpp, is in test_app already).
target_sources(test_app PRIVATE tests/profile_fill_look.cpp view/ProfileFillLook.cpp view/ProfileFillLook.hpp)
