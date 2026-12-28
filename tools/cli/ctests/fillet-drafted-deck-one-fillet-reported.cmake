# SPDX-License-Identifier: MIT
# All the slanted top's edges of a reported part (mitcad#6855, MitCad Cloud
# report 2265, the design found by its content id in cloud-2265/ under
# MITCAD_MITCAD_REPORTED) rounded by 6 mm in one Fillet after the rims, the
# concave edges listed first and then the convex ones first, with the real
# kernel (fillet-drafted-rims-reported-test.py --one-fillet): both chains,
# which end at the top's tip between the rims' roundings, built, the convex
# one first either way round, Fillet1 kept, Mirror1 rebuilt, one valid solid of
# the same volume (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fillet_drafted_deck_one_fillet_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-drafted-rims-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-drafted-deck-one-fillet-reported"
            --one-fillet)
  set_tests_properties(cli.fillet_drafted_deck_one_fillet_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "fillet drafted rims reported: skipped")
  if(WIN32)
    set_property(TEST cli.fillet_drafted_deck_one_fillet_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
