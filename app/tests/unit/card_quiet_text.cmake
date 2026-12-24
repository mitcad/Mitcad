# SPDX-License-Identifier: MIT
# The quiet texts on the see-through Floating cards at least 4.5:1 over every
# preset view background (mitcad#6416): the role, widgets the cards hold and
# the sources of the cards' contents, read from the source tree. The widgets
# come with message_band_time.cmake, palette_sections.cmake,
# parameter_form.cmake and choice_tile_button.cmake, the layout with
# browser_roles.cmake; Theme.cpp is in test_app already.
target_sources(test_app PRIVATE tests/card_quiet_text.cpp)
set_source_files_properties(tests/card_quiet_text.cpp PROPERTIES
  COMPILE_DEFINITIONS "MITCAD_CARD_TEXT_SOURCES=\"${CMAKE_CURRENT_SOURCE_DIR}\"")
