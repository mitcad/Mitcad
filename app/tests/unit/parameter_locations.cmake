# SPDX-License-Identifier: MIT
# Edit Parameters grouped by model location or by parameter name
# (mitcad#3255): the model's answer read into paths, both views' headings,
# labels and order, and the choice kept per design (Qt Core; the uses'
# words are Where Used's).
target_sources(test_app PRIVATE tests/parameter_locations.cpp
               browser/ParameterLocations.cpp browser/ParameterLocations.hpp
               browser/ParameterSort.cpp browser/ParameterSort.hpp
               framework/WhereUsedDialog.cpp framework/WhereUsedDialog.hpp
               framework/ModelMessages.cpp framework/ModelMessages.hpp
               framework/ModelMessageTemplates.cpp framework/Dialogs.cpp)
