# SPDX-License-Identifier: MIT
# Combine Join on two sections of a wrapped ring (mitcad#5744, mitcad#5793,
# mitcad#5916, MitCad Cloud report 2223), the design found by its content id
# in cloud-2223/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (combine-wrapped-ring-sections-reported-test.py): the first union of the
# design's chain (the seed and the copy beside it) and the reported pair of
# neighbouring sections joined in both orders, each into one valid solid
# holding both, with no invalid finding the copies do not have themselves
# but the copies' contact with each other's band across each seam's overlap
# (exactly 4 non-manifold edges at every seam: 2 of the overlap's width
# along the band's top and bottom edges, 2 of 0.0011 mm at the crossing
# pipe's feet; no opening; port patch 5793), the same after reopening and
# after a recompute (the shared union's trace and its shapes kept; skipped
# without the design). In seven parts (mitcad#5868: the whole took 380-516 s;
# mitcad#5936): `.store-Body1` and `.store-Body16-Body22`, which fill the
# result store the pair's openings take the design's own results from, each
# with some of the design's combines (side by side: before, the copies'
# opening evaluated all five combines for the store, 150 s of a 198 s run);
# `.sections`, the copies and the first union, from a copy of the design
# without its combines; the pair's two orders, which need the others
# (fixtures; the accepted join takes the preview's result, mitcad#5906); and
# each order's Recompute All, which evaluates the design's combines again
# and needs the store only (mitcad#6055: twice a day,
# tools/test-categories.tsv).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(part store-Body1 store-Body16-Body22 sections join-Body1-Body16 join-Body16-Body1
          recompute-Body1-Body16 recompute-Body16-Body1)
    add_test(NAME cli.combine_wrapped_ring_sections_reported.${part}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/combine-wrapped-ring-sections-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/combine-wrapped-ring-sections-reported"
              --part ${part})
    set_tests_properties(cli.combine_wrapped_ring_sections_reported.${part} PROPERTIES TIMEOUT 2400
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "combine wrapped ring sections reported: skipped")
    if(part MATCHES "^store-")
      set_tests_properties(cli.combine_wrapped_ring_sections_reported.${part} PROPERTIES
        FIXTURES_SETUP cli_combine_wrapped_ring_store)
    elseif(part STREQUAL "sections")
      set_tests_properties(cli.combine_wrapped_ring_sections_reported.${part} PROPERTIES
        FIXTURES_SETUP cli_combine_wrapped_ring_sections)
    elseif(part MATCHES "^recompute-")
      set_tests_properties(cli.combine_wrapped_ring_sections_reported.${part} PROPERTIES
        FIXTURES_REQUIRED cli_combine_wrapped_ring_store)
    else()
      set_tests_properties(cli.combine_wrapped_ring_sections_reported.${part} PROPERTIES
        FIXTURES_REQUIRED "cli_combine_wrapped_ring_sections;cli_combine_wrapped_ring_store")
    endif()
    if(WIN32)
      set_property(TEST cli.combine_wrapped_ring_sections_reported.${part} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
  endforeach()
endif()
