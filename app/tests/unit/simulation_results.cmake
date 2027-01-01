# SPDX-License-Identifier: MIT
# The Simulate workspace's results (mitcad#1335): the simulation_field answer read,
# the color scale and the log line, and a result's chart along a path
# (mitcad#8145): plain Qt Core (NoteChart.cpp comes with note_chart.cmake,
# SimulationUnits.cpp with simulation_units.cmake).
target_sources(test_app PRIVATE tests/simulation_results.cpp simulate/SimulationResults.cpp
               simulate/SimulationResults.hpp simulate/InfillResults.cpp simulate/InfillResults.hpp
               simulate/FlowScene.cpp simulate/FlowScene.hpp simulate/ExperimentalNotice.cpp
               simulate/ExperimentalNotice.hpp simulate/ResultsRangeNote.cpp simulate/ResultsRangeNote.hpp
               simulate/PathCurve.cpp simulate/PathCurve.hpp)
