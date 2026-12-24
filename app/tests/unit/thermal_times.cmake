# SPDX-License-Identifier: MIT
# Thermal studies over time in the Simulate workspace (mitcad#6152): the
# times' units, a condition's table as text, from a CSV file and as an on
# and an off time, the results' lines, the probes' curves and table and the
# animation's times: plain Qt Core (SimulationResults.cpp comes with
# simulation_results.cmake, SimulationUnits.cpp with simulation_units.cmake,
# NoteTable.cpp with flow_study.cmake).
target_sources(test_app PRIVATE tests/thermal_times.cpp simulate/ThermalTimes.cpp simulate/ThermalTimes.hpp)
