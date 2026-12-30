# SPDX-License-Identifier: MIT
# Inspect › Wing Parameter's panel in a component without a wing
# (mitcad#7926), with the model's answers given in the test.
target_sources(test_app PRIVATE tests/wing_parameter.cpp
               commands/WingParameterCommand.cpp commands/WingParameterCommand.hpp
               commands/FeatureComponent.cpp commands/FeatureComponent.hpp
               framework/Command.cpp framework/Command.hpp)
