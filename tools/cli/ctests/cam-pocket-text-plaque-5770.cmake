# SPDX-License-Identifier: MIT
# A Pocket round raised text on a recessed plaque, the text MitCad's own in
# the default font (mitcad#5770, the follow-up of mitcad#5747), with the
# real kernel (cam-pocket-text-plaque-test.py): the y's outline read stage
# by stage (the font file's one contour, the sketch's one region, the
# floor's one closed loop of edges on the font's outline, one CAM outline),
# three Pockets of the floor (1, 2 mm with Order by Depth and 3 mm end
# mills) clear of every letter as the font draws it and over the floor's
# round opening (mitcad#7120), the posted program
# the preview's, Simulate without gouges with the letters uncut and the
# reachable floor cut, the post with the gate on written, and a Pocket of
# the o's counter with a 6 mm end mill refused with no program issued.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.cam_pocket_text_plaque_5770
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/cam-pocket-text-plaque-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --font "${PROJECT_SOURCE_DIR}/third_party/fonts/droid-sans/DroidSans.ttf"
            --work "${CMAKE_CURRENT_BINARY_DIR}/cam-pocket-text-plaque-5770")
  set_tests_properties(cli.cam_pocket_text_plaque_5770 PROPERTIES TIMEOUT 1800
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.cam_pocket_text_plaque_5770 APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
