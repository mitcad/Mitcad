# SPDX-License-Identifier: MIT
# Repair Mesh, then Convert Mesh's Faceted solid at the same weld, on the
# reporter's design of MitCad Cloud report #2313 (mitcad#5980), found by its
# content id in cloud-2313/ under MITCAD_MITCAD_REPORTED, with the real
# kernel (mesh-repair-weld-reported-test.py): the imported mesh is closed,
# with walls thinner than the weld, and each of the design's three repairs
# keeps it closed (mitcad#6190); the first and the third, as saved and with
# the Largest Hole of 35.565 mm that filled every hole before, convert to a
# solid of the mesh's volume; no conversion finds an edge of more than two
# triangles (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.mesh_repair_weld_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/mesh-repair-weld-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/mesh-repair-weld-reported")
  set_tests_properties(cli.mesh_repair_weld_reported PROPERTIES TIMEOUT 1800
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "mesh repair weld reported: skipped")
endif()
