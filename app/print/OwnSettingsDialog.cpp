// SPDX-License-Identifier: MIT
#include "OwnSettingsDialog.hpp"
#include "framework/ModelMessages.hpp"

#include <exception>
#include <utility>

#include <QHBoxLayout>
#include <QJsonArray>
#include <QJsonValue>
#include <QLabel>
#include <QPoint>
#include <QPushButton>
#include <QStringList>
#include <QVBoxLayout>
#include <QtLogging>

#include "../browser/DocumentHost.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Icons.hpp"
#include "../framework/IdleCall.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../mcp/LogNames.hpp"
#include "../platform/MacDialogs.hpp"
#include "NozzleAssignments.hpp"
#include "PrintLibrary.hpp"
#include "SettingsForm.hpp"

namespace mitcad {
namespace {

QString text(const QJsonObject& object, const char* field) {
  return object.value(QLatin1String(field)).toString();
}

} // namespace

OwnSettingsDialog::OwnSettingsDialog(DocumentHost& host, QWidget* parent) : QDialog(parent), m_host(host) {
  setWindowIcon(themeIcon(QStringLiteral("print-3d")));
  resize(720, 560);
  auto* layout = new QVBoxLayout(this);
  // A print plate's nozzles (mitcad#6676), over its process values.
  m_nozzles = new NozzleAssignments;
  m_nozzles->hide();
  layout->addWidget(m_nozzles);
  m_form = new SettingsForm;
  layout->addWidget(m_form, 1);
  m_message = new QLabel;
  m_message->setWordWrap(true);
  setErrorStyleSheet(m_message);
  m_message->hide();
  layout->addWidget(m_message);
  auto* buttons = new QHBoxLayout;
  buttons->addStretch(1);
  m_close = new QPushButton(tr("Close"));
  buttons->addWidget(m_close);
  layout->addStretch(0);
  layout->addLayout(buttons);
  // Enter in a field saves it: no button takes Enter.
  mac::auxiliaryButton(m_close);
  mac::styleDialog(this);
  connect(m_form, &SettingsForm::valueChanged, this, &OwnSettingsDialog::edit);
  connect(m_nozzles, &NozzleAssignments::assigned, this, &OwnSettingsDialog::assignNozzles);
  connect(m_form, &SettingsForm::layoutChanged, this, &OwnSettingsDialog::scheduleLogPlaces);
  connect(m_close, &QPushButton::clicked, this, &QDialog::reject);
}

OwnSettingsDialog::~OwnSettingsDialog() = default;

void OwnSettingsDialog::setOwner(const QString& owner, const QString& name, const QString& occurrence) {
  m_owner = owner;
  m_occurrence = occurrence;
  m_plate.clear();
  m_build = false;
  m_name = name;
  setWindowTitle(tr("%1 · Own settings").arg(name));
  qDebug().noquote() << QStringLiteral("Own settings opened: %1").arg(windowTitle());
  refresh();
}

void OwnSettingsDialog::setPlate(const QString& plate, const QString& name) {
  m_plate = plate;
  m_owner = plate;
  m_occurrence.clear();
  m_build = plate.isEmpty();
  m_name = name;
  setWindowTitle(tr("%1 · Plate settings").arg(name));
  qDebug().noquote() << QStringLiteral("Own settings opened: %1").arg(windowTitle());
  refresh();
}

QJsonObject OwnSettingsDialog::query() const {
  if (m_plate.isEmpty()) {
    return m_host.model().queryObject(printSettingsQuery(m_owner, m_occurrence));
  }
  // The design's settings on the plate (mitcad#1050).
  QJsonObject request = printSettingsQuery(QStringLiteral("C0"));
  request.insert(QStringLiteral("plate"), m_plate);
  return m_host.model().queryObject(request);
}

// The nozzle assignments of the plate, or of the one print of a design
// without plates (mitcad#6676); hidden for any other owner, and for a printer
// of one nozzle with none assigned.
void OwnSettingsDialog::refreshNozzles() {
  if (m_plate.isEmpty() && !m_build) {
    m_nozzles->hide();
    return;
  }
  QJsonObject answer;
  try {
    answer = m_host.model().queryObject(
        {{QStringLiteral("query"), QStringLiteral("print_plates")}, {QStringLiteral("filaments"), true}});
  } catch (const std::exception& e) {
    m_nozzles->hide();
    say(mitcad::modelMessage(e.what()), true);
    return;
  }
  const QJsonArray plates = answer.value(QStringLiteral("plates")).toArray();
  QJsonObject owner;
  if (m_build) {
    if (!plates.isEmpty()) {
      reject(); // the design has plates now, each with its own nozzles
      return;
    }
    owner = answer;
  }
  for (const QJsonValue& value : plates) {
    if (text(value.toObject(), "id") == m_plate) {
      owner = value.toObject();
    }
  }
  // The one print's dialog stays open when its last assignment is taken
  // away: its rows are all it has.
  const bool offered = m_build || nozzlesOffered(answer, owner);
  if (offered) {
    m_nozzles->setFilaments(owner.value(QStringLiteral("filaments")).toArray(),
                            answer.value(QStringLiteral("printer_nozzles")).toInt(1));
  }
  m_nozzles->setVisible(offered);
}

void OwnSettingsDialog::assignNozzles(const QJsonArray& nozzles) {
  const QString plate = m_plate;
  // The model command rebuilds the rows: not while a box handles its signal.
  afterEventWhenIdle(m_host, this, [this, plate, nozzles] {
    if (!m_host.canChangePrintSettings()) {
      refreshNozzles();
      say(m_host.changeBlockedReason(), true);
      return;
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_print_plate")},
                        {QStringLiteral("nozzles"), nozzles}};
    if (!plate.isEmpty()) {
      command.insert(QStringLiteral("plate"), plate);
    }
    if (m_host.runModelCommand(command)) {
      m_message->hide();
      m_host.commandInputsChanged();
      const QString words = nozzlesText(nozzles);
      qDebug().noquote() << QStringLiteral("Plate nozzles %1 = %2")
                                .arg(plate.isEmpty() ? QStringLiteral("build") : plate,
                                     words.isEmpty() ? QStringLiteral("cleared") : words);
    } else if (!m_host.lastCancelled()) {
      qDebug().noquote() << QStringLiteral("Plate nozzles refused: %1").arg(logname::text(m_host.lastError()));
      say(mitcad::modelMessage(m_host.lastError()), true);
    }
    refreshNozzles();
  });
}

void OwnSettingsDialog::say(const QString& message, bool error) {
  if (error) {
    setErrorStyleSheet(m_message);
  } else {
    m_message->setStyleSheet(QString());
  }
  m_message->setText(message);
  m_message->show();
}

void OwnSettingsDialog::refresh() {
  refreshNozzles();
  // The one print of a design without plates has nozzles alone: its process
  // values are the design's.
  m_form->setVisible(!m_build);
  if (m_owner.isEmpty()) {
    return;
  }
  QJsonObject print;
  try {
    if (m_keys.isEmpty()) {
      m_keys = PrintKeyTable(m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("print_keys")}}));
    }
    print = query();
  } catch (const std::exception& e) {
    say(m_keys.plainText(mitcad::modelMessage(e.what())), true);
    return;
  }
  m_form->setKeys(m_keys, QStringLiteral("process"), designDialectOf(m_host.model()));
  // The owner's own values set; what it prints with otherwise as the
  // placeholders.
  QJsonObject own;
  QJsonObject inherited;
  for (const QJsonValue& value : print.value(QStringLiteral("process")).toObject().value(QStringLiteral("values")).toArray()) {
    const QJsonObject entry = value.toObject();
    const bool mine = m_plate.isEmpty()
                          ? text(entry, "from") == QStringLiteral("property") && text(entry, "owner") == m_owner
                          : text(entry, "from") == QStringLiteral("plate") && text(entry, "plate") == m_plate;
    (mine ? own : inherited).insert(text(entry, "key"), entry.value(QStringLiteral("value")));
  }
  m_form->setValues(own);
  m_form->setPlaceholderValues(inherited);
  scheduleLogPlaces();
}

void OwnSettingsDialog::edit(const QString& key, const QJsonValue& value) {
  const QString owner = m_owner;
  const QString plate = m_plate;
  // 100 % infill brings a pattern that works with it (mitcad#7719).
  QString note;
  const QJsonObject values = m_form->valuesWith(key, value, &note);
  // The model command rebuilds the form: not while the field handles its
  // signal.
  afterEventWhenIdle(m_host, this, [this, owner, plate, key, value, values, note] {
    if (!m_host.canChangePrintSettings()) {
      say(m_host.changeBlockedReason(), true);
      return;
    }
    const bool clear = value.isNull() || value.isUndefined();
    QJsonObject command{{QStringLiteral("cmd"), clear ? QStringLiteral("remove_property") : QStringLiteral("set_property")},
                        {QStringLiteral("owner"), owner},
                        {QStringLiteral("set"), QStringLiteral("Print Process")},
                        {QStringLiteral("key"), key}};
    if (!clear) {
      command.insert(QStringLiteral("value"), value);
    }
    if (!plate.isEmpty()) {
      // A print plate's value (mitcad#1050): null clears it.
      QJsonObject changed = values;
      if (clear) {
        changed.insert(key, QJsonValue::Null);
      }
      command = QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_print_plate")},
                            {QStringLiteral("plate"), plate},
                            {QStringLiteral("values"), changed}};
    }
    // The owner's other values, set with this one in one undo step.
    QJsonArray commands;
    for (auto it = values.begin(); it != values.end() && plate.isEmpty(); ++it) {
      if (it.key() != key) {
        QJsonObject beside = command;
        beside.insert(QStringLiteral("key"), it.key());
        beside.insert(QStringLiteral("value"), it.value());
        commands.append(beside);
      }
    }
    const PrintKey* named = m_keys.find(key);
    const bool several = !commands.isEmpty();
    commands.append(command);
    if (several ? m_host.runModelCommands(commands, tr("Set %1").arg(named != nullptr ? named->name : key))
                : m_host.runModelCommand(command)) {
      m_message->hide();
      m_host.commandInputsChanged();
      const PrintKey* printKey = m_keys.find(key);
      qDebug().noquote() << QStringLiteral("%1 %2 %3 = %4")
                                .arg(plate.isEmpty() ? QStringLiteral("Own setting") : QStringLiteral("Plate setting"),
                                     owner, key,
                                     clear ? QStringLiteral("cleared")
                                           : (printKey != nullptr ? printValueText(*printKey, value)
                                                                  : value.toVariant().toString()));
      if (!note.isEmpty()) {
        refresh();
        say(note, false);
        qDebug().noquote() << QStringLiteral("Own settings note: %1").arg(note);
        return;
      }
    } else if (!m_host.lastCancelled()) {
      qDebug().noquote() << QStringLiteral("Own settings: %1 refused: %2").arg(key, logname::text(m_host.lastError()));
      refresh();
      m_form->setError(key, m_keys.plainText(mitcad::modelMessage(m_host.lastError())));
      return;
    }
    refresh();
  });
}

void OwnSettingsDialog::showEvent(QShowEvent* event) {
  QDialog::showEvent(event);
  m_loggedPlaces.clear();
  scheduleLogPlaces();
}

void OwnSettingsDialog::scheduleLogPlaces() {
  TestSync::singleShot(0, this, [this] { logPlaces(); });
}

void OwnSettingsDialog::logPlaces() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible() || parentWidget() == nullptr) {
    return;
  }
  // In the main window's coordinates, as the other logged places.
  const QPoint origin = parentWidget()->window()->mapToGlobal(QPoint(0, 0));
  const auto at = [&origin](QWidget* widget, const QPoint& point) {
    const QPoint global = widget->mapToGlobal(point) - origin;
    return QStringLiteral("%1,%2").arg(global.x()).arg(global.y());
  };
  QStringList lines = m_form->places(QStringLiteral("Own settings"), at);
  lines << QStringLiteral("Own settings close at %1").arg(at(m_close, m_close->rect().center()));
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_loggedPlaces) {
    m_loggedPlaces = logged;
    for (const QString& line : std::as_const(lines)) {
      qDebug().noquote() << line;
    }
  }
}

} // namespace mitcad
