# SPDX-License-Identifier: MIT
# The fastener library of every size (mitcad#900,
# library-every-size-test.cmake): made by the generator, checked, fetched
# and searched; its smallest and largest rows, the inch fasteners
# (mitcad#3195), the set screws (mitcad#6003) and the rivet nuts (mitcad#4346)
# inserted and seated by their mount frames, the strength classes'
# materials (mitcad#6242), and the option choosers' answer for 4800 rows
# within its time. Needs git and Python. (A small library's versions,
# updates and copies are cli.library.)
find_package(Python3 COMPONENTS Interpreter QUIET)
find_package(Git QUIET)
if(Python3_Interpreter_FOUND AND GIT_EXECUTABLE)
  add_test(NAME cli.library_every_size
    COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DPYTHON=${Python3_EXECUTABLE}"
            "-DGENERATOR=${PROJECT_SOURCE_DIR}/tools/libraries/make-fastener-library.py"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/library-every-size"
            "-DMADE=${CMAKE_CURRENT_BINARY_DIR}/library-every-size-made.tar"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/library-every-size-test.cmake")
  if(WIN32)
    set_property(TEST cli.library_every_size APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
  # Modeled Threads in that library (mitcad#7715,
  # library-every-size-threads-test.py): for every component with rows and a
  # cosmetic thread the smallest, a middle and the largest row placed with
  # the choice on, no thread left cosmetic. The library comes as an archive.
  set_tests_properties(cli.library_every_size PROPERTIES FIXTURES_SETUP cli_library_every_size)
  add_test(NAME cli.library_every_size_threads
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/library-every-size-threads-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --library "${CMAKE_CURRENT_BINARY_DIR}/library-every-size-made.tar"
            --work "${CMAKE_CURRENT_BINARY_DIR}/library-every-size-threads" --jobs 4)
  set_tests_properties(cli.library_every_size_threads PROPERTIES FIXTURES_REQUIRED cli_library_every_size
    TIMEOUT 100 PROCESSORS 4 ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.library_every_size_threads APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
