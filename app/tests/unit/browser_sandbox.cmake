# SPDX-License-Identifier: MIT
# Whether the web browser component's CEF runs its helpers sandboxed, and
# which tutorials open (mitcad#2679): the Linux choice (user namespaces, the
# setuid helper, none), the macOS choice (the sandboxed helper apps), the
# module's answer read back, a tutorial of another source with the sandbox
# or from a source the user trusts; plain Qt Core (TutorialPageRules.cpp
# comes with tutorial_page_rules.cmake).
target_sources(test_app PRIVATE tests/browser_sandbox.cpp webbrowser/BrowserSandbox.cpp
               webbrowser/BrowserSandbox.hpp)
