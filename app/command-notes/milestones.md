# Milestones (mitcad#8118, GitHub #2106)

A version of a design named as a point to find again
(`core/model-api/src/reference/documents.md`, "Milestones of designs"),
beside the releases (`app/COMMANDS-3.md`, "Releases in Version History").

- **Version History** (`files/VersionHistory.cpp`): the **Milestone** column
  after Release (the note in its tooltip and in the version's details) and
  the check **Milestones only** (`versionHistoryMilestonesOnly`) above the
  list, on while the design has a milestone. The filter hides rows and keeps
  them in the list, so a version's comparison is with the version before it,
  not with the row above. A selected row that is left out gives the selection
  to the first one shown.
- **Mark as Milestone…** (Alt+L, `versionHistoryMarkMilestone`) asks the name
  and the note (`askMilestone`, `files/VersionDialogs.cpp`). For the latest
  version, with unsaved changes in the open design, the dialog says that they
  are not in it. A row's context menu has **Rename Milestone…** and **Remove
  Milestone**, which asks first, or Mark as Milestone….
- **Save with Description…**: the check **Mark as milestone**
  (`saveVersionMilestone`) with the name; the description is the note. The
  version is marked once it is recorded (`MainWindow::markSavedMilestone`),
  also in Edit in Place. A save that records no version because nothing
  changed marks the latest one. A name that is taken is said in the dialog,
  and Save is off.
- **Linked components**: `markChangedLinks` puts the milestone whose content
  a link took into `DocumentSnapshot::Component::milestone`
  (`milestonesOfLinks`: the vcs `milestone_of` with the link's digest), and
  the row's text ends with it (`browser_variants::rowText`), its tooltip has
  `Milestone: <name>`. The out-of-date mark is beside it. After a milestone
  or a sync changed, every window asks again (`showMilestonesOfLinks`).
- **Move Project to MitCad Cloud** says that the milestones stay in the local
  project, as it says of releases.
- **Log:** `Version History milestones of part.mitcad: Before fillets v2
  abc1234 | As tested v4 def5678` (`none`), `Version History milestones only:
  v4 v2` (`off`), `Version History mark milestone dialog: v2 (abc1234)`,
  `Milestone marked: Before fillets of part.mitcad v2, recorded as 1234abc`
  (`renamed`, `removed`), `Milestone not marked: <why>`, `Browser milestone of
  Root/part:1: Before fillets` (`none`).
- **Test:** `tools/ui-milestones-test.sh` (Docked and Floating).
