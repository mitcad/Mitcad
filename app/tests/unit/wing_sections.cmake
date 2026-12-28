# SPDX-License-Identifier: MIT
# The Wing panel's rows and its definition (mitcad#7196): a wing of one panel
# in its old fields, one of several sections, both loaded back, and the
# section edits with the model's answers given in the test.
target_sources(test_app PRIVATE tests/wing_sections.cpp commands/WingSections.cpp commands/WingSections.hpp
               commands/OperationFields.cpp commands/OperationFields.hpp
               commands/AirfoilInputs.cpp commands/AirfoilInputs.hpp
               commands/AirfoilFamilies.cpp commands/AirfoilFamilies.hpp
               framework/EditedRows.cpp framework/EditedRows.hpp
               framework/ParameterEdits.cpp framework/ParameterEdits.hpp
               framework/Command.cpp framework/Command.hpp framework/ModelMessages.cpp framework/ModelMessages.hpp
               framework/ModelMessageTemplates.cpp framework/LengthUnits.cpp framework/LengthUnits.hpp)
