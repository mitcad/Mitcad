# SPDX-License-Identifier: MIT
# A whole sketch text as one profile (mitcad#7368) with the real kernel:
# Extrude, Emboss, a Sheet Cut, a joined Face and a Perforate of r{t1}
# (mitcad#7533), each following
# its text parameter, with the volumes of the glyphs' exact areas
# (tests/whole_text_profiles.json); saved, opened again and followed on
# (tests/whole_text_profiles_reopened.json).
set(whole_text_profiles_design "${CMAKE_CURRENT_BINARY_DIR}/whole-text-profiles.mitcad")
add_test(NAME cli.whole_text_profiles
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/whole_text_profiles.json"
          --save "${whole_text_profiles_design}")
set_tests_properties(cli.whole_text_profiles PROPERTIES TIMEOUT 100 FIXTURES_SETUP cli_whole_text_profiles)
add_test(NAME cli.whole_text_profiles_reopened
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/whole_text_profiles_reopened.json"
          --open "${whole_text_profiles_design}")
set_tests_properties(cli.whole_text_profiles_reopened PROPERTIES TIMEOUT 100 FIXTURES_REQUIRED cli_whole_text_profiles)
