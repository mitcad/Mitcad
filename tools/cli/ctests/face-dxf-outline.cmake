# SPDX-License-Identifier: MIT
# Export Face as DXF's Outline through OCCT (mitcad#5281, GitHub
# mitcad/Mitcad#1569, face-dxf-outline-test.py): the reported cube's and
# block's corner triangles, tilted to every axis, written alone (This face
# only) as one closed triangle on CUT_OUTER from the origin, also in
# inches and through a turned occurrence; along the same faces the body's
# silhouette (Body along the face). A side parallel to z alone and along
# it, and a ring's top alone with its hole on CUT_INNER.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.face_dxf_outline
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/face-dxf-outline-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/face-dxf-outline")
  set_tests_properties(cli.face_dxf_outline PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.face_dxf_outline APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
