# SPDX-License-Identifier: MIT
# How often the sections of stored designs meet a pair of faces OCCT could
# not intersect, and that no section that is right is refused for it
# (mitcad#6330, follow-up of mitcad#6115; test_stored_sections.cpp and
# stored-sections-test.py say how): the bodies stored in the designs of
# MITCAD_F3D_CORPUS, and the bodies of the reported designs of
# MITCAD_MITCAD_REPORTED in four parts. Each prints its count, the designs by
# their content ids, and is skipped without its folder. The measure itself
# is checked on a box and a ball.
target_sources(test_core_bridge PRIVATE tests/test_stored_sections.cpp tests/stored_body.hpp)
target_link_libraries(test_core_bridge PRIVATE TKG3d TKGeomBase TKBRep TKTopAlgo TKPrim TKBO TKMesh)
add_test(NAME core.sections_judged COMMAND test_core_bridge stored_sections self-test)
set_tests_properties(core.sections_judged PROPERTIES TIMEOUT 120)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME f3d.corpus_sections
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tests/stored-sections-test.py"
            --test "$<TARGET_FILE:test_core_bridge>" --designs f3d
            --work "${CMAKE_CURRENT_BINARY_DIR}/stored-sections/f3d")
  set(mitcad_section_tests f3d.corpus_sections)
  foreach(part RANGE 1 4)
    add_test(NAME core.sections_reported.${part}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tests/stored-sections-test.py"
              --test "$<TARGET_FILE:test_core_bridge>" --designs reported --part ${part} --parts 4
              --work "${CMAKE_CURRENT_BINARY_DIR}/stored-sections/reported-${part}")
    list(APPEND mitcad_section_tests core.sections_reported.${part})
  endforeach()
  set_tests_properties(${mitcad_section_tests} PROPERTIES TIMEOUT 300 PROCESSORS 4
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;MITCAD_TEST_PEAK=3G"
    SKIP_REGULAR_EXPRESSION "stored sections: skipped")
endif()
