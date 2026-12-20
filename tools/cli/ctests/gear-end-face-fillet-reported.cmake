# SPDX-License-Identifier: MIT
# Fillet on both end faces of the reporter's gear design of MitCad Cloud
# report #2086 (mitcad#5580, after port patch 5452 of mitcad#5452), found by
# its content id in cloud-2086/ under MITCAD_MITCAD_REPORTED, with the real
# kernel (gear-end-face-fillet-reported-test.py): the saved Fillet2 on the
# pinion's start face (1 mm, 119 edges) builds ok and valid; the other end
# face rounded the same way (every edge, 1 mm, Constant, Tangent Chain on)
# builds ok and valid and takes the same volume, the sector cut running
# through the whole width. The kernel time limit is 120 s, as in
# cli.gear_end_face_fillet (before patch 5452 the second face reached the
# kernel's 300 s limit; with 5452 alone it failed in the OCCT lab's rebuild
# of the pinion, one tooth tip's rounding not cut where its corner curves
# meet, port patch 5580). Each run prints its time (skipped without the
# design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.gear_end_face_fillet_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/gear-end-face-fillet-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/gear-end-face-fillet-reported")
  set_tests_properties(cli.gear_end_face_fillet_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;MITCAD_KERNEL_TIME_LIMIT=120"
    SKIP_REGULAR_EXPRESSION "gear end face fillet reported: skipped")
  if(WIN32)
    set_property(TEST cli.gear_end_face_fillet_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
