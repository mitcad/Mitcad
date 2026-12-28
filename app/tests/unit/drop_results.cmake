# SPDX-License-Identifier: MIT
# A drop study's answers (mitcad#7011): the speed of an impact, a solve's time
# and progress in words, the verdict, the numbers', the bodies' and the
# energies' tables and the charts over time: plain Qt Core (FlowStudy.cpp and
# NoteTable.cpp come with flow_study.cmake, SimulationUnits.cpp with
# simulation_units.cmake, NoteChart.cpp with note_chart.cmake).
target_sources(test_app PRIVATE tests/drop_results.cpp simulate/DropResults.cpp simulate/DropResults.hpp)
