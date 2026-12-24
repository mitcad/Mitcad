# SPDX-License-Identifier: MIT
# A strength study's load cases and a case's reactions (mitcad#6149): a new
# load joined to every case or one, a case's loads in one line, and the
# reactions beside the loads as a table in metric and inch units: plain Qt
# Core (NoteTable.cpp comes with flow_study.cmake, SimulationUnits.cpp with
# simulation_units.cmake).
target_sources(test_app PRIVATE tests/load_cases.cpp simulate/LoadCases.cpp simulate/LoadCases.hpp)
