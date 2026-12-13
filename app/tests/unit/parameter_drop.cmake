# SPDX-License-Identifier: MIT
# Dragged user parameters in the Parameters table (mitcad#4501): the group
# a row takes them into and the drop frame's place; plain Qt Core.
target_sources(test_app PRIVATE tests/parameter_drop.cpp browser/ParameterDrop.cpp browser/ParameterDrop.hpp)
