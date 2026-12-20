# SPDX-License-Identifier: MIT
# A gradient hatch plotted as its gradient (mitcad#5034): mitcad-cli convert
# of a synthetic DXF file's gradient hatch to SVG (a linear gradient) and
# PDF (a mesh shading clipped to the hatch), and plot with the monochrome
# table (a black fill) (drafting-gradient-plot-test.cmake).
add_test(NAME cli.drafting_gradient_plot
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/drafting-gradient-plot"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/drafting-gradient-plot-test.cmake")
