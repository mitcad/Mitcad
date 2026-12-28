# SPDX-License-Identifier: MIT
# Shared by the real registrations and the isolated registration check.
include_guard(GLOBAL)
option(MITCAD_MACOS_HEADLESS_TESTS "Run Qt component workflows without system windows or a viewport" ON)

function(mitcad_macos_cargo_build test_name)
  if(APPLE)
    # The native runner reserves at least 6 GiB and samples live tree RSS.
    # Direct CTest runs also keep at most two compiler jobs.
    set_tests_properties(${test_name} PROPERTIES RUN_SERIAL FALSE RESOURCE_LOCK cargo_build)
    set_property(TEST ${test_name} APPEND PROPERTY LABELS macos_cargo_build)
    set_property(TEST ${test_name} APPEND PROPERTY ENVIRONMENT MITCAD_CARGO_MAX_JOBS=2)
    # Two compiler jobs build the whole debug test workspace from scratch
    # in more than the hour other platforms allow (0.70.0-rc3 timed out at
    # 3600 s): three hours here, the other platforms' limit unchanged.
    set_tests_properties(${test_name} PROPERTIES TIMEOUT 10800)
  endif()
endfunction()

function(mitcad_macos_headless_tests)
  if(APPLE AND MITCAD_MACOS_HEADLESS_TESTS)
    # These workflows inspect Qt controls, model values and saved files.
    # They never pick/render the 3D view or use native system dialogs;
    # each passed with the same assertions on Qt's offscreen platform.
    set(workflows settings dialogs naming configuration-tables-parity
        filament-variants make-tab dialog-gallery
        configurations material-color-parity cut-conversion edit-auto-operation
        sketch-finish-layout appearance-edit-keys texture-folders insert-open-design
        print-plates selection-owners assistant-setup bom-grouping)
    # The full updater fixture must start real bundles from the disk image
    # and through Launch Services. A release build only checks that it
    # ignores the test update source, which can run offscreen.
    if(NOT MITCAD_UPDATE_TEST_HOOKS)
      list(APPEND workflows update)
    endif()
    # Timber seating drives the camera and captures the viewport through MCP.
    # Keep its Qt desktop registration and shared Aqua lock for real OpenGL.
    # The Projects layout cases: Qt slots and bounds at 1x and 2x. Two of
    # them stay on the desktop for the window server's own bounds and glass.
    foreach(count IN ITEMS 0 1 24)
      foreach(chrome IN ITEMS floating docked)
        foreach(scale IN ITEMS 1 2)
          foreach(scheme IN ITEMS light dark)
            set(project_case "${count}-${chrome}-${scale}x-${scheme}")
            if(NOT project_case MATCHES "^1-(floating|docked)-2x-light$")
              list(APPEND workflows "projects-cards-${project_case}")
            endif()
          endforeach()
        endforeach()
      endforeach()
    endforeach()
    foreach(workflow IN LISTS workflows)
      set(test_name "app.ui-macos-${workflow}")
      if(TEST ${test_name})
        set_tests_properties(${test_name} PROPERTIES RESOURCE_LOCK "")
        get_property(labels TEST ${test_name} PROPERTY LABELS)
        list(REMOVE_ITEM labels macos_gui_harness)
        set_property(TEST ${test_name} PROPERTY LABELS ${labels} macos_headless)
        set_property(TEST ${test_name} APPEND PROPERTY ENVIRONMENT
          QT_QPA_PLATFORM=offscreen MITCAD_TEST_HEADLESS=1)
      endif()
    endforeach()
  endif()
endfunction()

# mitcad_macos_test_deadlines(): each macOS UI test's own TIMEOUT in its
# environment, by which ui_run_app (tools/ui-macos-lib.sh) ends a hung app
# itself. After mitcad_scale_test_timeouts(), so that it is the scaled one.
function(mitcad_macos_test_deadlines)
  if(APPLE)
    get_property(tests DIRECTORY PROPERTY TESTS)
    list(FILTER tests INCLUDE REGEX "^app\\.ui-macos")
    foreach(test_name IN LISTS tests)
      get_property(timeout TEST ${test_name} PROPERTY TIMEOUT)
      if("${timeout}" MATCHES "^[1-9][0-9]*$")
        set_property(TEST ${test_name} APPEND PROPERTY ENVIRONMENT "MITCAD_TEST_TIMEOUT=${timeout}")
      endif()
    endforeach()
  endif()
endfunction()

function(mitcad_macos_gui_harnesses)
  if(APPLE AND MITCAD_MACOS_PARALLEL_HARNESSES)
    # Every launch in these audited workflows goes through ui_run_app's
    # shared Aqua lock. ui_init gives each harness its own files/settings.
    # Binding and configuration parity launch the app several times.
    # Keep them in the desktop lane so Aqua queue time cannot consume
    # their CTest deadline between launches.
    foreach(frontend IN ITEMS "" "native-")
      foreach(workflow IN ITEMS configuration-tables-parity slicer-parity)
        set(test_name "app.ui-macos-${frontend}${workflow}")
        if(TEST ${test_name})
          set_tests_properties(${test_name} PROPERTIES RESOURCE_LOCK "")
          set_property(TEST ${test_name} APPEND PROPERTY LABELS macos_gui_harness)
        endif()
      endforeach()
    endforeach()
  endif()
endfunction()
