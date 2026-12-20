# SPDX-License-Identifier: MIT
# 2D drafting for agents and from the command line (mitcad#4751).
# A drawing's line typed on its command line as a person types it and read
# back by a window, by type, in a page and by a pick; one undo takes it back
# (tests/drafting_line_read_back.json).
add_test(NAME cli.drafting_line_read_back
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/drafting_line_read_back.json")
# The same through MCP's stdio transport: model_command's command line
# entries and model_query's drafting_query (a page with its total) and
# drafting_pick (mcp-drafting-test.cmake).
add_test(NAME cli.mcp_drafting
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>" "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/mcp-drafting"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/mcp-drafting-test.cmake")
# mitcad-cli convert of a DXF file to a design: a synthetic plate's lines and
# circle read back and drawn on; with MITCAD_DXF2D_CORPUS, the corpus's
# sample-bracket.dxf (drafting-convert-test.cmake).
add_test(NAME cli.drafting_convert
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/drafting-convert"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/drafting-convert-test.cmake")
# mitcad-cli plot and convert to PDF and DXF (mitcad#4748, mitcad#4749): a
# synthetic plate plotted from its .dxf file and from a design with plot
# settings, written as a DXF file and read back (drafting-plot-test.cmake);
# cli.drafting_convert converts the corpus file to PDF.
add_test(NAME cli.drafting_plot
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/drafting-plot"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/drafting-plot-test.cmake")
