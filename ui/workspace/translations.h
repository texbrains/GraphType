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
        parser.addOption({"register-file-association", "Register .gtype association for the current user (Windows)."});
        parser.addOption({"language", "Use en or zh_CN for this session.", "locale"});
        parser.addPositionalArgument("drawing", "Open a GraphType drawing.", "[drawing.gtype]");
        parser.process(app);
        if (parser.positionalArguments().size() > 1)
            parser.showHelp(2);
        filename = parser.positionalArguments().value(0);
        registerAssociation = parser.isSet("register-file-association");
        if (registerAssociation && !filename.isEmpty())
            parser.showHelp(2);
        auto language = parser.isSet("language") ? parser.value("language")
                                                 : QSettings().value("language", "en").toString();
        if (language != "en" && language != "zh_CN")
            parser.showHelp(2);

        active = this;
        if (!studio.load(":/i18n/graphtype_zh_CN.qm"))
            qFatal("Cannot load the GraphType Chinese translation");
        (void)qt.load("qtbase_zh_CN", QLibraryInfo::path(QLibraryInfo::TranslationsPath));
        switchTo(language);
    }

    ~Translations() {
        if (active == this)
            active = nullptr;
        qApp->removeTranslator(&studio);
        qApp->removeTranslator(&qt);
    }

    static bool switchTo(const QString &language) {
        if (!active || (language != "en" && language != "zh_CN"))
            return false;
        QLocale::setDefault(QLocale(language));
        qputenv("GRAPHTYPE_LANGUAGE", language.toUtf8());
        if (language == "en") {
            qApp->removeTranslator(&active->studio);
            qApp->removeTranslator(&active->qt);
        } else {
            if (!active->qt.isEmpty())
                qApp->installTranslator(&active->qt);
            qApp->installTranslator(&active->studio);
        }
        return true;
    }

    QString filename;
    bool registerAssociation = false;

private:
    inline static Translations *active = nullptr;
    QTranslator qt;
    QTranslator studio;
};
