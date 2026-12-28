# SPDX-License-Identifier: MIT
# The twice-wrapped ring of MitCad Cloud reports 2249 and 2267 (mitcad#5803,
# mitcad#5829), on the design found by its content id in cloud-2249/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (wrap-ring-pattern-reopen-reported-test.py): Body8 bent again round the z
# axis from one of its flat faces, one valid solid with its faces' names, of
# the volume the bend's stretch gives, the earlier features as they were;
# patterned 63 times round z as new bodies, saved and opened again; no new
# feature error, the copies as large as the bent ring and in their places,
# the same after reopening; each run's stages by feature printed from
# MITCAD_LOG_TIMING, the bend's "space map:" lines too; the join of the
# eleven wrapped tiles makes its exact union once and no fuzzy one it
# refuses, Body8 as it was (mitcad#6112; skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.wrap_ring_pattern_reopen_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wrap-ring-pattern-reopen-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/wrap-ring-pattern-reopen-reported")
  set_tests_properties(cli.wrap_ring_pattern_reopen_reported PROPERTIES TIMEOUT 1800
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "wrap ring pattern reopen reported: skipped")
  if(WIN32)
    set_property(TEST cli.wrap_ring_pattern_reopen_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
