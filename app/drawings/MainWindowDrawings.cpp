// SPDX-License-Identifier: MIT
// Drawings kept in the design (mitcad#707, app/COMMANDS.md "Drawings"):
// Create Drawing (the File menu, the browser's Drawings folders and a
// component's menu) with its sheet's size, orientation and projection
// method, a drawing opened in its own view over the 3D view
// (DrawingWorkspace) and back, the drawing tools as commands of the
// window on the ribbon's DRAWING tab (mitcad#1008), and the view following
// the model.
#include "../MainWindow.hpp"

#include <algorithm>
#include <exception>
#include <functional>
#include <memory>
#include <optional>
#include <utility>

#include <QAction>
#include <QApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QCursor>
#include <QDialog>
#include <QDialogButtonBox>
#include <QDockWidget>
#include <QFileInfo>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeySequence>
#include <QLabel>
#include <QPushButton>
#include <QMenu>
#include <QPushButton>
#include <QSettings>
#include <QSignalBlocker>
#include <QtLogging>

#include <gp_Dir.hxx>

#include "../OcctViewer.hpp"
#include "../browser/BrowserBackground.hpp"
#include "../browser/BrowserController.hpp"
#include "../commands/CommandSupport.hpp"
#include "../framework/CommandLayout.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/FloatingLayout.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/Json.hpp"
#include "../framework/LengthField.hpp"
#include "../framework/Ribbon.hpp"
#include "../framework/SheetStockFields.hpp"
#include "../framework/Theme.hpp"
#include "AssemblyInstructions.hpp"
#include "DrawingSketchEditor.hpp"
#include "DrawingTemplates.hpp"
#include "DrawingTools.hpp"
#include "DrawingWorkspace.hpp"
#include "DrawingsPanel.hpp"
#include "SheetSizeRows.hpp"
#include "../view/VersionWatermark.hpp"
#include "../view/SpaceMouseController.hpp"
#include "../view/SpaceMouseSheet.hpp"
#include "../mcp/LogNames.hpp"
#ifdef MITCAD_MACOS_NATIVE_UI
#include "../platform/NativeMacWindow.hpp"
#endif

namespace mitcad {
namespace {

// The 3D view's direction as a base view's Current View takes it
// (mitcad#725): toward the eye (the camera looks the other way) and up.
QJsonObject cameraOf(const OcctViewer& viewer) {
  const gp_Dir eye = viewer.viewDirection().Reversed();
  const gp_Dir up = viewer.viewUp();
  return {{QStringLiteral("toward_eye"), QJsonArray{eye.X() + 0.0, eye.Y() + 0.0, eye.Z() + 0.0}},
          {QStringLiteral("up"), QJsonArray{up.X() + 0.0, up.Y() + 0.0, up.Z() + 0.0}}};
}

// What Create Drawing's kind Assembly Instructions (mitcad#7285) needs of
// the design.
struct InstructionsOffer {
  // Left out of the kinds (Create Drawing of Flat Pattern).
  bool offered = true;
  // The exploded view the dialog opens with, at this kind; empty: the dialog
  // opens at Drawing.
  QString explode;
  drawings::InstructionsChoice start;
  // The component's exploded views now, the one to choose first before the
  // others.
  std::function<QList<drawings::InstructionsView>()> views;
  // Auto Explode for a view without steps (empty: a new one); false when it
  // was refused (the window says why).
  std::function<bool(const QString& explode)> autoExplode;
};

// Create Drawing's question: a drawing (the first sheet's template, size,
// orientation and projection method, the model's names), a cut sheet
// (mitcad#853: the material's width and height, in `unit`, as `kind`
// "cut_sheet") or assembly instructions (mitcad#7285: `kind`
// "instructions", the exploded view and the pages' choices), or none when
// cancelled. A template chosen brings its own
// sheet size; it opens with `start` (mitcad#1218: the last choice, else
// ISO), and a drawing's answer names its template's choice as
// `template_choice`, to be kept for the next time.
std::optional<QJsonObject> askNewDrawing(QWidget* parent, const QList<drawings::TemplateChoice>& templates,
                                         const drawings::StartingChoice& start, const QString& unit,
                                         const InstructionsOffer& instructions) {
  QDialog dialog(parent);
  dialog.setWindowTitle(QObject::tr("Create Drawing"));
  auto* form = new QFormLayout(&dialog);
  const auto combo = [](const QList<QPair<QString, QString>>& choices) {
    auto* box = new QComboBox;
    for (const auto& [value, label] : choices) {
      box->addItem(label, value);
    }
    return box;
  };
  // A drawing, or a cut sheet of flat parts at 1:1 (mitcad#853).
  QComboBox* kind = combo({{QStringLiteral("drawing"), QObject::tr("Drawing")},
                           {QStringLiteral("cut_sheet"), QObject::tr("Cut Sheet")}});
  // A picture manual of an exploded view (mitcad#7285).
  if (instructions.offered) {
    kind->addItem(QObject::tr("Assembly Instructions"), QStringLiteral("instructions"));
  }
  kind->setObjectName(QStringLiteral("drawingKind"));
  kind->setToolTip(instructions.offered
                       ? QObject::tr("Views, a cut sheet at 1:1 for cutting, or a page for each step of an exploded view")
                       : QObject::tr("A drawing of views, or a cut sheet of flat components at 1:1 for cutting"));
  form->addRow(QObject::tr("&Kind"), kind);
  // The instructions' exploded view; without one, or with one that has no
  // steps, why there is nothing to make and Auto Explode.
  auto* explodeBox = new QComboBox;
  explodeBox->setObjectName(QStringLiteral("drawingExplode"));
  explodeBox->setToolTip(QObject::tr("The instructions go through its steps from the last to the first"));
  form->addRow(QObject::tr("&Exploded view"), explodeBox);
  auto* noSteps = new QWidget;
  auto* noStepsRow = new QHBoxLayout(noSteps);
  noStepsRow->setContentsMargins(0, 0, 0, 0);
  auto* noStepsText = new QLabel;
  noStepsText->setObjectName(QStringLiteral("drawingNoSteps"));
  noStepsText->setWordWrap(true);
  auto* autoExplode = new QPushButton(QObject::tr("&Auto Explode"));
  autoExplode->setObjectName(QStringLiteral("drawingAutoExplode"));
  autoExplode->setAutoDefault(false);
  autoExplode->setToolTip(QObject::tr("Moves each component out from the assembly's center: one step for each"));
  noStepsRow->addWidget(noStepsText, 1);
  noStepsRow->addWidget(autoExplode);
  form->addRow(noSteps);
  auto* templateBox = new QComboBox;
  templateBox->setObjectName(QStringLiteral("drawingTemplate"));
  for (const drawings::TemplateChoice& choice : templates) {
    templateBox->addItem(choice.label, choice.choice);
  }
  templateBox->setCurrentIndex(std::max(0, drawings::templateIndex(templates, start.choice.choice)));
  form->addRow(QObject::tr("&Template"), templateBox);
  // The named sizes and Custom, a width and height of the user's
  // (mitcad#1625).
  drawings::SheetSizeRows sizeRows(form, QStringLiteral("drawingSize"));
  QComboBox* sizes = sizeRows.combo();
  QComboBox* orientation = combo({{QStringLiteral("landscape"), QObject::tr("Landscape")},
                                  {QStringLiteral("portrait"), QObject::tr("Portrait")}});
  orientation->setObjectName(QStringLiteral("drawingOrientation"));
  form->addRow(QObject::tr("Orientation"), orientation);
  sizeRows.linkOrientation(orientation);
  QComboBox* projection = combo({{QStringLiteral("third_angle"), QObject::tr("Third Angle")},
                                 {QStringLiteral("first_angle"), QObject::tr("First Angle")}});
  projection->setObjectName(QStringLiteral("drawingProjection"));
  form->addRow(QObject::tr("Projection"), projection);
  // How its dimensions are written (mitcad#2047): ISO 129-1 or ASME Y14.5.
  QComboBox* standard =
      combo({{QStringLiteral("iso"), QObject::tr("ISO")}, {QStringLiteral("asme"), QObject::tr("ASME")}});
  standard->setObjectName(QStringLiteral("drawingStandard"));
  standard->setToolTip(QObject::tr("ISO: values along the line. ASME: horizontal in a break, inches without leading zero"));
  form->addRow(QObject::tr("Standard"), standard);
  // A template chosen brings its sheet size, its projection method and its
  // standard (ISO: A3, first angle, ISO; ANSI: B, third angle, ASME;
  // mitcad#725, mitcad#2047).
  const auto templateSheet = [templateBox, &sizeRows, projection, standard, &templates] {
    const int at = drawings::templateIndex(templates, templateBox->currentData().toString());
    if (at >= 0) {
      sizeRows.set(templates.at(at).size);
    }
    const int method = at < 0 ? -1 : projection->findData(templates.at(at).projection);
    if (method >= 0) {
      projection->setCurrentIndex(method);
    }
    const int rule = at < 0 ? -1 : standard->findData(templates.at(at).standard);
    if (rule >= 0) {
      standard->setCurrentIndex(rule);
    }
  };
  QObject::connect(templateBox, &QComboBox::currentIndexChanged, sizes, templateSheet);
  // The template chosen first brings its sheet too, as the handler was not
  // connected when it was chosen (mitcad#722).
  templateSheet();
  // Then the sheet chosen last with it (mitcad#1218); a value the lists do
  // not have stays as the template brought it.
  sizeRows.set(start.choice.size);
  for (const auto& [box, value] : {std::pair<QComboBox*, QString>{orientation, start.choice.orientation},
                                   std::pair<QComboBox*, QString>{projection, start.choice.projection},
                                   std::pair<QComboBox*, QString>{standard, start.choice.standard}}) {
    const int at = value.isEmpty() ? -1 : box->findData(value);
    if (at >= 0) {
      box->setCurrentIndex(at);
    }
  }
  const auto choiceName = [](const QString& choice) {
    return choice.isEmpty() ? QStringLiteral("simple") : choice;
  };
  if (!start.note.isEmpty()) {
    qDebug().noquote() << start.note;
  }
  qDebug().noquote() << QStringLiteral("Create Drawing dialog starts with template %1, %2, %3, %4 (%5), standard %6")
                            .arg(choiceName(templateBox->currentData().toString()), sizeRows.text(),
                                 orientation->currentData().toString(), projection->currentData().toString(),
                                 drawings::startSourceName(start.source), standard->currentData().toString());
  // A cut sheet's material, 600 x 300 mm unless typed, in the design's unit
  // or as expressions (mitcad#7222).
  LengthField* width = sheetstock::widthField(QStringLiteral("drawingCutWidth"), unit);
  LengthField* height = sheetstock::heightField(QStringLiteral("drawingCutHeight"), unit);
  width->setMillimetres(600.0);
  height->setMillimetres(300.0);
  form->addRow(sheetstock::widthWords(), width);
  form->addRow(sheetstock::heightWords(), height);
  QLabel* wrong = sheetstock::problemLabel(QStringLiteral("drawingCutProblem"));
  form->addRow(wrong);
  // The instructions' pages (mitcad#7285).
  auto* stepsPerPage = new QComboBox;
  stepsPerPage->setObjectName(QStringLiteral("drawingStepsPerPage"));
  for (const int steps : drawings::stepsPerPageChoices()) {
    stepsPerPage->addItem(QString::number(steps), steps);
  }
  stepsPerPage->setCurrentIndex(std::max(0, stepsPerPage->findData(instructions.start.stepsPerPage)));
  stepsPerPage->setToolTip(QObject::tr("How many steps share a page"));
  form->addRow(QObject::tr("Steps per page"), stepsPerPage);
  auto* partsPage = new QCheckBox(QObject::tr("Parts page"));
  partsPage->setObjectName(QStringLiteral("drawingPartsPage"));
  partsPage->setChecked(instructions.start.partsPage);
  partsPage->setToolTip(QObject::tr("Each different component once, with its picture, name, number and count"));
  form->addRow(partsPage);
  auto* cover = new QCheckBox(QObject::tr("Cover"));
  cover->setObjectName(QStringLiteral("drawingCover"));
  cover->setChecked(instructions.start.cover);
  cover->setToolTip(QObject::tr("A first page with the assembled design and its name"));
  form->addRow(cover);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  // The exploded views read again, `chosen` kept when it is still there.
  QList<drawings::InstructionsView> views;
  const auto readViews = [&views, &instructions, explodeBox](const QString& chosen) {
    if (instructions.views) {
      views = instructions.views();
    }
    const QSignalBlocker blocked(explodeBox);
    explodeBox->clear();
    for (const drawings::InstructionsView& view : views) {
      explodeBox->addItem(view.name, view.name);
    }
    explodeBox->setCurrentIndex(std::max(0, explodeBox->findData(chosen)));
  };
  readViews(instructions.explode);
  const auto showExplode = [&views, form, kind, explodeBox, noSteps, noStepsText, buttons] {
    const bool chosen = kind->currentData().toString() == QStringLiteral("instructions");
    const bool any = !views.isEmpty();
    const bool steps = any && views.value(explodeBox->currentIndex()).steps > 0;
    form->setRowVisible(explodeBox, chosen && any);
    form->setRowVisible(noSteps, chosen && !steps);
    setRoleStyleSheet(noStepsText, ColorRole::TextSecondary);
    noStepsText->setText(any ? QObject::tr("This exploded view has no steps yet. Each step is a page of the "
                                           "instructions.")
                             : QObject::tr("There is no exploded view yet. Each of its steps is a page of the "
                                           "instructions."));
    buttons->button(QDialogButtonBox::Ok)->setEnabled(!chosen || steps);
  };
  QObject::connect(explodeBox, &QComboBox::currentIndexChanged, &dialog, showExplode);
  QObject::connect(autoExplode, &QPushButton::clicked, &dialog,
                   [&views, &instructions, explodeBox, noStepsText, readViews, showExplode] {
                     const QString view = explodeBox->currentData().toString();
                     const bool done = instructions.autoExplode && instructions.autoExplode(view);
                     readViews(view);
                     showExplode();
                     if (!done) {
                       noStepsText->setText(QObject::tr("Auto Explode made no steps. Add them with Explode… in the "
                                                        "Assemble group."));
                       setErrorStyleSheet(noStepsText);
                     }
                     qDebug().noquote() << QStringLiteral("Create Drawing: Auto Explode, %1 exploded view(s)")
                                               .arg(views.size());
                   });
  // The instructions' pages have a size and an orientation of their own:
  // the drawing's and theirs change places with the kind.
  struct Sheet {
    QString size;
    QString orientation;
  };
  Sheet waiting{instructions.start.size, instructions.start.orientation};
  bool pages = false; // the rows show the instructions' ones
  const auto showKind = [form, kind, templateBox, orientation, projection, standard, width, height, stepsPerPage,
                         partsPage, cover, showExplode, &sizeRows, &waiting, &pages] {
    const QString chosen = kind->currentData().toString();
    const bool cut = chosen == QStringLiteral("cut_sheet");
    const bool manual = chosen == QStringLiteral("instructions");
    if (!cut && manual != pages) {
      pages = manual;
      const Sheet shown{sizeRows.text(), orientation->currentData().toString()};
      sizeRows.set(waiting.size);
      orientation->setCurrentIndex(std::max(0, orientation->findData(waiting.orientation)));
      waiting = shown;
    }
    for (QWidget* field : {static_cast<QWidget*>(templateBox), static_cast<QWidget*>(projection),
                           static_cast<QWidget*>(standard)}) {
      form->setRowVisible(field, !cut && !manual);
    }
    form->setRowVisible(orientation, !cut);
    for (QWidget* field : {static_cast<QWidget*>(stepsPerPage), static_cast<QWidget*>(partsPage),
                           static_cast<QWidget*>(cover)}) {
      form->setRowVisible(field, manual);
    }
    // The sheet's size, and its own width and height while Custom is
    // chosen (mitcad#1625).
    sizeRows.setShown(!cut);
    form->setRowVisible(width, cut);
    form->setRowVisible(height, cut);
    showExplode();
  };
  if (!instructions.explode.isEmpty()) {
    kind->setCurrentIndex(std::max(0, kind->findData(QStringLiteral("instructions"))));
  }
  QObject::connect(kind, &QComboBox::currentIndexChanged, &dialog, showKind);
  showKind();
  // A cut sheet's size that is none keeps OK off, and so do instructions
  // without steps.
  const auto checkSize = [kind, width, height, wrong, showExplode, ok = buttons->button(QDialogButtonBox::Ok)] {
    showExplode();
    QString problem;
    if (kind->currentData().toString() == QStringLiteral("cut_sheet")) {
      problem = width->problem();
      problem = problem.isEmpty() ? height->problem() : problem;
    }
    if (!sheetstock::showProblem(wrong, problem)) {
      ok->setEnabled(false);
    }
  };
  QObject::connect(kind, &QComboBox::currentIndexChanged, &dialog, checkSize);
  QObject::connect(width, &LengthField::lengthChanged, &dialog, checkSize);
  QObject::connect(height, &LengthField::lengthChanged, &dialog, checkSize);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  form->addRow(buttons);
  qDebug().noquote() << QStringLiteral("Create Drawing dialog opened");
  if (execDialog(&dialog) != QDialog::Accepted) {
    qDebug().noquote() << QStringLiteral("Create Drawing cancelled");
    return std::nullopt;
  }
  if (kind->currentData().toString() == QStringLiteral("cut_sheet")) {
    qDebug().noquote() << QStringLiteral("Create Drawing dialog: cut sheet %1 x %2")
                              .arg(width->shownValue(), 0, 'g', 7)
                              .arg(height->shownValue(), 0, 'g', 7);
    return QJsonObject{{QStringLiteral("kind"), QStringLiteral("cut_sheet")},
                       {QStringLiteral("width"), width->length()},
                       {QStringLiteral("height"), height->length()}};
  }
  if (kind->currentData().toString() == QStringLiteral("instructions")) {
    qDebug().noquote() << QStringLiteral("Create Drawing dialog: assembly instructions of %1, %2 %3, %4 step(s) per "
                                         "page, parts page %5, cover %6")
                              .arg(explodeBox->currentData().toString(), sizeRows.text(),
                                   orientation->currentData().toString(), stepsPerPage->currentText(),
                                   partsPage->isChecked() ? QStringLiteral("on") : QStringLiteral("off"),
                                   cover->isChecked() ? QStringLiteral("on") : QStringLiteral("off"));
    return QJsonObject{{QStringLiteral("kind"), QStringLiteral("instructions")},
                       {QStringLiteral("explode"), explodeBox->currentData().toString()},
                       {QStringLiteral("size"), sizeRows.text()},
                       {QStringLiteral("orientation"), orientation->currentData().toString()},
                       {QStringLiteral("steps_per_page"), stepsPerPage->currentData().toInt()},
                       {QStringLiteral("parts_page"), partsPage->isChecked()},
                       {QStringLiteral("cover"), cover->isChecked()}};
  }
  QJsonObject out{{QStringLiteral("size"), sizeRows.value()},
                  {QStringLiteral("orientation"), orientation->currentData().toString()},
                  {QStringLiteral("projection"), projection->currentData().toString()},
                  {QStringLiteral("standard"), standard->currentData().toString()},
                  {QStringLiteral("template_choice"), templateBox->currentData().toString()}};
  const int chosen = drawings::templateIndex(templates, templateBox->currentData().toString());
  if (chosen >= 0) {
    out.insert(QStringLiteral("template"), templates.at(chosen).value);
  }
  qDebug().noquote() << QStringLiteral("Create Drawing dialog: template %1, %2, %3, standard %4")
                            .arg(chosen >= 0 && !templates.at(chosen).choice.isEmpty() ? templates.at(chosen).choice
                                                                                       : QStringLiteral("simple"),
                                 sizeRows.text(), projection->currentData().toString(),
                                 standard->currentData().toString());
  return out;
}

} // namespace

drawings::DrawingWorkspace* MainWindow::drawingWorkspace() {
  if (m_drawingWorkspace == nullptr) {
    m_drawingWorkspace = new drawings::DrawingWorkspace(
        m_viewer, *this, [this] { return drawingTitle(); }, [this] { return cameraOf(*m_viewer); },
        [this](const QKeySequence& key) {
          // A shortcut of the model's commands (a feature, a command of a
          // ribbon tab other than the drawing's), which would leave the
          // drawing (trigger, mitcad#725).
          // A key of the sketches alone works in none of the drawing's
          // contexts: Sketch Dimension's D is the drawing's Dimension
          // there (mitcad#5674).
          // While a drawing sketch is open on the sheet, the keys of the
          // sketch commands it takes start them (mitcad#6318).
          if (sheetSketchKey(key)) {
            return false;
          }
          if (m_registry->commandWithShortcut(key, ModelShortcutContext,
                                              [](const CommandDef& def) { return leavesDrawing(def); }) == nullptr) {
            return false;
          }
          // The same key of a command that runs in the drawing is that
          // command's here, D or the G of G, L (mitcad#6800).
          return !m_registry->startsShortcut(key, DrawingShortcutContext);
        });
    // The sheet's wheel follows Reverse the zoom direction as the 3D view
    // does, read at each wheel event (mitcad#5407).
    m_drawingWorkspace->setReverseZoomReader([this] { return m_viewer->navigation().reverseZoom; });
    // The Symbol Library (mitcad#6225): SY's quick search and Export as
    // Symbol's card, which another sheet or the Model tab closes.
    m_drawingWorkspace->setSymbolHooks(
        {[this](const QPoint& global) { searchSymbols(global); }, [this] { exportSymbol(); }});
    // A drawing command's time to the sheet's paint (mitcad#4659).
    connect(m_documentSession, &DocumentSession::jobStarted, m_drawingWorkspace,
            [this](const QString& label, const QString& /*stage*/) { m_drawingWorkspace->modelJobStarted(label); });
    // The Drawings card marks the sheet shown (mitcad#1990), and the views
    // and annotations selected on it (mitcad#2620, mitcad#7451).
    connect(m_drawingWorkspace, &drawings::DrawingWorkspace::sheetShown, this, [this] { refreshDrawingsCard(); });
    connect(m_drawingWorkspace, &drawings::DrawingWorkspace::sheetShown, this, [this] { followSymbolCards(); });
    connect(m_drawingWorkspace, &drawings::DrawingWorkspace::modelSpaceChanged, this,
            [this] { followSymbolCards(); });
    // The Model tab's ribbon or the sheet's (mitcad#5348).
    connect(m_drawingWorkspace, &drawings::DrawingWorkspace::modelSpaceChanged, this,
            [this] {
              followDraftingSpace();
              // The watermark at the lower right of the area shown
              // (mitcad#5347).
              if (m_versionWatermark != nullptr && drawingOpen()) {
                m_versionWatermark->setArea(m_drawingWorkspace->drawingArea());
              }
            });
    // Edit in Source Drawing of a linked drawing view (mitcad#3661).
    connect(m_drawingWorkspace, &drawings::DrawingWorkspace::linkedSourceOpened, this,
            [this](const QString& source, const QString& drawing, int sheet, int view) {
              openLinkedDrawingView(source, drawing, sheet, view);
            });
    connect(m_drawingWorkspace, &drawings::DrawingWorkspace::selectionShown, this,
            [this](const QList<int>& views, const QList<int>& annotations) {
              if (m_drawingsPanel != nullptr) {
                m_drawingsPanel->showSelection(views, annotations);
              }
            });
    connect(m_drawingWorkspace, &drawings::DrawingWorkspace::closed, this, [this] {
      m_drawingDesign.clear();
      m_viewer->setFocus(Qt::OtherFocusReason);
      updateDrawingChrome();
      updateActions();
    });
    // The Model tab disables the sheet-only tools (mitcad#5346).
    connect(m_drawingWorkspace, &drawings::DrawingWorkspace::modelTabChanged, this, [this] { updateActions(); });
    // A drawing sketch opened on the sheet goes into the Design sketch
    // editor, and leaves it when it is finished or cancelled (mitcad#5845,
    // MainWindowDrawingSketch.cpp).
    connect(m_drawingWorkspace, &drawings::DrawingWorkspace::drawingSketchOpened, this,
            [this](const QString& drawing, int view, int sketch) { openSheetSketch(drawing, view, sketch); });
    connect(m_drawingWorkspace, &drawings::DrawingWorkspace::drawingSketchClosed, this, [this] { closeSheetSketch(); });
    // The tool on shows checked on the ribbon's DRAWING tab (mitcad#1008).
    connect(m_drawingWorkspace, &drawings::DrawingWorkspace::toolChanged, this, [this](const QString& active) {
      // A tutorial's guide step hears of it too (mitcad#3253).
      noteGuideToolLater();
      // The Design sketch editor on the sheet leaves the clicks to the
      // drawing's own sketch tool while one is on (mitcad#6816).
      if (m_sheetSketch != nullptr) {
        m_sheetSketch->giveWay(drawings::isSketchTool(active));
      }
      for (const drawings::DrawingToolDef& tool : drawings::drawingTools()) {
        if (QAction* action = m_registry->action(tool.id)) {
          action->setCheckable(true);
          action->setChecked(tool.id == active);
        }
      }
      // Repeat waits while a drawing tool is on and starts the last one
      // once it is off (mitcad#4632).
      updateRepeatEnabled();
#ifdef MITCAD_MACOS_NATIVE_UI
      // The AppKit ribbon's buttons and menus too (mitcad#1073).
      if (m_nativeWindow) {
        refreshNativeActions();
      }
#endif
    });
    // The open drawing's Snap to Grid shows checked on the ribbon
    // (mitcad#4137).
    connect(m_drawingWorkspace, &drawings::DrawingWorkspace::snapGridChanged, this, [this](bool on) {
      if (QAction* action = m_registry->action(QStringLiteral("drawing.snap_grid"))) {
        action->setCheckable(true);
        action->setChecked(on);
      }
    });
    // Fillable Inspection Fields too (mitcad#6963).
    connect(m_drawingWorkspace, &drawings::DrawingWorkspace::fillableFieldsChanged, this,
            [this](bool on) { showFillableFields(on); });
    // Plot typed on the drafting command line (mitcad#4756).
    connectDraftPlot();
    // U, Undo and Redo typed on the drafting command line (mitcad#5228).
    connectDraftUndo();
    // Recover typed on the drafting command line (mitcad#5229).
    connectDraftRecover();
    // Open Reference and Edit Reference (mitcad#5215).
    connectDraftReferences();
    if (m_cutLabelsAction != nullptr) {
      m_drawingWorkspace->setCutLabels(m_cutLabelsAction->isChecked());
    }
    // The drawing keeps Edit Parameters and Fit at hand while the 3D
    // navigation bar is hidden (mitcad#1582, mitcad#4945).
    m_drawingWorkspace->addBarAction(m_registry->action(QStringLiteral("solid.parameters")));
    m_drawingWorkspace->addBarAction(m_registry->action(QStringLiteral("view.fit")));
    // The tools are the ribbon's (mitcad#1008), the AppKit frontend's too
    // (mitcad#1073): its ribbon shows the retained ribbon's DRAWING tab
    // (MainWindow::refreshNativeActions).
    // MITCAD_TEST_DRAWING_BAR=1 (UI tests, mitcad#4276): the drawing keeps
    // its own bar's tools and buttons, as in a window without the ribbon.
    if (m_ribbon != nullptr && !qEnvironmentVariableIsSet("MITCAD_TEST_DRAWING_BAR")) {
      m_drawingWorkspace->setRibbonTools([this](const QString& name) { return m_ribbon->placeOf(name); });
      connect(m_ribbon, &Ribbon::placesLogged, m_drawingWorkspace, &drawings::DrawingWorkspace::logPlaces);
    }
  }
  return m_drawingWorkspace;
}

bool MainWindow::isDrawingCommand(const CommandDef& def) {
  // A drawing sketch's own tools are on the Sketch tab (mitcad#6869).
  if (drawings::isSketchTool(def.id)) {
    return true;
  }
  // A command of a drawing's tabs in the default layout (mitcad#1951).
  const QString tab = defaultHome(def.id).tab;
  return tab == QStringLiteral("DRAWING") || tab == QStringLiteral("CUT SHEET") ||
         tab == QStringLiteral("DRAFTING") || tab == QStringLiteral("SKETCH MODE");
}

bool MainWindow::leavesDrawing(const CommandDef& def) {
  if (def.kind == CommandDef::Kind::Feature) {
    return true;
  }
  // Edit Parameters opens its table over the drawing (mitcad#1582): the
  // drawing follows the design's changes. Design Properties… is a dialog
  // of the File menu that also shows on the Manage tab (mitcad#1975).
  // Fit acts on the drawing's sheet while it is open (mitcad#4945).
  if (def.id == QStringLiteral("solid.parameters") || def.id == QStringLiteral("file.design_properties") ||
      def.id == QStringLiteral("view.fit")) {
    return false;
  }
  return !defaultHome(def.id).isEmpty() && !isDrawingCommand(def);
}

void MainWindow::updateDrawingChrome() {
  const bool open = drawingOpen();
  followSymbolCards(); // closed with the drawing they are for (mitcad#6225)
  // The model's idle hint ("Create a sketch to start modelling…") says
  // nothing about the drawing: it goes; a warning or an error stays, and
  // the drawing's own messages come in the same place (mitcad#1008).
  if (open && m_statusIsHint && !m_statusLabel->text().isEmpty()) {
    showHint(QString());
  }
  // The version watermark (mitcad#1209) at the sheet's lower right.
  if (m_versionWatermark != nullptr) {
    m_versionWatermark->setArea(open ? m_drawingWorkspace->drawingArea() : nullptr);
  }
  // A 3D mouse's cap held as the drawing opens or closes moves the view
  // now shown from here on, and the other one stops (mitcad#3132).
  if (m_spaceMouse != nullptr) {
    m_spaceMouse->targetChanged();
  }
  if (m_ribbon == nullptr) {
    return;
  }
  // A drawing opened from the browser while Render is shown leaves Render
  // first (mitcad#1990).
  if (open) {
    setRenderWorkspace(false);
  }
  // The AppKit frontend reads its tabs from this ribbon (mitcad#1073).
  // The Model tab's DRAFTING tab while it shows the model space (mitcad#5348).
  // Its Sketch Mode (mitcad#5926) ends with the drawing.
  if (!open && m_drawingWorkspace != nullptr) {
    m_drawingWorkspace->setDraftSketchMode(false);
  }
  m_ribbon->setDrawingMode(open, open && m_drawingWorkspace->isCutSheet(),
                           open && m_drawingWorkspace->modelSpaceShown(),
                           open && m_drawingWorkspace->draftSketchMode());
  // The Docked layout's model docks out of the sheet's way while it is
  // open, back as they were after (mitcad#2082); the Browser and the Chat
  // panel stay, with the Drawings dock under the Browser (mitcad#2620).
  updateDrawingDocks(open);
  if (open && m_drawingsDock != nullptr) {
    refreshDrawingsCard();
  }
  // The sheet takes the whole view: of the cards over it only the Drawings
  // card stays (mitcad#1008), the design's drawings and their sheets in
  // place of the whole model's Browser, from which another drawing or sheet
  // is opened (mitcad#1990); the Browser's card comes back with the 3D view.
  // The Chat card stays as Chat has it (mitcad#3645), an open tutorial's
  // card with its lesson (mitcad#7743, drawingCards).
  if (m_floating != nullptr) {
    if (m_drawingsCard != nullptr) {
      m_drawingsCard->setVisible(open);
    }
    m_floating->showOnlyCards(open ? drawingCards() : QStringList());
    if (open) {
      refreshDrawingsCard();
    }
  }
#ifdef MITCAD_MACOS_NATIVE_UI
  if (m_nativeWindow) {
    m_nativeWindow->setDrawingOpen(open);
  }
#endif
  // The navigation bar of the 3D view (mitcad#1086): in the Docked
  // layout's status bar too, not while the sheet takes the view.
  updateNavigationBar();
}

void MainWindow::addDrawingRibbonExtras() {
  // A cut sheet's tab (mitcad#853, mitcad#1008): Close Drawing as the
  // drawing's, and its Export: DXF…, SVG… and whether the parts' names go
  // on the layer LABEL.
  QAction* closeAction = m_registry->action(QStringLiteral("drawing.close"));
  QAction* dxfAction = m_registry->action(QStringLiteral("drawing.export_dxf"));
  QAction* svgAction = m_registry->action(QStringLiteral("drawing.export_svg"));
  QAction* pdfAction = m_registry->action(QStringLiteral("drawing.export_pdf"));
  m_cutLabelsAction = new QAction(tr("Component Names on the LABEL Layer"), this);
  m_cutLabelsAction->setCheckable(true);
  connect(m_cutLabelsAction, &QAction::toggled, this, [this](bool on) {
    if (m_drawingWorkspace != nullptr) {
      m_drawingWorkspace->setCutLabels(on);
    }
  });
  auto* separator = new QAction(this);
  separator->setSeparator(true);
  if (closeAction != nullptr) {
    m_ribbon->addGroupExtras(QStringLiteral("cut_sheet.close"), {closeAction}, {closeAction});
  }
  if (dxfAction != nullptr && svgAction != nullptr && pdfAction != nullptr) {
    // PDF… is a saw plan's, DXF… a cut sheet's of outlines.
    m_ribbon->addGroupExtras(QStringLiteral("cut_sheet.export"),
                             {pdfAction, dxfAction, svgAction, separator, m_cutLabelsAction});
  }
  // The Model tab's DRAFTING tab (mitcad#5348).
  addDraftingRibbonExtras();
}

QString MainWindow::drawingTitle() const {
  if (m_filePath.isEmpty()) {
    return documentName();
  }
  // A file named by its extension only (.mitcad) shows that, as the model's
  // computed File name does (mitcad#6155).
  const QFileInfo file(m_filePath);
  const QString name = file.completeBaseName();
  return name.isEmpty() ? file.fileName() : name;
}

void MainWindow::tellModelFileName() {
  // The root's computed File name (mitcad#6006) is the name the root's
  // drawing shows as {name}, so that the two always agree: the file's name
  // without its folder and extension, a design never saved its window's
  // name. Runtime context in the model (no undo step, never saved): told
  // again whenever it changes (open, save, Save As, a rename, a move) and
  // to each new document; a busy model is told at a later refresh.
  if (m_documentSession == nullptr || m_viewer == nullptr) {
    return; // the window is still being made
  }
  const QString name = drawingTitle();
  if (name == m_fileNameSent || modelBusy() || m_viewer->isPainting()) {
    return;
  }
  try {
    command({{QStringLiteral("cmd"), QStringLiteral("set_file_name")}, {QStringLiteral("name"), name}});
    m_fileNameSent = name;
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("File name: the model was not told %1: %2")
                                .arg(name, logname::text(QString::fromUtf8(e.what())));
  }
}

bool MainWindow::drawingOpen() const { return m_drawingWorkspace != nullptr && m_drawingWorkspace->isOpen(); }

bool MainWindow::drawingToolOn() const { return drawingOpen() && !m_drawingWorkspace->toolId().isEmpty(); }

void MainWindow::moveBySpaceMouse(const SpaceMouseRates& rates) {
  // Only the view shown moves (mitcad#3132): the sheet while a drawing is
  // open, the 3D view otherwise; the other one gets zero rates, which stop
  // a motion it had when the drawing opened or closed.
  const bool sheet = drawingOpen();
  m_viewer->setSpaceMouseRates(sheet ? SpaceMouseRates() : rates);
  if (m_drawingWorkspace != nullptr) {
    m_drawingWorkspace->setSpaceMouseRates(sheet ? rates : SpaceMouseRates(), m_viewer->navigation().spaceMouse.mode);
  }
}

void MainWindow::spaceMouseDeflection(bool deflected) {
  if (drawingOpen()) {
    m_drawingWorkspace->spaceMouseInput(deflected);
  } else {
    m_viewer->spaceMouseInput(deflected);
  }
}

bool MainWindow::spaceMouseCommandInDrawing(const QString& id) {
  if (!drawingOpen()) {
    return false;
  }
  switch (spaceMouseSheetCommand(id)) {
  case SpaceMouseSheetCommand::FitSheet:
    fitView();
    qDebug().noquote() << QStringLiteral("Drawing sheet fitted by the 3D mouse");
    return true;
  case SpaceMouseSheetCommand::Nothing:
    qDebug().noquote() << QStringLiteral("3D mouse: %1 does nothing in a drawing").arg(id);
    return true;
  case SpaceMouseSheetCommand::Run:
    break;
  }
  return false;
}

void MainWindow::registerDrawingCommands() {
  // The drawing tools, Close Drawing and the exports as the window's
  // commands: the command search and the shortcuts find them, enabled
  // while a drawing is open. On the ribbon's DRAWING tab (mitcad#1008),
  // shown only while a drawing is open; a command of the drawing's tabs
  // does not lead back to the 3D view (trigger, isDrawingCommand).
  // `when`: for a drawing ("drawing"), a cut sheet ("cut"), a saw plan
  // ("saw", also a cut sheet to the rest), a drawing or a saw plan
  // ("printed"), all but a saw plan ("outline") or any ("").
  const auto make = [this](const QString& id, const QString& name, const QString& icon, const QString& tooltip,
                           const QString& when, std::function<void()> run) {
    CommandDef def;
    def.id = id;
    def.name = name;
    def.icon = icon;
    def.tooltip = tooltip;
    def.kind = CommandDef::Kind::Action;
    def.mode = CommandDef::Mode::Model;
    def.inDrawing = CommandDef::InDrawing::Only; // its keys (mitcad#6800)
    // The tools' other words (Leader, Chain, BOM, …; mitcad#725).
    def.keywords = drawings::toolKeywords(id);
    def.run = std::move(run);
    def.enabled = [this, when] {
      if (!drawingOpen()) {
        return false;
      }
      const bool saw = m_drawingWorkspace->isSawPlan();
      const bool cut = m_drawingWorkspace->isCutSheet();
      return when.isEmpty()                          ? true
             : when == QStringLiteral("saw")     ? saw
             : when == QStringLiteral("printed") ? saw || !cut
             : when == QStringLiteral("outline") ? !saw
             : when == QStringLiteral("cut")     ? cut && !saw
                                                 : !cut;
    };
    if (when == QStringLiteral("saw") || when == QStringLiteral("cut") || when == QStringLiteral("outline")) {
      def.disabledReason = [this, when] {
        if (!drawingOpen() || !m_drawingWorkspace->isCutSheet()) {
          return QString();
        }
        return when == QStringLiteral("saw") ? tr("the cut sheet is not a saw plan: Make › Saw makes one")
                                             : tr("it does not work on a saw plan");
      };
    }
    return def;
  };
  const auto add = [this, &make](const QString& id, const QString& name, const QString& icon, const QString& tooltip,
                                 const QString& when, std::function<void()> run) {
    m_registry->add(make(id, name, icon, tooltip, when, std::move(run)));
  };
  add(QStringLiteral("drawing.close"), tr("Close Drawing"), QStringLiteral("view-arrow-left"),
      tr("Shows the 3D view again"), QString(), [this] { static_cast<void>(leaveDrawing()); });
  for (const drawings::DrawingToolDef& tool : drawings::drawingTools()) {
    const QString id = tool.id;
    // The drawing's Bill of Materials is told apart from the Build tab's in the
    // command search (mitcad#718).
    const QString name = id == QStringLiteral("drawing.parts_list") ? tr("Bill of Materials (Drawing)") : tool.name;
    CommandDef def = make(id, name, tool.icon, tool.tooltip, QStringLiteral("drawing"), [this, id] {
      if (drawingOpen()) {
        m_drawingWorkspace->startTool(id);
      }
    });
    def.spacedApart = tool.spacedApart; // Cancel Sketch (mitcad#6154)
    // Dimension's D (mitcad#5674, GitHub mitcad/Mitcad#1771): in the
    // Drawing context (mitcad#6800); a sketch's D is Sketch Dimension's (the
    // Sketch context).
    if (id == QStringLiteral("drawing.dimension")) {
      def.shortcut = QKeySequence(Qt::Key_D);
    }
    // Flat Pattern View (mitcad#2446): only with a sheet-metal body in the
    // drawing's component; its tooltip says so while it is disabled.
    if (id == QStringLiteral("drawing.flat_pattern_view")) {
      const std::function<bool()> open = def.enabled;
      def.enabled = [this, open] { return open() && drawingHasFlatPattern(); };
      def.disabledReason = [this] {
        if (!drawingOpen() || m_drawingWorkspace->isCutSheet()) {
          return QString();
        }
        return m_drawingWorkspace->component() == QStringLiteral("C0")
                   ? tr("the design has no sheet-metal body")
                   : tr("the drawing's component has no sheet-metal body");
      };
    }
    // Line Type, Hide, Hatch Fill, Delete Sketch Item, Finish Sketch and
    // Cancel Sketch: only while a drawing sketch is open (mitcad#6816).
    if (drawings::isSketchTool(id)) {
      const std::function<bool()> open = def.enabled;
      def.enabled = [this, open] { return open() && m_drawingWorkspace->openSketchView() > 0; };
      def.disabledReason = [this] {
        return drawingOpen() && !m_drawingWorkspace->isCutSheet() ? tr("open a drawing sketch first") : QString();
      };
    }
    // The Model tab (mitcad#5346): a tool that draws runs its drafting
    // command in the model space; one that works on a sheet only is
    // disabled there, its tooltip saying so.
    if (drawings::modelSpaceInputs(id).isEmpty()) {
      const std::function<bool()> enabled = def.enabled;
      def.enabled = [this, enabled] { return enabled() && !m_drawingWorkspace->modelTabShown(); };
      const std::function<QString()> reason = def.disabledReason;
      def.disabledReason = [this, reason] {
        if (drawingOpen() && m_drawingWorkspace->modelTabShown()) {
          return tr("it works on a sheet, not on the Model tab");
        }
        return reason ? reason() : QString();
      };
    }
    m_registry->add(def);
  }
  // Export: the menu of the group's caption, as the bar's Export… had it;
  // DXF and SVG also a cut sheet's (its tab's extras, addDrawingRibbonExtras).
  struct ExportFormat {
    const char* format;
    const char* label;
    const char* kind;
  };
  static const ExportFormat formats[] = {
      {"pdf", QT_TRANSLATE_NOOP("mitcad::MainWindow", "PDF…"), "printed"},
      {"svg", QT_TRANSLATE_NOOP("mitcad::MainWindow", "SVG…"), ""},
      {"dxf", QT_TRANSLATE_NOOP("mitcad::MainWindow", "DXF…"), "outline"},
      {"dwg", QT_TRANSLATE_NOOP("mitcad::MainWindow", "DWG…"), "drawing"}};
  for (const ExportFormat& exported : formats) {
    const QString suffix = QString::fromLatin1(exported.format);
    add(QStringLiteral("drawing.export_") + suffix, tr(exported.label), QStringLiteral("export"),
        tr("Writes the drawing as a %1 file").arg(suffix.toUpper()), QString::fromLatin1(exported.kind),
        [this, suffix] {
          if (drawingOpen()) {
            m_drawingWorkspace->exportDrawing(suffix);
          }
        });
  }
  // DXF with Model and Layouts (mitcad#4748): the drawing's 2D drafting, to
  // edit on in another program; not a cut sheet's.
  add(QStringLiteral("drawing.export_drafting_dxf"), tr("DXF with Model and Layouts…"), QStringLiteral("export"),
      tr("Writes the model space, and each sheet as a layout with its viewports, to edit on"),
      QStringLiteral("drawing"), [this] {
        if (drawingOpen()) {
          m_drawingWorkspace->exportDrafting();
        }
      });
  // The same as a DWG file (mitcad#8119).
  add(QStringLiteral("drawing.export_drafting_dwg"), tr("DWG with Model and Layouts…"), QStringLiteral("export"),
      tr("Writes the model space, and each sheet as a layout with its viewports, to edit on"),
      QStringLiteral("drawing"), [this] {
        if (drawingOpen()) {
          m_drawingWorkspace->exportDrafting(drawings::DrawingWorkspace::DraftingFile::Dwg);
        }
      });
  // Write Block (mitcad#5223): a block, objects or the model space as a
  // drawing file of its own, the command line's steps and the save dialog.
  add(QStringLiteral("drawing.write_block"), tr("Write Block…"), QStringLiteral("export"),
      tr("Writes a block, selected objects or the model space as a drawing file of its own"),
      QStringLiteral("drawing"), [this] {
        if (drawingOpen()) {
          m_drawingWorkspace->writeBlock();
        }
      });
  // Include View Warnings (mitcad#3649): the out-of-date views' markers in
  // the exported PDF, SVG and DXF files, for review copies; checked while
  // on, off by default.
  add(QStringLiteral("drawing.include_view_warnings"), tr("Include View Warnings"), QStringLiteral("export"),
      tr("Writes the out-of-date views' warning markers into the exported files"), QStringLiteral("drawing"), [this] {
        if (!drawingOpen()) {
          return;
        }
        const bool on = !m_drawingWorkspace->includeViewWarnings();
        m_drawingWorkspace->setIncludeViewWarnings(on);
        if (QAction* action = m_registry->action(QStringLiteral("drawing.include_view_warnings"))) {
          action->setCheckable(true);
          action->setChecked(on);
        }
      });
  // Fillable Inspection Fields (mitcad#6963): an inspection table's blank
  // cells as fields of the exported PDF's form; checked while on, on when
  // the application starts.
  add(QStringLiteral("drawing.fillable_fields"), tr("Fillable Inspection Fields"), QStringLiteral("export"),
      tr("Writes the inspection table's blank cells as fields to fill in the PDF file"), QStringLiteral("drawing"),
      [this] {
        if (drawingOpen()) {
          m_drawingWorkspace->setFillableFields(!m_drawingWorkspace->fillableFields());
          showFillableFields(m_drawingWorkspace->fillableFields());
        }
      });
  showFillableFields(true);
  // Renumber Inspection Balloons (mitcad#6963), in the DRAWING tab's Tables
  // group after its tools.
  {
    CommandDef def = make(
        QStringLiteral("drawing.renumber_inspection"), tr("Renumber Inspection Balloons"),
        QStringLiteral("drawing-inspection-renumber"), tr("Numbers the inspection balloons again without gaps"),
        QStringLiteral("drawing"), [this] {
          if (drawingOpen()) {
            m_drawingWorkspace->renumberInspection();
          }
        });
    const std::function<bool()> open = def.enabled;
    def.enabled = [this, open] { return open() && m_drawingWorkspace->hasInspectionItems(); };
    def.disabledReason = [this] {
      return drawingOpen() && !m_drawingWorkspace->isCutSheet() ? tr("the drawing has no inspection balloons")
                                                                : QString();
    };
    m_registry->add(def);
  }
  // Snap to Grid (mitcad#4137), the open drawing's setting, on the DRAWING
  // tab's Sheet group: checked while on.
  add(QStringLiteral("drawing.snap_grid"), tr("Snap to Grid"), QStringLiteral("snap-grid"),
      tr("Views snap to the sheet's grid, annotations to their view's grid; Alt places freely"),
      QStringLiteral("drawing"), [this] {
        if (drawingOpen()) {
          m_drawingWorkspace->setSnapGrid(!m_drawingWorkspace->snapGrid());
        }
      });
  // A cut sheet's Add Parts… (mitcad#853), on its CUT SHEET tab.
  add(QStringLiteral("drawing.add_parts"), tr("Add Components…"), QStringLiteral("add"),
      drawings::DrawingWorkspace::addPartsTip(),
      QStringLiteral("cut"), [this] {
        if (drawingOpen()) {
          m_drawingWorkspace->addParts();
        }
      });
  // The sheet's size, projection, units, template and title block, on the
  // DRAWING tab's Sheet group (mitcad#1990; the drawing's bar had it).
  add(QStringLiteral("drawing.edit_sheet"), tr("Sheet…"), QStringLiteral("settings"),
      tr("The sheet's size, scale, projection, units, template and title block"), QStringLiteral("drawing"), [this] {
        if (drawingOpen()) {
          m_drawingWorkspace->editSheetSettings();
        }
      });
  // A row of the drawing's revision table (mitcad#707 phase 4), on the
  // DRAWING tab's Sheet group (mitcad#1990).
  add(QStringLiteral("drawing.add_revision"), tr("Add Revision…"), QStringLiteral("version-history"),
      tr("Adds a row to the drawing's revision table"), QStringLiteral("drawing"), [this] {
        if (drawingOpen()) {
          m_drawingWorkspace->addRevision();
        }
      });
  // The drawing's plot style tables edited (mitcad#5328), on the DRAWING
  // tab's Sheet group; also the Plot Style Table choice's Edit… in a sheet's
  // panel.
  add(QStringLiteral("drawing.plot_style_tables"), tr("Plot Style Tables…"), QStringLiteral("plot-styles"),
      tr("Edits the colors and line weights that the drawing's plot style tables plot with"),
      QStringLiteral("drawing"), [this] {
        if (drawingOpen()) {
          m_drawingWorkspace->editPlotStyleTables();
        }
      });
  // A view of a linked design's drawing placed on the sheet (mitcad#3661),
  // in the DRAWING tab's Create group.
  add(QStringLiteral("drawing.insert_view"), tr("Insert Drawing View…"), QStringLiteral("drawing-base-view"),
      tr("Places a live view of a linked design's drawing on the sheet"), QStringLiteral("drawing"),
      [this] { insertDrawingView(); });
  // A cut sheet's nesting, cutting paths and plasma program (mitcad#2553),
  // on its CUT SHEET tab.
  add(QStringLiteral("cut_sheet.nest"), tr("Nest Components…"), QStringLiteral("cell-grid"),
      tr("Places the components in rows on the sheet, a spacing apart"), QStringLiteral("cut"), [this] {
        if (drawingOpen()) {
          m_drawingWorkspace->nestParts();
        }
      });
  add(QStringLiteral("cut_sheet.cutting_paths"), tr("Show Cutting Paths"), QStringLiteral("cnc-contour"),
      tr("Draws the torch's paths, lead-ins and cutting order over the sheet"), QStringLiteral("cut"), [this] {
        if (!drawingOpen()) {
          return;
        }
        const bool on = !m_drawingWorkspace->cuttingPaths();
        m_drawingWorkspace->setCuttingPaths(on);
        if (QAction* action = m_registry->action(QStringLiteral("cut_sheet.cutting_paths"))) {
          action->setCheckable(true);
          action->setChecked(on);
        }
      });
  add(QStringLiteral("cut_sheet.post"), tr("Cutting Program…"), QStringLiteral("cnc-post"),
      tr("Writes the sheet's plasma cutting program as G-code for grbl"), QStringLiteral("cut"), [this] {
        if (drawingOpen()) {
          m_drawingWorkspace->postCuttingProgram();
        }
      });
  // A saw plan's (app/command-notes/saw-plan.md), on the same tab.
  add(QStringLiteral("cut_sheet.saw_edit"), tr("Edit Saw Plan…"), QStringLiteral("saw-plan"),
      tr("Changes the plan's parts, the sheets they are cut from and the saw"), QStringLiteral("saw"), [this] {
        if (drawingOpen()) {
          m_drawingWorkspace->editSawPlan();
        }
      });
  add(QStringLiteral("cut_sheet.saw_compute"), tr("Compute Again"), QStringLiteral("recompute-all"),
      tr("Lays the saw plan out again from the design as it is now"), QStringLiteral("saw"), [this] {
        if (drawingOpen()) {
          m_drawingWorkspace->computeSawPlan();
        }
      });
  add(QStringLiteral("cut_sheet.saw_savings"), tr("Find Savings…"), QStringLiteral("parameters"),
      tr("Tries a parameter's values and lists how many sheets each takes"), QStringLiteral("saw"), [this] {
        if (drawingOpen()) {
          m_drawingWorkspace->findSawSavings();
        }
      });
  // The 2D drafting commands of the Model tab's DRAFTING tab (mitcad#5348).
  registerDraftingCommands();
}

void MainWindow::openDrawing(const QString& uid) {
  if (m_mode != Mode::Idle) {
    showStatus(changeBlockedReason(), NoticeLevel::Error);
    return;
  }
  // Another drawing open: the changes of its title block being edited are
  // asked about first; kept, it stays open (mitcad#6418).
  if (drawingOpen() && m_drawingWorkspace->drawing() != uid &&
      !m_drawingWorkspace->mayDropTitleBlock(drawings::DrawingWorkspace::TitleBlockLoss::Drawing)) {
    refreshDrawingsCard(); // the card's row chosen: the open sheet's again
    return;
  }
  m_drawingDesign = designId();
  if (!drawingWorkspace()->open(uid)) {
    m_drawingDesign.clear();
    showStatus(tr("There is no drawing %1.").arg(uid), NoticeLevel::Error);
  }
  updateDrawingChrome();
  updateActions();
}

void MainWindow::createDrawing(const QString& component) { createDrawingOf(component, false); }

bool MainWindow::drawingHasFlatPattern() const {
  if (!drawingOpen()) {
    return false;
  }
  try {
    // While the actions are updated these are read once (updateActions).
    const QJsonArray sheets = queryArray(QStringLiteral("sheet_bodies"));
    if (sheets.isEmpty()) {
      return false;
    }
    const QString component = m_drawingWorkspace->component();
    const QJsonArray bodies = queryArray(QStringLiteral("bodies"));
    // The occurrences (mitcad#7661) only without one of the component's own.
    return !drawings::flatPatternChoices(component, {}, bodies, sheets).isEmpty() ||
           !drawings::flatPatternChoices(component,
                                         queryObject({{QStringLiteral("query"), QStringLiteral("components")}}),
                                         bodies, sheets)
                .isEmpty();
  } catch (const std::exception&) {
  }
  return false;
}

void MainWindow::createFlatPatternDrawing(const QString& body) {
  if (body.isEmpty()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Create Drawing of Flat Pattern: %1").arg(body);
  createDrawingOf(QStringLiteral("C0"), false, body);
}

drawings::SelectionSubject MainWindow::selectionDrawingSubject() const {
  // The bodies and occurrences selected, in the view or the browser, in
  // their order: (body, occurrence path) pairs, an occurrence's body empty.
  QVector<QPair<QString, QString>> items;
  for (const SelectionItem& item : m_selection) {
    if (item.kind == SelectKind::Body && !item.owner.isEmpty()) {
      items.append({item.owner, item.occurrence});
    } else if (item.kind == SelectKind::Component && !item.occurrence.isEmpty()) {
      items.append({QString(), item.occurrence});
    }
  }
  if (items.isEmpty()) {
    return {};
  }
  try {
    return drawings::selectionSubject(items,
                                      queryObject({{QStringLiteral("query"), QStringLiteral("components")}}),
                                      queryArray(QStringLiteral("bodies")));
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Create Drawing: the selection not read: %1")
                              .arg(logname::text(QString::fromUtf8(e.what())));
  }
  return {};
}

void MainWindow::createInstructions(const QString& component, const QJsonObject& chosen) {
  const QString of = component.isEmpty() ? QStringLiteral("C0") : component;
  drawings::InstructionsChoice choice;
  choice.size = chosen.value(QStringLiteral("size")).toString();
  choice.orientation = chosen.value(QStringLiteral("orientation")).toString();
  choice.stepsPerPage = chosen.value(QStringLiteral("steps_per_page")).toInt(1);
  choice.partsPage = chosen.value(QStringLiteral("parts_page")).toBool(true);
  choice.cover = chosen.value(QStringLiteral("cover")).toBool(true);
  // Named for the component, a name of its drawings not taken.
  QStringList taken;
  try {
    for (const QJsonValue& value : queryArray(QStringLiteral("drawings"))) {
      const QJsonObject drawing = value.toObject();
      const QString owner = drawing.value(QStringLiteral("component")).toString();
      if ((owner.isEmpty() ? QStringLiteral("C0") : owner) == of) {
        taken << drawing.value(QStringLiteral("name")).toString();
      }
    }
  } catch (const std::exception&) {
  }
  QJsonObject result;
  if (!runModelCommand(drawings::instructionsCommand(choice, chosen.value(QStringLiteral("explode")).toString(),
                                                     drawings::instructionsNameFor(cmd::componentName(of, *this), taken)),
                       &result)) {
    return;
  }
  const QString uid = result.value(QStringLiteral("drawing")).toString();
  qDebug().noquote() << QStringLiteral("Drawing created: %1 %2 in %3")
                            .arg(uid, result.value(QStringLiteral("name")).toString(),
                                 result.value(QStringLiteral("component")).toString());
  qDebug().noquote() << QStringLiteral("Assembly instructions made: %1 page(s), %2 step(s)")
                            .arg(result.value(QStringLiteral("sheets")).toArray().size())
                            .arg(result.value(QStringLiteral("steps")).toArray().size());
  // The next Create Drawing opens the kind with these.
  QSettings settings;
  choice.save(settings);
  openDrawing(uid);
}

void MainWindow::createInstructionsOf(const QString& explode) {
  try {
    for (const QJsonValue& value : queryArray(QStringLiteral("explode_views"))) {
      const QJsonObject view = value.toObject();
      if (view.value(QStringLiteral("name")).toString() == explode) {
        createDrawingOf(view.value(QStringLiteral("component")).toString(), false, QString(), explode);
        return;
      }
    }
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Explode views not listed: %1")
                              .arg(logname::text(QString::fromUtf8(e.what())));
  }
}

void MainWindow::createDrawingOf(const QString& component, bool fromSelection, const QString& flatBody,
                                 const QString& explode) {
  if (!canChangeModel()) {
    showStatus(changeBlockedReason(), NoticeLevel::Error);
    return;
  }
  // The new drawing opens in place of the one open: the changes of its
  // title block being edited are asked about before anything is made
  // (mitcad#6418).
  if (drawingOpen() &&
      !m_drawingWorkspace->mayDropTitleBlock(drawings::DrawingWorkspace::TitleBlockLoss::Drawing)) {
    return;
  }
  // File › Create Drawing with bodies or occurrences selected
  // (mitcad#2399): the root's drawing of them, named for them, its first
  // Base View showing them.
  const drawings::SelectionSubject selected =
      fromSelection && flatBody.isEmpty() && (component.isEmpty() || component == QStringLiteral("C0"))
          ? selectionDrawingSubject()
          : drawings::SelectionSubject();
  // Create Drawing of Flat Pattern (mitcad#2446): named for the Flat
  // Pattern ("Plate Flat Pattern Drawing"), which it shows at once.
  const QString flatShows = flatBody.isEmpty() ? QString() : drawings::flatPatternLabel(bodyName(flatBody));
  if (!selected.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Create Drawing from the selection: %1 (%2)")
                              .arg(selected.bodies == 1  ? QStringLiteral("1 body")
                                   : selected.bodies > 1 ? QStringLiteral("%1 bodies").arg(selected.bodies)
                                                         : selected.choice,
                                   selected.shows);
  }
  // The dialog opens with the last choice (mitcad#1218), kept in the
  // user's settings.
  QSettings settings;
  const QList<drawings::TemplateChoice> templates = drawings::availableTemplates(*this);
  // Assembly instructions of the component's exploded views (mitcad#7285):
  // the one asked for, else the one shown in 3D, first.
  InstructionsOffer instructions;
  instructions.offered = flatBody.isEmpty();
  instructions.explode = explode;
  instructions.start = drawings::InstructionsChoice::load(settings);
  instructions.views = [this, &component, &explode] {
    try {
      return drawings::instructionsViews(queryArray(QStringLiteral("explode_views")), component,
                                         explode.isEmpty() ? m_explodeShown : explode);
    } catch (const std::exception&) {
      return QList<drawings::InstructionsView>();
    }
  };
  instructions.autoExplode = [this, &component](const QString& view) {
    QJsonObject steps{{QStringLiteral("cmd"), QStringLiteral("auto_explode")}};
    if (!view.isEmpty()) {
      steps.insert(QStringLiteral("name"), view);
    } else if (!component.isEmpty() && component != QStringLiteral("C0")) {
      steps.insert(QStringLiteral("component"), component);
    }
    QJsonObject made;
    return runModelCommand(steps, &made) && made.value(QStringLiteral("steps")).toInt() > 0;
  };
  const std::optional<QJsonObject> sheet =
      askNewDrawing(this, templates, drawings::startingChoice(templates, drawings::NewDrawingChoice::load(settings)),
                    lengthUnit(), instructions);
  if (!sheet) {
    return;
  }
  if (sheet->value(QStringLiteral("kind")).toString() == QStringLiteral("instructions")) {
    createInstructions(component, *sheet);
    return;
  }
  QJsonObject command = *sheet;
  const QString templateChoice = command.take(QStringLiteral("template_choice")).toString();
  // A cut sheet (mitcad#853) starts with the bodies selected in the model.
  const bool cut = command.take(QStringLiteral("kind")).toString() == QStringLiteral("cut_sheet");
  command.insert(QStringLiteral("cmd"), cut ? QStringLiteral("add_cut_sheet") : QStringLiteral("add_drawing"));
  if (cut) {
    // Of the Flat Pattern's body (mitcad#2446), else of the selection.
    const QJsonArray bodies = flatBody.isEmpty() ? selectedModelBodies() : QJsonArray{flatBody};
    if (!bodies.isEmpty()) {
      command.insert(QStringLiteral("bodies"), bodies);
    }
  }
  if (!component.isEmpty() && component != QStringLiteral("C0")) {
    command.insert(QStringLiteral("component"), component);
  }
  // Named for what it shows ("Bracket:3 Drawing"), a name of the root's
  // drawings not taken.
  if (!cut && (!selected.isEmpty() || !flatShows.isEmpty())) {
    QStringList taken;
    try {
      for (const QJsonValue& value : queryArray(QStringLiteral("drawings"))) {
        const QJsonObject drawing = value.toObject();
        const QString owner = drawing.value(QStringLiteral("component")).toString();
        if (owner.isEmpty() || owner == QStringLiteral("C0")) {
          taken << drawing.value(QStringLiteral("name")).toString();
        }
      }
    } catch (const std::exception&) {
    }
    command.insert(QStringLiteral("name"),
                   drawings::drawingNameFor(flatShows.isEmpty() ? selected.shows : flatShows, taken));
  }
  QJsonObject result;
  if (!runModelCommand(command, &result)) {
    return;
  }
  const QString uid = result.value(QStringLiteral("drawing")).toString();
  qDebug().noquote() << QStringLiteral("Drawing created: %1 %2 in %3")
                            .arg(uid, result.value(QStringLiteral("name")).toString(),
                                 result.value(QStringLiteral("component")).toString());
  if (!cut) {
    // The next Create Drawing opens with this choice (mitcad#1218).
    drawings::NewDrawingChoice kept;
    kept.choice = templateChoice;
    kept.size = drawings::sheetSizeText(command.value(QStringLiteral("size")));
    kept.orientation = command.value(QStringLiteral("orientation")).toString();
    kept.projection = command.value(QStringLiteral("projection")).toString();
    kept.standard = command.value(QStringLiteral("standard")).toString();
    kept.save(settings);
    qDebug().noquote() << QStringLiteral("Create Drawing choice kept: template %1, %2, %3, %4, standard %5")
                              .arg(kept.choice.isEmpty() ? QStringLiteral("simple") : kept.choice, kept.size,
                                   kept.orientation, kept.projection, kept.standard);
  }
  openDrawing(uid);
  // A new drawing's first view comes next (mitcad#725): Base View is on.
  // A cut sheet takes its parts from Add Parts.
  if (drawingOpen() && !cut && !flatBody.isEmpty()) {
    // The Flat Pattern placed at once, fitted to the sheet (mitcad#2446);
    // refused, Base View is on as for any new drawing.
    if (m_drawingWorkspace->placeFlatPattern(flatBody)) {
      return;
    }
  }
  if (drawingOpen() && !cut) {
    // Showing the selection the drawing was made from (mitcad#2399).
    if (!selected.isEmpty()) {
      m_drawingWorkspace->setSelectionSubject(selected.choice, selected.label);
    }
    m_drawingWorkspace->startTool(QStringLiteral("drawing.base_view"));
  }
}

bool MainWindow::queryInJob(const QString& label, const QJsonObject& query, QObject* context, QueryDone done) {
  if (modelBusy()) {
    return false;
  }
  // Read on the worker, handed over when the job ends.
  auto answer = std::make_shared<QJsonObject>();
  return m_documentSession->queryAsync(
      label, query, [answer](const QJsonValue& value) { *answer = value.toObject(); }, context,
      [answer, done = std::move(done)](const DocumentSession::AsyncResult& outcome) {
        done(*answer, outcome.cancelled, outcome.cancelled ? QString() : outcome.error);
      });
}

bool MainWindow::stopQueryInJob(const QString& label, const QObject* context) {
  return DocumentSession::cancelAsync(label, context);
}

QJsonArray MainWindow::selectedModelBodies() const {
  QJsonArray out;
  for (const SelectionItem& item : m_selection) {
    if (item.kind != SelectKind::Body || item.owner.isEmpty()) {
      continue;
    }
    const QJsonValue body = item.occurrence.isEmpty()
                                ? QJsonValue(item.owner)
                                : QJsonValue(QJsonObject{{QStringLiteral("body"), item.owner},
                                                         {QStringLiteral("occurrence"), item.occurrence}});
    if (!out.contains(body)) {
      out.append(body);
    }
  }
  return out;
}

void MainWindow::followDrawing() {
  if (!drawingOpen()) {
    return;
  }
  // Another design: its drawings are not this one's.
  if (designId() != m_drawingDesign) {
    m_drawingWorkspace->closeDrawing();
    return;
  }
  m_drawingWorkspace->refresh();
  // The Drawings card follows the design's drawings (mitcad#1990).
  refreshDrawingsCard();
}

QStringList MainWindow::drawingCards() const {
  // The Chat card stays shown or hidden as Chat has it (mitcad#3645, GitHub
  // mitcad/Mitcad#1239): Chat's button shows and hides it over the drawing
  // as over the model, the drawing's column standing left of it (the
  // view's overlay insets, DrawingWorkspace::place). A tutorial's card stays
  // too while its tutorial is open (mitcad#7743): a lesson on drawings goes
  // on in its place, under the Drawings card at the left (tutorialCardWidth).
  return {m_drawingsCard != nullptr ? QStringLiteral("drawingsDock") : QStringLiteral("browserDock"),
          QStringLiteral("chatCard"), QStringLiteral("tutorialDock")};
}

void MainWindow::addDrawingsCard() {
  // Floating: a card; Docked: a dock (mitcad#2620); the AppKit frontend has
  // neither.
  if (m_drawingsPanel != nullptr || m_controller == nullptr || (m_floating == nullptr && m_nativeUi)) {
    return;
  }
  drawings::DrawingsPanel::Hooks hooks;
  hooks.open = [this](const QString& drawing) {
    openDrawing(drawing);
    return drawingOpen() && m_drawingWorkspace->drawing() == drawing;
  };
  hooks.showSheet = [this](int sheet) {
    if (drawingOpen() && !m_drawingWorkspace->chooseSheet(sheet)) {
      refreshDrawingsCard(); // the sheet shown stays, and its row (mitcad#6418)
    }
  };
  // The command file.create_drawing's run: a drawing of the design.
  hooks.create = [this] { createDrawing(QStringLiteral("C0")); };
  hooks.menu = [this](const QString& drawing, const QString& component, const QString& name, const QPoint& at,
                      const std::function<void()>& startRename) {
    m_controller->drawingMenu(drawing, component, name, at, startRename);
  };
  hooks.rename = [this](const QString& drawing, const QString& name) { m_controller->renameDrawing(drawing, name); };
  // A sheet's views and annotations, its frame and title block
  // (mitcad#2620): selected on the sheet, edited, hidden or shown.
  hooks.select = [this](int sheet, int view, int annotation) {
    if (drawingOpen()) {
      m_drawingWorkspace->selectItem(sheet, view, annotation);
    }
  };
  // Several rows selected, and Delete (mitcad#7451).
  hooks.selectSeveral = [this](int sheet, const QList<int>& views, const QList<int>& annotations) {
    if (drawingOpen()) {
      m_drawingWorkspace->selectItems(sheet, views, annotations);
    }
  };
  hooks.deleteItems = [this](const QString& drawing, const QString& name, const QList<int>& views,
                             const QList<int>& annotations, const QList<std::pair<int, int>>& sketches) {
    if (m_drawingWorkspace != nullptr) {
      m_drawingWorkspace->deleteItems(drawing, name, views, annotations, sketches);
    }
  };
  hooks.editTitleBlock = [this](int sheet) {
    if (drawingOpen()) {
      m_drawingWorkspace->afterOpenSketch(QStringLiteral("Edit Title Block"),
                                          [this, sheet] { m_drawingWorkspace->editTitleBlock(sheet); });
    }
  };
  hooks.hide = [this](const QString& drawing, int view, int annotation, bool hidden) {
    if (m_drawingWorkspace != nullptr) {
      m_drawingWorkspace->setItemHidden(drawing, view, annotation, hidden);
    }
  };
  // Convert to Base View and Convert to Projected View… (mitcad#6966).
  hooks.convert = [this](const QString& drawing, int sheet, int view, const QString& to) {
    if (m_drawingWorkspace != nullptr) {
      m_drawingWorkspace->convertView(drawing, sheet, view, to);
    }
  };
  // A sheet's row (mitcad#3129): the sheet tab's menu and Add Sheet, for
  // that sheet, its drawing opened only by Edit Title Block.
  hooks.sheetMenu = [this](const QString& drawing, int sheet, const QPoint& at) {
    if (m_drawingWorkspace != nullptr) {
      m_drawingWorkspace->sheetRowMenu(drawing, sheet, at, [this, drawing] { openDrawing(drawing); });
    }
  };
  // A view's parametric sketch (mitcad#5811): opened for editing on the
  // sheet, or drawn on the sheet or not.
  hooks.editSketch = [this](const QString& drawing, int sheet, int view, int sketch) {
    if (drawingOpen()) {
      m_drawingWorkspace->editDrawingSketch(drawing, sheet, view, sketch);
    }
  };
  hooks.hideSketch = [this](const QString& drawing, int view, int sketch, bool hidden) {
    if (m_drawingWorkspace != nullptr) {
      m_drawingWorkspace->setSketchHidden(drawing, view, sketch, hidden);
    }
  };
  hooks.sketchOpen = [this](const QString& drawing, int view, int sketch) {
    return m_drawingWorkspace != nullptr && m_drawingWorkspace->isSketchOpen(drawing, view, sketch);
  };
  // Views dragged onto another sheet's row, or Move to Sheet (mitcad#6961).
  hooks.moveViews = [this](const QString& drawing, const QList<int>& views, int sheet) {
    if (m_drawingWorkspace != nullptr) {
      m_drawingWorkspace->moveViewsToSheet(drawing, views, sheet);
    }
  };
  m_drawingsPanel = new drawings::DrawingsPanel(std::move(hooks));
  if (m_floating == nullptr) {
    // Docked (mitcad#2620): the same list as a dock under the Browser,
    // shown only while a drawing is open (updateDrawingDocks), not in the
    // window's menu of its panels nor in the kept arrangement of the docks.
    m_drawingsDock = new QDockWidget(tr("Drawings"), this);
    m_drawingsDock->setObjectName(QStringLiteral("drawingsDock"));
    m_drawingsDock->setWidget(m_drawingsPanel);
    m_drawingsDock->setFeatures(QDockWidget::DockWidgetMovable | QDockWidget::DockWidgetFloatable);
    addDockWidget(Qt::LeftDockWidgetArea, m_drawingsDock);
    if (auto* browser = findChild<QDockWidget*>(QStringLiteral("browserDock"), Qt::FindDirectChildrenOnly)) {
      splitDockWidget(browser, m_drawingsDock, Qt::Vertical);
    }
    m_drawingsDock->hide();
    m_drawingsDock->toggleViewAction()->setVisible(false);
    return;
  }
  m_drawingsCard = new GlassCard;
  m_drawingsCard->setObjectName(QStringLiteral("drawingsDock"));
  m_drawingsCard->setTitle(tr("Drawings"));
  m_drawingsCard->setContent(m_drawingsPanel, QMargins(8, 0, 8, 8));
  // In the left column, as high as its rows (and its + Drawing); hidden
  // until a drawing opens.
  FloatingLayout::Sizing sizing{kBrowserCardWidth, [panel = m_drawingsPanel] { return panel->contentHeight(); },
                                1.0, false};
  m_floating->addCard(m_drawingsCard, FloatingLayout::Anchor::TopLeft, sizing);
  connect(m_drawingsPanel, &drawings::DrawingsPanel::contentHeightChanged, m_floating,
          &FloatingLayout::requestLayout);
  m_floating->watchContent(m_drawingsPanel);
}

void MainWindow::refreshDrawingsCard() {
  if (m_drawingsPanel == nullptr || !drawingOpen()) {
    return;
  }
  m_drawingsPanel->setDrawings(m_snapshot.drawings, m_drawingWorkspace->drawing(), m_drawingWorkspace->sheet());
}

bool MainWindow::escapeDrawing() {
  if (!drawingOpen()) {
    return false;
  }
  const QWidget* focus = QApplication::focusWidget();
  if (focus != nullptr && focus != m_viewer && !m_drawingWorkspace->isAncestorOf(focus)) {
    return false; // the browser's, a panel's, ...
  }
  m_drawingWorkspace->escape();
  return true;
}

bool MainWindow::leaveDrawing() { return !drawingOpen() || m_drawingWorkspace->leaveDrawing(); }

bool MainWindow::mayDropTitleBlock() {
  return !drawingOpen() ||
         m_drawingWorkspace->mayDropTitleBlock(drawings::DrawingWorkspace::TitleBlockLoss::Design);
}

bool MainWindow::titleBlockChanged() const { return drawingOpen() && m_drawingWorkspace->titleBlockChanged(); }

bool MainWindow::keepBeforeDelete(const QJsonArray& commands) {
  if (!drawingOpen() || !m_drawingWorkspace->editingTitleBlock()) {
    return true;
  }
  // The drawing itself; a component's drawing goes with its component, and
  // with one that holds it.
  const bool componentDrawing = m_drawingWorkspace->component() != QStringLiteral("C0");
  for (const QJsonValue& value : commands) {
    const QJsonObject command = value.toObject();
    const QString kind = command.value(QStringLiteral("cmd")).toString();
    if ((kind == QStringLiteral("delete_drawing") &&
         command.value(QStringLiteral("drawing")).toString() == m_drawingWorkspace->drawing()) ||
        (componentDrawing &&
         (kind == QStringLiteral("delete_occurrence") || kind == QStringLiteral("build_remove")))) {
      return m_drawingWorkspace->keepTitleBlock();
    }
  }
  return true;
}

void MainWindow::setRenderWorkspace(bool on) {
  if (m_ribbon == nullptr || m_ribbon->renderTabShown() == on) {
    return;
  }
  m_ribbon->setRenderMode(on);
  holdRenderedView(on);
  // Its stages, panels and live line (mitcad#2013), also when the tab
  // shown did not change.
  updateRenderWorkspace(on ? QStringLiteral("RENDER") : m_ribbon->currentTab());
}

void MainWindow::holdRenderedView(bool on) {
  if (on == m_renderedViewHeld) {
    return;
  }
  m_renderedViewHeld = on;
  // The rendered view on while the Render workspace is shown; the view
  // mode that was on before it comes back when it is left (the owner,
  // 17.11.2026).
  QAction* rendered = m_registry->action(QStringLiteral("view.rendered"));
  if (on) {
    m_renderedBeforeRender = rendered != nullptr && rendered->isChecked();
    if (rendered != nullptr && rendered->isEnabled() && !rendered->isChecked()) {
      rendered->trigger();
    }
    qDebug().noquote() << QStringLiteral("Workspace RENDER: the rendered view %1")
                              .arg(rendered != nullptr && rendered->isChecked() ? QStringLiteral("on")
                                                                                 : QStringLiteral("not available"));
  } else {
    if (rendered != nullptr && !m_renderedBeforeRender && rendered->isChecked()) {
      rendered->trigger();
    }
    qDebug().noquote() << QStringLiteral("Workspace RENDER left: the rendered view %1")
                              .arg(rendered != nullptr && rendered->isChecked() ? QStringLiteral("on")
                                                                                 : QStringLiteral("off"));
  }
}

void MainWindow::requestWorkspace(const QString& workspace) {
  if (workspace == QLatin1String("RENDER")) {
    // From a drawing: it closes first, then the Render tab (mitcad#1990).
    if (drawingOpen()) {
      if (!leaveDrawing()) {
        return; // its title block is edited on (mitcad#6417)
      }
      qDebug().noquote() << QStringLiteral("Workspace RENDER: the drawing closed");
    }
    setRenderWorkspace(true);
    return;
  }
  // Another workspace leaves Render first.
  setRenderWorkspace(false);
  if (workspace != QLatin1String("DRAWING")) {
    // Design or Make while a drawing is open: the drawing closes, and the
    // ribbon shows that workspace's tabs (mitcad#1990).
    if (drawingOpen() && leaveDrawing()) {
      qDebug().noquote() << QStringLiteral("Workspace %1: the drawing closed").arg(workspace);
    }
    return;
  }
  if (drawingOpen()) {
    return;
  }
  // The design's drawings and cut sheets, as the browser's Drawings
  // folders list them.
  QJsonArray drawings;
  try {
    drawings = queryArray(QStringLiteral("drawings"));
  } catch (const std::exception&) {
  }
  if (drawings.isEmpty()) {
    // None yet: Create Drawing, as File › Create Drawing… asks for it.
    qDebug().noquote() << QStringLiteral("Workspace DRAWING: no drawing, Create Drawing asked");
    createDrawing(QStringLiteral("C0"));
    return;
  }
  if (drawings.size() == 1) {
    const QString uid = drawings.at(0).toObject().value(QStringLiteral("drawing")).toString();
    qDebug().noquote() << QStringLiteral("Workspace DRAWING: opened %1").arg(uid);
    openDrawing(uid);
    return;
  }
  // Several: the one to open, or a new one, from a menu under the selector.
  QMenu menu(this);
  menu.setObjectName(QStringLiteral("workspaceDrawingsMenu"));
  QStringList entries;
  for (const QJsonValue& value : std::as_const(drawings)) {
    const QJsonObject drawing = value.toObject();
    const QString uid = drawing.value(QStringLiteral("drawing")).toString();
    QString name = drawing.value(QStringLiteral("name")).toString();
    const QString component = drawing.value(QStringLiteral("component_name")).toString();
    if (!component.isEmpty() && drawing.value(QStringLiteral("component")).toString() != QLatin1String("C0")) {
      name = tr("%1 (%2)").arg(name, component);
    }
    QAction* open = menu.addAction(name);
    connect(open, &QAction::triggered, this, [this, uid] {
      qDebug().noquote() << QStringLiteral("Workspace DRAWING: opened %1").arg(uid);
      openDrawing(uid);
    });
    entries << name;
  }
  menu.addSeparator();
  QAction* create = menu.addAction(tr("Create Drawing…"));
  connect(create, &QAction::triggered, this, [this] { createDrawing(QStringLiteral("C0")); });
  // As the context menus log their entries (ui_menu_choose): those the
  // arrow keys reach, in order.
  entries << create->text();
  qDebug().noquote() << QStringLiteral("Context menu: %1").arg(entries.join(QStringLiteral(" | ")));
  const QWidget* selector = m_ribbon != nullptr ? m_ribbon->findChild<QWidget*>(QStringLiteral("ribbonWorkspace")) : nullptr;
  const QPoint at = selector != nullptr ? selector->mapToGlobal(QPoint(0, selector->height() + 4)) : QCursor::pos();
  execMenu(&menu, at);
}


namespace {

// Insert Drawing View…'s question (mitcad#3661): a linked design (each
// once, with a drawing), one of its drawings and a view of it, and the
// scale here (its own drawing's by default); none when cancelled or when
// no linked design has a view. `sources`: the linked_drawing_views query's.
std::optional<QJsonObject> askLinkedView(QWidget* parent, const QJsonArray& sources) {
  QJsonArray offered;
  for (const QJsonValue& value : sources) {
    const QJsonObject source = value.toObject();
    bool views = false;
    for (const QJsonValue& drawing : source.value(QStringLiteral("drawings")).toArray()) {
      views = views || !drawing.toObject().value(QStringLiteral("views")).toArray().isEmpty();
    }
    if (views && !source.contains(QStringLiteral("problem"))) {
      offered.append(source);
    }
  }
  if (offered.isEmpty()) {
    return std::nullopt;
  }
  QDialog dialog(parent);
  dialog.setWindowTitle(QObject::tr("Insert Drawing View"));
  auto* form = new QFormLayout(&dialog);
  auto* design = new QComboBox;
  design->setObjectName(QStringLiteral("insertViewDesign"));
  auto* drawing = new QComboBox;
  drawing->setObjectName(QStringLiteral("insertViewDrawing"));
  auto* view = new QComboBox;
  view->setObjectName(QStringLiteral("insertViewView"));
  auto* scale = new QComboBox;
  scale->setObjectName(QStringLiteral("insertViewScale"));
  for (const QJsonValue& value : std::as_const(offered)) {
    const QJsonObject source = value.toObject();
    // A design that uses this one (mitcad#5815: the assembly a Drawing
    // Only design is for), told apart from the linked ones by its path.
    if (source.value(QStringLiteral("containing")).toBool()) {
      design->addItem(QObject::tr("%1 (uses this design)").arg(source.value(QStringLiteral("source")).toString()));
    } else {
      design->addItem(source.value(QStringLiteral("design")).toString());
    }
  }
  // A model space view (mitcad#5591): Model Space View, as its panel and
  // the Drawings card name it, with its own number (mitcad#6105).
  const auto kindName = [](const QString& kind, bool modelSpace) {
    return modelSpace                            ? QObject::tr("Model Space View")
           : kind == QStringLiteral("base")      ? QObject::tr("Base View")
           : kind == QStringLiteral("projected") ? QObject::tr("Projected View")
           : kind == QStringLiteral("section")   ? QObject::tr("Section View")
           : kind == QStringLiteral("auxiliary") ? QObject::tr("Auxiliary View")
                                                 : QObject::tr("Detail View");
  };
  // The chosen design's drawings with a view, and the chosen one's views.
  const auto drawingsOf = [&offered, design] {
    return offered.at(std::max(0, design->currentIndex())).toObject().value(QStringLiteral("drawings")).toArray();
  };
  const auto fillViews = [view, drawing, drawingsOf, kindName] {
    view->clear();
    const QString uid = drawing->currentData().toString();
    for (const QJsonValue& value : drawingsOf()) {
      const QJsonObject chosen = value.toObject();
      if (chosen.value(QStringLiteral("drawing")).toString() != uid) {
        continue;
      }
      for (const QJsonValue& entry : chosen.value(QStringLiteral("views")).toArray()) {
        const QJsonObject v = entry.toObject();
        const int id = v.value(QStringLiteral("view")).toInt();
        QString text = QObject::tr("%1 %2")
                           .arg(kindName(v.value(QStringLiteral("type")).toString(),
                                         v.value(QStringLiteral("model_space")).toBool()))
                           .arg(v.value(QStringLiteral("model_space_number")).toInt(id));
        if (const QString label = v.value(QStringLiteral("label")).toString(); !label.isEmpty()) {
          text = QObject::tr("%1 (%2)").arg(text, label);
        }
        if (chosen.value(QStringLiteral("sheets")).toInt() > 1) {
          text = QObject::tr("%1, %2").arg(text, v.value(QStringLiteral("sheet_name")).toString());
        }
        view->addItem(text, id);
      }
    }
  };
  const auto fillDrawings = [drawing, drawingsOf, fillViews] {
    {
      const QSignalBlocker quiet(drawing);
      drawing->clear();
      for (const QJsonValue& value : drawingsOf()) {
        const QJsonObject d = value.toObject();
        if (!d.value(QStringLiteral("views")).toArray().isEmpty()) {
          drawing->addItem(d.value(QStringLiteral("name")).toString(),
                           d.value(QStringLiteral("drawing")).toString());
        }
      }
    }
    fillViews();
  };
  QObject::connect(design, &QComboBox::currentIndexChanged, &dialog, fillDrawings);
  QObject::connect(drawing, &QComboBox::currentIndexChanged, &dialog, fillViews);
  fillDrawings();
  for (const auto& [value, label] : drawings::scaleChoices(false)) {
    scale->addItem(value == QStringLiteral("auto") ? QObject::tr("Its Own Drawing's") : label, value);
  }
  form->addRow(QObject::tr("Design"), design);
  form->addRow(QObject::tr("Drawing"), drawing);
  form->addRow(QObject::tr("View"), view);
  form->addRow(QObject::tr("Scale"), scale);
  auto* note = new QLabel(QObject::tr("The view stays linked: its geometry, dimensions and annotations are edited in "
                                      "its own drawing, and saved edits show here."));
  note->setWordWrap(true);
  form->addRow(note);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  form->addRow(buttons);
  if (execDialog(&dialog) != QDialog::Accepted || view->currentIndex() < 0) {
    return std::nullopt;
  }
  QJsonObject out{
      {QStringLiteral("source"),
       offered.at(design->currentIndex()).toObject().value(QStringLiteral("source")).toString()},
      {QStringLiteral("source_drawing"), drawing->currentData().toString()},
      {QStringLiteral("source_view"), view->currentData().toInt()}};
  if (const QString chosen = scale->currentData().toString(); chosen != QStringLiteral("auto")) {
    out.insert(QStringLiteral("scale"), chosen);
  }
  // A design that uses this one (mitcad#5815): its view is read from its
  // file, with no link to it.
  if (offered.at(design->currentIndex()).toObject().value(QStringLiteral("containing")).toBool()) {
    out.insert(QStringLiteral("containing"), true);
  }
  qDebug().noquote() << QStringLiteral("Insert Drawing View dialog chose: %1").arg(view->currentText());
  qDebug().noquote() << QStringLiteral("Insert Drawing View dialog: %1, %2, view %3, scale %4")
                            .arg(logname::design(design->currentText()), drawing->currentText())
                            .arg(view->currentData().toInt())
                            .arg(scale->currentData().toString());
  return out;
}

} // namespace

void MainWindow::showFillableFields(bool on) {
  if (QAction* action = m_registry->action(QStringLiteral("drawing.fillable_fields"))) {
    action->setCheckable(true);
    action->setChecked(on);
  }
}

void MainWindow::insertDrawingView() {
  if (!drawingOpen() || m_drawingWorkspace->isCutSheet()) {
    return;
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("linked_drawing_views")}};
  const QString base = m_filePath.isEmpty() ? QString() : QFileInfo(m_filePath).absolutePath();
  if (!base.isEmpty()) {
    query.insert(QStringLiteral("base"), base);
    // The designs of the project that use this one follow the linked ones
    // (mitcad#5815: a Drawing Only design's assembly).
    query.insert(QStringLiteral("file"), QFileInfo(m_filePath).absoluteFilePath());
  }
  QJsonArray sources;
  try {
    sources = queryObject(query).value(QStringLiteral("sources")).toArray();
  } catch (const std::exception& e) {
    showStatus(errorText(e), NoticeLevel::Error);
    return;
  }
  const std::optional<QJsonObject> chosen = askLinkedView(this, sources);
  if (!chosen) {
    if (sources.isEmpty()) {
      showStatus(tr("Insert Drawing View: the design links no design and no saved design uses it. Insert a "
                    "linked component first."),
                 NoticeLevel::Warning);
    }
    return;
  }
  QJsonObject choice = *chosen;
  if (!base.isEmpty()) {
    choice.insert(QStringLiteral("base"), base);
  }
  // An open drawing sketch is finished first (mitcad#6819): the view is a
  // step of its own, not one of the sketch's.
  m_drawingWorkspace->afterOpenSketch(QStringLiteral("Insert Drawing View"),
                                      [this, choice] { m_drawingWorkspace->placeLinkedView(choice); });
}

void MainWindow::openLinkedDrawingView(const QString& path, const QString& drawing, int sheet, int view) {
  MainWindow* source = openLinkedWindow(path);
  if (source == nullptr) {
    return;
  }
  // Its drawing opened on the view's sheet with the view selected, once
  // the design is read (mitcad#3661); saving it refreshes the sheets that
  // show the view (refreshLinkedDrawing).
  source->whenIdle(source, [source, drawing, sheet, view] {
    source->openDrawing(drawing);
    if (!source->drawingOpen() || source->drawingWorkspace()->drawing() != drawing) {
      return; // not there, or another one's title block is edited on
    }
    source->drawingWorkspace()->selectItem(sheet, view, 0);
    qInfo().noquote() << QStringLiteral("Open Linked Design: drawing %1, sheet %2, view %3 selected")
                             .arg(drawing)
                             .arg(sheet)
                             .arg(view);
  });
}

void MainWindow::refreshLinkedDrawing() {
  // The open drawing may show views of the linked designs' drawings
  // (mitcad#3661): drawn again from their files as they are now.
  whenIdle(this, [this] {
    if (m_drawingWorkspace != nullptr && m_drawingWorkspace->isOpen()) {
      qDebug().noquote() << QStringLiteral("Drawing refreshed: a linked design changed");
      m_drawingWorkspace->refresh();
    }
  });
}

bool MainWindow::runEachModelCommand(const QJsonArray& commands, const QString& label, QList<int>* refused) {
  // A value set on several selected drawing items (mitcad#5471): each item's
  // command on its own, one that the model refuses left out (a refused
  // command changes nothing), the others one undo step.
  if (refused != nullptr) {
    refused->clear();
  }
  if (m_documentSession->busy() && !m_documentSession->yieldBackgroundJob()) {
    return commands.isEmpty() || runCommand(commands.first().toObject()); // refused: the model is a job's
  }
  finishSheetSketchFor(commands);
  const UndoSteps steps = undoSteps();
  // The last refusal, as runCommand left it, kept over the merge.
  QString error;
  QString modelError;
  QString errorSubject;
  bool anyRefused = false;
  for (int i = 0; i < static_cast<int>(commands.size()); ++i) {
    const UndoSteps own = undoSteps();
    if (runCommand(commands.at(i).toObject())) {
      continue;
    }
    if (m_lastCancelled) {
      // A cancel takes back the whole step: the model is as it was.
      takeBack(steps);
      refreshScene();
      showHint(tr("Computation canceled."));
      return false;
    }
    // Nothing of it kept, should a refusal have left a step.
    takeBack(own);
    error = m_lastError;
    modelError = m_lastModelError;
    errorSubject = m_lastErrorSubject;
    anyRefused = true;
    if (refused != nullptr) {
      refused->append(i);
    }
  }
  steps.merge(label);
  if (anyRefused) {
    m_lastError = error;
    m_lastModelError = modelError;
    m_lastErrorSubject = errorSubject;
    m_lastCancelled = false;
  }
  refreshScene();
  return true;
}

} // namespace mitcad
