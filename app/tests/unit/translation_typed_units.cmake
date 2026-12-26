# SPDX-License-Identifier: MIT
# The examples to type in the CNC feed's tooltip, the refusal of a number
# format, the sketch value's tooltip, the angle's form and the thread size's
# name keep their numbers and units as they are typed (40 in, 0.00, 2 in,
# 90 deg, 0.8 in) in every catalogue of languages.txt (mitcad#6781,
# mitcad#6783), and the sketch value's tooltip says what renames the parameter
# as it is typed (name = value, mitcad#6785, mitcad#6835). Reads the build's
# compiled catalogues (MITCAD_TEST_TRANSLATIONS_DIR).
target_sources(test_app PRIVATE tests/translation_typed_units.cpp)
target_compile_definitions(test_app PRIVATE
  MITCAD_TEST_LANGUAGES_LIST="${CMAKE_CURRENT_SOURCE_DIR}/translations/languages.txt")
