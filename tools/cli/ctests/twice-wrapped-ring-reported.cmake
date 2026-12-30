# SPDX-License-Identifier: MIT
# The twice-wrapped ring of MitCad Cloud report 2267 as it was sent
# (mitcad#5829), the design found by its content id in cloud-2259/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (twice-wrapped-ring-reported-test.py): 32 features, the second wrap
# patterned 63 times round z and a 19 mm cut both ways inside a circle.
# cli.twice_wrapped_ring_reported.open: opened and after Recompute All no
# feature in error (each one listed otherwise, the first first), 63 rings as
# large as each other in their places, of the volume that the ring before the
# second wrap gives; .reopen: saved and opened again, the same rings. The
# times by stage and feature printed (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(part open reopen)
    set(name cli.twice_wrapped_ring_reported.${part})
    add_test(NAME ${name}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/twice-wrapped-ring-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/twice-wrapped-ring-reported-${part}"
              --part ${part})
    set_tests_properties(${name} PROPERTIES TIMEOUT 1500
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "twice wrapped ring reported: skipped")
    if(WIN32)
      set_property(TEST ${name} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
  endforeach()
endif()
