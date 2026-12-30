# SPDX-License-Identifier: MIT
# A ring wrapped twice, repeated and cut (mitcad#5829, MitCad Cloud report
# 2267), with the real kernel: tests/wrap_ring_cut.json makes a small design
# with the reported one's last steps (a holed tile wrapped, repeated and
# joined into a ring, the ring bent again round z, eight of it round z, a
# round cut through them all), each ring of the volume and in the place that
# integration gives; wrap_ring_cut_reopened.json opens it again and
# recomputes it. It runs on every platform: the reported design itself
# (twice-wrapped-ring-reported.cmake) is on the Linux machines alone.
set(mitcad_wrap_ring_cut "${CMAKE_CURRENT_BINARY_DIR}/wrap_ring_cut")
file(MAKE_DIRECTORY "${mitcad_wrap_ring_cut}")
add_test(NAME cli.wrap_ring_cut
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/wrap_ring_cut.json"
          --save "${mitcad_wrap_ring_cut}/ring.mitcad")
set_tests_properties(cli.wrap_ring_cut PROPERTIES
  FIXTURES_SETUP cli_wrap_ring_cut TIMEOUT 600)
add_test(NAME cli.wrap_ring_cut_reopened
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/wrap_ring_cut_reopened.json"
          --open "${mitcad_wrap_ring_cut}/ring.mitcad")
set_tests_properties(cli.wrap_ring_cut_reopened PROPERTIES
  FIXTURES_REQUIRED cli_wrap_ring_cut TIMEOUT 600)
if(WIN32)
  foreach(mitcad_wrap_ring_cut_test wrap_ring_cut wrap_ring_cut_reopened)
    set_property(TEST cli.${mitcad_wrap_ring_cut_test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endforeach()
endif()
