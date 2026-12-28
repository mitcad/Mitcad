# SPDX-License-Identifier: MIT
# The Tolerance Stack panel's result (mitcad#7237): the rows, the arrows and
# the warnings of the model's answers, and the tables as CSV. Qt Core and
# OCCT edges.
target_sources(test_app PRIVATE tests/tolerance_stack.cpp commands/ToleranceStackResult.cpp
               commands/ToleranceStackResult.hpp view/MeasurementWire.cpp view/MeasurementWire.hpp
               build/ListTables.cpp build/ListTables.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp framework/ModelMessages.cpp
               framework/ModelMessages.hpp framework/ModelMessageTemplates.cpp)
target_link_libraries(test_app PRIVATE TKTopAlgo TKBRep)
