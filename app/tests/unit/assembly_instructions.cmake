# SPDX-License-Identifier: MIT
# Create Drawing's kind Assembly Instructions and a base view's Step
# (mitcad#7285): what is kept, the command and the choices. Plain Qt Core;
# the drawing tools' sources come with drawing_tools.cmake.
target_sources(test_app PRIVATE tests/assembly_instructions.cpp drawings/AssemblyInstructions.cpp
                                drawings/AssemblyInstructions.hpp)
