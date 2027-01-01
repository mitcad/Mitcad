# SPDX-License-Identifier: MIT
# Airflow studies (mitcad#6076): a round bar on the real kernel in a slow
# wind on 10 cells, estimated, solved on the CPU, its drag, its pressure,
# a plane through the air, streamlines and vortices, the pressure around a
# section and along paths (mitcad#8145), and what is refused
# (tests/simulation_airflow.json). --timings prints each step's time: nearly
# all of the test is the one solve (mitcad#6540).
if(BUILD_TESTING)
  add_test(NAME cli.simulation_airflow
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_airflow.json" --timings)
  # A whole study in three dimensions whose flow sheds (mitcad#7318): a bar
  # five times as long as wide with free ends, solved as the app solves it,
  # and how often its wake sheds (tests/simulation_airflow_sheds.json). By the
  # cells it steps and the pace of the test above, 35 s after 60 lengths of the
  # wind's travel and 55 s after the longest solve's 90, on one core.
  add_test(NAME cli.simulation_airflow_sheds
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_airflow_sheds.json" --timings)
endif()
