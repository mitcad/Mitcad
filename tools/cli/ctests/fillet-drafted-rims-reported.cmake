# SPDX-License-Identifier: MIT
# 6 mm roundings of the drafted rims of a reported part (mitcad#5830, MitCad
# Cloud report 2265), the design found by its content id in cloud-2265/
# under MITCAD_MITCAD_REPORTED, with the real kernel
# (fillet-drafted-rims-reported-test.py): the rims where the pocket's and
# the boss's drafted walls meet the revolved top and the boss's slanted top
# rounded by 6 mm together in Fillet2, each chain alone and one after the
# other in both orders; every fillet built (the slanted top's chain in a
# Fillet of its own too, where the pocket wall above it narrows to nothing,
# mitcad#5873, its volume checked), only the second Fillet of each order
# built or refused in words, Fillet1 kept, Mirror1 rebuilt, one valid
# solid. Each case's words are printed first and each fillet's
# input and kernel builds written for the OCCT lab into the work folder's
# dump-<case>, the deck cases' dressup trace into <case>-trace.txt
# (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.fillet_drafted_rims_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/fillet-drafted-rims-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/fillet-drafted-rims-reported")
  set_tests_properties(cli.fillet_drafted_rims_reported PROPERTIES TIMEOUT 1800
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "fillet drafted rims reported: skipped")
  if(WIN32)
    set_property(TEST cli.fillet_drafted_rims_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
