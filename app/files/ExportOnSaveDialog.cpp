// SPDX-License-Identifier: MIT
#include "files/ExportOnSaveDialog.hpp"

#include <algorithm>
#include <utility>

#include <QCheckBox>
#include <QDialogButtonBox>
#include <QDir>
#include <QFileInfo>
#include <QGridLayout>
#include <QHBoxLayout>
#include <QLabel>
#include <QPushButton>
#include <QStringList>
#include <QVBoxLayout>
#include <QtLogging>

#include "files/ExportOnSaveText.hpp"
#include "mcp/LogNames.hpp"
#include "platform/MacDialogs.hpp"

namespace mitcad {
namespace {

QString text(const QJsonObject& object, const char* name) { return object.value(QLatin1String(name)).toString(); }

} // namespace

QString exportOptionsText(const QString& format, const QJsonObject& options) {
  QStringList parts;
  if (format == QLatin1String("step")) {
    const QString schema = text(options, "schema");
    const QString unit = text(options, "unit");
    parts << (schema.isEmpty() ? QStringLiteral("AP214") : schema.toUpper())
          << (unit.isEmpty() ? QStringLiteral("mm") : unit);
  } else {
    const QString refinement = text(options, "refinement");
    parts << (refinement == QLatin1String("low")    ? ExportOnSaveDialog::tr("Low refinement")
              : refinement == QLatin1String("high") ? ExportOnSaveDialog::tr("High refinement")
                                                    : ExportOnSaveDialog::tr("Medium refinement"));
  }
  if (format == QLatin1String("stl")) {
    parts << (options.value(QLatin1String("ascii")).toBool() ? ExportOnSaveDialog::tr("text")
                                                             : ExportOnSaveDialog::tr("binary"));
  }
  if (format == QLatin1String("3mf")) {
    if (options.contains(QLatin1String("plates"))) {
      parts << ExportOnSaveDialog::tr("all plates");
    } else if (options.contains(QLatin1String("plate"))) {
      parts << ExportOnSaveDialog::tr("one plate");
    } else if (options.value(QLatin1String("on_bed")).toBool()) {
      parts << ExportOnSaveDialog::tr("on the print bed");
    }
  }
  const QJsonValue coordinates = options.value(QLatin1String("coordinates"));
  if (coordinates.isObject()) {
    parts << ExportOnSaveDialog::tr("in a coordinate system");
  } else if (coordinates.toString() == QLatin1String("component")) {
    parts << ExportOnSaveDialog::tr("in component coordinates");
  }
  return parts.join(QStringLiteral(", "));
}

ExportOnSaveDialog::ExportOnSaveDialog(ExportOnSaveSetup setup, QWidget* parent)
    : QDialog(parent), m_setup(std::move(setup)), m_place(m_setup.place) {
  setObjectName(QStringLiteral("exportOnSaveDialog"));
  setWindowTitle(tr("Export on Save"));
  auto* layout = new QVBoxLayout(this);
  auto* intro = new QLabel(tr("Each save of the design also writes the visible bodies as:"), this);
  intro->setWordWrap(true);
  layout->addWidget(intro);

  auto* grid = new QGridLayout;
  grid->setColumnStretch(1, 1);
  layout->addLayout(grid);
  const QStringList names = export_on_save::formats();
  for (std::size_t i = 0; i < m_rows.size(); ++i) {
    Row& entry = m_rows[i];
    entry.format = names.at(static_cast<qsizetype>(i));
    const QString name = export_on_save::formatName(entry.format);
    const bool ticked = m_setup.formats.contains(entry.format);
    entry.values = m_setup.formats.value(entry.format).toObject();
    entry.box = new QCheckBox(name, this);
    entry.box->setObjectName(QStringLiteral("exportOnSave_") + entry.format);
    entry.box->setChecked(ticked);
    entry.box->setToolTip(tr("Writes a %1 file named after the design on each save").arg(name));
    entry.summary = new QLabel(this);
    entry.options = new QPushButton(tr("Options…"), this);
    entry.options->setObjectName(QStringLiteral("exportOnSaveOptions_") + entry.format);
    entry.options->setAccessibleName(tr("%1 options").arg(name));
    entry.options->setToolTip(tr("The options File › Export has for a %1 file").arg(name));
    mac::auxiliaryButton(entry.options);
    const int line = static_cast<int>(i);
    grid->addWidget(entry.box, line, 0);
    grid->addWidget(entry.summary, line, 1);
    grid->addWidget(entry.options, line, 2);
    connect(entry.box, &QCheckBox::toggled, this, [this, i](bool on) {
      Row& changed = m_rows[i];
      if (on && changed.values.isEmpty() && m_setup.startOptions) {
        // The options the export dialog had when it was ticked.
        changed.values = m_setup.startOptions(changed.format);
      }
      showState();
    });
    connect(entry.options, &QPushButton::clicked, this, [this, i] { chooseOptions(m_rows[i]); });
  }

  auto* folderLine = new QHBoxLayout;
  auto* label = new QLabel(tr("Folder:"), this);
  m_folder = new QLabel(this);
  m_folder->setObjectName(QStringLiteral("exportOnSaveFolder"));
  m_folder->setWordWrap(true);
  m_folder->setTextInteractionFlags(Qt::TextSelectableByMouse);
  m_folderButton = new QPushButton(tr("&Folder…"), this);
  m_folderButton->setObjectName(QStringLiteral("exportOnSaveChooseFolder"));
  m_folderButton->setToolTip(tr("Chooses the folder the files go to"));
  mac::auxiliaryButton(m_folderButton);
  m_besideButton = new QPushButton(tr("&Beside the Design"), this);
  m_besideButton->setObjectName(QStringLiteral("exportOnSaveBeside"));
  m_besideButton->setToolTip(tr("Writes the files into the design's own folder"));
  mac::auxiliaryButton(m_besideButton);
  folderLine->addWidget(label);
  folderLine->addWidget(m_folder, 1);
  folderLine->addWidget(m_folderButton);
  folderLine->addWidget(m_besideButton);
  layout->addLayout(folderLine);
  connect(m_folderButton, &QPushButton::clicked, this, [this] { chooseFolder(); });
  connect(m_besideButton, &QPushButton::clicked, this, [this] {
    m_place = {QJsonObject{{QStringLiteral("in"), QStringLiteral("beside")}}, QString()};
    showState();
  });
  // The folder of a MitCad Cloud working copy is not one the user sees:
  // nothing goes beside the design there.
  m_besideButton->setVisible(!m_setup.workingCopy);
  if (export_on_save::needsFolder(m_place, m_setup.workingCopy) && !m_setup.lastFolder.isEmpty()) {
    // The one used last is offered; OK takes it.
    m_place = export_on_save::placeOf(m_setup.lastFolder, m_setup.design, m_setup.project, m_setup.workingCopy);
  }

  m_hint = new QLabel(this);
  m_hint->setObjectName(QStringLiteral("exportOnSaveHint"));
  m_hint->setWordWrap(true);
  layout->addWidget(m_hint);

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, this);
  m_ok = buttons->button(QDialogButtonBox::Ok);
  connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  layout->addWidget(buttons);
  setMinimumWidth(fontMetrics().averageCharWidth() * 72);
  showState();
  m_rows.front().box->setFocus();
}

const ExportOnSaveDialog::Row* ExportOnSaveDialog::row(const QString& format) const {
  const auto found =
      std::find_if(m_rows.begin(), m_rows.end(), [&format](const Row& entry) { return entry.format == format; });
  return found == m_rows.end() ? nullptr : &*found;
}

QCheckBox* ExportOnSaveDialog::formatBox(const QString& format) const {
  const Row* found = row(format);
  return found != nullptr ? found->box : nullptr;
}

QPushButton* ExportOnSaveDialog::optionsButton(const QString& format) const {
  const Row* found = row(format);
  return found != nullptr ? found->options : nullptr;
}

QString ExportOnSaveDialog::folderShown() const { return m_folder->text(); }

QString ExportOnSaveDialog::hint() const { return m_hint->text(); }

bool ExportOnSaveDialog::anyTicked() const {
  return std::any_of(m_rows.begin(), m_rows.end(), [](const Row& entry) { return entry.box->isChecked(); });
}

QJsonObject ExportOnSaveDialog::formats() const {
  QJsonObject chosen;
  for (const Row& entry : m_rows) {
    if (entry.box->isChecked()) {
      chosen.insert(entry.format, entry.values);
    }
  }
  return chosen;
}

void ExportOnSaveDialog::chooseOptions(Row& entry) {
  if (!m_setup.askOptions) {
    return;
  }
  if (const std::optional<QJsonObject> values = m_setup.askOptions(this, entry.format, entry.values)) {
    entry.values = *values;
    showState();
  }
}

void ExportOnSaveDialog::chooseFolder() {
  if (!m_setup.askFolder) {
    return;
  }
  QString start = m_place.chosen;
  if (start.isEmpty() && !m_setup.workingCopy && !m_setup.design.isEmpty()) {
    start = QFileInfo(m_setup.design).absolutePath();
  }
  if (start.isEmpty()) {
    start = m_setup.lastFolder;
  }
  const QString chosen = m_setup.askFolder(this, start);
  if (chosen.isEmpty()) {
    return;
  }
  m_place = export_on_save::placeOf(chosen, m_setup.design, m_setup.project, m_setup.workingCopy);
  showState();
}

void ExportOnSaveDialog::showState() {
  QStringList states;
  for (const Row& entry : m_rows) {
    const bool on = entry.box->isChecked();
    entry.summary->setText(on ? exportOptionsText(entry.format, entry.values) : QString());
    entry.options->setEnabled(on);
    states << export_on_save::formatName(entry.format) + (on ? QStringLiteral(" on") : QStringLiteral(" off"));
  }
  const bool ticked = anyTicked();
  const QString folder = export_on_save::folderText(m_place);
  m_folder->setText(folder);
  m_besideButton->setEnabled(text(m_place.folder, "in") != QLatin1String("beside") || !m_place.chosen.isEmpty());
  const bool missing = ticked && export_on_save::needsFolder(m_place, m_setup.workingCopy);
  m_ok->setEnabled(!missing);
  if (missing) {
    m_hint->setText(m_setup.workingCopy
                        ? tr("Choose a folder: the design is in MitCad Cloud and has none of its own to show.")
                        : tr("Choose a folder: the one this design uses is kept on each computer."));
  } else if (!m_place.chosen.isEmpty()) {
    m_hint->setText(tr("This folder is kept on this computer only, not in the design."));
  } else {
    m_hint->setText(tr("Files with the design's name, written in the background after each save."));
  }
  qDebug().noquote() << QStringLiteral("Export on Save dialog: %1; %2")
                            .arg(states.join(QStringLiteral(", ")),
                                 text(m_place.folder, "in") == QLatin1String("beside") ? folder
                                                                                       : logname::file(folder));
}

} // namespace mitcad
