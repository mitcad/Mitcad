# SPDX-License-Identifier: MIT
# Keeps the app's tooltips to one short line (docs/development.md, code
# conventions): a command's at most 80 characters, any other control's 100;
# in some files also a number and its unit together; no key's name written
# into one (mitcad#7256).
add_executable(mitcad-check-tooltips check-tooltips.cpp)
mitcad_utf8_code_page(mitcad-check-tooltips)
# It reads a dozen files at a time (mitcad#7692).
find_package(Threads REQUIRED)
target_link_libraries(mitcad-check-tooltips PRIVATE mitcad_warnings Threads::Threads)
# Optimized in a Debug build too: it reads every source of the app, and the light checks run the
# same program (unoptimized the four text checkers took up to 107 s each).
target_compile_options(mitcad-check-tooltips PRIVATE
                       $<$<AND:$<CONFIG:Debug>,$<COMPILE_LANG_AND_ID:CXX,GNU,Clang,AppleClang>>:-O1>)

add_test(NAME repo.tooltips COMMAND mitcad-check-tooltips "${PROJECT_SOURCE_DIR}/app")
# The scan finds the long tooltips and the split values planted in it, and
# only those.
add_test(NAME repo.tooltips-self-test COMMAND mitcad-check-tooltips --self-test)
