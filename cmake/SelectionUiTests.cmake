# SPDX-License-Identifier: MIT
# The UI tests that one registration serves on Linux, Windows and macOS
# alike, each in a file of its own in cmake/ui-tests/shared/, included at the
# end of this module; here what they share: the platform's name in the test's
# name (selection_ui_platform, empty where they cannot run), its lock
# (selection_ui_alone), the command's prefix (selection_ui_command_prefix)
# and the built web browser component (selection_ui_web_browser).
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
      # instead of xvfb-run's display. LIBGL_ALWAYS_SOFTWARE: Mesa's software
      # renderer also on a machine with a graphics card, on which the app
      # would else start again (mitcad#8086), as in tools/ui-test-lib.sh.
      set(selection_ui_prefix env -u WAYLAND_DISPLAY LIBGL_ALWAYS_SOFTWARE=1 "${MITCAD_XVFB_RUN_EXECUTABLE}" -a -n ${display}
          -s "-screen 0 1600x1000x24" PARENT_SCOPE)
    else()
      set(selection_ui_prefix "" PARENT_SCOPE)
    endif()
  endfunction()
endif()

# The web browser component the build made (app/webbrowser/CMakeLists.txt),
# empty where it is not built.
get_property(selection_ui_web_browser GLOBAL PROPERTY MITCAD_BROWSER_COMPONENT_DIR)

# A new test adds a file and edits no shared list, as the platforms' own do
# (docs/development.md, "Adding a test without a shared list").
if(BUILD_TESTING)
  file(GLOB selection_ui_test_files CONFIGURE_DEPENDS
       "${CMAKE_CURRENT_LIST_DIR}/ui-tests/shared/*.cmake")
  list(SORT selection_ui_test_files)
  foreach(selection_ui_test_file IN LISTS selection_ui_test_files)
    include("${selection_ui_test_file}")
  endforeach()
endif()
