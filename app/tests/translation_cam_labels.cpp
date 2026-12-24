// SPDX-License-Identifier: MIT
// CAM labels read as what they are, and the texts that quote a label quote it
// as the label reads (mitcad#5364): in Turkish the Choice Free, the Step Down
// field, Grain and Post Process; in Latvian the setup of the Stock Material
// messages and the Setup Sheet; in Lithuanian the feminine Stock to Leave; in
// Danish one word for a CAM setup; in Vietnamese the gears, the grain and the
// setup (mitcad#5655).
#include "UnitTests.hpp"

#include <cstdio>
#include <iterator>

#include <QDir>
#include <QString>
#include <QTranslator>

namespace {

#ifdef MITCAD_TEST_TRANSLATIONS_DIR

int failures = 0;

void check(bool condition, const QString& what) {
  if (!condition) {
    std::fprintf(stderr, "translation_cam_labels.cpp: %s\n", what.toUtf8().constData());
    ++failures;
  }
}

// A label and the translation it reads as, word for word.
struct Label {
  const char* context;
  const char* source;
  const char* translation;
};

// A text that quotes a label: it holds the label as the label reads
// (compared in lower case) and none of the old words (lower case).
struct Quote {
  const char* context;
  const char* source;
  const char* label;
  const char* old[3]; // ends at a nullptr
};

struct Language {
  const char* code;
  const Label* labels;
  int labelCount;
  const Quote* quotes;
  int quoteCount;
};

const Label kTurkishLabels[] = {
    {"Choice", "Free", "Serbest"},
    {"mitcad::DomainDialog", "Free", "Serbest"},
    {"mitcad::MainWindow", "Step Down", "Paso derinliği"},
    {"NestParts", "Grain", "Lif yönü"},
    {"QObject", "Grain", "Lif yönü"},
    {"QObject", "Grain Direction", "Lif yönü"},
    {"mitcad::MainWindow", "Post Process", "Son işlem"},
    {"RibbonLabel", "Post Process", "Son işlem"},
    {"mitcad::MainWindow", "Post Process…", "Son işlem…"},
};

const Quote kTurkishQuotes[] = {
    {"QObject", "A closed loft takes no start or end condition: choose Free, or clear Closed.", "serbest", {"özgür"}},
    {"ModelMessage",
     "Plunge by Tool geometry needs the insert and holder of tool %1: give them in Machines and Tools (Edit Tool), or "
     "choose Free or Don't plunge.",
     "serbest",
     {"özgür"}},
    {"ModelMessage",
     "The tool cannot go down into the stock at the limit towards the face: choose Plunge Free, or a tool whose insert "
     "leaves room behind its nose.",
     "dalış: serbest",
     {"özgür"}},
    {"mitcad::MainWindow", "The most it goes down in one lap; empty: the Step Down", "paso derinliği", {"step down"}},
    {"ModelMessage", "The step down must be more than zero.", "paso derinliği", {"düşüş", "adım"}},
    {"ModelMessage", "The step down is deeper than the tool's flutes are long.", "paso derinliği", {"adım"}},
    {"ModelMessage", "Grain: along its height", "lif yönü", {"tohum"}},
    {"ModelMessage", "Set Grain Direction of", "lif yönü", {"tane", "tazelik"}},
    {"QObject", "The grain runs along a straight edge, axis or sketch line: pick one.", "lif yönü", {"tohum"}},
    {"mitcad::MainWindow", "Post Process was canceled.", "son işlem", {"süreci"}},
    {"mitcad::MainWindow", "The drill larger than the holes is meant (clearance holes): Post Process no longer warns of it",
     "son işlem",
     {"süreci"}},
};

const Label kLatvianLabels[] = {
    {"mitcad::MainWindow", "Setup Sheet", "Iestatījuma lapa"},
    {"mitcad::MainWindow", "New Setup", "Jauns iestatījums"},
};

const Quote kLatvianQuotes[] = {
    {"ModelMessage",
     " The setup has no Stock Material: the made tools get no speeds. Set it in Edit Setup, or right-click Stock Material "
     "› Make Default for your usual one.",
     "iestatījum",
     {"uzstādīšan"}},
    {"ModelMessage", " The setup has no Stock Material: the made tools' speeds are for %1, your default.", "iestatījum",
     {"uzstādīšan"}},
    {"ModelMessage", "The setup has no machine.", "iestatījum", {"uzstādīšan"}},
    {"mitcad::MainWindow", "Save Setup Sheet", "iestatījuma lapu", {"uzstādīšan"}},
};

const Label kLithuanianLabels[] = {
    {"mitcad::MainWindow", "Stock to Leave", "Paliekama užlaida"},
    {"mitcad::MainWindow", "Axial (floor) Stock to Leave", "Ašinė (dugno) paliekama užlaida"},
    {"mitcad::MainWindow", "Radial (wall) Stock to Leave", "Radialinė (sienelės) paliekama užlaida"},
};

const Quote kLithuanianQuotes[] = {
    {"mitcad::CamPlayerDock", "(the operations' Stock to Leave)", "paliekama užlaida", {"skirtumas"}},
    {"ModelMessage", "The Axial (floor) Stock to Leave must be zero or more.", "ašinė (dugno) paliekama užlaida",
     {"užlaidas", "lygus"}},
    {"ModelMessage",
     "A 2D Chamfer has no Bottom, Stepdown or Stock to Leave: its Chamfer Width and Chamfer Tip Offset set how deep it "
     "goes.",
     "paliekamos užlaidos",
     {"paliekamo užlaido"}},
    {"ModelMessage", "The stock to leave must be zero or more.", "paliekama užlaida", {"užlaidas", "lygus"}},
};

const Label kDanishLabels[] = {
    {"RibbonLabel", "New Setup", "Ny opspænd."},
    {"mitcad::MainWindow", "New Setup", "Ny opspænding"},
    {"mitcad::MainWindow", "Setup Sheet", "Opspændingsark"},
};

const Quote kDanishQuotes[] = {
    {"mitcad::MainWindow", "Add a setup first: New Setup.", "ny opspænding", {"opsætning"}},
    {"ModelMessage", "The setup has no machine.", "opspænding", {"opsætning"}},
    {"ModelMessage", "A setup uses the machine: choose another machine for it first.", "opspænding", {"opsætning"}},
};

// Vietnamese (mitcad#5655): the gears, the grain and the CAM words the
// contributed catalogues had in another sense.
const Label kVietnameseLabels[] = {
    {"Choice", "Spur", "Răng thẳng"},
    {"Choice", "Rack", "Thanh răng"},
    {"Choice", "Bevel Pair", "Cặp bánh răng côn"},
    {"Choice", "Stake", "Hàn xuyên"},
    {"Choice", "Close", "Khít"},
    {"Choice", "Bead", "Chỉ tròn"},
    {"DrawingTools", "Fillet", "Hàn góc"},
    {"mitcad", "Insert", "Mảnh dao"},
    {"QObject", "Panel", "Tấm"},
    {"QObject", "Grain Direction", "Hướng vân"},
    {"mitcad::MainWindow", "New Setup", "Thiết lập mới"},
    {"mitcad::MainWindow", "Setup Sheet", "Phiếu thiết lập"},
    {"mitcad::MainWindow", "Step Down", "Chiều sâu lớp cắt"},
    {"mitcad::MainWindow", "Stock to Leave", "Lượng dư để lại"},
    {"mitcad::MainWindow", "Post Process", "Hậu xử lý"},
    {"mitcad::MainWindow", "Settings", "Cài đặt"},
};

const Quote kVietnameseQuotes[] = {
    {"ModelMessage", "Grain: along its height", "vân", {"hạt"}},
    {"ModelMessage", "Bevel Mesh", "ăn khớp", {"lưới", "vát"}},
    {"ModelMessage", "Rack Joint", "thanh răng", {"xếp", "giá đỡ"}},
    {"ModelMessage", "Router Edge has nothing to cut", "phay cạnh", {"định tuyến", "router"}},
    {"ModelMessage", "Parting off needs a parting tool.", "cắt đứt", {"cắt rời", "dụng cụ"}},
    {"ModelMessage", "The setup is not on a lathe.", "thiết lập", {"cấu hình"}},
};

template <typename T>
constexpr int sizeOf(const T& array) {
  return static_cast<int>(std::size(array));
}

const Language kLanguages[] = {
    {"tr", kTurkishLabels, sizeOf(kTurkishLabels), kTurkishQuotes, sizeOf(kTurkishQuotes)},
    {"lv", kLatvianLabels, sizeOf(kLatvianLabels), kLatvianQuotes, sizeOf(kLatvianQuotes)},
    {"lt", kLithuanianLabels, sizeOf(kLithuanianLabels), kLithuanianQuotes, sizeOf(kLithuanianQuotes)},
    {"da", kDanishLabels, sizeOf(kDanishLabels), kDanishQuotes, sizeOf(kDanishQuotes)},
    {"vi", kVietnameseLabels, sizeOf(kVietnameseLabels), kVietnameseQuotes, sizeOf(kVietnameseQuotes)},
};

void languageTests(const Language& language) {
  const QString code = QString::fromLatin1(language.code);
  const QDir folder(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR));
  QTranslator catalogue;
  const bool loaded = catalogue.load(folder.filePath(QStringLiteral("mitcad_%1.qm").arg(code)));
  check(loaded, QStringLiteral("%1: the catalogue loads").arg(code));
  if (!loaded) {
    return;
  }
  for (int i = 0; i < language.labelCount; ++i) {
    const Label& label = language.labels[i];
    const QString translation = catalogue.translate(label.context, label.source);
    check(translation == QString::fromUtf8(label.translation),
          QStringLiteral("%1: the label \"%2\" (%3) reads \"%4\", not \"%5\"")
              .arg(code, QString::fromUtf8(label.source), QString::fromLatin1(label.context),
                   QString::fromUtf8(label.translation), translation));
  }
  for (int i = 0; i < language.quoteCount; ++i) {
    const Quote& quote = language.quotes[i];
    const QString source = QString::fromUtf8(quote.source);
    const QString translation = catalogue.translate(quote.context, quote.source);
    check(!translation.isEmpty() && translation != source,
          QStringLiteral("%1: \"%2\" is translated").arg(code, source));
    const QString lower = translation.toLower();
    check(lower.contains(QString::fromUtf8(quote.label)),
          QStringLiteral("%1: \"%2\" quotes the label as \"%3\" (\"%4\")")
              .arg(code, source, QString::fromUtf8(quote.label), translation));
    for (const char* const* old = quote.old; *old != nullptr; ++old) {
      check(!lower.contains(QString::fromUtf8(*old)),
            QStringLiteral("%1: \"%2\" has no \"%3\" left (\"%4\")").arg(code, source, QString::fromUtf8(*old), translation));
    }
  }
}

#endif

} // namespace

int translationCamLabelsTests() {
#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  failures = 0;
  for (const Language& language : kLanguages) {
    languageTests(language);
  }
  return failures;
#else
  std::fprintf(stderr, "translation_cam_labels.cpp: note: the build has no catalogues; nothing to check\n");
  return 0;
#endif
}

MITCAD_UNIT_TEST(translationCamLabelsTests);
