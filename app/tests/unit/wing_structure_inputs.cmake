# SPDX-License-Identifier: MIT
# The Wing Structure panel without its command (mitcad#7196): its definition
# made and loaded back, the ribs' keys and body numbers, the rows' actions,
# and what the views and the marks show.
target_sources(test_app PRIVATE tests/wing_structure_inputs.cpp
               commands/WingStructureInputs.cpp commands/WingStructureInputs.hpp
               commands/WingStructureDefinition.cpp commands/WingStructureKeys.hpp
               commands/WingStructureParts.cpp commands/WingStructureParts.hpp
               commands/WingStructurePartsDefinition.cpp commands/WingStructureRows.hpp
               commands/AirfoilInputs.cpp commands/AirfoilInputs.hpp
               commands/AirfoilFamilies.cpp commands/AirfoilFamilies.hpp
               framework/EditedRows.cpp framework/EditedRows.hpp
               framework/NoticePlaces.cpp framework/NoticePlaces.hpp
               framework/ParameterEdits.cpp framework/ParameterEdits.hpp
               framework/Command.cpp framework/Command.hpp framework/ModelMessages.cpp framework/ModelMessages.hpp
               framework/ModelMessageTemplates.cpp)
