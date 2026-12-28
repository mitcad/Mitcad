// SPDX-License-Identifier: MIT
// The Symbol Library in the main window (mitcad#6225; app/COMMANDS.md "The
// Symbol Library"): Add Symbol's card and the quick search, which put a
// symbol on the pointer in the open sketch or drawing; Export as Symbol's
// card on what is selected there; Update from Library; and the Symbol
// Library window under Tools › Libraries. The cards close with the sketch
// or the drawing they are for.
#include "../MainWindow.hpp"

#include <exception>
#include <functional>
#include <utility>

#include <QCoreApplication>
#include <QCursor>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeySequence>
#include <QPointer>
#include <QRect>
#include <QStringList>
#include <QTimer>

#include "../OcctViewer.hpp"
#include "../drawings/DrawingWorkspace.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "../sketch/SketchController.hpp"
#include "SymbolBrowser.hpp"
#include "SymbolExportCard.hpp"
#include "SymbolLibraryDialog.hpp"
#include "SymbolList.hpp"

namespace mitcad {

void MainWindow::registerSymbolCommands() {
  const auto add = [this](const char* id, const QString& name, const char* icon, const QString& tooltip,
                          CommandDef::Mode mode, const QStringList& keywords, std::function<void()> run,
                          const QKeySequence& shortcut = {}) {
    CommandDef def;
    def.id = QString::fromLatin1(id);
    def.name = name;
    def.icon = QString::fromLatin1(icon);
    def.tooltip = tooltip;
    def.kind = CommandDef::Kind::Action;
    def.mode = mode;
    def.shortcut = shortcut;
    def.keywords = keywords;
    def.keywords << QStringLiteral("symbol") << QStringLiteral("library") << QStringLiteral("block");
    if (def.id.startsWith(QLatin1String("drafting."))) {
      def.keywords << QStringLiteral("drafting") << QStringLiteral("2d");
      def.enabled = [this] { return drawingOpen() && !m_drawingWorkspace->isCutSheet(); };
      def.inDrawing = CommandDef::InDrawing::Only; // its keys (mitcad#6800)
      if (def.id == QLatin1String("drafting.add_symbol")) {
        // Pinned to the toolbar, under the Blocks group's caption: one word
        // of its name.
        def.shortLabel = QCoreApplication::translate("RibbonLabel", "Symbol");
      }
    }
    def.run = std::move(run);
    m_registry->add(def);
  };
  const QStringList placing{QStringLiteral("insert"), QStringLiteral("electrical"), QStringLiteral("pneumatic"),
                            QStringLiteral("schematic")};
  const QStringList searching = placing + QStringList{QStringLiteral("sy"), QStringLiteral("find")};
  const QStringList saving{QStringLiteral("save"), QStringLiteral("create")};
  const QStringList updating{QStringLiteral("refresh")};
  // The open sketch's.
  m_sketch->setToolIcon(QObject::tr("Add Symbol"), QStringLiteral("add-symbol")); // the tools' cursors
  m_sketch->setToolIcon(QObject::tr("Export as Symbol"), QStringLiteral("export-symbol"));
  add("sketch.add_symbol", tr("Add Symbol"), "add-symbol",
      tr("Opens the symbol libraries; the symbol chosen follows the pointer"), CommandDef::Mode::Sketch, placing,
      [this] { openSymbolBrowser(); });
  add("sketch.symbol_search", tr("Search Symbols"), "symbol-search",
      tr("Finds a symbol by its words at the pointer and places it"), CommandDef::Mode::Sketch, searching,
      [this] { searchSymbols(QCursor::pos()); }, QKeySequence(Qt::Key_Y));
  add("sketch.export_symbol", tr("Export as Symbol…"), "export-symbol",
      tr("Saves the selected geometry in a symbol library"), CommandDef::Mode::Sketch, saving,
      [this] { exportSymbol(); });
  add("sketch.update_symbol", tr("Update from Library"), "update",
      tr("Takes the form the symbol's library has now, for every one of it in the design"),
      CommandDef::Mode::Sketch, updating, [this] { updateSymbols(); });
  // The open drawing's, on the Model tab and on a sheet. The search is the
  // command line's SY, whose alias is changed as every other one is.
  add("drafting.add_symbol", tr("Add Symbol"), "add-symbol",
      tr("Opens the symbol libraries; the symbol chosen follows the pointer"), CommandDef::Mode::Model, placing,
      [this] { openSymbolBrowser(); });
  add("drafting.symbol_search", tr("Search Symbols"), "symbol-search",
      tr("Finds a symbol by its words at the pointer and places it (alias SY)"), CommandDef::Mode::Model, searching,
      [this] {
        if (drawingOpen()) {
          m_drawingWorkspace->searchSymbol();
        }
      });
  add("drafting.export_symbol", tr("Export as Symbol…"), "export-symbol",
      tr("Saves what is selected of the drawn entities in a symbol library"), CommandDef::Mode::Model, saving,
      [this] { exportSymbol(); });
  add("drafting.update_symbol", tr("Update from Library"), "update",
      tr("Takes the form the symbol's library has now, for every one of it in the drawing"),
      CommandDef::Mode::Model, updating, [this] { updateSymbols(); });
  add("tools.symbol_library", tr("Symbol Library…"), "symbol-library",
      tr("Rename, group, copy, import and export this design's and your own symbols"),
      CommandDef::Mode::Any, {QStringLiteral("my library"), QStringLiteral("electrical"), QStringLiteral("pneumatic")},
      [this] { showSymbolLibrary(); });
}

MainWindow::SymbolPlace MainWindow::symbolPlace() const {
  if (drawingOpen()) {
    return m_drawingWorkspace->isCutSheet() ? SymbolPlace::None : SymbolPlace::Drawing;
  }
  return m_mode == Mode::Sketch && m_sketch != nullptr && m_sketch->isActive() ? SymbolPlace::Sketch
                                                                               : SymbolPlace::None;
}

QString MainWindow::symbolSubject(bool space) const {
  switch (symbolPlace()) {
  case SymbolPlace::Sketch:
    return QStringLiteral("sketch %1").arg(m_sketch->uid());
  case SymbolPlace::Drawing: {
    const QString drawing = QStringLiteral("drawing %1").arg(m_drawingWorkspace->drawing());
    if (!space) {
      return drawing;
    }
    return m_drawingWorkspace->modelTabShown() ? drawing + QStringLiteral(" model")
                                               : drawing + QStringLiteral(" sheet %1").arg(m_drawingWorkspace->sheet());
  }
  case SymbolPlace::None:
    break;
  }
  return QString();
}

QRect MainWindow::symbolArea() const {
  const QRectF free = m_viewer->uncoveredArea();
  QRect area(m_viewer->mapToGlobal(free.topLeft().toPoint()), free.size().toSize());
  if (drawingOpen()) {
    // Beside the drawing's own panel and above its command line.
    if (const QWidget* shown = m_drawingWorkspace->drawingArea()) {
      const QRect drawn(shown->mapToGlobal(QPoint(0, 0)), shown->size());
      if (area.intersects(drawn)) {
        area = area.intersected(drawn);
      }
    }
  }
  return area;
}

QJsonObject MainWindow::symbolQuery(const QJsonObject& request) const {
  try {
    return queryOrError(request).toObject();
  } catch (const std::exception& e) { // a job holds the model
    return QJsonObject{{QStringLiteral("error"), QJsonObject{{QStringLiteral("message"), errorText(e)}}}};
  }
}

QString MainWindow::runSymbolCommand(const QJsonObject& command, QJsonObject* result) {
  // The card or the window shows a refusal itself.
  if (runPreviewCommand(command, result)) {
    commandApplied(command);
    return QString();
  }
  return lastError().isEmpty() ? tr("The change was canceled.") : lastError();
}

void MainWindow::openSymbolBrowser() {
  if (symbolPlace() == SymbolPlace::None) {
    return;
  }
  if (m_symbolBrowser == nullptr) {
    m_symbolBrowser = new symbols::SymbolBrowser(
        [this](const QJsonObject& request) { return symbolQuery(request); }, this, [this] { return symbolArea(); });
    connect(m_symbolBrowser, &symbols::SymbolBrowser::chosen, this, &MainWindow::placeSymbol);
  }
  if (m_symbolExport != nullptr) {
    m_symbolExport->dismiss(); // the same place
  }
  m_symbolBrowserFor = symbolSubject(false);
  m_symbolBrowser->open();
}

void MainWindow::searchSymbols(const QPoint& global) {
  if (symbolPlace() == SymbolPlace::None) {
    return;
  }
  if (m_symbolSearch == nullptr) {
    m_symbolSearch =
        new symbols::SymbolSearch([this](const QJsonObject& request) { return symbolQuery(request); }, this);
    connect(m_symbolSearch, &symbols::SymbolSearch::chosen, this, &MainWindow::placeSymbol);
    connect(m_symbolSearch, &symbols::SymbolSearch::dismissed, this, [this] {
      if (drawingOpen()) {
        m_drawingWorkspace->cancelSymbolSearch();
      }
    });
  }
  m_symbolSearch->openAt(global);
}

void MainWindow::placeSymbol(const QJsonObject& symbol) {
  const QString key = symbols::symbolKey(symbol);
  // Space and what is typed next are the tool's fields' or the command
  // line's, which take the focus; a card in a window of its own (the
  // system's glass) gives the keyboard back.
  if (m_symbolBrowser != nullptr && m_symbolBrowser->isWindow() && m_symbolBrowser->isOpen()) {
    window()->activateWindow();
  }
  switch (symbolPlace()) {
  case SymbolPlace::Sketch:
    m_sketch->addSymbol(key, symbol.value(QStringLiteral("name")).toString());
    break;
  case SymbolPlace::Drawing:
    m_drawingWorkspace->placeSymbol(key);
    break;
  case SymbolPlace::None:
    return;
  }
  symbols::rememberSymbol(key);
}

void MainWindow::exportSymbol() {
  const SymbolPlace place = symbolPlace();
  QJsonObject selection;
  int count = 0;
  if (place == SymbolPlace::Sketch) {
    const QStringList items = m_sketch->symbolItems();
    count = static_cast<int>(items.size());
    if (count > 0) {
      selection = QJsonObject{{QStringLiteral("sketch"), m_sketch->uid()},
                              {QStringLiteral("items"), QJsonArray::fromStringList(items)}};
    }
  } else if (place == SymbolPlace::Drawing) {
    selection = m_drawingWorkspace->symbolSelection();
    count = static_cast<int>(selection.value(QStringLiteral("handles")).toArray().size());
  } else {
    return;
  }
  if (selection.isEmpty()) {
    showHint(tr("Export as Symbol: select the geometry of the symbol first."));
    return;
  }
  if (m_symbolExport == nullptr) {
    m_symbolExport = new symbols::SymbolExportCard(
        [this](const QJsonObject& request) { return symbolQuery(request); },
        [this](const QJsonObject& command) {
          const QString why = runSymbolCommand(command, nullptr);
          if (why.isEmpty()) {
            showStatus(command.value(QStringLiteral("library")).toString() == QStringLiteral("my")
                           ? tr("Saved the symbol in My Library.")
                           : tr("Saved the symbol in This Design."),
                       NoticeLevel::Information);
            symbolsChanged();
          }
          return why;
        },
        this, [this] { return symbolArea(); });
    connect(m_symbolExport, &symbols::SymbolCard::closed, this, [this] {
      ++m_symbolBasePick; // the pick that ends now closes no later card
      m_sketch->endSymbolBase();
      if (m_drawingWorkspace != nullptr) {
        m_drawingWorkspace->endSymbolBase();
      }
    });
  }
  m_symbolExport->dismiss(); // open on another selection
  if (m_symbolBrowser != nullptr) {
    m_symbolBrowser->dismiss(); // the same place
  }
  const QString why = m_symbolExport->start(selection, count);
  if (!why.isEmpty()) {
    showStatus(why, NoticeLevel::Error);
    return;
  }
  m_symbolExportFor = symbolSubject(true);
  // The clicks in the view give the base point until the card closes; Esc
  // there, or another tool, closes it.
  const int pick = ++m_symbolBasePick;
  const auto picked = [this](QPointF at) { m_symbolExport->setBase(at); };
  const auto ended = [self = QPointer<MainWindow>(this), pick] {
    if (self.isNull()) {
      return;
    }
    QTimer::singleShot(0, self, [self, pick] {
      if (!self.isNull() && self->m_symbolBasePick == pick) {
        self->m_symbolExport->dismiss();
      }
    });
  };
  const QPointF base = m_symbolExport->base().value_or(QPointF());
  if (place == SymbolPlace::Sketch) {
    // After the key: the card may ask a question, and ends the tool.
    const auto accepted = [this] { QTimer::singleShot(0, m_symbolExport, &symbols::SymbolExportCard::accept); };
    m_sketch->pickSymbolBase(base, picked, accepted, ended);
  } else {
    m_drawingWorkspace->pickSymbolBase(base, picked, ended);
  }
}

void MainWindow::updateSymbols() {
  switch (symbolPlace()) {
  case SymbolPlace::Sketch:
    m_sketch->updateSymbol();
    break;
  case SymbolPlace::Drawing:
    m_drawingWorkspace->updateSymbols();
    break;
  case SymbolPlace::None:
    break;
  }
}

void MainWindow::showSymbolLibrary() {
  auto* open = findChild<symbols::SymbolLibraryDialog*>(QStringLiteral("symbolLibrary"));
  if (open == nullptr) {
    open = new symbols::SymbolLibraryDialog(
        [this](const QJsonObject& request) { return symbolQuery(request); },
        [this](const QJsonObject& command, QJsonObject* result) { return runSymbolCommand(command, result); }, this);
    open->setAttribute(Qt::WA_DeleteOnClose);
    connect(open, &symbols::SymbolLibraryDialog::changed, this, &MainWindow::symbolsChanged);
  } else {
    open->refresh();
  }
  open->show();
  open->raise();
  open->activateWindow();
}

void MainWindow::symbolsChanged() {
  if (m_symbolBrowser != nullptr) {
    m_symbolBrowser->refresh();
  }
}

void MainWindow::followSymbolCards() {
  if (m_symbolBrowser != nullptr && m_symbolBrowser->isOpen() && symbolSubject(false) != m_symbolBrowserFor) {
    m_symbolBrowser->dismiss();
  }
  // What it saves is of one space: another sheet, or the Model tab, ends it.
  if (m_symbolExport != nullptr && m_symbolExport->isOpen() && symbolSubject(true) != m_symbolExportFor) {
    m_symbolExport->dismiss();
  }
}

} // namespace mitcad
