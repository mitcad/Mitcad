# SPDX-License-Identifier: MIT
# The projects as the last reads found them (mitcad#5090): what the project
# picker shows before its own read ends. Plain Qt Core.
target_sources(test_app PRIVATE tests/projects_read_cache.cpp projects/ProjectsReadCache.cpp
               projects/ProjectsReadCache.hpp)
