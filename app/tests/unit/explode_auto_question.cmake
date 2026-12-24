# SPDX-License-Identifier: MIT
# Auto Explode's question on a view with steps (mitcad#6261): the Explode
# panel on a model of the test's own, the number of steps in the plural forms
# of the build's catalogues (mitcad#6384, MITCAD_TEST_TRANSLATIONS_DIR) for
# the languages of languages.txt. Qt Widgets on the offscreen platform;
# framework/TestSync.cpp and what it links come with
# tests/unit/library_picker_choice.cmake.
target_sources(test_app PRIVATE tests/explode_auto_question.cpp
               motion/ExplodeViewDialog.cpp motion/ExplodeViewDialog.hpp
               framework/Command.cpp framework/Command.hpp framework/Dialogs.cpp)
# The same definition as in tests/unit/choice_label_catalogues.cmake.
target_compile_definitions(test_app PRIVATE
  MITCAD_TEST_LANGUAGES_LIST="${CMAKE_CURRENT_SOURCE_DIR}/translations/languages.txt")
