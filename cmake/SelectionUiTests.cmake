# SPDX-License-Identifier: MIT
# The same visible Qt selection-card assertions on every desktop platform.
# Linux needs its own hidden X server; Windows needs the configured Mesa VM.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  set(selection_ui_platform "")
  # Each test has its own settings (an INI file, not the registry),
  # autosave, project, thumbnail, crash and discovery folders, MCP listens
  # on a port the system picks, and the in-process test driver sends its
  # events to the app's own widgets and grabs its own windows, so nothing
  # of one test is another's. On Linux each also has a hidden X server of
  # its own (xvfb-run). On Linux and Windows they therefore run beside the
  # other tests; the test runner holds them to the machine's UI entries at
  # once and reruns one that failed beside others alone
  # (tools/testrun/README.md, mitcad#832, mitcad#870). Windows: no window
  # is activated by the system in the VM's session 0 (ssh), so no other
  # process can deactivate one and hide its tooltip or focus, as with the
  # PowerShell UI tests, which already run side by side there. On macOS
  # they share the macos_desktop resource lock: one Aqua session, whose
  # frontmost application, key window and menu bar every UI test shares.
  # Other tests may run beside them (tools/test-macos.sh).
  set(selection_ui_alone "")
  if(APPLE AND MITCAD_MACOS_UI_TESTS)
    set(selection_ui_platform macos)
    set(selection_ui_alone RESOURCE_LOCK macos_desktop)
  elseif(WIN32 AND MITCAD_MESA_DIR)
    set(selection_ui_platform windows)
  elseif(UNIX AND NOT APPLE)
    find_program(MITCAD_XVFB_RUN_EXECUTABLE xvfb-run)
    if(MITCAD_XVFB_RUN_EXECUTABLE)
      set(selection_ui_platform linux)
    endif()
  endif()
  # selection_ui_command_prefix(<display>): selection_ui_prefix, the
  # command's prefix; on Linux xvfb-run looking for a free display from a
  # number of the test's own. xvfb-run -a
  # takes the first number without a lock file and only then starts the
  # server, so tests starting at the same moment from one number could
  # pick the same one; the shell UI tests use 90-189 (tools/ui-test-lib.sh).
  function(selection_ui_command_prefix display)
    if(selection_ui_platform STREQUAL "linux")
      # Without WAYLAND_DISPLAY: the app picks Wayland in a Wayland session
      # (mitcad#2031, DisplayPlatform.cpp) and would open on the desktop
      # instead of xvfb-run's display.
      set(selection_ui_prefix env -u WAYLAND_DISPLAY "${MITCAD_XVFB_RUN_EXECUTABLE}" -a -n ${display}
          -s "-screen 0 1600x1000x24" PARENT_SCOPE)
    else()
      set(selection_ui_prefix "" PARENT_SCOPE)
    endif()
  endfunction()
  if(Python3_Interpreter_FOUND AND selection_ui_platform)
    set(selection_ui_test "app.ui-${selection_ui_platform}-selection-owners")
    selection_ui_command_prefix(200)
    add_test(NAME "${selection_ui_test}"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-selection-owners-test.py"
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-selection-owners"
              "$<TARGET_FILE_DIR:Qt6::Core>")
    set_tests_properties("${selection_ui_test}" PROPERTIES TIMEOUT 240 ${selection_ui_alone}
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
    if(selection_ui_platform STREQUAL "linux")
      set_property(TEST "${selection_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
    endif()
  endif()
endif()

# The same text-based formula editor and limits acceptance on every platform.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform)
  set(formula_ui_test "app.ui-${selection_ui_platform}-formula-builder")
  selection_ui_command_prefix(220)
  add_test(NAME "${formula_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-formula-builder-test.py"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-formula-builder"
            "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties("${formula_ui_test}" PROPERTIES TIMEOUT 420 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${formula_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()

# Assistant setup uses private config homes and a compiled stub on each platform.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND TARGET test_assistant_client
   AND Python3_Interpreter_FOUND AND selection_ui_platform)
  set(assistant_ui_test "app.ui-${selection_ui_platform}-assistant-setup")
  selection_ui_command_prefix(240)
  add_test(NAME "${assistant_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-assistant-setup-test.py"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "$<TARGET_FILE:test_assistant_client>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-assistant-setup"
            "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties("${assistant_ui_test}" PROPERTIES TIMEOUT 600 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "windows")
    # Its copy buttons write the system clipboard and the driver reads it
    # back. On Windows every test of one ssh logon shares that clipboard,
    # so the tests that write it do not run at once (MesaRuntime.cmake);
    # a Linux test has its X server's own.
    set_property(TEST "${assistant_ui_test}" PROPERTY RESOURCE_LOCK system_clipboard)
  endif()
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${assistant_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()

# Portable timeline inspection also runs on Linux and the Windows Mesa VM.
# macOS uses its platform wrapper in MacUiTests.cmake.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND NOT APPLE)
  set(timeline_ui_test "app.ui-${selection_ui_platform}-timeline-inspection")
  selection_ui_command_prefix(260)
  add_test(NAME "${timeline_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-timeline-inspection-test.py"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-timeline-inspection"
            "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties("${timeline_ui_test}" PROPERTIES TIMEOUT 360 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${timeline_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()

# The chat panel (mitcad#947) with its scripted test agent in place of Claude
# Code, through the real live MCP server and bridge. Linux runs the same
# script as tools/ui-chat-test.sh among check-all's UI tests; Windows and
# macOS run it here (app.ui-windows-chat, app.ui-macos-chat).
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND TARGET test_chat_agent
   AND Python3_Interpreter_FOUND AND selection_ui_platform AND NOT selection_ui_platform STREQUAL "linux")
  set(chat_ui_test "app.ui-${selection_ui_platform}-chat")
  selection_ui_command_prefix(280)
  add_test(NAME "${chat_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-chat-test.py"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:test_chat_agent>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-chat"
            "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties("${chat_ui_test}" PROPERTIES TIMEOUT 1200 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()

# Sign in Again in the chat panel (mitcad#1585): the scripted test agent and
# a copy of it as the terminal (MITCAD_TEST_TERMINAL); the confirmation shown
# whole in both layouts (mitcad#1590). Linux runs the same
# script as tools/ui-chat-sign-in-again-test.sh among check-all's UI tests.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND TARGET test_chat_agent
   AND Python3_Interpreter_FOUND AND selection_ui_platform AND NOT selection_ui_platform STREQUAL "linux")
  set(chat_sign_in_ui_test "app.ui-${selection_ui_platform}-chat-sign-in-again")
  selection_ui_command_prefix(300)
  add_test(NAME "${chat_sign_in_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-chat-sign-in-again-test.py"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:test_chat_agent>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-chat-sign-in-again"
            "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties("${chat_sign_in_ui_test}" PROPERTIES TIMEOUT 450 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()

# Read-only BOM grouping and actual shown CSV/PDF on the default Qt frontend.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform)
  set(bom_ui_test "app.ui-${selection_ui_platform}-bom-grouping")
  if(APPLE)
    add_test(NAME "${bom_ui_test}"
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-bom-grouping-test.sh"
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-macos-bom-grouping")
  else()
    selection_ui_command_prefix(380)
    add_test(NAME "${bom_ui_test}"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-bom-grouping-test.py"
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-bom-grouping"
              "$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
  set_tests_properties("${bom_ui_test}" PROPERTIES TIMEOUT 240 SKIP_RETURN_CODE 77 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${bom_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()

# Insert > Component from Web (mitcad#1579): a page of the test's own HTTP
# server with a STEP file, a zip of two and a PDF, through the real CEF
# window of the web browser component the build made, used from the build
# tree (MITCAD_BROWSER_COMPONENT_DIR: no download, no network beyond the
# test's own server); only where the component is built
# (app/webbrowser/CMakeLists.txt).
get_property(selection_ui_web_browser GLOBAL PROPERTY MITCAD_BROWSER_COMPONENT_DIR)
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser)
  set(web_ui_test "app.ui-${selection_ui_platform}-component-web")
  if(APPLE)
    add_test(NAME "${web_ui_test}"
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-component-web-test.sh"
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-macos-component-web" "${selection_ui_web_browser}")
  else()
    selection_ui_command_prefix(400)
    add_test(NAME "${web_ui_test}"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-component-web-test.py"
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-component-web"
              "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}")
  endif()
  set_tests_properties("${web_ui_test}" PROPERTIES TIMEOUT 420 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${web_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
    # The same view on a display scaled by 1.65 (mitcad#1654): the page
    # fills it and a click at the button's place on the screen clicks it,
    # also after the window's scale changes; the frames of the view's
    # physical pixels (--device-scale, mitcad#1657: CEF given the view in
    # physical pixels, the page's zoom the scale); the screen read with xwd,
    # the clicks X input.
    selection_ui_command_prefix(410)
    add_test(NAME "app.ui-linux-component-web-scale"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-component-web-scale-test.py" --device-scale
              "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-linux-component-web-scale"
              "${selection_ui_web_browser}" "$<TARGET_FILE_DIR:Qt6::Core>")
    set_tests_properties("app.ui-linux-component-web-scale" PROPERTIES TIMEOUT 420 ${selection_ui_alone}
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;LIBGL_ALWAYS_SOFTWARE=1")
    # The same at an integer scale, 2 (mitcad#1716): with the window resized
    # in steps, every frame drawn at the scale it was painted with, at 1.65
    # above and at 2 here.
    selection_ui_command_prefix(420)
    add_test(NAME "app.ui-linux-component-web-scale-2"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-component-web-scale-test.py" --device-scale --scale 2
              "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-linux-component-web-scale-2"
              "${selection_ui_web_browser}" "$<TARGET_FILE_DIR:Qt6::Core>")
    set_tests_properties("app.ui-linux-component-web-scale-2" PROPERTIES TIMEOUT 420 ${selection_ui_alone}
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1;LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()

# WebGL in Component from Web's browser (mitcad#1861, GitHub
# mitcad/Mitcad#333): a page of the test's own HTTP server makes a WebGL
# context, draws a triangle and reads it back, through the GPU where there
# is one and in software (SwiftShader) on the hidden displays here; the
# same script on Linux and Windows, run by a wrapper on macOS; only where
# the web browser component is built. In two sessions (mitcad#1906): a
# failure of the GPU process given to the first leaves the marker the second
# follows (WebGL in software only), and both check that Help > Send
# Feedback's diagnostics carry the browser's WebGL, GPU and page errors.
if(BUILD_TESTING AND TARGET mitcad AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser)
  set(webgl_ui_test "app.ui-${selection_ui_platform}-component-web-webgl")
  if(APPLE)
    add_test(NAME "${webgl_ui_test}"
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-component-web-webgl-test.sh"
              "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-macos-component-web-webgl"
              "${selection_ui_web_browser}")
  else()
    selection_ui_command_prefix(430)
    add_test(NAME "${webgl_ui_test}"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-component-web-webgl-test.py"
              "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-component-web-webgl"
              "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}")
  endif()
  set_tests_properties("${webgl_ui_test}" PROPERTIES TIMEOUT 480 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${webgl_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()

# In-app tutorials (mitcad#2012, docs/tutorials.md): a two-step tutorial of
# a repository of the test's own shown as a card on the Start page by Help >
# Tutorials... (mitcad#2346) and started from it in the real CEF view of the
# web browser component the build made; its
# bridge's guide steps, a command refused, the steps completed with their
# events, no bridge for a page outside the tutorial, Leave Tutorial; then, in
# a run of its own, the example tutorials repository's tutorial
# (docs/examples/tutorials, mitcad#2078) with each of its steps done, so that
# a UI change that breaks the example fails here (the example's folder is in
# the command, so that a change of it reruns the test); and in a third run a
# tutorial whose page reads the design through the bridge's query
# (mitcad#2371): a free square told from a fully constrained one while its
# sketch is open, a cut through a cube from a blind pocket and a new body,
# a command and another design refused. Three runs of at most 300 s each
# (RUN_TIMEOUT) within the TIMEOUT. The same script on
# Linux and Windows, run by a wrapper on macOS; only where the web browser
# component is built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser)
  set(tutorials_ui_test "app.ui-${selection_ui_platform}-tutorials")
  if(APPLE)
    add_test(NAME "${tutorials_ui_test}"
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-tutorials-test.sh"
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-macos-tutorials" "${selection_ui_web_browser}"
              "${CMAKE_SOURCE_DIR}/docs/examples/tutorials")
  else()
    selection_ui_command_prefix(440)
    add_test(NAME "${tutorials_ui_test}"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py"
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorials"
              "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}"
              "${CMAKE_SOURCE_DIR}/docs/examples/tutorials")
  endif()
  set_tests_properties("${tutorials_ui_test}" PROPERTIES TIMEOUT 1020 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorials_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
  # The example tutorial opened over the Start page (mitcad#2168): at
  # launch, after the last design closed and over a modified design, in the
  # Floating and the Docked layout; each time the page's Tutorials button
  # shows its card and its Start starts it (mitcad#2346) in an empty design
  # of its own, its card In progress (Done over the modified design), and it
  # is done to its end. Six
  # runs of the application, each stopped after
  # 300 s (ui-tutorials-test.py's RUN_TIMEOUT, the macOS wrapper's
  # UI_TIMEOUT): the test's TIMEOUT leaves room for all six at that length
  # and the example's preparation, so that a run that hangs is reported with
  # its log before CTest kills the test (mitcad#2311).
  set(tutorials_start_ui_test "app.ui-${selection_ui_platform}-tutorials-start-page")
  if(APPLE)
    add_test(NAME "${tutorials_start_ui_test}"
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-tutorials-start-page-test.sh"
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-macos-tutorials-start-page" "${selection_ui_web_browser}"
              "${CMAKE_SOURCE_DIR}/docs/examples/tutorials")
  else()
    selection_ui_command_prefix(450)
    add_test(NAME "${tutorials_start_ui_test}"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" start-page
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorials-start-page"
              "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}"
              "${CMAKE_SOURCE_DIR}/docs/examples/tutorials")
  endif()
  set_tests_properties("${tutorials_start_ui_test}" PROPERTIES TIMEOUT 1860 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorials_start_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()

# Work that arrives while a command is open (mitcad#2281): a Component from
# Web download (its test command, no web browser) and a STEP file dropped on
# the 3D view come in at once beside Measure, which stays open (Move on the
# download once it closes), and wait while Extrude is open, said, coming in
# after its Cancel.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform)
  set(insert_during_command_ui_test "app.ui-${selection_ui_platform}-insert-during-command")
  if(APPLE)
    add_test(NAME "${insert_during_command_ui_test}"
      COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-insert-during-command-test.sh"
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-macos-insert-during-command")
  else()
    selection_ui_command_prefix(460)
    add_test(NAME "${insert_during_command_ui_test}"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-insert-during-command-test.py"
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-insert-during-command"
              "$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
  set_tests_properties("${insert_during_command_ui_test}" PROPERTIES TIMEOUT 360 SKIP_RETURN_CODE 77
    ${selection_ui_alone} ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${insert_during_command_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()

# Quitting with a tutorial open (mitcad#2394): the example tutorial started
# from the Start page's card at launch, its page loaded with the bridge and
# its first step started, then MitCad quits with the tutorial pane open (in
# the Docked layout with the Start page shown again over it). CEF ends
# before the window goes; the run must end with exit code 0 and no fatal
# check of the browser component in its log. Two runs of the application,
# each stopped after 300 s (ui-tutorials-test.py's RUN_TIMEOUT). Linux and
# Windows; only where the web browser component is built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(tutorials_quit_ui_test "app.ui-${selection_ui_platform}-tutorials-quit")
  selection_ui_command_prefix(470)
  add_test(NAME "${tutorials_quit_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" quit
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorials-quit"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}"
            "${CMAKE_SOURCE_DIR}/docs/examples/tutorials")
  set_tests_properties("${tutorials_quit_ui_test}" PROPERTIES TIMEOUT 660 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorials_quit_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()

# The web browser refused on a Windows that Chromium reads as older than
# Windows 10 (mitcad#2802, GitHub mitcad/Mitcad#867): CEF's start would end
# MitCad with a fatal check there. With Windows' version given as Windows
# 8's (MITCAD_TEST_WEB_WINDOWS_VERSION), the example tutorial and Component
# from Web are refused in words before CEF starts, over a modified design
# that keeps its block and changes and is worked on after; exit code 0. One
# run of the application, stopped after 300 s (ui-tutorials-test.py's
# RUN_TIMEOUT). Windows only: the version is Windows'.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform STREQUAL "windows" AND selection_ui_web_browser)
  set(tutorials_old_windows_ui_test "app.ui-windows-tutorials-old-windows")
  add_test(NAME "${tutorials_old_windows_ui_test}"
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" old-windows
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-windows-tutorials-old-windows"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}"
            "${CMAKE_SOURCE_DIR}/docs/examples/tutorials")
  set_tests_properties("${tutorials_old_windows_ui_test}" PROPERTIES TIMEOUT 360 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()

# A tutorial step with hold (mitcad#2368): done while the rectangle tool is
# open, the page hears it once; clicks in the view add no geometry and a
# command is refused during the hold; the page's next step releases it and
# its rectangle is drawn; Leave Tutorial during the hold frees all input.
# One run of the application, stopped after 300 s (ui-tutorials-test.py's
# RUN_TIMEOUT). Linux and Windows; only where the web browser component is
# built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(tutorials_hold_ui_test "app.ui-${selection_ui_platform}-tutorials-hold")
  selection_ui_command_prefix(480)
  add_test(NAME "${tutorials_hold_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" hold
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorials-hold"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}")
  set_tests_properties("${tutorials_hold_ui_test}" PROPERTIES TIMEOUT 360 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorials_hold_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()

# The tutorial pane's places (mitcad#2367): a tutorial of the test's own
# whose page moves its pane with window.mitcad.place: centred for its
# introduction, at the left, at the right with a step whose Browser row is
# picked there, centred for the review, at the right for the next step; in
# the Floating and the Docked layout, animated, and in the Floating layout
# once more at once with reduced motion. Leave Tutorial in sight in every
# place, the page never loaded again, the pane back at the left when the
# tutorial is left. Three runs of the application, each stopped after 300 s
# (ui-tutorials-test.py's RUN_TIMEOUT). Linux and Windows; only where the
# web browser component is built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(tutorials_placement_ui_test "app.ui-${selection_ui_platform}-tutorials-placement")
  selection_ui_command_prefix(487)
  add_test(NAME "${tutorials_placement_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" placement
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorials-placement"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}")
  set_tests_properties("${tutorials_placement_ui_test}" PROPERTIES TIMEOUT 960 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorials_placement_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()

# The tutorials' hints (mitcad#2366, docs/tutorials.md "Demonstrations"): a
# tutorial of the test's own reads the learner's keys and navigation gestures
# (the run's settings choose Alt + left to orbit), the mouse's and the
# trackpad's each on its own, and again after the scheme and View Front's
# key changed while it runs (mitcad#2439); on a Browser-row step its
# page plays its demonstration (its own pictures of a mouse) over the row
# after a delay of its own, a click held back on the timeline reaches the
# page as `held` and starts the hint at once, the page stops it, and only
# the learner's own click on the row, through the playing demonstration,
# completes the step; an orbit step's demonstration shows the configured
# gesture with its modifier until Leave Tutorial ends it. One run of the
# application, stopped after 300 s (ui-tutorials-test.py's RUN_TIMEOUT).
# Linux and Windows; only where the web browser component is built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(tutorials_hints_ui_test "app.ui-${selection_ui_platform}-tutorials-hints")
  selection_ui_command_prefix(493)
  add_test(NAME "${tutorials_hints_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" hints
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorials-hints"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}")
  set_tests_properties("${tutorials_hints_ui_test}" PROPERTIES TIMEOUT 420 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorials_hints_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()

# A tutorial left and continued (mitcad#2610, GitHub mitcad/Mitcad#758):
# the example tutorial left after its sketch, and left during its Extrude
# with the panel then closed; each time Help › Tutorials… shows its card in
# progress, Continue goes on in the design it was left in (no new design)
# and its page offers the step that design is ready for, Extrude, whose
# part is then finished. After the first one's end, Back to Tutorials shows
# the card Done, and Start Again starts it from its first step in a design
# of its own. Two runs of the application, each stopped after 300 s
# (ui-tutorials-test.py's RUN_TIMEOUT). Linux and Windows; only where the
# web browser component is built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(tutorials_resume_ui_test "app.ui-${selection_ui_platform}-tutorials-resume")
  selection_ui_command_prefix(497)
  add_test(NAME "${tutorials_resume_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" resume
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorials-resume"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}"
            "${CMAKE_SOURCE_DIR}/docs/examples/tutorials")
  set_tests_properties("${tutorials_resume_ui_test}" PROPERTIES TIMEOUT 660 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorials_resume_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()

# A tutorial page's demonstration on a command panel's input scrolled out of
# view (mitcad#3841, follow-up of mitcad#3801): the page's step on
# Extrude's Operation, below the panel's page in a low window, brings the
# field into view once and its demonstration plays on it; scrolled out of
# the page's view by the learner, the demonstration waits with no frame
# drawn and does not end; scrolled back, it plays on the field again. In the
# Floating and the Docked layout, two runs of the application, each stopped
# after 300 s (ui-tutorials-test.py's RUN_TIMEOUT). Linux and Windows; only
# where the web browser component is built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(tutorials_input_hint_ui_test "app.ui-${selection_ui_platform}-tutorials-input-hint")
  selection_ui_command_prefix(501)
  add_test(NAME "${tutorials_input_hint_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" input-hint
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorials-input-hint"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}")
  set_tests_properties("${tutorials_input_hint_ui_test}" PROPERTIES TIMEOUT 660 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorials_input_hint_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()

# A tutorial step that holds the panel's OK (mitcad#3862, GitHub
# mitcad/Mitcad#1316): the page reads Extrude's Distance, Extent and
# Operation (state().panel) before OK; OK and Enter with Join are held
# without a change to the design or its undo history, Esc clears the hold,
# the outline on OK and the callout stay apart after a resize, the page's
# release alone makes nothing and the next OK makes one cut through all. In
# the Floating and the Docked layout, two runs of the application, each
# stopped after 300 s (ui-tutorials-test.py's RUN_TIMEOUT). Linux and
# Windows; only where the web browser component is built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(tutorials_hold_commit_ui_test "app.ui-${selection_ui_platform}-tutorials-hold-commit")
  selection_ui_command_prefix(505)
  add_test(NAME "${tutorials_hold_commit_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" hold-commit
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorials-hold-commit"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}")
  set_tests_properties("${tutorials_hold_commit_ui_test}" PROPERTIES TIMEOUT 660 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorials_hold_commit_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()

# The selection card's totals, Mass and Material (mitcad#4624, MitCad Cloud
# feedback report 1821): the reported pair of edges' Total length 5736 mm,
# totals past the card's eight blocks, faces, bodies and a component with
# its own body, then Mass and Material from saved settings (a body, a
# component of two materials, totals, a material changed and undone); in
# the Docked and the Floating layout, four runs of the application.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform)
  set(selection_totals_ui_test "app.ui-${selection_ui_platform}-selection-totals")
  selection_ui_command_prefix(509)
  add_test(NAME "${selection_totals_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-selection-totals-test.py"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-selection-totals"
            "$<TARGET_FILE_DIR:Qt6::Core>")
  set_tests_properties("${selection_totals_ui_test}" PROPERTIES TIMEOUT 420 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${selection_totals_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()

# A tutorial replaced or left while its page is being made (mitcad#5139,
# MitCad Cloud feedback report 1977): a tutorial started and, at once, a
# second one over it while the first one's browser is made and its page
# loads; the second one left with its page shown; the first one started
# again and left at once. Each closed tutorial page's private request
# context is let go once, CEF ends at the quit with no browser left open or
# being made, exit code 0, no fatal check of the browser component. One run
# of the application, stopped after 300 s (ui-tutorials-test.py's
# RUN_TIMEOUT). Linux and Windows; only where the web browser component is
# built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(tutorials_reopen_ui_test "app.ui-${selection_ui_platform}-tutorials-reopen")
  selection_ui_command_prefix(513)
  add_test(NAME "${tutorials_reopen_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" reopen
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorials-reopen"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}")
  set_tests_properties("${tutorials_reopen_ui_test}" PROPERTIES TIMEOUT 360 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorials_reopen_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
endif()

# MitCad's lessons of the example tutorials repository (mitcad#5930,
# mitcad#6104): Drafting, Drawing, Bottom up and Hybrid.
# tutorial-lessons: each started from its card in Help > Tutorials... in
# the Floating and the Docked layout, its page ready at its first part with
# its progress and its first guide step shown; the drawing lesson's bracket
# opened and read by its page, then continued from its card at the part it
# was left at; a checkpoint's check answered in words. Two runs of the
# application.
# tutorial-lesson-<lesson>: that lesson followed to its last part in the
# Floating layout, its results checked. One run of the application.
# A run is stopped after 300 s (ui-tutorials-test.py's RUN_TIMEOUT). Linux
# and Windows; only where the web browser component is built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND Python3_Interpreter_FOUND
   AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(tutorial_lessons_ui_test "app.ui-${selection_ui_platform}-tutorial-lessons")
  selection_ui_command_prefix(517)
  add_test(NAME "${tutorial_lessons_ui_test}"
    COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
            "${CMAKE_SOURCE_DIR}/tools/ui-tutorial-lessons-test.py"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
            "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorial-lessons"
            "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}"
            "${CMAKE_SOURCE_DIR}/docs/examples/tutorials")
  set_tests_properties("${tutorial_lessons_ui_test}" PROPERTIES TIMEOUT 660 ${selection_ui_alone}
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(selection_ui_platform STREQUAL "linux")
    set_property(TEST "${tutorial_lessons_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
  endif()
  set(tutorial_lesson_display 521)
  foreach(lesson drafting-2d drawing-part assembly-bottom-up assembly-hybrid)
    set(tutorial_lesson_ui_test "app.ui-${selection_ui_platform}-tutorial-lesson-${lesson}")
    selection_ui_command_prefix(${tutorial_lesson_display})
    add_test(NAME "${tutorial_lesson_ui_test}"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-tutorial-lessons-test.py" walk ${lesson}
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>"
              "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-tutorial-lesson-${lesson}"
              "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}"
              "${CMAKE_SOURCE_DIR}/docs/examples/tutorials")
    set_tests_properties("${tutorial_lesson_ui_test}" PROPERTIES TIMEOUT 360 ${selection_ui_alone}
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
    if(selection_ui_platform STREQUAL "linux")
      set_property(TEST "${tutorial_lesson_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
    endif()
    math(EXPR tutorial_lesson_display "${tutorial_lesson_display} + 4")
  endforeach()
endif()

# The web browser component installed while MitCad is worked in (mitcad#6292,
# MitCad Cloud feedback report 2383): `update`, its background update
# installing while the part Component from Web inserted is moved by its
# arrow, the drag followed and nothing else changed; `install`, the first
# download and the one Tutorials starts for a component too old for them,
# their progress dialog shown while the package installs. A local HTTPS
# server serves a small package signed for the run (openssl, mitcad-release),
# which only a build with MITCAD_UPDATE_TEST_HOOKS reads. One run of the
# application and two, each stopped after 300 s. Linux and Windows; only
# where the web browser component is built.
if(BUILD_TESTING AND TARGET mitcad AND TARGET mitcad-cli AND TARGET mitcad-release AND Python3_Interpreter_FOUND
   AND MITCAD_UPDATE_TEST_HOOKS AND selection_ui_platform AND selection_ui_web_browser AND NOT APPLE)
  set(web_update_ui_display 521)
  foreach(web_update_ui_mode IN ITEMS update install)
    set(web_update_ui_test "app.ui-${selection_ui_platform}-component-web-${web_update_ui_mode}")
    selection_ui_command_prefix(${web_update_ui_display})
    math(EXPR web_update_ui_display "${web_update_ui_display} + 4")
    add_test(NAME "${web_update_ui_test}"
      COMMAND ${selection_ui_prefix} "${Python3_EXECUTABLE}"
              "${CMAKE_SOURCE_DIR}/tools/ui-component-web-update-test.py" ${web_update_ui_mode}
              "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "$<TARGET_FILE:mitcad-release>"
              "${CMAKE_BINARY_DIR}/ui-${selection_ui_platform}-component-web-${web_update_ui_mode}"
              "$<TARGET_FILE_DIR:Qt6::Core>" "${selection_ui_web_browser}")
    set_tests_properties("${web_update_ui_test}" PROPERTIES TIMEOUT 420 ${selection_ui_alone}
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
    if(selection_ui_platform STREQUAL "linux")
      set_property(TEST "${web_update_ui_test}" APPEND PROPERTY ENVIRONMENT "LIBGL_ALWAYS_SOFTWARE=1")
    endif()
  endforeach()
endif()
