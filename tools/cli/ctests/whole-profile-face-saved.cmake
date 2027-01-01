# SPDX-License-Identifier: MIT
# An extrusion of the front of two walls and two bars, one face, that an older
# design names by the first of its pieces (W-847;
# whole-profile-face-saved-test.py, the design made there, with the real
# kernel): it raises the whole face, opened, and saved and opened again;
# another piece's name does not find it, nor the first one's where it can have
# been a face of its own (W-1010).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.whole_profile_face_saved
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/whole-profile-face-saved-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/whole-profile-face-saved")
  set_tests_properties(cli.whole_profile_face_saved PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.whole_profile_face_saved APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
