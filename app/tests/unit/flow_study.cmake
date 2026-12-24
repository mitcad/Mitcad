# SPDX-License-Identifier: MIT
# The flow studies' shared logic (mitcad#6074, mitcad#6123): the numbers'
# names, units and ranges, kept results and a range's steps as a table and a
# chart, a range's time in words, and what the view draws beside the bodies:
# plain Qt Core (FlowScene.cpp comes with simulation_results.cmake,
# NoteChart.cpp with note_chart.cmake, SimulationUnits.cpp with
# simulation_units.cmake).
target_sources(test_app PRIVATE tests/flow_study.cpp simulate/FlowStudy.cpp simulate/FlowStudy.hpp
               framework/NoteTable.cpp framework/NoteTable.hpp)
