# SPDX-License-Identifier: MIT
# An airfoil's profile rows (mitcad#6184), for one profile and for a root
# and a tip in the same panel: a designation set into the values, the
# formulas it keeps named and replaced, the definition's `profile` and
# `trailing_edge`, a stored airfoil loaded back in percent, and a profile
# from a file (mitcad#6186).
target_sources(test_app PRIVATE tests/airfoil_inputs.cpp commands/AirfoilInputs.cpp commands/AirfoilInputs.hpp
               commands/AirfoilFamilies.cpp commands/AirfoilFamilies.hpp
               framework/Command.cpp framework/Command.hpp framework/ModelMessages.cpp framework/ModelMessages.hpp
               framework/ModelMessageTemplates.cpp)
