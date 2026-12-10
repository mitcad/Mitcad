# SPDX-License-Identifier: MIT
# Help › User Guide in the interface language with the English guide as the
# fallback (mitcad#4011): plain Qt Core.
target_sources(test_app PRIVATE tests/user_guide_language.cpp framework/UserGuide.hpp)
