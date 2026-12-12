// SPDX-License-Identifier: MIT
#pragma once

#include <QDialog>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QVector>

#include "../framework/MessageLog.hpp"
#include "PrintImportSummary.hpp"

class QPushButton;

namespace mitcad {

// Details… of an import from a slicer (mitcad#654, mitcad#655): the whole
// report (PrintImportSummary: its title and the sections that have
// something, under bold headings) in a small read-only view titled
// Import Details, with Copy (the report to the clipboard) and Close. Logs
// "Import details opened: <n> lines", each line as "Import details:
// <line>", its buttons' places ("Import details copy at x,y", `close`)
// and "Import details closed". The same view shows a message's details
// (mitcad#4397, MessageDetails: a send's warnings, Send Details), logged
// by their own name (`Send details opened: <n> lines`, ...).
class ImportDetailsDialog : public QDialog {
  Q_OBJECT

public:
  ImportDetailsDialog(const PrintImportSummary& summary, QWidget* parent = nullptr);
  ImportDetailsDialog(const MessageDetails& details, QWidget* parent = nullptr);

  // Shows the report modally (a sheet on macOS) and logs it.
  static void showReport(const PrintImportSummary& summary, QWidget* parent);
  // Shows a message's details the same way (mitcad#4397).
  static void showDetails(const MessageDetails& details, QWidget* parent);

protected:
  void showEvent(QShowEvent* event) override;

private:
  void build(const QString& window, const QString& title, const QVector<QPair<QString, QStringList>>& sections);
  void logPlaces();
  static void present(ImportDetailsDialog& dialog, const QString& report);

  QString m_log = QStringLiteral("Import details"); // what its log lines start with
  QString m_report;
  QPushButton* m_copy = nullptr;
  QPushButton* m_close = nullptr;
};

} // namespace mitcad
