# SPDX-License-Identifier: MIT
# Sketch text finds fonts installed for the current user only on Windows
# (mitcad#3514, follow-up of mitcad#3488): two of the model's test fonts
# installed in the current user's font list for the test's own run, one in a
# folder named outside the system's code page, checked in a child process.
# Beside it the bundled font asked for a letter it lacks (OCCT's fallback
# face). Compiled everywhere, ctests on Windows only.
target_sources(test_geometry_base PRIVATE tests/test_user_fonts_windows.cpp)
set_property(SOURCE tests/test_user_fonts_windows.cpp APPEND PROPERTY COMPILE_DEFINITIONS
             "MITCAD_TEST_FONT_DIR=\"${PROJECT_SOURCE_DIR}/core/model/data/fonts\"")
if(WIN32)
  target_link_libraries(test_geometry_base PRIVATE advapi32)
  add_test(NAME geometry.user_fonts_windows COMMAND test_geometry_base user_fonts_windows)
  add_test(NAME geometry.text_bundled_missing_letter COMMAND test_geometry_base user_fonts_windows --bundled-letter)
endif()
