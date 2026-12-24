# SPDX-License-Identifier: MIT
# The material a study uses for each body (mitcad#5925): the
# simulation_studies query's body_materials, the body's own without an
# override, an override marked as the study's own with the body's own
# material unchanged, and the body's own again once the override is removed.
add_test(NAME cli.simulation_study_materials
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_study_materials.json")
