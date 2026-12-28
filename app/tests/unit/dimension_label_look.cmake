# SPDX-License-Identifier: MIT
# A sketch dimension's value over the view (mitcad#6956), light and dark, in
# each of its states: Qt Gui alone (Theme.cpp is in test_app already).
target_sources(test_app PRIVATE tests/dimension_label_look.cpp sketch/DimensionLabelLook.cpp
  sketch/DimensionLabelLook.hpp)
