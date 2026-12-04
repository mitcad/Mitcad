# SPDX-License-Identifier: MIT
# The Program Units a new CAM setup starts with (mitcad#3314): plain Qt
# Core, a header of its own.
target_sources(test_app PRIVATE tests/cam_program_units.cpp cam/CamProgramUnits.hpp)
