# SPDX-License-Identifier: MIT
# The program's own folder and the interface language chosen from it
# (mitcad#7064, GitHub mitcad/Mitcad#1994) in an AppImage's folder layout:
# after a start, after a start again in the same process (the graphics
# fallback's exec), through a link and by a relative path. A program of its
# own, as it starts itself again: it copies itself into the layout. Linux
# only, as the start again is.
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  add_executable(test_program_file tests/program_file.cpp framework/Language.cpp framework/Language.hpp
    framework/ProgramFile.hpp)
  target_include_directories(test_program_file PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}")
  # Where cmake/Translations.cmake compiles the catalogues.
  target_compile_definitions(test_program_file PRIVATE
    "MITCAD_TEST_CATALOGUES=\"${CMAKE_BINARY_DIR}/translations\"")
  target_link_libraries(test_program_file PRIVATE Qt6::Core mitcad_warnings)
  add_dependencies(test_program_file mitcad_translations)
  add_test(NAME app.program_file COMMAND test_program_file)
  set_tests_properties(app.program_file PROPERTIES TIMEOUT 60)
endif()
