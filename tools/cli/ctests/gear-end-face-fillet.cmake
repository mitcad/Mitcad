# SPDX-License-Identifier: MIT
# Fillet on a gear's end face (mitcad#5452, MitCad Cloud report #2086): a
# spur gear of module 1.5 and 34 teeth, its end face picked whole and
# rounded 1 mm, then a second gear's start face the same, with the same
# faces and volume (tests/gear_end_face_fillet.json).
#
# Before port patch 5452 the rounding ran minutes (the reported design's
# first end face took 190 s, its second one reached the kernel's 300 s
# limit; the kernel's build alone 35 to 57 s in the OCCT lab, 12 to 18 s
# with the patch), and this test was a known failure with a kernel time
# limit of its own (30 s, then 5 s, mitcad#5513): with 30 s, Fillet1
# finished within the limit on the faster check machines (14 to 20 s) and
# was given up on the slower ones, so the test passed or failed by where it
# ran. With the patch the whole script's expectations decide (mitcad#5515).
# The test runs with a kernel time limit of 120 s, well within the 300 s a
# user's rounding gets; the kernel's own time is checked by
# geometry.port.5452 (60 s).
#
# The two rounded bodies' volumes differed by 0.078 mm3 on Linux and
# Windows alike (3.9e-6 of the volume); the script compares them within
# 1e-5 and says why.
add_test(NAME cli.gear_end_face_fillet
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/gear_end_face_fillet.json")
set_tests_properties(cli.gear_end_face_fillet PROPERTIES TIMEOUT 600
  ENVIRONMENT "MITCAD_KERNEL_TIME_LIMIT=120")
