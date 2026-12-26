# SPDX-License-Identifier: MIT
# The Interference panel's result (mitcad#6392): the rows of the pairs that
# overlap and the warning that names the pairs whose overlap could not be
# computed, with their bodies as places. Qt Core and OCCT shapes.
target_sources(test_app PRIVATE tests/interference_result.cpp commands/InterferenceResult.cpp
               commands/InterferenceResult.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp framework/ModelMessages.cpp
               framework/ModelMessages.hpp framework/ModelMessageTemplates.cpp)
