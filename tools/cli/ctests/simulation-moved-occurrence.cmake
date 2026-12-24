# SPDX-License-Identifier: MIT
# Simulation studies of bodies in moved occurrences (mitcad#3883): a bolt
# body with a modelled thread in an occurrence moved away from its
# component's origin is found as a bolt through two plates of the root,
# its section on the moved axis; a cantilever in a moved occurrence is
# meshed and solved where the occurrence places it (a probe there is in
# the mesh, the same point in the component's own coordinates outside),
# and moving the occurrence makes the results out of date.
add_test(NAME cli.simulation_moved_occurrence
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_moved_occurrence.json")
