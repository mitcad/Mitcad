# SPDX-License-Identifier: MIT
# The component color palettes and a color per component (mitcad#3134): the
# palettes' contrast, hues and separation, Custom, the preference's settings
# and notifier, a chosen color and the active component's tint. Qt Core and
# Gui; the palettes are Theme.cpp's, already in test_app.
target_sources(test_app PRIVATE tests/component_palettes.cpp view/ComponentColorsPreference.cpp
               view/ComponentColorsPreference.hpp)
