// SPDX-License-Identifier: MIT
#pragma once

// CNC Libraries (docs/cam.md "The CNC Libraries window", mitcad#7226): one
// window with the tabs Tools, Machines, Holders, Fixtures, Templates and
// Cutting Data. Each lists its items by the place they live in, as the
// print managers do and with their code (CamLibraryPanel): This design,
// This project, My library and Built-in. Tools is the tool libraries and
// tool cribs (CamToolLibraryDialog); Machines a machine's settings, tools
// and files (CamMachinesDialog as the tab's page); Holders and Fixtures an
// item with its picture, a fixture put into the design for a setup;
// Templates what a template brings; Cutting Data the speeds and feeds of
// each place (CamCuttingDataPage). A tab is read when it is shown.

#include <QDialog>
#include <QJsonObject>
#include <QString>

#include "../print/PrintLibrary.hpp"

#include "CamMachinesDialog.hpp"

class QComboBox;
class QLabel;
class QPushButton;
class QStackedWidget;
class QTabWidget;

namespace mitcad {

class CamToolLibraryDialog;
class CamHolderPicture;
class CamFixturePicture;
class CamCuttingDataPage;
class CamLibraryPanel;

class CamLibrariesDialog : public QDialog {
  Q_OBJECT

public:
  enum class Tab { Tools, Machines, Holders, Fixtures, Templates, CuttingData };

  // `host` as the Tool Library takes it (a design's model, or one holding
  // no design with `design` false); the window opens on `tab`.
  CamLibrariesDialog(CamMachinesDialog::Host host, Tab tab, QWidget* parent = nullptr);

  // The Tools tab, for a setup's Update Tools from Crib….
  CamToolLibraryDialog* toolLibrary() const { return m_tools; }
  // Shows a machine of the design in the Machines tab.
  void showDesignMachine(const QString& id);
  // The Fixtures tab's setup an inserted fixture is for.
  void setFixtureSetup(int setup);

protected:
  // Tools dragged from a machine's table onto another machine of the list.
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  // Reads the tab's items again: another tab, or another computer, may
  // have changed them.
  void refreshTab(Tab tab);

  // Machines: the page of the selected machine's place, and the list after
  // a page read its machines again.
  QWidget* machinesTab();
  CamMachinesDialog* machinesOf(const QString& library);
  void showMachine();
  void followMachines();
  bool copyMachine(const LibraryItem& item, const QString& place);
  // Machines' Open in Tools Tab: the machine's tools in the Tools tab.
  void showTools(const QString& library, const QString& machine);

  QWidget* holdersTab();
  void showHolder();
  QWidget* fixturesTab();
  void showFixture();
  void insertFixture();
  QWidget* templatesTab();
  void showTemplate();
  QWidget* cuttingDataTab();
  // The button that opens the folder an item's file is in.
  QPushButton* folderButton(const QString& objectName, const QString& text, CamLibraryPanel* panel);

  CamMachinesDialog::Host m_host;
  QString m_opening; // the library Machine Library… opens on; the design's first when empty
  QTabWidget* m_tabs = nullptr;
  CamToolLibraryDialog* m_tools = nullptr;
  CamLibraryPanel* m_machines = nullptr;
  QStackedWidget* m_machineStack = nullptr;
  CamMachinesDialog* m_libraryMachines = nullptr;
  CamMachinesDialog* m_designMachines = nullptr; // none without a design
  bool m_followPending = false;  // followMachines is to run
  bool m_following = false;      // the list follows the page: showMachine leaves it
  QString m_deleted;             // the machine of My library being deleted, for the default
  CamLibraryPanel* m_holders = nullptr;
  QLabel* m_holderDetails = nullptr;
  CamHolderPicture* m_holderPicture = nullptr;
  CamLibraryPanel* m_fixtures = nullptr;
  QLabel* m_fixtureDetails = nullptr;
  CamFixturePicture* m_fixturePicture = nullptr;
  QComboBox* m_fixtureSetup = nullptr;
  QPushButton* m_insertFixture = nullptr;
  CamLibraryPanel* m_templates = nullptr;
  QLabel* m_templateDetails = nullptr;
  CamLibraryPanel* m_cutting = nullptr;
  CamCuttingDataPage* m_cuttingData = nullptr; // the shop's numbers (calculator C1)
};

} // namespace mitcad
