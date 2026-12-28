# SPDX-License-Identifier: MIT
# The name field in the title row of a command's panel and of the Sketch
# Palettes (mitcad#6699): the name it gives, its keys and where the row puts
# it. Qt Widgets on the offscreen platform.
target_sources(test_app PRIVATE
  tests/feature_name_field.cpp
  framework/FeatureName.hpp
  framework/FeatureNameField.cpp
  framework/FeatureNameField.hpp)
