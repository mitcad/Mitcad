# SPDX-License-Identifier: MIT
# The slanted top's chain of a reported part (mitcad#5873, MitCad Cloud
# report 2265, the design found by its content id in cloud-2265/ under
# MITCAD_MITCAD_REPORTED) rounded by 6 mm in a Fillet of its own after
# Fillet2, with the real kernel (fillet-drafted-rims-reported-test.py
# --deck-alone): built, Fillet1 kept, Mirror1 rebuilt, one valid solid of
# the exact volume. The pocket wall beside the chain narrows to nothing
# where the top crosses the revolved top, and the chain goes on straight
# past it along the boss's wall, turning from concave to convex there (port
# patch 5873 ends both roundings on one flat at that vertex). The narrow case of
# cli.fillet_drafted_rims_reported (one rounding run, 20 to 65 s); its
# dressup trace is written into the work folder and, where it fails, the
# deck fillet's traced steps printed (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fillet_drafted_deck_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-drafted-rims-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-drafted-deck-reported"
            --deck-alone)
  set_tests_properties(cli.fillet_drafted_deck_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "fillet drafted rims reported: skipped")
  if(WIN32)
    set_property(TEST cli.fillet_drafted_deck_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
