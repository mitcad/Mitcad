# SPDX-License-Identifier: MIT
# The interface languages' catalogues (mitcad#1460, docs/translations.md):
# the build prepares each app/translations/mitcad_<code>.ts for lrelease and
# makes the tests' pseudo-language with this tool (cmake/Translations.cmake);
# the ctest repo.translations checks the .ts files against their baselines.
add_executable(mitcad-translations mitcad-translations.cpp)
# Optimized in a Debug build too: a bundle's light check counts the entries of
# every catalogue with it, two minutes of CPU without this.
target_compile_options(mitcad-translations PRIVATE
                       $<$<AND:$<CONFIG:Debug>,$<COMPILE_LANG_AND_ID:CXX,GNU,Clang,AppleClang>>:-O1>)
mitcad_utf8_code_page(mitcad-translations)
# The check reads the languages' catalogues side by side (mitcad#5990).
find_package(Threads REQUIRED)
target_link_libraries(mitcad-translations PRIVATE mitcad_warnings Threads::Threads)
# Plain C++: nothing of Qt's to generate.
set_target_properties(mitcad-translations PROPERTIES AUTOMOC OFF AUTOUIC OFF AUTORCC OFF)

if(BUILD_TESTING)
  add_test(NAME repo.translations
           COMMAND mitcad-translations check "${PROJECT_SOURCE_DIR}/app/translations/languages.txt")
  # It reads every catalogue beside the list: declared, so that the scoped
  # check's fingerprint (tools/ctest-fingerprints.py) counts the folder and a
  # change of a .ts file alone runs the test (mitcad#4815).
  set_tests_properties(repo.translations PROPERTIES
                       REQUIRED_FILES "${PROJECT_SOURCE_DIR}/app/translations")
  # The scan and the pseudo-language on planted catalogues.
  add_test(NAME repo.translations-self-test COMMAND mitcad-translations --self-test)
  # Every message template of core/'s Rust sources is in the generated list
  # app/framework/ModelMessageTemplates.cpp, and so in the model_<code>.ts
  # files, and none that is gone (mitcad#1284).
  add_test(NAME repo.model-messages COMMAND mitcad-translations messages "${PROJECT_SOURCE_DIR}")
  # Its command names only the checkout's root, which counts for no
  # fingerprint: it declares what it reads, core/'s sources and the two
  # generated lists (mitcad#4815).
  set_tests_properties(repo.model-messages PROPERTIES REQUIRED_FILES
                       "${PROJECT_SOURCE_DIR}/core;${PROJECT_SOURCE_DIR}/app/framework/ModelMessageTemplates.cpp;${PROJECT_SOURCE_DIR}/app/framework/ModelMessagePluralTemplates.h")
  # Every text the command walk looked up (app/translations/lookups.tsv) is
  # translated in its context in every catalogue (mitcad#2755,
  # docs/translations.md "The lookup check"): a scan without a build.
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME repo.translation-lookups
             COMMAND "${Python3_EXECUTABLE}" -I "${CMAKE_CURRENT_SOURCE_DIR}/check-lookups.py"
                     "${PROJECT_SOURCE_DIR}/app/translations")
    # The check reports the planted gaps of planted catalogues, and only those.
    add_test(NAME repo.translation-lookups-self-test
             COMMAND "${Python3_EXECUTABLE}" -I "${CMAKE_CURRENT_SOURCE_DIR}/check-lookups.py" --self-test)
    set_tests_properties(repo.translation-lookups repo.translation-lookups-self-test
                         PROPERTIES ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  endif()
endif()

# The context a text is looked up in at run time is the one lupdate files it
# under (mitcad#5342, docs/translations.md "The context check"): the check of
# a branch's changed files runs as a light check without a build; its test
# here runs it on the planted sources of context-fixtures/ with Qt's lupdate.
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  find_package(Qt6 QUIET COMPONENTS LinguistTools)
  if(Python3_Interpreter_FOUND AND TARGET Qt6::lupdate)
    add_test(NAME repo.translation-contexts
             COMMAND "${Python3_EXECUTABLE}" -I "${CMAKE_CURRENT_SOURCE_DIR}/check-contexts.py" --self-test
                     --lupdate "$<TARGET_FILE:Qt6::lupdate>"
                     --work "${CMAKE_CURRENT_BINARY_DIR}/check-contexts-self-test")
    set_tests_properties(repo.translation-contexts PROPERTIES
                         ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
                         REQUIRED_FILES "${CMAKE_CURRENT_SOURCE_DIR}/context-fixtures")
  endif()
endif()

# The script that gives the catalogues back the translations a merge dropped
# (mitcad#7720, docs/translations.md "Translations a merge dropped"), on
# planted catalogues.
if(BUILD_TESTING)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  if(Python3_Interpreter_FOUND)
    add_test(NAME repo.translation-restore-self-test
             COMMAND "${Python3_EXECUTABLE}" -I "${CMAKE_CURRENT_SOURCE_DIR}/restore-texts.py" --self-test)
    set_tests_properties(repo.translation-restore-self-test
                         PROPERTIES ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  endif()
endif()
