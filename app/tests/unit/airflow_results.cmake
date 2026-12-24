# SPDX-License-Identifier: MIT
# An airflow study without a window (mitcad#6076): the streamlines and the
# vortices read, the moving dots, the wind's directions and arrow, a probe
# off a body, and the estimate, progress and end in words: plain Qt Core
# (simulate/FlowStudy.cpp comes with flow_study.cmake, FlowScene.cpp with
# simulation_results.cmake, SimulationUnits.cpp with simulation_units.cmake).
target_sources(test_app PRIVATE tests/airflow_results.cpp simulate/AirflowResults.cpp simulate/AirflowResults.hpp)
