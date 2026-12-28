// SPDX-License-Identifier: MIT
#pragma once

// The Export on Save window (mitcad#7241,
// app/command-notes/export-on-save.md): Design Settings › Export on Save in
// the Browser, its menu, and Manage › Design. STEP, STL and 3MF, any of
// them ticked, each with Options… (File › Export's own, given by the
// window), and the folder the files go to. Nothing changes until OK, which
// the caller turns into one `set_export_on_save` and this computer's folder.
//
// Logs "Export on Save dialog: STEP off, STL on, 3MF off; Beside the design"
// as it opens and with every change.

#include <array>
#include <functional>
#include <optional>

#include <QCoreApplication>
#include <QDialog>
#include <QJsonObject>
#include <QString>

#include "files/ExportOnSave.hpp"

class QCheckBox;
class QLabel;
class QPushButton;

namespace mitcad {

// What the window starts with and asks.
struct ExportOnSaveSetup {
  QString design;           // the design's file; empty before its first save
  QString project;          // its project's folder; empty in none
  bool workingCopy = false; // in a MitCad Cloud working copy
  QJsonObject formats;      // the `export_on_save` query's
  export_on_save::FolderPlace place;
  QString lastFolder; // the folder chosen last for any design
  // A format's options as the export dialog had them last.
  std::function<QJsonObject(const QString& format)> startOptions;
  // Options…: File › Export's options of the format; none when cancelled.
  std::function<std::optional<QJsonObject>(QWidget* parent, const QString& format, const QJsonObject& options)>
      askOptions;
  // Folder…: the system's folder dialog; empty when cancelled.
  std::function<QString(QWidget* parent, const QString& start)> askFolder;
};

class ExportOnSaveDialog : public QDialog {
  Q_DECLARE_TR_FUNCTIONS(mitcad::ExportOnSaveDialog)

public:
  explicit ExportOnSaveDialog(ExportOnSaveSetup setup, QWidget* parent = nullptr);

  // As the window leaves them: the formats ticked, each with its options,
  // and the folder.
  QJsonObject formats() const;
  const export_on_save::FolderPlace& place() const { return m_place; }

  QCheckBox* formatBox(const QString& format) const;
  QPushButton* optionsButton(const QString& format) const;
  QPushButton* folderButton() const { return m_folderButton; }
  QPushButton* besideButton() const { return m_besideButton; }
  QPushButton* okButton() const { return m_ok; }
  QString folderShown() const;
  QString hint() const;

private:
  struct Row {
    QString format;
    QCheckBox* box = nullptr;
    QLabel* summary = nullptr;
    QPushButton* options = nullptr;
    QJsonObject values;
  };
  const Row* row(const QString& format) const;
  void chooseOptions(Row& entry);
  void chooseFolder();
  void showState();
  bool anyTicked() const;

  ExportOnSaveSetup m_setup;
  export_on_save::FolderPlace m_place;
  std::array<Row, 3> m_rows;
  QLabel* m_folder = nullptr;
  QPushButton* m_folderButton = nullptr;
  QPushButton* m_besideButton = nullptr;
  QLabel* m_hint = nullptr;
  QPushButton* m_ok = nullptr;
};

// A format's options in a few words: "AP214, mm", "Medium refinement,
// binary", "Medium refinement, on the print bed".
QString exportOptionsText(const QString& format, const QJsonObject& options);

} // namespace mitcad
