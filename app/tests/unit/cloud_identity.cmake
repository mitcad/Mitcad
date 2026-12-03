# SPDX-License-Identifier: MIT
# MitCad Cloud's address and the app as an identity (mitcad-cloud#36): the
# order --cloud-service, MITCAD_CLOUD_SERVICE, the preference, the default;
# the address shown when it is not the default; the keychain entries per
# address and secret; the notices of My Reports in words. ReportText is in
# test_app already.
target_sources(test_app PRIVATE tests/cloud_identity.cpp cloud/CloudService.cpp cloud/CloudService.hpp)
