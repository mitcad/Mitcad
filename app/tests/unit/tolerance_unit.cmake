# SPDX-License-Identifier: MIT
# A drawing dimension's tolerance in the sheet's length unit (mitcad#3420):
# the fields of each unit, ±0.005 in stored as 0.127 mm and shown again as
# 0.005 in, unequal deviations both ways, values kept when only opened;
# plain Qt Core.
target_sources(test_app PRIVATE tests/tolerance_unit.cpp view/ToleranceUnit.cpp view/ToleranceUnit.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp)
