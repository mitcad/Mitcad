// SPDX-License-Identifier: MIT
#include "VersionDialogs.hpp"

#include <QCheckBox>
#include <QDialog>
#include <QDialogButtonBox>
#include <QDir>
#include <QFileDialog>
#include <QFileInfo>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QShortcut>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/AppSettings.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Theme.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// A summary line git and the history list show whole.
constexpr int kSummaryLength = 72;

QLabel* note(const QString& text) {
  auto* label = new QLabel(text);
  label->setWordWrap(true);
  return label;
}

// The longest name of a milestone (core/vcs, MAX_MILESTONE_NAME).
constexpr int kMilestoneNameLength = 40;

// The field of a milestone's name.
QLineEdit* milestoneName(const QString& name) {
  auto* field = new QLineEdit(name);
  field->setObjectName(QStringLiteral("milestoneName"));
  field->setAccessibleName(QObject::tr("Milestone name"));
  field->setMaxLength(kMilestoneNameLength);
  return field;
}

// Why the name in that field cannot be taken: hidden until it cannot.
QLabel* nameProblem() {
  auto* label = note(QString());
  setWarningStyleSheet(label);
  label->hide();
  return label;
}

// Whether the name in `field` can be a milestone's: there is one, and none
// of `taken` has it, letter case aside, which `problem` says.
bool checkMilestoneName(const QLineEdit* field, const QStringList& taken, QLabel* problem) {
  const QString name = field->text().trimmed();
  const bool free = !taken.contains(name, Qt::CaseInsensitive);
  if (problem != nullptr) {
    problem->setText(free ? QString() : QObject::tr("This design has a milestone with this name already."));
    problem->setVisible(!free);
  }
  return !name.isEmpty() && free;
}

} // namespace

std::optional<VersionSettings> askVersionAuthor(QWidget* parent, const VersionSettings& settings) {
  QDialog dialog(parent);
  dialog.setWindowTitle(QObject::tr("Version Author"));
  auto* layout = new QVBoxLayout(&dialog);
  layout->addWidget(note(QObject::tr("Every version of a project records who made it: a name and an email "
                                     "address. Neither this project nor git names anyone yet.")));
  auto* form = new QFormLayout;
  auto* name = new QLineEdit(settings.name);
  auto* email = new QLineEdit(settings.email);
  form->addRow(QObject::tr("&Name:"), name);
  form->addRow(QObject::tr("E&mail:"), email);
  layout->addLayout(form);
  auto* warning = note(QObject::tr("The email address is part of every version: anyone the project is "
                                   "shared with, or who sees a repository it is pushed to, sees it. A "
                                   "no-reply address can be used instead."));
  setWarningStyleSheet(warning);
  layout->addWidget(warning);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  layout->addWidget(buttons);
  const auto check = [&] {
    buttons->button(QDialogButtonBox::Ok)
        ->setEnabled(!name->text().trimmed().isEmpty() && email->text().trimmed().contains(QLatin1Char('@')));
  };
  check();
  QObject::connect(name, &QLineEdit::textChanged, &dialog, check);
  QObject::connect(email, &QLineEdit::textChanged, &dialog, check);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  name->setFocus();
  qInfo().noquote() << QStringLiteral("Version author dialog: git has none");
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qInfo().noquote() << QStringLiteral("Version author dialog cancelled");
    return std::nullopt;
  }
  VersionSettings chosen = settings;
  chosen.name = name->text().trimmed();
  chosen.email = email->text().trimmed();
  return chosen;
}

std::optional<VersionDescription> askVersionDescription(QWidget* parent, const QString& file, const QString& automatic,
                                                        const QStringList& milestones) {
  QDialog dialog(parent);
  dialog.setWindowTitle(QObject::tr("Save with Description"));
  auto* layout = new QVBoxLayout(&dialog);
  layout->addWidget(note(QObject::tr("Saves %1 and records a version with this description. Its first line "
                                     "is what the version list shows.")
                             .arg(file)));
  auto* text = new QPlainTextEdit;
  text->setPlaceholderText(automatic);
  text->setTabChangesFocus(true);
  layout->addWidget(text);
  // The version as a milestone (mitcad#8118); its note is the description.
  auto* milestoneRow = new QHBoxLayout;
  auto* milestone = new QCheckBox(QObject::tr("&Mark as milestone"));
  milestone->setObjectName(QStringLiteral("saveVersionMilestone"));
  milestone->setToolTip(QObject::tr("Marks the saved version as a point to find again in Version History; the "
                                    "description is its note"));
  auto* name = milestoneName(QString());
  name->setPlaceholderText(QObject::tr("Milestone name"));
  name->setEnabled(false);
  milestoneRow->addWidget(milestone);
  milestoneRow->addWidget(name, 1);
  layout->addLayout(milestoneRow);
  QLabel* problem = nameProblem();
  layout->addWidget(problem);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* save = buttons->button(QDialogButtonBox::Ok);
  save->setText(QObject::tr("Save"));
  save->setToolTip(QKeySequence(Qt::CTRL | Qt::Key_Return).toString(QKeySequence::NativeText));
  layout->addWidget(buttons);
  const auto check = [&] {
    const bool named = checkMilestoneName(name, milestones, milestone->isChecked() ? problem : nullptr);
    if (!milestone->isChecked()) {
      problem->hide();
    }
    save->setEnabled(!milestone->isChecked() || named);
  };
  QObject::connect(milestone, &QCheckBox::toggled, &dialog, [&](bool on) {
    name->setEnabled(on);
    if (on) {
      name->setFocus();
    }
    check();
  });
  QObject::connect(name, &QLineEdit::textChanged, &dialog, check);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  // Return inserts a newline; Command+Return on macOS (Ctrl elsewhere) saves.
  for (const QKeySequence& key : {QKeySequence(Qt::CTRL | Qt::Key_Return), QKeySequence(Qt::CTRL | Qt::Key_Enter)}) {
    QObject::connect(new QShortcut(key, &dialog), &QShortcut::activated, save, &QPushButton::click);
  }
  dialog.resize(520, 260);
  text->setFocus();
  qInfo().noquote() << QStringLiteral("Save with Description dialog: %1")
                           .arg(automatic.section(QLatin1Char('\n'), 0, 0));
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qInfo().noquote() << QStringLiteral("Save with Description cancelled");
    return std::nullopt;
  }
  return VersionDescription{text->toPlainText().trimmed(),
                            milestone->isChecked() ? name->text().trimmed() : QString()};
}

std::optional<MilestoneText> askMilestone(QWidget* parent, const QString& title, const QString& text,
                                          const QString& name, const QStringList& milestones, bool noteAsked) {
  QDialog dialog(parent);
  dialog.setWindowTitle(title);
  auto* layout = new QVBoxLayout(&dialog);
  layout->addWidget(note(text));
  auto* form = new QFormLayout;
  auto* nameField = milestoneName(name);
  form->addRow(QObject::tr("&Name:"), nameField);
  QLabel* problem = nameProblem();
  form->addRow(QString(), problem);
  QPlainTextEdit* noteField = nullptr;
  if (noteAsked) {
    noteField = new QPlainTextEdit;
    noteField->setObjectName(QStringLiteral("milestoneNote"));
    noteField->setPlaceholderText(QObject::tr("Optional"));
    noteField->setTabChangesFocus(true);
    form->addRow(QObject::tr("N&ote:"), noteField);
  }
  layout->addLayout(form);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  layout->addWidget(buttons);
  const auto check = [&] { ok->setEnabled(checkMilestoneName(nameField, milestones, problem)); };
  check();
  QObject::connect(nameField, &QLineEdit::textChanged, &dialog, check);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  // As Save with Description: Return in the note inserts a newline.
  for (const QKeySequence& key : {QKeySequence(Qt::CTRL | Qt::Key_Return), QKeySequence(Qt::CTRL | Qt::Key_Enter)}) {
    QObject::connect(new QShortcut(key, &dialog), &QShortcut::activated, ok, &QPushButton::click);
  }
  dialog.resize(460, noteAsked ? 260 : 140);
  nameField->selectAll();
  nameField->setFocus();
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return std::nullopt;
  }
  return MilestoneText{nameField->text().trimmed(),
                       noteField != nullptr ? noteField->toPlainText().trimmed() : QString()};
}

std::optional<ExternalChange> askExternalChange(QWidget* parent, const QString& file, bool newerVersion,
                                                bool unrecorded) {
  QMessageBox box(QMessageBox::Warning, QObject::tr("MitCad"),
                  QObject::tr("%1 has changed since you opened it.").arg(file), QMessageBox::Cancel, parent);
  QString details = newerVersion ? QObject::tr("The project's history has a newer version of it (saved by "
                                               "another MitCad, or brought in with git).")
                                 : QObject::tr("The file in the folder was changed by another program.");
  details += QLatin1Char(' ');
  details += unrecorded ? QObject::tr("Save as New Version records that change as a version first, then yours "
                                      "on top, so both stay in the history.")
                        : QObject::tr("Save as New Version records yours on top of it; it stays in the history.");
  box.setInformativeText(details);
  QPushButton* version = box.addButton(QObject::tr("Save as &New Version"), QMessageBox::AcceptRole);
  QPushButton* copy = box.addButton(QObject::tr("Save &As…"), QMessageBox::AcceptRole);
  QPushButton* compare = box.addButton(QObject::tr("C&ompare"), QMessageBox::ActionRole);
  box.setDefaultButton(copy);
  prepareModal(&box);
  execDialog(&box);
  if (box.clickedButton() == version) {
    return ExternalChange::NewVersion;
  }
  if (box.clickedButton() == copy) {
    return ExternalChange::SaveAs;
  }
  if (box.clickedButton() == compare) {
    return ExternalChange::Compare;
  }
  return std::nullopt;
}

void showComparison(QWidget* parent, const QString& title, const QString& text) {
  QDialog dialog(parent);
  dialog.setWindowTitle(title);
  auto* layout = new QVBoxLayout(&dialog);
  auto* view = new QPlainTextEdit(text);
  view->setReadOnly(true);
  view->setLineWrapMode(QPlainTextEdit::NoWrap);
  layout->addWidget(view);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Close);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  layout->addWidget(buttons);
  dialog.resize(640, 420);
  prepareModal(&dialog);
  execDialog(&dialog);
}

std::optional<bool> askRestoreVersion(QWidget* parent, const QString& file, const QString& version,
                                      const QString& when, int next, bool modified) {
  QMessageBox box(QMessageBox::Question, QObject::tr("Restore Version"),
                  QObject::tr("Restore %1 of %2?").arg(version, file), QMessageBox::Cancel, parent);
  QString details = QObject::tr("The design as it was in %1 (saved %2) becomes the latest version, v%3. The "
                                "versions since stay in the history.")
                        .arg(version, when)
                        .arg(next);
  QPushButton* restore = nullptr;
  QPushButton* discard = nullptr;
  if (modified) {
    details += QLatin1Char(' ');
    details += QObject::tr("The open design has unsaved changes: Save and Restore records them as a version "
                           "first; Discard and Restore drops them.");
    restore = box.addButton(QObject::tr("&Save and Restore"), QMessageBox::AcceptRole);
    discard = box.addButton(QObject::tr("&Discard and Restore"), QMessageBox::DestructiveRole);
  } else {
    restore = box.addButton(QObject::tr("&Restore"), QMessageBox::AcceptRole);
  }
  box.setInformativeText(details);
  box.setDefaultButton(restore);
  qInfo().noquote() << QStringLiteral("Restore dialog: %1 of %2%3")
                           .arg(version, logname::file(file),
                                modified ? QStringLiteral(" (unsaved changes)") : QString());
  prepareModal(&box);
  execDialog(&box);
  if (box.clickedButton() == restore) {
    return true;
  }
  if (discard != nullptr && box.clickedButton() == discard) {
    return false;
  }
  qInfo().noquote() << QStringLiteral("Restore cancelled");
  return std::nullopt;
}

QString automaticVersionMessage(const QString& file, const QStringList& steps) {
  const QString plain = QObject::tr("Save %1").arg(file);
  QStringList distinct;
  for (const QString& step : steps) {
    if (distinct.isEmpty() || distinct.last() != step) {
      distinct << step;
    }
  }
  if (distinct.isEmpty()) {
    return plain;
  }
  QString summary = plain + QStringLiteral(": ") + distinct.first();
  qsizetype shown = 1;
  while (shown < distinct.size()) {
    const QString next = summary + QStringLiteral(", ") + distinct[shown];
    const QString more = QObject::tr(" and %1 more").arg(distinct.size() - shown - 1);
    if ((shown + 1 < distinct.size() ? next + more : next).size() > kSummaryLength) {
      break;
    }
    summary = next;
    ++shown;
  }
  if (shown == distinct.size()) {
    return summary;
  }
  summary += QObject::tr(" and %1 more").arg(distinct.size() - shown);
  QStringList lines;
  for (const QString& step : distinct) {
    lines << QStringLiteral("- ") + step;
  }
  return summary + QStringLiteral("\n\n") + lines.join(QLatin1Char('\n'));
}

} // namespace mitcad
