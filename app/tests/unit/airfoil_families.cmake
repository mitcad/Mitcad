# SPDX-License-Identifier: MIT
# The NACA families in an airfoil's profile rows (mitcad#6187): each one's
# rows, a change of family with the formulas it keeps, leaves out and gets
# back, a designation that chooses the family, and a stored profile loaded.
target_sources(test_app PRIVATE tests/airfoil_families.cpp commands/AirfoilFamilies.cpp commands/AirfoilFamilies.hpp
               commands/AirfoilInputs.cpp commands/AirfoilInputs.hpp framework/Command.cpp framework/Command.hpp
               framework/ModelMessages.cpp framework/ModelMessages.hpp framework/ModelMessageTemplates.cpp)
