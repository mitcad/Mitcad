// SPDX-License-Identifier: MIT
// Symbols of the Symbol Library in a drawing (mitcad#6225; app/COMMANDS.md
// "The Symbol Library"): the command line's Add Symbol (SY) opens the quick
// search at its Symbol step, and a symbol chosen there or in the Add Symbol
// card is given to it, as typed; the base point of Export as Symbol is
// clicked with the drafting snaps; Update from Library brings the selected
// symbols' blocks up to their library's present form. On the Model tab and
// on a sheet's paper space.
#include "DrawingWorkspace.hpp"

#include <exception>
#include <utility>

#include <QCursor>
#include <QDebug>
#include <QJsonArray>
#include <QJsonObject>
#include <QLineEdit>
#include <QMenu>
#include <QSet>
#include <QTimer>
#include <QtLogging>

#include "../browser/DocumentHost.hpp"
#include "../framework/Icons.hpp"
#include "DraftCommandLine.hpp"
#include "DraftingCanvas.hpp"
#include "DrawingSheetView.hpp"

namespace mitcad::drawings {

namespace {

const QString kSymbolCommand = QStringLiteral("symbol");

} // namespace

void DrawingWorkspace::setSymbolHooks(SymbolHooks hooks) { m_symbolHooks = std::move(hooks); }

void DrawingWorkspace::searchSymbol() {
  if (!isOpen() || m_cutSheet) {
    return;
  }
  startDraftCommand(kSymbolCommand);
}

void DrawingWorkspace::placeSymbol(const QString& key) {
  if (!isOpen() || m_cutSheet || m_draftLine == nullptr) {
    return;
  }
  // The step that asks for the symbol (the quick search's); else a new run.
  if (!(m_draftLine->runningCommand() == kSymbolCommand && m_symbolWaits)) {
    if (!m_draftLine->runningCommand().isEmpty()) {
      m_draftLine->cancel();
    }
    endSheetTool(); // it would take the symbol's clicks (mitcad#6208)
    m_symbolGiven = true; // the card's: no search opens
    m_draftLine->giveText(kSymbolCommand);
  }
  m_symbolWaits = false;
  m_symbolGiven = true;
  m_draftLine->giveText(key);
  qDebug().noquote() << QStringLiteral("Drafting symbol on the pointer: %1").arg(key);
  // Coordinates and an angle typed next go to the command line.
  m_draftLine->field()->setFocus(Qt::OtherFocusReason);
}

void DrawingWorkspace::cancelSymbolSearch() {
  if (m_symbolWaits && m_draftLine != nullptr && m_draftLine->runningCommand() == kSymbolCommand) {
    m_draftLine->cancel();
  }
  m_symbolWaits = false;
}

void DrawingWorkspace::symbolAsked(const QJsonObject& response) {
  if (response.value(QStringLiteral("command")).toString() != kSymbolCommand) {
    m_symbolGiven = false;
    m_symbolWaits = false;
    return;
  }
  if (m_symbolGiven || !m_symbolHooks.search) {
    return;
  }
  m_symbolGiven = true;
  m_symbolWaits = true;
  // Once the line has shown its answer: the search takes the keys.
  QTimer::singleShot(0, this, [this] {
    if (m_symbolWaits && m_symbolHooks.search) {
      m_symbolHooks.search(QCursor::pos());
    }
  });
}

QJsonArray DrawingWorkspace::selectedDraftHandles() const {
  if (!isOpen() || m_cutSheet) {
    return {};
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drafting_selection")},
                    {QStringLiteral("drawing"), m_drawing}};
  if (const std::optional<int> sheet = draftDialogSheet()) {
    query.insert(QStringLiteral("sheet"), *sheet);
  }
  return draftingQuery(query).value(QStringLiteral("handles")).toArray();
}

QJsonObject DrawingWorkspace::symbolSelection() const {
  const QJsonArray handles = selectedDraftHandles();
  if (handles.isEmpty()) {
    return {};
  }
  QJsonObject out{{QStringLiteral("drawing"), m_drawing}, {QStringLiteral("handles"), handles}};
  if (const std::optional<int> sheet = draftDialogSheet()) {
    out.insert(QStringLiteral("sheet"), *sheet);
  }
  return out;
}

QJsonArray DrawingWorkspace::selectedSymbols() const {
  QJsonObject query = symbolSelection();
  if (query.isEmpty()) {
    return {};
  }
  query.insert(QStringLiteral("query"), QStringLiteral("symbol_origin"));
  return draftingQuery(query).value(QStringLiteral("placed")).toArray();
}

void DrawingWorkspace::updateSymbols() {
  const QJsonArray placed = selectedSymbols();
  if (placed.isEmpty()) {
    m_host.showStatus(tr("Update from Library: select a symbol placed from a library first."), NoticeLevel::Hint);
    return;
  }
  // One of each block: every reference of it follows.
  QSet<QString> seen;
  QJsonArray commands;
  for (const QJsonValue& value : placed) {
    const QJsonObject symbol = value.toObject();
    const QString key = QStringLiteral("%1:%2@%3").arg(symbol.value(QStringLiteral("library")).toString(),
                                                       symbol.value(QStringLiteral("id")).toString())
                            .arg(symbol.value(QStringLiteral("version")).toInt());
    if (seen.contains(key)) {
      continue;
    }
    seen.insert(key);
    if (!symbol.value(QStringLiteral("latest")).isNull() &&
        symbol.value(QStringLiteral("latest")) == symbol.value(QStringLiteral("version"))) {
      continue; // as its library has it
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("symbol.update")},
                        {QStringLiteral("drawing"), m_drawing},
                        {QStringLiteral("handle"), symbol.value(QStringLiteral("handle"))}};
    if (const std::optional<int> sheet = draftDialogSheet()) {
      command.insert(QStringLiteral("sheet"), *sheet);
    }
    commands.append(command);
  }
  if (commands.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Update from Library in the drawing: up to date");
    setStatus(tr("The symbol is as its library has it now."), false);
    return;
  }
  const bool done = commands.size() == 1
                        ? run(commands.first().toObject())
                        : m_host.runModelCommands(commands, QStringLiteral("Update from Library"));
  if (done) {
    qDebug().noquote() << QStringLiteral("Update from Library in the drawing: updated");
    setStatus(tr("Updated every one of this symbol in the drawing."), false);
  }
}

void DrawingWorkspace::addSymbolActions(QMenu& menu, QStringList& entries) {
  if (!m_symbolHooks.exportSelection || selectedDraftHandles().isEmpty()) {
    return;
  }
  // After the menu: a card or a dialog has the events to itself.
  const auto later = [this](std::function<void()> act) {
    return [this, act = std::move(act)] { QTimer::singleShot(0, this, act); };
  };
  QAction* made = menu.addAction(themeIcon(QStringLiteral("export-symbol")), tr("Export as Symbol…"), this,
                                 later([this] { m_symbolHooks.exportSelection(); }));
  made->setToolTip(tr("Saves the selection in a symbol library"));
  entries << made->text();
  if (!selectedSymbols().isEmpty()) {
    QAction* update = menu.addAction(themeIcon(QStringLiteral("update")), tr("Update from Library"), this,
                                     later([this] { updateSymbols(); }));
    update->setToolTip(tr("Takes the form the symbol's library has now, for every one of it in the drawing"));
    entries << update->text();
  }
}

void DrawingWorkspace::pickSymbolBase(QPointF base, std::function<void(QPointF)> picked,
                                      std::function<void()> ended) {
  if (!isOpen() || m_draftLine == nullptr) {
    return;
  }
  if (!m_draftLine->runningCommand().isEmpty()) {
    m_draftLine->cancel();
  }
  m_symbolBasePicked = std::move(picked);
  m_symbolBaseEnded = std::move(ended);
  markSymbolBase(base);
  setStatus(tr("Export as Symbol: click the point the symbol is placed by, then OK in the card."), false);
}

void DrawingWorkspace::markSymbolBase(std::optional<QPointF> base) {
  m_draftMark = base;
  if (m_sheetView != nullptr) {
    m_sheetView->update();
  }
  if (m_draftCanvas != nullptr) {
    m_draftCanvas->update();
  }
}

bool DrawingWorkspace::giveSymbolBase(QPointF at) {
  if (!m_symbolBasePicked) {
    return false;
  }
  markSymbolBase(at);
  m_symbolBasePicked(at);
  return true;
}

bool DrawingWorkspace::endSymbolBase() {
  if (!m_symbolBasePicked) {
    return false;
  }
  m_symbolBasePicked = nullptr;
  markSymbolBase(std::nullopt);
  if (const std::function<void()> ended = std::exchange(m_symbolBaseEnded, nullptr)) {
    ended();
  }
  return true;
}

} // namespace mitcad::drawings
