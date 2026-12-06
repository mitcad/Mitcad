// SPDX-License-Identifier: MIT
#pragma once

// File › Project › Export Drawing Pack… (mitcad#3493, app/COMMANDS.md
// "Export Drawing Pack"): the dialog. Above, the pack's folder, its
// prefix (a pack number) and the date and time put once before every
// file's name, and the STEP and 3MF options. In the middle, the project's
// designs: a design checked is read (its saved file, or the saved version
// chosen in its Version column) and shows its components and bodies, each
// with what it offers in the columns STEP, 3MF, Drawing PDFs, Face DXFs
// (the planar faces picked in the design's window) and Flat Pattern DXFs;
// what it does not offer is a dash with the reason as its tooltip. Under
// each body, its planar faces (mitcad#3531), each with a Face DXFs box of
// its own, so that a design open in no window gives face DXFs too. Below,
// the files the pack writes, named before anything is written: a name
// taken twice in the pack or already in the folder waits for a choice (Add
// a number, Skip, Replace for a file in the folder), and Export waits with
// it. Export writes the files design by design; each file then says
// Written, or Failed with the reason, and Retry Failed writes the failed
// ones again (never a written one, never over a file without Replace).
// Nothing changes a design.
//
// Logged for the UI tests: "Export Drawing Pack opened: <n> design(s) in
// <project>", "Export Drawing Pack read <design> (<version>): <rows>",
// "Export Drawing Pack files: <name> [<state>] | …" whenever they change,
// "Export Drawing Pack: wrote <n> of <m>, <k> failed".

#include <functional>

#include <QDialog>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

#include "DrawingPackItems.hpp"

class QCheckBox;
class QComboBox;
class QLabel;
class QLineEdit;
class QPushButton;
class QTreeWidget;
class QTreeWidgetItem;

namespace mitcad {

// A design of the project as the dialog lists it.
struct DrawingPackDesign {
  QString path;          // in the project ('/')
  bool unsaved = false;  // open in a window with unsaved changes
};

// A saved version of a design, for the Version column.
struct DrawingPackVersion {
  QString id;
  QString label; // its date and summary
};

// What the dialog asks of its window.
struct DrawingPackHost {
  // The saved versions of a design, newest first; none when the project
  // keeps none.
  std::function<QVector<DrawingPackVersion>(const QString& path)> versions;
  // Reads a design at a version (empty: its saved file) and answers what
  // it offers a pack (pack::survey); false with the reason in `error`
  // (empty when cancelled).
  std::function<bool(const QString& path, const QString& version, QJsonObject& survey, QString& error)> read;
  // Names the outputs (pack::nameOutputs): the number of taken names
  // without a choice.
  std::function<int(QVector<pack::Output>& outputs, const QString& prefix, const QString& stamp,
                    const QString& folder)>
      name;
  // Writes the outputs of one design read at a version (pack::writeOutputs
  // on the design read); false when cancelled.
  std::function<bool(const QString& path, const QString& version, QVector<pack::Output*>& outputs,
                     const QString& folder, const pack::Options& options)>
      write;
  // The folder chosen in the system's dialog; empty when cancelled.
  std::function<QString(const QString& start)> chooseFolder;
};

class DrawingPackDialog : public QDialog {
  Q_OBJECT
public:
  DrawingPackDialog(const QString& project, const QVector<DrawingPackDesign>& designs,
                    const QVector<pack::PickedFace>& faces, const QString& startFolder, const QString& stamp,
                    DrawingPackHost host, QWidget* parent = nullptr);

  QString folder() const;
  QString prefix() const;
  // Whether the date and time go before the names.
  bool dated() const;
  pack::Options options() const;
  // The choices the window kept from the last pack.
  void setChoices(const QString& prefix, bool dated, const pack::Options& options);
  const QVector<pack::Output>& outputs() const { return m_outputs; }

  // For the tests: a design's row checked (and read) or unchecked; a
  // row's kind checked (a row: "design", a component's or a body's uid,
  // a planar face's pack::faceKey); a taken name's choice; Export and
  // Retry Failed.
  void includeDesign(const QString& path, bool included);
  bool checkKind(const QString& path, const QString& row, pack::Kind kind, bool checked);
  void resolve(int output, const QString& resolution);
  void exportPack();
  void retryFailed();
  QString message() const;
  bool exportEnabled() const;

private:
  QTreeWidgetItem* designItem(const QString& path) const;
  void readDesign(QTreeWidgetItem* design);
  void fillDesign(QTreeWidgetItem* design, const QJsonObject& survey);
  void setKindCell(QTreeWidgetItem* item, const QJsonObject& row, pack::Kind kind, bool checked);
  void collectOutputs();
  void rename();
  void showOutputs();
  void refresh();
  void writeWaiting(bool failedOnly);
  QVector<pack::PickedFace> facesOf(const QString& path) const;

  QString m_project;
  QVector<pack::PickedFace> m_faces;
  DrawingPackHost m_host;
  QString m_stampText;
  QLineEdit* m_folder = nullptr;
  QPushButton* m_chooseFolder = nullptr;
  QLineEdit* m_prefix = nullptr;
  QCheckBox* m_dated = nullptr;
  QComboBox* m_schema = nullptr;
  QComboBox* m_refinement = nullptr;
  QTreeWidget* m_designs = nullptr;
  QTreeWidget* m_files = nullptr;
  QLabel* m_message = nullptr;
  QPushButton* m_export = nullptr;
  QPushButton* m_retry = nullptr;
  QPushButton* m_close = nullptr;
  QVector<pack::Output> m_outputs;
  int m_unresolved = 0;
  bool m_building = false;
  bool m_ran = false;
  bool m_running = false;
  QString m_runMessage;
  QString m_logged;
};

} // namespace mitcad
