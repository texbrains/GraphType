#pragma once

#include <QApplication>
#include <QCommandLineParser>
#include <QLibraryInfo>
#include <QLocale>
#include <QSettings>
#include <QTranslator>

class Translations {
public:
    explicit Translations(QApplication &app) {
        app.setOrganizationName("texbrains");
        QCommandLineParser parser;
        parser.addHelpOption();
        parser.addOption({"language", "Use en or zh_CN for this session.", "locale"});
        parser.process(app);
        auto language = parser.isSet("language") ? parser.value("language")
                                                 : QSettings().value("language", "en").toString();
        if (language != "en" && language != "zh_CN")
            parser.showHelp(2);

        QLocale::setDefault(QLocale(language));
        qputenv("GRAPHTYPE_LANGUAGE", language.toUtf8());
        if (language == "en")
            return;

        if (qt.load("qtbase_" + language, QLibraryInfo::path(QLibraryInfo::TranslationsPath)))
            app.installTranslator(&qt);
        if (!studio.load(":/i18n/graphtype_" + language + ".qm"))
            qFatal("Cannot load the GraphType translation for %s", qPrintable(language));
        app.installTranslator(&studio);
    }

private:
    QTranslator qt;
    QTranslator studio;
};
