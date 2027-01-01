#include "studio.h"

#include "file_association.h"
#include "diagnostics.h"
#include "theme.h"
#include "translations.h"
#include "window_placement.h"

#include <QFileInfo>
#include <QFileOpenEvent>
#include <QMessageBox>
#include <QProcess>
#include <QUrl>
#include <utility>

class Application final : public QApplication {
public:
    using QApplication::QApplication;
    Studio *window = nullptr;
    QStringList pendingFiles;

    bool event(QEvent *event) override {
        if (event->type() == QEvent::FileOpen) {
            const auto *open = static_cast<QFileOpenEvent *>(event);
            const auto filename = !open->file().isEmpty() ? open->file() : open->url().toLocalFile();
            if (!filename.isEmpty()) {
                const auto path = QFileInfo(filename).absoluteFilePath();
                if (window)
                    emit window->openInNewWindowRequested(path);
                else if (!pendingFiles.contains(path))
                    pendingFiles.append(path);
                return true;
            }
        }
        return QApplication::event(event);
    }
};

int main(int argc, char **argv) {
    Application app(argc, argv);
    configureApplication(app);
    Translations translations(app);
    if (translations.registerAssociation) {
        const auto result = FileAssociation::registerCurrentApp();
        if (!result.ok)
            qWarning("GraphType file association registration failed: %s", qPrintable(result.detail));
        return result.ok ? 0 : 1;
    }
    Diagnostics::start(Diagnostics::directory());
    struct LogLifetime {
        ~LogLifetime() { Diagnostics::event("app.exit"); Diagnostics::stop(); }
    } logs;
    Diagnostics::event("app.start");
    QSettings settings;
    Studio studio;
    QObject::connect(&studio, &Studio::openInNewWindowRequested, &studio, [&studio](const QString &filename) {
        const auto path = QFileInfo(filename).absoluteFilePath();
        if (!QProcess::startDetached(QCoreApplication::applicationFilePath(), {path}))
            QMessageBox::warning(&studio, "GraphType", Studio::tr("Could not open the drawing in a new window."));
    });
    app.window = &studio;
    auto filename = translations.filename.isEmpty() ? QString() : QFileInfo(translations.filename).absoluteFilePath();
    if (filename.isEmpty() && !app.pendingFiles.isEmpty())
        filename = app.pendingFiles.takeFirst();
    studio.start(Autosave::defaultDirectory(), filename);
    WindowPlacement::show(studio, settings);
    for (const auto &path : std::as_const(app.pendingFiles))
        if (path != filename)
            emit studio.openInNewWindowRequested(path);
    app.pendingFiles.clear();
    QObject::connect(&app, &QApplication::aboutToQuit, &studio, [&] {
        WindowPlacement::save(studio, settings);
    });
    const int result = app.exec();
    app.window = nullptr;
    return result;
}
