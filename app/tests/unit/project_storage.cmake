# SPDX-License-Identifier: MIT
# A project's storage (mitcad#2628): Local, Git and MitCad Cloud as one
# choice, MitCad Cloud only while on, and what changing it does.
target_sources(test_app PRIVATE tests/project_storage.cpp files/ProjectStorage.cpp files/ProjectStorage.hpp)
