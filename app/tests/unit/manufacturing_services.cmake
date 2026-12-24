# SPDX-License-Identifier: MIT
# The services of Send to a manufacturing service (mitcad#2043): each entry
# whole and placed in the default layout (the resource of
# command_layout.cmake); plain Qt Core.
target_sources(test_app PRIVATE tests/manufacturing_services.cpp files/ManufacturingServices.cpp
               files/ManufacturingServices.hpp)
