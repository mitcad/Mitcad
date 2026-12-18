// SPDX-License-Identifier: MIT
// The Slovak catalogue names the CAM stock polotovar, the raw material a job
// cuts, not a magazine (zásobník), a supply (zásoba) or a warehouse (sklad),
// and a mill and its cutters frézka and fréza, not a grain mill or a kitchen
// mincer (mlyn, mlynček) (mitcad#5187). The Stock Detail menu's Fine is a
// detail, not "all right".
#include "UnitTests.hpp"

#include <cstdio>

#include <QDir>
#include <QString>
#include <QTranslator>

namespace {

#ifdef MITCAD_TEST_TRANSLATIONS_DIR

int failures = 0;

void check(bool condition, const QString& what) {
  if (!condition) {
    std::fprintf(stderr, "translation_cam_stock_sk.cpp: %s\n", what.toUtf8().constData());
    ++failures;
  }
}

// A text, its context and the word (lower case) it must contain.
struct Text {
  const char* context;
  const char* source;
  const char* word;
};

const Text kTexts[] = {
    // The stock: polotovar in every declined form.
    {"NestParts", "The stock sheet's width, along X", "polotovar"},
    {"NestParts", "The stock sheet's height, along Y", "polotovar"},
    {"NestParts", "Stock sheets of the job's thickness:", "polotovar"},
    {"NestParts", "&Add Stock Size", "polotovar"},
    {"NestParts", "The room between the parts and the stock's edges", "polotovar"},
    {"NestParts", "The stock's thickness; parts of another thickness are listed and not nested", "polotovar"},
    {"QObject", "Pieces (mm, in cutting order; | between stock pieces)", "polotovar"},
    {"mitcad", "All three or none: the speeds of a setup without a Stock Material, or of one this tool has no row for.",
     "polotovar"},
    {"mitcad", "The bar's diameter: it must fit the stock's bore", "polotovar"},
    {"mitcad", "Give each stock material's spindle speed, feed and plunge feed as numbers.", "polotovar"},
    {"mitcad::CamPlayerDock",
     "Play stops where a problem begins: a gouge, a rapid into the stock, a limit or a holder hit", "polotovar"},
    {"mitcad::CamPlayerDock", "Stock Detail", "polotovar"},
    {"mitcad::CamPlayerDock", "point at the stock", "polotovar"},
    {"mitcad::CamPlayerDock", "stock", "polotovar"},
    {"mitcad::CamSimulateDialog", "Shows the stock as cut so far", "polotovar"},
    {"mitcad::MainWindow", "%1 cuts out to the stock bottom at %2.", "polotovar"},
    {"mitcad::MainWindow", "%1 keeps using the stock bottom at %2.", "polotovar"},
    {"mitcad::MainWindow", "Pick the body the stock is.", "polotovar"},
    {"mitcad::MainWindow", "Auto: the stock's top", "polotovar"},
    {"mitcad::MainWindow", "Auto: the stock's bottom, to cut the outline out", "polotovar"},
    {"mitcad::MainWindow", "Auto: the stock's bottom, as this saved operation keeps it", "polotovar"},
    {"mitcad::MainWindow", "Auto: the stock's bottom", "polotovar"},
    {"mitcad::MainWindow", "Stock added on the four sides of the bodies; on a lathe, on the radius", "polotovar"},
    {"mitcad::MainWindow", "Stock added above the bodies; on a lathe, in front of the part's face", "polotovar"},
    {"mitcad::MainWindow", "Stock added below the bodies; on a lathe, behind the part towards the chuck", "polotovar"},
    {"mitcad::MainWindow", "The stock bar's diameter, in place of the side margin", "polotovar"},
    {"mitcad::MainWindow", "The stock bar's length from its face towards the chuck, in place of the bottom margin",
     "polotovar"},
    {"mitcad::MainWindow", "A body of the design that is the stock", "polotovar"},
    {"mitcad::MainWindow", "What the stock is made of: the operations take their tool's speeds for it", "polotovar"},
    {"mitcad::MainWindow", "The diameter of the stock's hole: a tube or a drilled hole", "polotovar"},
    {"mitcad::MainWindow", "How far above the stock the tool travels and changes", "polotovar"},
    {"mitcad::MainWindow", "The program starts by probing the work zero on the stock", "polotovar"},
    {"mitcad::MainWindow", "Planar faces or sketch profiles to face; none: the stock's top", "polotovar"},
    {"mitcad::MainWindow",
     "Faces or sketch profiles the tool's center stays within, seen from above; none: the stock", "polotovar"},
    {"mitcad::MainWindow",
     "Clears the area out to the stock round bosses and into open pockets, from outside the stock", "polotovar"},
    {"mitcad::MainWindow",
     "How an open side runs out past the stock: along the walls, to the nearest side, or square to it", "polotovar"},
    {"mitcad::MainWindow", "How much farther outside the stock the tool comes down and the cuts start", "polotovar"},
    {"mitcad::MainWindow",
     "Where the cut starts, in the work's Z (a diameter on the diameter); empty: the stock's top", "polotovar"},
    {"mitcad::MainWindow", "On a mill, Auto uses the picked floor or the stock bottom for an outside cutout",
     "polotovar"},
    {"mitcad::MainWindow", "This saved operation uses the stock bottom while Bottom is empty.", "polotovar"},
    {"mitcad::MainWindow", "Leaves bridges that hold the part in the stock", "polotovar"},
    {"mitcad::MainWindow",
     "MitCad CAM is highly experimental: treat the machine code with caution. Check every toolpath in a simulator, "
     "then run it first without stock, at a low feed, with a hand on the emergency stop, before cutting.",
     "polotovar"},
    {"mitcad::MainWindow", "Simulate again to see the stock in the new detail.", "polotovar"},
    {"mitcad::MainWindow", "point at the stock", "polotovar"},
    {"mitcad::MainWindow",
     "The tolerance is finer than the stock's detail can show: choose Display ▸ Stock Detail ▸ Fine and Simulate "
     "again.",
     "polotovar"},
    {"mitcad::MainWindow", "How far from the stock the tool starts and comes back", "polotovar"},
    {"mitcad::MainWindow", "%1: give a distance more than zero, or leave it empty for the stock's size plus 10 mm.",
     "polotovar"},
    {"mitcad::MainWindow", "From one copy to the next; empty: the stock's size along it plus 10 mm", "polotovar"},
    {"mitcad::OptionChooser", "Stock length:", "polotovar"},
    {"mitcad::build::BuildListsDialog", "What each saw cut takes from the stock, for the stock pieces needed",
     "polotovar"},
    // Stock to Leave: the allowance, not a warehouse to abandon.
    {"mitcad::MainWindow", "Stock to Leave along Z", "prídavok"},
    {"mitcad::MainWindow", "Compared with the part, Leftover Stock %1 ± %2:", "prídavok"},
    // The mill: the machine and its cutters.
    {"mitcad::MainWindow", "On a mill, Auto needs a blind hole with a clear depth", "frézk"},
    {"mitcad", "The cutting diameter; a tapered mill's at the top of its flutes", "fréz"},
    {"mitcad::CamMachinesDialog", "Tapered mill", "fréz"},
    {"mitcad::CamMachinesDialog", "Slot mill", "fréz"},
    {"mitcad::CamMachinesDialog", "Dovetail mill", "fréz"},
    {"mitcad::CamMachinesDialog", "Lollipop mill", "fréz"},
    {"mitcad::CamMachinesDialog", "Thread mill", "fréz"},
};

// The words of the other senses (lower case).
const char* const kWrong[] = {"zásob", "sklad", "mlyn", "príspev"};

bool load(QTranslator& translator) {
  const QDir folder(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR));
  const bool loaded = translator.load(folder.filePath(QStringLiteral("mitcad_sk.qm")));
  check(loaded, QStringLiteral("sk: the catalogue loads"));
  return loaded;
}

void textTests(const QTranslator& catalogue) {
  for (const Text& text : kTexts) {
    const QString source = QString::fromUtf8(text.source);
    const QString shown = catalogue.translate(text.context, text.source);
    check(!shown.isEmpty() && shown != source,
          QStringLiteral("sk: \"%1\" is translated in %2").arg(source, QString::fromLatin1(text.context)));
    const QString lower = shown.toLower();
    check(lower.contains(QString::fromUtf8(text.word)),
          QStringLiteral("sk: \"%1\" names it %2 (\"%3\")").arg(source, QString::fromUtf8(text.word), shown));
    for (const char* wrong : kWrong) {
      check(!lower.contains(QString::fromUtf8(wrong)),
            QStringLiteral("sk: \"%1\" says what it is, not \"%2\"").arg(source, shown));
    }
  }
}

// The Stock Detail menu: Coarse, Normal and Fine as degrees of detail, and
// the advice that names them reads the menu's own words.
void detailTests(const QTranslator& catalogue) {
  const QString fine = catalogue.translate("mitcad::CamPlayerDock", "Fine");
  check(!fine.isEmpty() && fine != QStringLiteral("Fine") && !fine.toLower().contains(QStringLiteral("dobre")),
        QStringLiteral("sk: the Stock Detail menu's Fine is a degree of detail (\"%1\")").arg(fine));
  const QString display = catalogue.translate("mitcad::CamPlayerDock", "Display");
  const QString detail = catalogue.translate("mitcad::CamPlayerDock", "Stock Detail");
  const QString advice = catalogue.translate(
      "mitcad::MainWindow",
      "The tolerance is finer than the stock's detail can show: choose Display ▸ Stock Detail ▸ Fine and Simulate "
      "again.");
  const QString path = QStringLiteral("%1 ▸ %2 ▸ %3").arg(display, detail, fine);
  check(advice.contains(path), QStringLiteral("sk: the advice names the menu as it reads (\"%1\" in \"%2\")")
                                   .arg(path, advice));
}

#endif

} // namespace

int translationCamStockSkTests() {
#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  failures = 0;
  QTranslator catalogue;
  if (load(catalogue)) {
    textTests(catalogue);
    detailTests(catalogue);
  }
  return failures;
#else
  std::fprintf(stderr, "translation_cam_stock_sk.cpp: note: the build has no catalogues; nothing to check\n");
  return 0;
#endif
}

MITCAD_UNIT_TEST(translationCamStockSkTests);
