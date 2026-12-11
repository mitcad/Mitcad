# SPDX-License-Identifier: MIT
# Export Face as DXF of a ring's top face through OCCT (mitcad#4263, GitHub
# mitcad/Mitcad#1478, face-dxf-ring-test.py): two circles of 100 and 90 mm
# on one centre, the ring between them extruded; its top written with the
# 100 mm circle on CUT_OUTER and the 90 mm one on CUT_INNER, 100 x 100 from
# the origin, in a live document after the disc was extruded first, with
# and without the design's units, in a moved occurrence with and without
# its occurrence, read again, and by mitcad-cli pack; a cut sheet of both
# rings keeps each outer circle with its inner one.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.face_dxf_ring
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/face-dxf-ring-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/face-dxf-ring")
  set_tests_properties(cli.face_dxf_ring PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
