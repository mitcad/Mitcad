# SPDX-License-Identifier: MIT
# MitCad Cloud off until turned on (mitcad#2322): the preference's default,
# the test hook, the terms' acceptance recorded, the migration of a kept
# sign-in (once, only while never written), the cloud commands offered
# (mitcad#2334); MitCad Cloud available by default (mitcad#3094), hidden by
# the preference cloud/available=false or MITCAD_CLOUD_AVAILABLE=0 (mitcad#2988).
target_sources(test_app PRIVATE tests/cloud_consent.cpp cloud/CloudConsent.cpp cloud/CloudConsent.hpp)
