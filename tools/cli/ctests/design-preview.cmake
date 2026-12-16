# SPDX-License-Identifier: MIT
# mitcad-cli's saves store a design preview (mitcad#5009, GitHub #1661), so
# that file managers show a thumbnail of a design the command line saved
# first: run --save of a script's block draws one (format png, at most 256
# pixels a side, a PNG through mitcad-thumbnailer), convert of a version 1
# file without one adds one, a preview the file has is kept by convert and
# run --open --save, and a design with no body to draw is saved without one
# with a warning (design-preview-test.cmake).
set(mitcad_design_preview_thumbnailer "")
if(TARGET mitcad-thumbnailer)
  set(mitcad_design_preview_thumbnailer "-DTHUMBNAILER=$<TARGET_FILE:mitcad-thumbnailer>")
endif()
add_test(NAME cli.design_preview
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPT=${CMAKE_CURRENT_SOURCE_DIR}/tests/holed_block.json"
          "-DOLD=${CMAKE_CURRENT_SOURCE_DIR}/tests/v1_boss.mitcad"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/design-preview" ${mitcad_design_preview_thumbnailer}
          -P "${CMAKE_CURRENT_SOURCE_DIR}/design-preview-test.cmake")
set_tests_properties(cli.design_preview PROPERTIES TIMEOUT 300)
