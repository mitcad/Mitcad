# SPDX-License-Identifier: MIT
# A fatigue study's answers (mitcad#6150): lives in words, the factors', the
# numbers' and the load cycles' tables, the S-N chart, and the results' field
# with a logarithmic legend: plain Qt Core (SimulationResults.cpp comes with
# simulation_results.cmake, SimulationUnits.cpp with simulation_units.cmake,
# NoteChart.cpp with note_chart.cmake, NoteTable.cpp with flow_study.cmake).
target_sources(test_app PRIVATE tests/fatigue_results.cpp simulate/FatigueResults.cpp simulate/FatigueResults.hpp)
