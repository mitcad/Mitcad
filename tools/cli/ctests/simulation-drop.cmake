# SPDX-License-Identifier: MIT
# Drop studies (mitcad#6432) on the real kernel: a plastic case dropped from a
# meter on its corner, which yields there, jumps off again and keeps its
# energy; the same case calculated as elastic, whose stress passes its
# material's strength; and a steel ball on its lid
# (tests/simulation_drop.json).
if(BUILD_TESTING)
  add_test(NAME cli.simulation_drop
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_drop.json")
endif()
