# SPDX-License-Identifier: MIT
# The machine's table (FX1): the cam_table query's table as a solid with
# its holes' rings, and Edit Machine's Table page read back.
target_sources(test_app PRIVATE tests/cam_table.cpp cam/CamTable.cpp cam/CamTable.hpp
  cam/CamMachineTable.cpp cam/CamMachineTable.hpp cam/CamMachinesShared.cpp cam/CamMachinesShared.hpp
  framework/LengthUnits.cpp framework/LengthUnits.hpp)
