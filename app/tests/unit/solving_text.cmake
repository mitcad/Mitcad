# SPDX-License-Identifier: MIT
# The status line of a running solve (mitcad#6951, simulate/SolvingText.hpp
# and the loops' own lines): plain Qt Core (NonlinearSteps.cpp comes with
# nonlinear_steps.cmake, InfillResults.cpp with simulation_results.cmake,
# AirflowResults.cpp with airflow_results.cmake, FlowStudy.cpp with
# flow_study.cmake, SimulationUnits.cpp with simulation_units.cmake).
target_sources(test_app PRIVATE tests/solving_text.cpp simulate/SolvingText.cpp simulate/SolvingText.hpp)
