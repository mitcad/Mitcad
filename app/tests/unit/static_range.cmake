# SPDX-License-Identifier: MIT
# A static study's range over angles and sizes as a table and a chart
# (mitcad#8144): plain Qt Core (simulate/FlowStudy.cpp and NoteTable.cpp come
# with flow_study.cmake, SimulationUnits.cpp with simulation_units.cmake,
# NoteChart.cpp with note_chart.cmake).
target_sources(test_app PRIVATE tests/static_range.cpp framework/LengthUnits.cpp framework/LengthUnits.hpp)
