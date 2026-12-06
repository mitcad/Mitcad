# SPDX-License-Identifier: MIT
# The preset of a new design (mitcad#3547): the preference's ids, the
# question's message box and its answers on the offscreen platform, the
# setting documents/newDesignPreset read back, and the presets' icons and
# names (header only) told apart.
target_sources(test_app PRIVATE tests/new_design_preset.cpp files/NewDesignPreset.cpp files/NewDesignPreset.hpp
               files/DesignPresetIcons.hpp framework/AppSettings.cpp framework/AppSettings.hpp)
