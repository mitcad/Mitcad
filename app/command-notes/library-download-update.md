<!-- SPDX-License-Identifier: MIT -->
# Insert from Library: Download, Insert and Update (mitcad#6917)

Insert from Library's main button said **Insert** also while a press only
got a library, after a question, and **Update** only named the newer
versions of the Community libraries: each had to be got one by one. Now the
button says what a press does, and Update downloads them.

## The main button

- **One button** (`libraryPrimary`, `LibraryBrowser::setPrimary`), the
  default one, as wide with either text (`keepPrimaryWidth`):
  - **Download** while a press gets a library (`itemToDownload`): a
    Community component whose library is not on this computer, or the
    version chosen in Version is not. Its tooltip names the library, the
    version and, once `library_info` has told it, the size.
  - **Insert** otherwise.
  - Either is off, with the reason as its tooltip, for a version that needs a
    newer MitCad ([Libraries for a newer MitCad](library-needs-mitcad.md)).
- It follows the selection and Version at once. A double-click or Return on
  a tile does what the button says.
- **No question before the download**: the button, the tooltip and the
  details say it. Signed out, the sign-in question stays; after signing in
  the download goes on, except of a version for subscribers, whose versions
  are asked for again first. A version that needs a subscription is refused
  in words, nothing downloaded.
- **After it** the same component is selected as installed at the version
  got, and the button says Insert, which opens Place Component, where its
  size and options are chosen
  ([Insert from Library without options](library-place-component.md)). Nothing
  is placed. After a failed download the version stays chosen and the button
  stays Download.
- **While a library is downloaded** (`busy`), Download, Insert and Update are
  off. The focus waits on the tiles and goes back to the button pressed or
  to the control of the details that had it (Version).
- **Return presses it** wherever the focus is, except on a control that takes
  Return itself: no other button of the window is ever the default one
  (`setAutoDefault(false)`, also **Show All** beside the filters, which took Return
  while it was hidden, mitcad#7872).
- A version chosen by hand stays chosen while the results are listed again
  (`rememberVersion`, `m_chosenVersion`); selecting another component
  forgets it.

The question **Get Library** stays in Components in This Design, where
choosing a version not downloaded gets it, and Get Missing Libraries is
unchanged.

## Update

`LibraryBrowser::updateLibraries`, one after another:

1. The changed Community pictures are asked for (mitcad#4684) and the
   enabled Library Sources fetched, as before.
2. The versions of every Community library on this computer are read again
   (`checkCommunityLibraries`), and what is newer is planned
   (`planCommunityUpdate`, `cloudlibrary::newerVersions`): the newest version
   the account can download, and a newer one still that needs a subscription,
   which is only named. A library that is not on this computer is left out,
   and older versions stay.
3. Signed out with something newer, one question offers to sign in. On No
   the report names the newer versions.
4. The newest versions are downloaded (`downloadNextLibrary`,
   `community_library_fetch` through `CloudCommunity::cancellable`), with a
   progress window titled Update Libraries and Cancel.
5. One report (`cloudlibrary::updateReportText`): the libraries updated with
   their versions, those not updated each with the reason, those left, or
   that there is nothing newer.

**What stops it:** Cancel (what was downloaded before stays, and the report
says so) and the daily download limit (`cloudlibrary::dailyDownloadsUsedUp`:
the service's answer 429 with the limit `download.account`), whose sentence,
with the time when downloads start again, is shown as the service words it.
Any other failure goes into the report and the next library is downloaded.

The list, the selection and the place in it stay. Version then has the newest
version got, unless another was chosen by hand in this window. Auto-update
fetches git sources only and gets no Community library.

## Logs

`Library browser button: Download|Insert[ (off)[: <reason>]]`; `Library browser update:
Community libraries to check: <n>`, `… <id> has a newer version <version> in
the Community library`, `… a newer version needs a sign-in`, `… getting|got
<id> <version> from the Community library`, `… getting <id> <version> failed:
<error>`, `… canceled`; `Library browser update report: <the text on one
line>`. With the places logged for the UI tests, `Library browser tile
<library>/<component> at x,y`.

## Tests

- `app.unit`: `cloud_library_data` (`updateTests`: what is newer, the daily
  limit, every kind of report).
- `core/cloud/src/tests/libraries.rs`:
  `a_used_up_daily_download_limit_is_named_in_the_services_words`, with the
  stand-in's control `/fake/library-downloads`.
- `tools/ui-community-library-test.sh` (Download, a refused one, Insert, an
  older version, a double-click), `tools/ui-community-library-pictures-test.sh`
  (Update, a second time, the daily limit),
  `tools/ui-subscriber-library-test.sh` (the sign-in question once, a version
  that needs a subscription), `tools/ui-library-link-test.sh` and
  `tools/ui-community-votes-test.sh`.
- `tools/ui-library-download-look.sh <dir>`: the pictures for a reviewer,
  light and dark.
