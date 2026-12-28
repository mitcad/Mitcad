# core/cloud: MitCad Cloud projects

The client of MitCad Cloud (mitcad#1957): a hosted service that keeps
projects, file versions, rights and edit locks behind a REST API. The
API's contract is the service's OpenAPI document; `api/openapi.yaml` is a
copy of it, updated with the service, never edited here. The service's
own code is not in this repository; its address is configurable (the
application's preference `cloud/service`).

| Module | What |
|---|---|
| `http` | The checked service address (`https`, or `http` to this computer only) and one call per endpoint the app uses; the service's errors read into classes with words |
| `auth` | OAuth 2.0 authorization code with PKCE (S256) and a loopback redirect on 127.0.0.1; refresh and revocation |
| `session` | The signed-in sessions of the process: the access token in memory, refreshed before it expires and once after a 401; refreshes serialized, rotated refresh tokens handed to the app with a generation |
| `workcopy` | Working copies: the state file, fetching (B-rep blobs named by their decompressed data), the upload queue, uploads (missing blobs, then the version on its base; the project's picture `PREVIEW_FILE` first), the whole-file choices of a held upload (a save made since the choice stays and waits, mitcad#6838; so does a design written but not queued yet when an update or a choice would replace it, mitcad#6889; one written just after goes on the version its window compared, `State::earlier`, mitcad#6895, or knew where the file was missing, mitcad#7035), Move to MitCad Cloud (designs, the project's marker and its picture only, `is_moved_path`, mitcad#2467), Publish Design to MitCad Cloud (one design's copy with its stored files, `read_design`, mitcad#2470) |
| `project_files` | Which files go as files of a project (mitcad#6480): designs and MitCad's own few files, in a library's project also its pictures, JSON files and licence, as the service takes them; any other waits for no upload, and a queue an earlier MitCad stopped at one is mended when the working copy is read |
| `stores` | The files of a project's stores a design names, one list for every upload (mitcad#6461): B-rep files as they are and the drawings' 2D drafting files as zlib data, blob references of the design's version, never files of the project; read, packed, unpacked at their places and copied |
| `history` | The saved versions a move with all saved history still has to upload (mitcad#6491): noted in the working copy's state before the first one goes, sent before the waiting saves by the next upload, read again from the local project; a design whose versions cannot go any more is named and gets its newest version alone. `src/tests/history_6491.rs`: interrupted offline, by a full storage and by a cancel, a part's, with the local project gone, after someone else's save, with a design saved meanwhile |
| `rights` | Who has access and why; grants |
| `events` | The live events' WebSocket on a thread of its own (the HTTP upgrade here, tungstenite's frames over TCP or rustls), polled by the app |
| `feedback` | Feedback and bug reports (mitcad#1961): the policy's preselection, per-part visibility, the outbox, resumable attachment uploads, submitting, the user's reports, similar issues and Me Too; the report kinds open to the caller, the question kind and the vote limits (mitcad#2725); an imported assembly's files as one zip (`feedback/pack.rs`) and files added to a report already sent (`feedback/add.rs`; mitcad#7096) |
| `identity` | The installed app as an identity (mitcad-cloud#36, the service's `docs/app-identity.md`): an Ed25519 key made here (`ring`), the bot check solved (ALTCHA's proof of work), registration and key sign-in by signed challenges (`session` signs a new one when the token expires), notices of replies, the one-time web link |
| `community` | The community (mitcad#2335): the gallery's categories and licences, the search over the current publications (text, category, tags (mitcad#2386, every one must match, at most five), pages by cursor), Explore over projects (`GET /projects`: published ones, drafts too only when asked, mitcad-cloud#54), a publication's page and pictures, public and without a sign-in unless signed in with an account; the fork of a publication, or of a draft as a project, into the user's own space (an account only; `reuse` answers an earlier one) |
| `community_parts` | Insert from Community (mitcad#2360): a publication, or a draft, fetched into this computer's cache of Community parts by a reused fork and a plain download, with its record (`community-part.json`: where it came from, its licence, attribution and design versions) and `ATTRIBUTION.txt` beside its designs; taken from the cache again while its designs are at the same versions |
| `community_open` | Open from the Community (mitcad#2978, mitcad#2983): a publication's MitCad files fetched into the same cache with or without an account and without a fork (the service's `open` download, mitcad-cloud#100: a short-lived address of its own whose zip is a project folder), the zip's paths, links and sizes checked before anything is written, the record's `fork` empty |
| `spaces` | The account's spaces with its plan and their storage, and reorganizing in them (mitcad#2336, the Start page's groups): a folder made, a project or folder renamed, moved (several at once, the first refusal said), made private or public, deleted into the service's trash and restored from it (mitcad#2386); Download a Copy as a plain local folder; a project's or a design's tags and a project's description (mitcad#2387, mitcad-cloud#55) |
| `publish` | Publishing a project (mitcad#2363, mitcad#2387): the pictures and the 3D view (the designs' `.glb` files joined into one by `mitcad_gltf::join_glb`) uploaded as blobs, then the publication; a project's public page with its state (draft or published) and its designs' tags |
| `libraries` | The Community library (mitcad#2776, the service's mitcad-cloud#89): the curated tree of groups and its search by name and synonyms, the catalogue by group and words, a library's versions with their review states, its curated placement, what a new version changes against the last approved one, a library of one's own sent as a version in review through a working copy of its project, and a version fetched into the library cache as the same commit on every computer (`mitcad_vcs::library::LibraryCache::keep_snapshot`) |
| `settings` | Settings sync (mitcad#1959): the catalogue of the application's settings with their class (synced, this computer's own, a secret; `tests/settings_catalogue.rs` fails on a key in `app/` without one), the three-way merge by key, the service's sync profiles and computers, the user's library files, and this computer's state file; off until `settings_sync_start` |
| `library_votes` | Votes on and reports of the Community library's components (mitcad#1962): a component's page with its votes and open reports, a vote up, down or taken back with an account, and a report with or without one |
| `api` | The JSON commands (`core/model-api/src/reference/documents.md`, "MitCad Cloud") |
| `fake` | The in-process stand-in for the service, for tests only (the feature `fake-server`; `mitcad-cli cloud test-server` for the UI tests) |

**The app's version on every request** (mitcad#2354; the service's
`docs/app-identity.md` §9): the shared client's default headers
(`http::client()`) carry `X-MitCad-App: <version> (<platform>)`, e.g.
`X-MitCad-App: 0.72.0 (linux-x86_64)`, and the User-Agent
`MitCad/<version> (<platform>)`; the events' WebSocket upgrade sends both
too. The version is the app's release version as About shows it, set once
at start-up with `http::set_app_version` (the bridge's
`cloud_set_app_version`, from the app's `main.cpp`) before the first
request; without it (mitcad-cli, the tests) the crate's own, the
workspace's version. Both are sanitised to the contract: the version
`[0-9A-Za-z.+-]`, at most 32 characters, starting with a digit (else the
crate's own); the platform `<os>-<arch>` in lower case from
`std::env::consts`, at most 32 characters of `[0-9a-z._-]`. Nothing else
about the computer or the user is sent. The stand-in ignores the header.

Tests: `cargo test -p mitcad-cloud` runs the client against the stand-in
(`src/tests.rs`: sign-in through the loopback address, token rotation,
opening with files without access, saves and uploads, offline saves, a
lost race and its choices, the project's picture `.mitcad/preview.png`
(mitcad#2357: uploaded first, never a choice, its lock let go), a full storage, locks and requests, live
events, rights, B-rep blobs, a file shared alone, new and moved projects,
the UI scenario; `src/tests/feedback.rs`: the policy, a private design zip
that never shows publicly, a broken chunk continued, an offline report
that waits, the size limit, the duplicate key, an organisation's private
report, similar issues and Me Too; `src/tests/feedback_files.rs`
(mitcad#7096): files added to a sent report, over the limit, interrupted
and continued, refused, and an imported assembly's files as one private
zip or, too large, the report without them (the zip's paths:
`src/feedback/pack_tests.rs`; `/feedback/issues/{issue_id}/files` is in
`api/openapi.yaml` when it is next updated from the service);
`src/tests/drafting_6461.rs`: a design's 2D drafting from a save, a moved
project, one part, the saved history and a published design, and back on
another computer, in an older version's folder and in a publication opened,
the stand-in refusing any other file in a project as the service does
(`src/fake/world/project_files.rs`); `src/tests/feedback_limits.rs`
(mitcad#2725): the report kinds with a closed one, its refusal in the
service's words and never left waiting, a question answered, the votes a
board row carries under the vote limits and the board's counts with
questions; `src/tests/identity.rs`: Send Without an
Account registering a key behind the bot check, the notices, the one-time
link used once, the installation's scopes, a new key sign-in when the
token expires, also after the account became ordinary or was merged, and
the service's refusals; `src/tests/community.rs`: the gallery without a
sign-in and with an account, the search by text, category and tags, its
pages, Explore over projects with drafts (the stand-in's `GET /projects`),
a publication with its pictures, the fork with its licence rule, refused
for the app's own identity and without a sign-in, drafts only when asked in Explore over projects, a draft fetched by its project's fork,
Insert from Community's part refused without an account, fetched with its
record and attribution, taken from the cache again without a call and
fetched beside an unfinished folder with the fork reused; `src/tests/spaces.rs`:
the spaces with the plan and their storage, a folder made, projects moved
into it and back, renamed, a name already there refused, a folder never
into itself, a move partly refused, private projects refused without paid
plans (`always_public`) and without Pro (`pro_required`), made public with
a licence (`licence_required` without one), a delete with everything
below it into the trash and the restore (its name taken, its folder
deleted too), a delete refused while someone else edits in it, a personal
space's folder without grants or Restricted, the Manager role and the
space a move needs, Download a Copy, Move to MitCad Cloud as a project per
folder). The stand-in answers as the service v0.7 does (mitcad#2386,
reference/documents.md "MitCad Cloud: tags in the gallery and the trash"); it still takes a new public project without a licence, which the
service refuses (`licence_required`). Each test's files go to a folder of
its own under `build/test-scratch/cloud` (`scratch()` in `src/tests.rs`),
removed by its guard when the test ends, also when it fails; a test's
start removes its name's folders older than a day, left by a killed run.
`MITCAD_KEEP_TEST_SCRATCH=1` keeps a failed test's folder for debugging
(mitcad#5025, `src/tests/scratch_folders.rs`). `src/tests/publish.rs` also covers the project card's
details (mitcad#2387): a project's description set, listed, cleared and
too long, a design's tags set by an Editor and refused on a folder and on
another file, Publish… starting with the project's description, a draft
published by its first publication, and the 3D view: two designs' `.glb`
files joined, uploaded with the pictures and served back as one scene with
a node per design, a damaged one refused before anything is sent. The
Start page's project card is `tools/ui-start-project-card-test.sh`,
`app.ui-windows-start-project-card` and `app.ui-macos-start-project-card`
(`tools/ui-scripts/start-project-card.mitcad-ui`, `cloud test-server
--scenario groups`). In the app MitCad Cloud is off until the
person turns it on (mitcad#2322, docs/architecture.md "MitCad Cloud
projects"): no command of this crate that reaches the service runs
before that, so the UI tests below turn it on for their run
(`MITCAD_TEST_CLOUD_ENABLED=1`). The app's UI tests are `tools/ui-cloud-mitcad-test.sh`
(Linux) and the ctests `app.ui-windows-cloud-mitcad` and
`app.ui-macos-cloud-mitcad`, all running
`tools/ui-scripts/cloud-mitcad.mitcad-ui`; `tools/ui-cloud-mitcad-look.sh`
keeps every step's picture in light and dark for a review of the
journeys. Feedback's are `tools/ui-feedback-cloud-test.sh`,
`app.ui-windows-feedback-cloud` and `app.ui-macos-feedback-cloud`
(`tools/ui-scripts/feedback-cloud.mitcad-ui`), its pictures
`tools/ui-feedback-cloud-look.sh`. The Start page's Community row
(mitcad#2335) is `tools/ui-start-community-test.sh`,
`app.ui-windows-start-community` and `app.ui-macos-start-community`
(`tools/ui-scripts/start-community.mitcad-ui`, `cloud test-server
--scenario community`). Insert from Community (mitcad#2360, Browse
Components' MitCad Cloud tab) is `tools/ui-insert-community-test.sh`,
`app.ui-windows-insert-community` and `app.ui-macos-insert-community`
(`tools/ui-scripts/insert-community.mitcad-ui`, the same scenario). The MitCad Cloud card's Activity (mitcad#2347,
`src/activity.rs`, `src/tests/activity.rs`: the newest entries with the
unread count and full addresses, pages, only the unread, read marks by id
and all, nothing sent without an account or as the app's own identity,
`notification.created` on the live events) is
`tools/ui-start-activity-test.sh`, `app.ui-windows-start-activity` and
`app.ui-macos-start-activity` (`tools/ui-scripts/start-activity.mitcad-ui`,
`cloud test-server --scenario activity`: Ada's six entries, three unread;
the stand-in's controls `/fake/activity` and `/fake/activity-add`).
MitCad Cloud tutorial courses and their links (mitcad#2401,
`src/tutorial.rs`, `src/tests/tutorials.rs`: hostile tutorial links refused
with nothing sent, a link's lesson and author read from the service, a
course installed with its hash checked, unchanged, updated, left alone for
another service, removed once hidden; packages that would write outside
their folder refused) are `tools/ui-cloud-tutorial-links-test.sh`,
`app.ui-windows-cloud-tutorial-links` and `app.ui-macos-cloud-tutorial-links`
(`tools/ui-scripts/cloud-tutorial-links*.mitcad-ui`, `cloud test-server
--scenario links`: the course "Sketch basics"; the stand-in's controls
`/fake/tutorials-hide`, `/fake/tutorials-show`, `/fake/tutorials-version`).
Projects with instructions for AI assistants (mitcad#6100; the scenario
`instructions`: of unknown origin, a text the test writes first, none) are
`tools/ui-agent-content-cloud-test.sh`
(`tools/ui-scripts/agent-content-cloud.mitcad-ui`).
The Community library (mitcad#2776): `src/tests/libraries.rs` (the tree
and its search by synonyms without a sign-in, the catalogue by group, a
library refused before anything is sent while something is missing or
without an account, sent in review and hidden from the catalogue, the
same version refused in the service's words, rejected with reasons per
component and the answer in the activity, sent again and approved with a
renamed group, the placement offered back, the next version's changes,
and the version fetched as the commit a design pins); the stand-in's
scenario `libraries` and its controls `/fake/library-review` and
`/fake/libraries`; the scenario `library-versions` (mitcad#4192) has the
library approved at two versions, for a newer version of a library got
once. A component's preview carries its picture's hash as its `ETag` and
answers `If-None-Match` with it by `304`, as the service does; the control
`/fake/library-previews` (`library`) renders the current version's pictures
again without a new version (160 x 120, a new `ETag`), for Update in Insert
from Library fetching a changed picture (mitcad#4684); with `too_many` it
has every picture refused with `429` and that many seconds of `Retry-After`
(0: no more), and `/fake/state` counts the pictures asked for with an
account's sign-in and without one (`preview_reads`, mitcad#7304). The control
`/fake/library-downloads` (`used_up`) has the accounts' downloads of the day
used up (mitcad#6917): a library's files are refused with `429` in the
service's words, its page is not. The web page's
insert links (`mitcad://library/insert`, mitcad#6182) are read by
`src/link.rs` and looked up by `libraries::link_target`
(`src/tests/libraries.rs`: a component at an older version without a
sign-in or a file fetched, each missing thing by its code); the app's test
is `tools/ui-library-link-test.sh`, whose library with a table of sizes the
control `/fake/library-add` adds. A library got stays in the curated groups
(mitcad#6930, the service's mitcad-cloud#190):
`src/tests/library_groups_6930.rs` (the groups before and after it is got,
offline, moved again, with a category the placement lacks, without a
placement and for the same library from a folder); the control
`/fake/library-group-move` moves a group of the tree. The client follows the library endpoints of the
service's mitcad-cloud#89 (the review states, `/community-groups`,
`/libraries/{ref}/placement`), which `api/openapi.yaml` gets when it is
next updated from the service. Votes and reports of
components (mitcad#1962) are `src/tests/library_votes.rs`; the control
`/fake/library-votes` (`refuse`) refuses votes as the service does, and
`/fake/libraries` lists the votes and reports.
A trial version's channel (mitcad#5973, the service's mitcad-cloud#164):
`src/trials.rs` with `src/tests/trials.rs` (the newest build and its file,
each refusal as a state, the app's own identity no member, an untested
build's consent asked once, a channel's name checked before anything is
sent); the stand-in's scenario `trials` and its controls `/fake/trials-…`
(`src/fake/world/trials.rs`); `tools/ui-trial-test.sh` updates a trial from
it. The signed manifest is verified by `core/update`, not here.

Libraries for a newer MitCad (mitcad#7272): `src/tests/library_needs_7272.rs`
(the newest version that this MitCad can use is offered and downloaded, one
for a newer MitCad refused as `needs_mitcad` before any file of it, a
`min_mitcad` that is no version told and not used); the stand-in's control
`/fake/library-newer` takes `min_mitcad`.

MitCad's libraries for Pro and Enterprise subscribers (mitcad#6093, the
service's mitcad-cloud#172): `src/tests/subscriber_libraries.rs` (listed
only with `subscriber`, described to everybody; refused as
`subscription_required` signed out, without a subscription, with one that
ended and with Pro for an Enterprise library, nothing downloaded;
Enterprise opens both; a version got before inserted, resized and copied
after the end, signed out and offline, with nothing asked of the service; a
design opened without the library; a publication's `subscriber_parts`;
`subscriber_libraries_shown` beside the groups, mitcad-cloud#177: shown,
hidden, missing and changed while the application runs; the catalogue read
page by page to its end, mitcad#6700, each component once with and without
these libraries, by group, words and library); the stand-in's
scenario `subscriber-libraries` and its controls
`/fake/library-subscription`, `/fake/library-shown`,
`/fake/library-access` and `/fake/precision-pins`. `library_info` marks each version with `can_fetch`;
the account's subscription (`GET /account/subscription`) is asked only when
the page does not tell.

Dependencies beyond core/vcs's: `mitcad-gltf` (this repository's, for the
3D view), `mitcad-zip` (this repository's, for the tutorial courses'
packages), `tungstenite` (MIT OR Apache-2.0,
default features off: frames only), `ring` (directly, for SHA-256, PKCE
and random bytes; also Ed25519, the app's key), `base64`, `miniz_oxide`;
the system keychain is the app's QtKeychain, not a crate here.

Settings sync (mitcad#1959): `src/tests/settings_sync.rs` runs computers
of one account against the stand-in (a sign-in turns nothing on, two
computers on one profile and a third apart, a lost race merged by key, an
organization's locked setting, a switch on the web and back, library
files, offline), `src/tests/settings_merge.rs` the merge and the values,
`src/tests/settings_catalogue.rs` the catalogue against the application's
sources, its names in `app/cloud/SettingNames.cpp`, its settings'
controls in `app/cloud/SettingLocks.cpp` and their rows for Export Settings
in `app/framework/SettingsTransfer.cpp`. `src/settings/defaults.tsv` holds
what each synced setting is while none is stored (mitcad#6355): a setting
stored at its default is no change (`settings/values.rs`, `Likeness`), and a
new synced setting with a default of its own needs a row; a single one with
neither a row nor a reason in `NO_DEFAULT` of
`src/tests/settings_catalogue.rs` fails there (mitcad#6438). The stand-in's
part is `src/fake/world/sync.rs`; `cloud test-server --scenario sync` serves
it to `tools/ui-settings-sync-test.sh`, `app.ui-windows-settings-sync` and
`app.ui-macos-settings-sync` (`tools/ui-scripts/settings-sync.mitcad-ui`),
`--scenario sync-second` to the first two for a computer that takes a
profile (`settings-sync-second.mitcad-ui`).
