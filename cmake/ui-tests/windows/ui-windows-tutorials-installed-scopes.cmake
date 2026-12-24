# SPDX-License-Identifier: MIT
# Tutorials and Component from Web in each installer scope (mitcad#3504,
# follow-up of mitcad#3346): this build's installer installs MitCad silently
# just for the current user and for all users, each in the installer's own
# folder, and the installed mitcad.exe is started as the installer's last
# page starts it and as its Start menu shortcut starts it. In each run the
# example tutorial opens, is done, is started again after it was left, and
# Component from Web opens, with the build's web browser component; no
# refusal, and Windows' version read as Windows 10 or newer. Each run's
# version read and where it ran are printed, a failed run's too. Every run,
# and the installer just for the current user, is started without
# administrator rights, as a person's start is. One more run of each scope
# downloads the web browser component first, from a local HTTPS server (a
# test build only), and opens the tutorial right after. Skipped (77) until
# `package` has made this build's installer; for all users it needs
# administrator rights (the VM's test session). It installs, uninstalls and registers in
# both scopes as app.installer-windows does, so the two never run at the
# same time (RESOURCE_LOCK). Only where the web browser component is built.
find_package(Python3 COMPONENTS Interpreter QUIET)
get_property(tutorials_installed_web_browser GLOBAL PROPERTY MITCAD_BROWSER_COMPONENT_DIR)
if(Python3_Interpreter_FOUND AND tutorials_installed_web_browser)
  add_test(NAME app.ui-windows-tutorials-installed-scopes
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-tutorials-test.py" installed-scopes
            "$<TARGET_FILE:mitcad>" "${CMAKE_BINARY_DIR}"
            "${CMAKE_BINARY_DIR}/ui-windows-tutorials-installed-scopes"
            "${MITCAD_MESA_DIR}" "${tutorials_installed_web_browser}"
            "${CMAKE_SOURCE_DIR}/docs/examples/tutorials")
  set_tests_properties(app.ui-windows-tutorials-installed-scopes PROPERTIES TIMEOUT 2700
    SKIP_RETURN_CODE 77 RESOURCE_LOCK mitcad-installer RUN_SERIAL TRUE
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
