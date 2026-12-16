// SPDX-License-Identifier: MIT
#pragma once

// Libraries (CNC › Setup; docs/cam.md "The Libraries window", design
// `MitCad machine library + tool library - design.md` ML1): one window with
// the tabs Tools, Machines, Holders and Fixtures. Tools is the Tool Library (standard
// libraries, tool cribs, This Design); Machines lists the machines of your
// library, the project's or the design's with their settings (Edit
// Machine…, New, Duplicate, Delete, Add to Design, Save to Library, Import
// and Export, Default for new setups), their tools one click away in the
// Tools tab (Open in Tool Library); Holders shows your own holders, saved
// from parts, and the common ones of the holder library; Fixtures your own
// vises, clamps and plates, put into the design for a setup (FX2).

#include <QDialog>
#include <QJsonObject>
#include <QString>

#include "CamMachinesDialog.hpp"

class QComboBox;
class QLabel;
class QListWidget;
class QPushButton;
class QStackedWidget;
class QTabWidget;
class QTreeWidget;

namespace mitcad {

class CamToolLibraryDialog;
class CamHolderPicture;
class CamFixturePicture;
class CamCuttingDataPage;

class CamLibrariesDialog : public QDialog {
  Q_OBJECT

public:
  enum class Tab { Tools, Machines, Holders, Fixtures, CuttingData };

  // `host` as the Tool Library takes it (a design's model, or one holding
  // no design with `design` false); the window opens on `tab`.
  CamLibrariesDialog(CamMachinesDialog::Host host, Tab tab, QWidget* parent = nullptr);

  // The Tools tab, for a setup's Update Tools from Crib….
  CamToolLibraryDialog* toolLibrary() const { return m_tools; }
  // The Machines tab's design machines (none without a design).
  CamMachinesDialog* designMachines() const { return m_designMachines; }
  // The Fixtures tab's setup an inserted fixture is for.
  void setFixtureSetup(int setup);

private:
  // Machines: which machines the tab lists (the source list's entry).
  void showMachineSource();
  // Machines' Open in Tool Library: the machine's tools in the Tools tab.
  void showTools(const QString& library, const QString& machine);
  // Holders.
  void fillHolders();
  void showHolder();
  // Fixtures.
  QWidget* fixturesPage();
  void fillFixtures();
  void showFixture();
  void insertFixture();

  CamMachinesDialog::Host m_host;
  QTabWidget* m_tabs = nullptr;
  CamToolLibraryDialog* m_tools = nullptr;
  QComboBox* m_source = nullptr;
  QStackedWidget* m_machineStack = nullptr;
  CamMachinesDialog* m_libraryMachines = nullptr;
  CamMachinesDialog* m_designMachines = nullptr; // none without a design
  QTreeWidget* m_holders = nullptr;
  QLabel* m_holderDetails = nullptr;
  CamHolderPicture* m_holderPicture = nullptr;
  QJsonObject m_holderLibrary; // the `cam_holders` query's
  QListWidget* m_fixtures = nullptr;
  QLabel* m_fixtureDetails = nullptr;
  CamFixturePicture* m_fixturePicture = nullptr;
  QComboBox* m_fixtureSetup = nullptr;
  QPushButton* m_insertFixture = nullptr;
  QString m_fixtureFolder;
  CamCuttingDataPage* m_cuttingData = nullptr; // the shop's numbers (calculator C1)
};

} // namespace mitcad
