# SPDX-License-Identifier: MIT
# Keeps the user-facing texts to the UI conventions (docs/ui-conventions.md,
# "The check"): the ellipsis, MitCad, menu paths with "›", no retired terms
# and no British spelling, Title Case's short words, "×" and "°", AppKit
# texts through tr(), in the app's texts, the user guide and the README; and
# the quoting of values in the core's Rust messages. The model's messages (their
# generated list, app/framework/ModelMessageTemplates.cpp) and the geometry's
# texts (geometry/src and its libraries' sources and headers) are read for the
# British spellings (mitcad#7228), and so are the literals of core/mcp/src, the
# MCP tools' descriptions among them (mitcad#7233). The commands'
# developer document (app/COMMANDS.md with its continuations COMMANDS-2.md
# and COMMANDS-3.md, and the folder app/command-notes with a file per newer
# section, mitcad#6632) is read for the British spellings only (mitcad#1478).
add_executable(mitcad-check-ui-strings check-ui-strings.cpp)
mitcad_utf8_code_page(mitcad-check-ui-strings)
# It reads a dozen files at a time (mitcad#7684).
find_package(Threads REQUIRED)
target_link_libraries(mitcad-check-ui-strings PRIVATE mitcad_warnings Threads::Threads)
# Optimized in a Debug build too: it reads every source of the app, and the light checks run the
# same program (unoptimized the four text checkers took up to 107 s each).
target_compile_options(mitcad-check-ui-strings PRIVATE
                       $<$<AND:$<CONFIG:Debug>,$<COMPILE_LANG_AND_ID:CXX,GNU,Clang,AppleClang>>:-O1>)

# The user guide is its start and one file per chapter (mitcad#5699),
# each named, so that check-all's fingerprint reruns the test when one
# changes.
file(GLOB mitcad_ui_strings_guide CONFIGURE_DEPENDS "${PROJECT_SOURCE_DIR}/docs/user-guide/*.md"
     "${PROJECT_SOURCE_DIR}/docs/user-guide/experimental/*.md")
list(SORT mitcad_ui_strings_guide)
# The folder of the developer notes is read whole; its files are named as
# what the test reads, for the same fingerprint.
file(GLOB_RECURSE mitcad_ui_strings_notes CONFIGURE_DEPENDS "${PROJECT_SOURCE_DIR}/app/command-notes/*.md")
list(SORT mitcad_ui_strings_notes)
add_test(NAME repo.ui-strings
         COMMAND mitcad-check-ui-strings "${PROJECT_SOURCE_DIR}/app" "${PROJECT_SOURCE_DIR}/core"
                 "${PROJECT_SOURCE_DIR}/docs/user-guide.md" ${mitcad_ui_strings_guide} "${PROJECT_SOURCE_DIR}/README.md"
                 --spelling "${PROJECT_SOURCE_DIR}/app/COMMANDS.md" "${PROJECT_SOURCE_DIR}/app/COMMANDS-2.md"
                 "${PROJECT_SOURCE_DIR}/app/COMMANDS-3.md" "${PROJECT_SOURCE_DIR}/app/command-notes"
                 "${PROJECT_SOURCE_DIR}/geometry/src"
                 "${PROJECT_SOURCE_DIR}/geometry/include"
                 "${PROJECT_SOURCE_DIR}/geometry/analysis/src"
                 "${PROJECT_SOURCE_DIR}/geometry/analysis/include"
                 "${PROJECT_SOURCE_DIR}/geometry/io/src"
                 "${PROJECT_SOURCE_DIR}/geometry/io/include")
set_tests_properties(repo.ui-strings PROPERTIES REQUIRED_FILES "${mitcad_ui_strings_notes}")
# The scan finds the texts planted in it, and only those.
add_test(NAME repo.ui-strings-self-test COMMAND mitcad-check-ui-strings --self-test)
