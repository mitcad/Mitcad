# SPDX-License-Identifier: MIT
# A second Wrap Body of a ring an earlier wrap made (mitcad#5803, MitCad
# Cloud report 2249), the design found by its content id in cloud-2249/
# under MITCAD_MITCAD_REPORTED, with the real kernel
# (wrap-body-again-reported-test.py): Body8, a joined circular pattern of
# a wrapped tile, bent again round the z axis from one of its flat faces.
# cli.wrap_body_again_reported previews and adds it: one valid solid with
# its faces' names, of the volume the bend's stretch gives, the earlier
# features as they were. cli.wrap_body_again_recompute_reported (mitcad#6594,
# twice a day: tools/test-categories.tsv): the same after Recompute All. The
# reopening is cli.wrap_ring_pattern_reopen_reported's. The bend's "space
# map:" lines printed (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(part wrap recompute)
    if(part STREQUAL "wrap")
      set(name cli.wrap_body_again_reported)
      set(folder wrap-body-again-reported)
    else()
      set(name cli.wrap_body_again_recompute_reported)
      set(folder wrap-body-again-recompute-reported)
    endif()
    add_test(NAME ${name}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wrap-body-again-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/${folder}"
              --part ${part})
    set_tests_properties(${name} PROPERTIES TIMEOUT 1500
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "wrap body again reported: skipped")
    if(WIN32)
      set_property(TEST ${name} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
  endforeach()
endif()
