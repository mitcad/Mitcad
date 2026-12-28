# SPDX-License-Identifier: MIT
# Manufacturing Check's words and tables (mitcad#7292): a component's result,
# its findings by kind, the limits' defaults and their sources, an answer
# that fills component by component. Qt Core (the link of a finding is
# commands/CheckGeometry.cpp's, in test_app already).
target_sources(test_app PRIVATE tests/manufacturing_check.cpp commands/ManufacturingCheck.cpp
               commands/ManufacturingCheck.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp framework/ModelMessages.cpp
               framework/ModelMessages.hpp framework/ModelMessageTemplates.cpp)
