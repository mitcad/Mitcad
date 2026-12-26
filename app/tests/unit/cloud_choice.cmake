# SPDX-License-Identifier: MIT
# The choice for a held save of a MitCad Cloud project (mitcad#6664): what
# is offered, and where the user's version is afterwards. Plain Qt Core.
target_sources(test_app PRIVATE tests/cloud_choice.cpp cloud/CloudChoice.cpp cloud/CloudChoice.hpp)
