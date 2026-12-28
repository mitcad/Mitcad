# SPDX-License-Identifier: MIT
# The component of a command's profiles' sketch, read without what the sketch
# draws (mitcad#6402).
target_sources(test_app PRIVATE tests/feature_component.cpp commands/FeatureComponent.cpp
               commands/FeatureComponent.hpp framework/Command.cpp framework/Command.hpp)
