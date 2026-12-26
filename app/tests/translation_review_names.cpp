// SPDX-License-Identifier: MIT
// Command names and terms the tooltip review of the Danish, Swedish, Dutch,
// Slovak, Slovenian, Lithuanian, Latvian and Estonian catalogues found
// wrong (mitcad#5151): Edit Tool read as an editing tool, Finish Block as
// a surface-finish block, Unisolate as a state, CAM cutters as flour mills
// (the Slovak ones: translation_cam_stock_sk.cpp), a stake weld as riveting,
// a plug weld as an electrical plug, a dovetail as a swan's tail, a point as
// a score, and the glossary's design, body and library as other words. Each
// name is checked in every context that shows it, and the contexts of one
// name read the same.
#include "TranslationCatalogues.hpp"
#include "UnitTests.hpp"

#include <QString>
#include <QTranslator>

namespace {

mitcad::tests::CatalogueChecks checks("translation_review_names.cpp");

using Name = mitcad::tests::CatalogueName;

const Name kNames[] = {
    // Edit Tool: the action, not an editing tool.
    {"da", "Edit Tool", {"mitcad::CamMachinesDialog", "mitcad::CamToolLibraryDialog"}, {"redigeringsværktøj"}},
    {"sv", "Edit Tool", {"mitcad::CamMachinesDialog", "mitcad::CamToolLibraryDialog"}, {"redigeringsverktyg"}},
    {"sk", "Edit Tool", {"mitcad::CamMachinesDialog", "mitcad::CamToolLibraryDialog"}, {"na úpravy"}},
    {"lt", "Edit Tool", {"mitcad::CamMachinesDialog", "mitcad::CamToolLibraryDialog"}, {"redagavimo"}},
    {"lv", "Edit Tool", {"mitcad::CamMachinesDialog", "mitcad::CamToolLibraryDialog"}, {"rediģēšanas"}},
    {"sl", "Edit Tool", {"mitcad::CamMachinesDialog", "mitcad::CamToolLibraryDialog"}, {"za urejanje"}},
    // Finish Block ends the block's edit; Unisolate and Isolate are actions.
    {"sl", "Finish Block", {"QObject"}, {"za zaključek"}},
    {"lv", "Finish Block", {"QObject"}, {"apdare"}},
    {"et", "Finish Block", {"QObject"}, {"viimistlus"}},
    {"nl", "Unisolate", {"mitcad::MainWindow", "mitcad::BrowserController"}, {"niet "}},
    {"sk", "Unisolate", {"mitcad::MainWindow", "mitcad::BrowserController"}, {"neizolovan"}},
    {"sl", "Unisolate", {"mitcad::MainWindow", "mitcad::BrowserController"}, {"neizolirano"}},
    {"lv", "Unisolate", {"mitcad::MainWindow", "mitcad::BrowserController"}, {"neizolēt"}},
    {"lv", "Isolate", {"mitcad::MainWindow", "mitcad::BrowserController"}, {"izolāts"}},
    {"et", "Unisolate", {"mitcad::MainWindow", "mitcad::BrowserController"}, {"isoleerimata"}},
    // A crib's tool whose library entry is gone.
    {"da", "Library tool gone", {"mitcad"}, {"væk"}},
    {"nl", "Library tool gone", {"mitcad"}, {"tool"}},
    {"lv", "Library tool gone", {"mitcad"}, {"aizgāj", "rīks"}},
    {"et", "Library tool gone", {"mitcad"}, {"raamatukogu"}},
    // CAM: the setup, the cutters, the bit, the slicer.
    {"sv", "New Setup", {"mitcad::MainWindow", "mitcad::BrowserController"}, {"ställ"}},
    {"lv", "New Setup", {"mitcad::MainWindow", "mitcad::BrowserController"}, {"iestatīšan", "uzstādīšan"}},
    {"lv", "Setup", {"mitcad::MainWindow"}, {"uzstādīšan", "iestatīšan"}},
    {"sk", "Tap", {"mitcad::CamMachinesDialog"}, {"nájsť"}},
    {"lt", "Chamfer mill", {"mitcad::CamMachinesDialog"}, {"staklės"}},
    {"lt", "Tap", {"mitcad::CamMachinesDialog"}, {"rasti"}},
    {"et", "Dovetail mill", {"mitcad::CamMachinesDialog"}, {"veski", "luige"}},
    {"et", "Bit", {"QObject"}, {"bitt"}},
    {"sv", "Slicer", {"mitcad::SlicerPresetsDialog"}, {"skivare"}},
    // Welds: a stake weld is no riveting, a plug weld no electrical plug.
    {"lt", "Stake", {"Choice", "QObject"}, {"kniedij"}},
    {"et", "Stake", {"Choice", "QObject"}, {"needis"}},
    {"lv", "Stake", {"Choice", "QObject"}, {"fiksēšan"}},
    {"lt", "Plug or Slot", {"DrawingTools"}, {"kištuk", "lizd"}},
    {"et", "Plug or Slot", {"DrawingTools"}, {"pistik", "pesa"}},
    {"lv", "Passing (+)", {"DrawingTools"}, {"nodošan"}},
    {"lv", "Bevel Butt with Broad Root Face (Left Chamfer)", {"DrawingTools"}, {"sadurnošuve"}},
    {"lv", "Bead", {"mitcad"}, {"lodīt"}},
    {"da", "Square", {"Choice"}, {"kvadrat"}},
    {"da", "Bevel", {"Choice"}, {"faset"}},
    {"nl", "Bevel", {"Choice"}, {"afschuin"}},
    // Other names.
    {"nl", "Half-Blind Dovetail", {"Choice"}, {"zwanen", "half-blind"}},
    {"nl", "Sliding Dovetail", {"Choice"}, {"zwanen", "sliding"}},
    {"nl", "Coil", {"QObject"}, {"spoel"}},
    {"et", "Timeline", {"mitcad::MainWindow", "mitcad::TimelineWindow"}, {"aajajoon"}},
    {"et", "Glue Flap", {"QObject"}, {"klamber"}},
    {"et", "Member", {"QObject"}, {"liige"}},
    {"sv", "point", {"SelectionKind"}, {"poäng"}},
    {"sv", "%1 points", {"SelectionKind"}, {"poäng"}},
    {"da", "Facing", {"Choice"}, {"fræsning"}},
    // The glossary's design, body and library.
    {"sk", "This design", {"mitcad::MainWindow", "mitcad::BrowserController", "QObject"}, {"dizajn", "návrh"}},
    {"sk", "Measuring the draft", {"QObject"}, {"návrh"}},
    {"sk", "smallest draft", {"ModelMessage"}, {"návrh"}},
    {"lt", "This design", {"mitcad::MainWindow", "mitcad::BrowserController", "QObject"}, {"dizain"}},
    {"lv", "body kinds", {"ModelMessage"}, {"virsbūv"}},
    {"lv", "Selected bodies (%1)", {"QObject"}, {"virsbūv"}},
    {"et", "My library", {"mitcad::CamMachinesDialog", "mitcad::CamLibrariesDialog", "QObject"}, {"raamatukogu"}},
    // The texts that quote these names (the closing review's second round).
    {"lt", "Fillet: in the corner. Groove: a butt joint's V. Spot: nuggets on a lap. Stake: through the other",
     {"QObject"}, {"kniedij"}},
    {"et", "Fillet: in the corner. Groove: a butt joint's V. Spot: nuggets on a lap. Stake: through the other",
     {"QObject"}, {"needist"}},
    {"lv", "Fillet: in the corner. Groove: a butt joint's V. Spot: nuggets on a lap. Stake: through the other",
     {"QObject"}, {"fiksē"}},
    {"sv", "Add a setup on a router first: New Setup with a milling machine.", {"mitcad::MainWindow"}, {"ställ"}},
    {"sv", "Add a setup on a lathe first: New Setup with a lathe as its machine.", {"mitcad::MainWindow"}, {"ställ"}},
    {"sv", "The slicer or other program that opens the files, or Folder only", {"mitcad::MainWindow"}, {"skivare"}},
    {"lv", "Setup Sheet…", {"mitcad::BrowserController"}, {"uzstādīšan"}},
    {"lv", "Wrote the setup sheet to %1; it opens in your browser to print.", {"mitcad::MainWindow"}, {"uzstādīšan"}},
    {"lv", "The setup has no machine to add the tool to.", {"mitcad::MainWindow"}, {"uzstādīšan"}},
    {"lv", "The setup's fixtures: the vise, clamps or plate that hold the stock", {"mitcad::CamPlayerDock"}, {"uzstādīšan"}},
    {"lv", "The setup whose stock it holds: it is put under it and joins its Fixtures", {"mitcad::CamLibrariesDialog"},
     {"uzstādīšan"}},
    {"lv", "The bead stands out of the sketch's face, or is pressed into it", {"QObject"}, {"lodīt", "sejas"}},
    {"lv", "The inside radius of the bead's bends", {"QObject"}, {"lodīt"}},
    {"lt", "The desi&gn", {"mitcad::report::FeedbackDialog"}, {"dizain"}},
    {"sk", "The desi&gn", {"mitcad::report::FeedbackDialog"}, {"dizajn"}},
};

// Estonian: Record Macro and Save Macro are two commands with two names.
void macroTests() {
  const QTranslator* catalogue = CATALOGUE(QStringLiteral("et"));
  if (catalogue == nullptr) {
    return;
  }
  const QString record = catalogue->translate("mitcad::MainWindow", "Record Macro");
  const QString save = catalogue->translate("mitcad::MainWindow", "Save Macro");
  CHECK(!record.isEmpty() && record != QStringLiteral("Record Macro") && record != save,
        QStringLiteral("et: Record Macro (\"%1\") and Save Macro (\"%2\") have names of their own").arg(record, save));
}

} // namespace

int translationReviewNamesTests() {
  return checks.run([] {
    CHECK_NAMES(kNames, "is");
    macroTests();
  });
}

MITCAD_UNIT_TEST(translationReviewNamesTests);
