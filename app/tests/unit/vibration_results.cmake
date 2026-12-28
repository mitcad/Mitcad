# SPDX-License-Identifier: MIT
# A vibration study's answers (mitcad#6852): frequencies and modes in words,
# the numbers', the bodies' and the peaks' tables, the curves with their peaks
# named by mode, and the usual damping: plain Qt Core (SimulationResults.cpp
# comes with simulation_results.cmake, SimulationUnits.cpp with
# simulation_units.cmake, NoteChart.cpp with note_chart.cmake, NoteTable.cpp
# with flow_study.cmake).
target_sources(test_app PRIVATE tests/vibration_results.cpp simulate/VibrationResults.cpp
               simulate/VibrationResults.hpp)
