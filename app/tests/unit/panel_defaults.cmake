# SPDX-License-Identifier: MIT
# Make Default (D16): the settings key, kept and read back, an empty text
# and Back to Built-in Default clearing it, apart from remembered values:
# plain Qt Core.
target_sources(test_app PRIVATE tests/panel_defaults.cpp framework/PanelDefaults.cpp framework/PanelDefaults.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp)
