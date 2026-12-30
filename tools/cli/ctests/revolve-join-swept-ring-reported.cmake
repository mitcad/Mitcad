# SPDX-License-Identifier: MIT
# A ball joined into a ring swept along an ellipse, and the cuts, the
# pattern, the fillets, the chamfers and the joints built on it (mitcad#7741,
# MitCad Cloud report 2675), on the reporter's design found by its content id
# in cloud-2675/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (revolve-join-swept-ring-reported-test.py): opened four times, recomputed,
# saved and opened again, against what the version that saved it stored, and
# a copy opened as a later version's (skipped without the design). The
# timeout leaves room for the trace of a run that ends on a signal: 120 s
# with the booleans' steps, 420 s under valgrind and 120 s under gdb
# (crash_trace.py).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.revolve_join_swept_ring_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/revolve-join-swept-ring-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/revolve-join-swept-ring-reported")
  set_tests_properties(cli.revolve_join_swept_ring_reported PROPERTIES TIMEOUT 1200
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "revolve join swept ring reported: skipped")
  if(WIN32)
    set_property(TEST cli.revolve_join_swept_ring_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
