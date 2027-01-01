# SPDX-License-Identifier: MIT
# The twice-wrapped ring of MitCad Cloud report 2267 as it was sent
# (mitcad#5829), the design found by its content id in cloud-2259/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (twice-wrapped-ring-reported-test.py): 32 features, the second wrap
# patterned 63 times round z and a 19 mm cut both ways inside a circle.
# cli.twice_wrapped_ring_reported.open: opened no feature in error (each one
# listed otherwise, the first first), 63 rings as large as each other in their
# places; it leaves the design saved, its results in a result store and the
# rings for the two others (a fixture). .recompute: opened with that store,
# after Recompute All the same rings, of the volume that the ring before the
# second wrap gives; .reopen: the saved file opened again, the same rings. The
# times by stage and feature printed (skipped without the design). Each
# evaluates the whole design once (mitcad#8151). .join needs none of them: the
# design up to F57, whose join of two tiles and a thin block has every edge on
# two faces (port patch 8073). `.open` is labelled node-only
# as other heavy setups are (fixture-setups-on-nodes.cmake).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(part open recompute reopen join)
    set(name cli.twice_wrapped_ring_reported.${part})
    add_test(NAME ${name}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/twice-wrapped-ring-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/twice-wrapped-ring-reported"
              --part ${part})
    set_tests_properties(${name} PROPERTIES TIMEOUT 1500
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "twice wrapped ring reported: skipped")
    if(part STREQUAL "open")
      set_tests_properties(${name} PROPERTIES
        FIXTURES_SETUP cli_twice_wrapped_ring_reported LABELS node-only)
    elseif(NOT part STREQUAL "join")
      set_tests_properties(${name} PROPERTIES FIXTURES_REQUIRED cli_twice_wrapped_ring_reported)
    endif()
    if(WIN32)
      set_property(TEST ${name} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
  endforeach()
endif()
