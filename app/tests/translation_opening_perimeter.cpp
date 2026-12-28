// SPDX-License-Identifier: MIT
// Check Geometry's "%1 round" is the length around a closed opening
// (mitcad#7057, mitcad/Mitcad#1995): every catalogue names it with its word
// for a perimeter, not a diameter (Vietnamese had "Ø60 mm" for a 20 x 10 mm
// opening), a hub, a wheel or a round. In Vietnamese, the reported case: the
// open box's row in the result, the bearing's Flange (a rim) apart from the
// sheet-metal command Flange (a bent edge), and the texts that stated
// another limit or named another thing. A pulley's flanges are rims in
// Vietnamese too, and no catalogue's example for the library's search is a
// word the search does not find (mitcad#7058).
#include "TranslationCatalogues.hpp"
#include "UnitTests.hpp"
#include "commands/CheckGeometry.hpp"

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QRegularExpression>
#include <QString>
#include <QStringList>
#include <QTranslator>

namespace {

mitcad::tests::CatalogueChecks checks("translation_opening_perimeter.cpp");

// Each language's word for the length around something, in lower case.
// Finnish is not listed: its text is kept in its catalogue alone, and the
// checks for all languages read it.
struct Perimeter {
  const char* code;
  const char* word;
};

const Perimeter kPerimeter[] = {
    {"bg", "обиколка"},  {"cs", "obvod"},      {"da", "omkreds"},   {"de", "umfang"},    {"el", "περίμετρος"},
    {"es", "perímetro"}, {"et", "perimeeter"}, {"fr", "de tour"},   {"ga", "imlíne"},
    {"hr", "opseg"},     {"hu", "kerület"},    {"it", "perimetro"}, {"ja", "周長"},      {"ko", "둘레"},
    {"lt", "perimetras"}, {"lv", "perimetrs"}, {"mt", "perimetru"}, {"nl", "omtrek"},    {"pl", "obwód"},
    {"pt_BR", "perímetro"}, {"pt_PT", "perímetro"}, {"ro", "perimetru"}, {"sk", "obvod"}, {"sl", "obseg"},
    {"sv", "omkrets"},   {"tr", "çevre"},      {"uk", "периметр"},  {"vi", "chu vi"},    {"zh_CN", "周长"},
};

void perimeterTests(const QString& code, const QTranslator& translator) {
  const QString shown = translator.translate("QObject", "%1 round");
  CHECK(shown.contains(QStringLiteral("%1")) && shown != QStringLiteral("%1 round"),
        QStringLiteral("%1: a closed opening's measure is translated, not \"%2\"").arg(code, shown));
  CHECK(!shown.contains(QChar(0x00D8)) && !shown.contains(QChar(0x2300)),
        QStringLiteral("%1: a closed opening's measure is no diameter (\"%2\")").arg(code, shown));
  for (const Perimeter& perimeter : kPerimeter) {
    if (code == QLatin1String(perimeter.code)) {
      CHECK(shown.toLower().contains(QString::fromUtf8(perimeter.word)),
            QStringLiteral("%1: a closed opening's measure is its perimeter, not \"%2\"").arg(code, shown));
    }
  }
}

// The library's search reads the components' own texts, English in the
// shipped libraries: beside the number and the size, the example holds no
// word but the English washer (mitcad#7058).
void libraryExampleTests(const QString& code, const QTranslator& translator) {
  static const QRegularExpression example(
      QStringLiteral("4762\\s*[,\\x{3001}\\x{FF0C}]\\s*(washer\\s*[,\\x{3001}\\x{FF0C}]\\s*)?M5"));
  const QString shown =
      translator.translate("mitcad::LibraryBrowser", "Search: name, standard, size, tag (e.g. 4762, washer, M5)");
  CHECK(example.match(shown).hasMatch(),
        QStringLiteral("%1: the library search's example is one it finds, not \"%2\"").arg(code, shown));
}

// The reported open box, 20 x 10 x 5 mm without its top, as the query
// answers it: a surface body with one closed opening, 60 mm around.
void vietnameseRowTests() {
  const QJsonObject opening{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                            {QStringLiteral("name"), QStringLiteral("Body1")},
                            {QStringLiteral("kind"), QStringLiteral("opening")},
                            {QStringLiteral("severity"), QStringLiteral("opening")},
                            {QStringLiteral("value"), 60.0},
                            {QStringLiteral("closed"), true}};
  const QJsonObject body{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                         {QStringLiteral("name"), QStringLiteral("Body1")},
                         {QStringLiteral("kind"), QStringLiteral("surface")},
                         {QStringLiteral("valid"), true}};
  QJsonArray bodies;
  bodies.append(body);
  QJsonArray findings;
  findings.append(opening);
  const QJsonObject answer{{QStringLiteral("bodies"), bodies}, {QStringLiteral("findings"), findings}};
  mitcad::Inspection result;
  mitcad::checkGeometryRows(answer, QStringLiteral("mm"), result);
  const bool one = result.groups.size() == 1 && result.groups[0].values.size() == 1;
  CHECK(one, QStringLiteral("vi: the open box has one opening's row"));
  if (one) {
    const auto& row = result.groups[0].values[0];
    CHECK(row.name == QStringLiteral("Ranh giới mở 1"),
          QStringLiteral("vi: the opening's row is Ranh giới mở 1, not \"%1\"").arg(row.name));
    CHECK(row.value == QStringLiteral("Chu vi 60 mm"),
          QStringLiteral("vi: the opening measures Chu vi 60 mm, not \"%1\"").arg(row.value));
  }
}

struct Text {
  const char* context;
  const char* source;
  const char* disambiguation;
  const char* shown;
};

const Text kVietnamese[] = {
    {"QObject", "%1 long, not closed", nullptr, "dài %1, không khép kín"},
    {"ModelMessage", "the chamfer of %1 mm must be smaller than the races' walls and half the width (%2 mm)", nullptr,
     "kích thước vát mép %1 mm phải nhỏ hơn %2 mm (giới hạn tính theo chiều dày vòng mỏng nhất và nửa chiều rộng ổ "
     "lăn, lấy giá trị nhỏ hơn)"},
    {"QObject", "A DIN 6885 keyway in the bore, sized for its diameter", nullptr,
     "Rãnh then theo DIN 6885 trong lỗ, kích thước chọn theo đường kính lỗ"},
    {"QObject", "Flange", "bearing", "Vành bích"},
    {"QObject", "Flange", nullptr, "Mép gấp"},
    {"QObject", "A flange round the outer race at the face on the plane", nullptr,
     "Vành bích bao quanh vòng ngoài, ở phía tiếp giáp với mặt phẳng đặt ổ"},
    {"QObject", "The flange's outside diameter, larger than the bearing's outside", nullptr,
     "Đường kính ngoài của vành bích, lớn hơn đường kính ngoài của ổ lăn"},
    {"QObject", "How thick the flange is along the axis, less than the width", nullptr,
     "Chiều dày vành bích theo phương trục, nhỏ hơn chiều rộng ổ lăn"},
    {"ModelMessage", "the flange must be larger than the outside diameter (%1 mm), got %2", nullptr,
     "đường kính vành bích phải lớn hơn đường kính ngoài của ổ lăn (%1 mm), giá trị đã nhập là %2"},
    {"ModelMessage", "the flange must be thinner than the bearing's width (%1 mm), got %2", nullptr,
     "chiều dày vành bích phải nhỏ hơn chiều rộng ổ lăn (%1 mm), giá trị đã nhập là %2"},
    {"QObject", "Places rails, carriages, bearings and motor plates", nullptr,
     "Đặt ray dẫn hướng, con trượt, ổ trục và tấm gá động cơ"},
    {"QObject", "Linear Component", nullptr, "Thành phần chuyển động tuyến tính"},
    {"QObject", "Flanges", nullptr, "Vành bích"},
    {"ModelMessage", "the flanges must be larger than the %1's outside diameter (%2 mm), got %3", nullptr,
     "đường kính vành bích phải lớn hơn đường kính ngoài của %1 (%2 mm), giá trị đã nhập là %3"},
    {"QObject", "Flanges that keep the belt on: none, one on the side away from the hub, or both", nullptr,
     "Vành bích giữ đai: không có, một cái ở phía xa moay-ơ, hoặc cả hai"},
    {"QObject", "The flanges' diameter; empty: the outside diameter plus the grooves' depth and 1 mm all round", nullptr,
     "Đường kính của vành bích; rỗng: đường kính ngoài cộng với chiều sâu của rãnh và 1 mm xung quanh"},
    {"QObject", "How thick each flange is along the axis", nullptr, "Chiều dày của mỗi vành bích dọc theo trục"},
    // No Vietnamese word as an example: the library's search reads the
    // components' own names and tags, which are English.
    {"mitcad::LibraryBrowser", "Search: name, standard, size, tag (e.g. 4762, washer, M5)", nullptr,
     "Tìm theo tên, tiêu chuẩn, kích thước hoặc thẻ (ví dụ 4762, M5)"},
};

void vietnameseTextTests(const QTranslator& translator) {
  for (const Text& text : kVietnamese) {
    const QString shown = translator.translate(text.context, text.source, text.disambiguation);
    CHECK(shown == QString::fromUtf8(text.shown),
          QStringLiteral("vi: \"%1\" reads \"%2\", not \"%3\"")
              .arg(QString::fromUtf8(text.source), QString::fromUtf8(text.shown), shown));
  }
}

} // namespace

int translationOpeningPerimeterTests() {
  return checks.run([] {
    const QStringList codes = mitcad::tests::languageCodes();
    CHECK(codes.contains(QStringLiteral("vi")), QStringLiteral("languages.txt lists the languages, Vietnamese too"));
    for (const QString& code : codes) {
      if (const QTranslator* translator = CATALOGUE(code)) {
        perimeterTests(code, *translator);
        libraryExampleTests(code, *translator);
      }
    }
    if (const QTranslator* latvian = CATALOGUE(QStringLiteral("lv"))) {
      const QString length = latvian->translate("QObject", "%1 long");
      CHECK(length == QStringLiteral("%1 garš"),
            QStringLiteral("lv: a small edge's length is translated, not \"%1\"").arg(length));
    }
    if (QTranslator* vietnamese = CATALOGUE(QStringLiteral("vi"))) {
      vietnameseTextTests(*vietnamese);
      QCoreApplication::installTranslator(vietnamese);
      vietnameseRowTests();
      QCoreApplication::removeTranslator(vietnamese);
    }
  });
}

MITCAD_UNIT_TEST(translationOpeningPerimeterTests);
