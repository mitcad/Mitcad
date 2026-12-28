# SPDX-License-Identifier: MIT
# The slanted top's edges of a reported part (mitcad#6797, MitCad Cloud
# report 2265, the design found by its content id in cloud-2265/ under
# MITCAD_MITCAD_REPORTED) rounded by 6 mm after the rims, its concave edges in
# one Fillet and its convex ones in the next, with the real kernel
# (fillet-drafted-rims-reported-test.py --concave-first): every Fillet built,
# Fillet1 kept, Mirror1 rebuilt, one valid solid of the volume the OCCT lab
# built. The other way round, the convex edges first, is the second Fillet of
# cli.fillet_drafted_rims_reported's `rim then deck` (skipped without the
# design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fillet_drafted_deck_concave_first_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-drafted-rims-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-drafted-deck-concave-first-reported"
            --concave-first)
  set_tests_properties(cli.fillet_drafted_deck_concave_first_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "fillet drafted rims reported: skipped")
  if(WIN32)
    set_property(TEST cli.fillet_drafted_deck_concave_first_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
