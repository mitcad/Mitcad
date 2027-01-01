# SPDX-License-Identifier: MIT
# The flow studies' shared logic (mitcad#6074, mitcad#6123): the numbers'
# names, units and ranges, kept results and a range's steps as a table and a
# chart, a range's time in words, what the view draws beside the bodies, and an
# external flow's streamline look and charts (mitcad#8145):
# plain Qt Core (FlowScene.cpp and PathCurve.cpp come with simulation_results.cmake,
# NoteChart.cpp with note_chart.cmake, SimulationUnits.cpp with
# simulation_units.cmake).
target_sources(test_app PRIVATE tests/flow_study.cpp simulate/FlowStudy.cpp simulate/FlowStudy.hpp
               simulate/AirflowCurves.cpp simulate/AirflowCurves.hpp
               framework/NoteTable.cpp framework/NoteTable.hpp)
