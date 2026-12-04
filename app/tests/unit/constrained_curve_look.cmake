# SPDX-License-Identifier: MIT
# The fully constrained curves' custom style (mitcad#3201): the settings'
# load and save and the widths, Qt Core and Gui only.
target_sources(test_app PRIVATE tests/constrained_curve_look.cpp view/ConstrainedCurveLook.cpp
               view/ConstrainedCurveLook.hpp)
