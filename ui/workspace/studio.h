#pragma once

#include "session.h"
#include "recovery.h"
#include "document_io.h"
#include "feedback.h"
#include <QAction>
#include <QJsonArray>
#include <QMap>
#include <QRectF>
#include <QWidget>
#include <optional>

class Canvas;
class Inspector;
class QLabel;
class QMenu;
class QPushButton;
class SourceEditor;
class QAbstractButton;
class QDragEnterEvent;
class QDragMoveEvent;
class QDropEvent;
class QScrollArea;
class QToolButton;
class QResizeEvent;

class Studio final : public QWidget {
    Q_OBJECT

public:
    using Completion = Session::Completion;

    explicit Studio(std::unique_ptr<Engine> engine = makeEngine());
    void start(const QString &recoveryDirectory, const QString &filename = {});
    bool idle() const { return session.idle(); }
    void openFile(const QString &filename, Completion done = {});
    void saveFile(const QString &filename, Completion done = {});
    void appendFile(const QString &filename, Completion done = {});
    void exportFile(const QString &filename, const QString &format, Completion done = {});
    void exportRegionFile(const QString &filename, const QString &format,
                          const QRectF &region, double width = 0., Completion done = {});

signals:
    void previewApplied(double x, double y);
    void openInNewWindowRequested(const QString &filename);

private:
    void closeEvent(QCloseEvent *event) override;
    void resizeEvent(QResizeEvent *event) override;
    void updateCompactLayout();
    void dragEnterEvent(QDragEnterEvent *event) override;
    void dragMoveEvent(QDragMoveEvent *event) override;
    void dropEvent(QDropEvent *event) override;
    bool handleFileDrag(QEvent *event);
    void dropFiles(const QStringList &filenames);
    bool eventFilter(QObject *watched, QEvent *event) override;
    using Step = Session::Step;
    void updateSchedule();
    void saveSnapshot();
    void showRecovery(bool startup);
    void recover(RecoveryCopy copy, const QJsonObject &contents);
    static QString readObject(const QString &filename, QJsonObject &result,
                              qint64 limit = DocumentIo::maxNativeBytes, DocumentIo::Stamp *stamp = nullptr);
    enum class SaveIntent { Save, SaveAs, ConfirmedCopy };
    static QString saveCode(SaveIntent intent);
    bool validDestination(const QString &filename, SaveIntent intent);
    bool pending() const;
    void apply();
    void updateControls();
    void createCommands();
    void updateCommands();
    void createSelectionCommands();
    void updateSelectionCommands(bool ready);
    QStringList selectionModes() const;
    void runSelectionCommand(const QString &mode);
    void parameterConstruction(const QString &mode, qint64 id);
    void cleanupHelpers();
    void retranslateCommands();
    static void bindButton(QAbstractButton *button, QAction *command);
    enum class DependencyAction { Inspect, Delete };
    void checkDependencies(DependencyAction action);
    void showDependents(const QString &name, const QStringList &dependents, const QStringList &inputs);
    void confirmDeletion(const QString &name, const QStringList &dependents, const QStringList &locked, const QStringList &helpers, Step step);
    void confirmMultiDeletion(const QStringList &selection, const QStringList &dependents, const QStringList &locked, const QStringList &helpers, Step step);
    void copySelection();
    void pasteSelection();
    bool canPasteSelection() const;
    void showContextMenu(qint64 id, QPoint globalPosition);
    void showShortcuts();
    void showPalette();
    void showExamples();
    void openExample(const QString &id);
    void addAnnotation(const QJsonObject &node, bool formula);
    void annotationInput(const QJsonObject &node,bool formula,const QString &initial,const QString &reason);
    void showStatus(const QString &message, bool problem = false);
    void showNotice(const QString &message, bool problem = false, const QString &code = {});
    void showSuccess(const QString &message, const QString &code, const QString &file = {});
    void showDiagnostics();
    void applyDiagnostics(const QJsonObject &reply, bool replaced = false);
    void reportRejection(const QString &op, const QString &message, int line, bool preview,
                         quint64 request, qint64 revision);
    void updateDocument(const QJsonObject &reply, Session::Change change);
    QWidget *createHeader();
    QWidget *createTools();
    QWidget *createSnapControl();
    void addObject(const QString &prefix, const QString &expression);
    void addDrawing(const QString &mode, const QJsonArray &points, const QJsonArray &arities, int branch);
    void submitDrawing(QJsonObject command,std::function<void(bool,const QString&)> result={});
    void showMathDialog();
    void previewCurve(const QJsonObject &command, QLabel *target);

    void confirmClose(Step step, Completion done);
    void newDrawing(const QString &contents = {});
    void loadDrawing(const QString &filename, Step step);
    void open();
    void appendDrawing(const QString &filename, Step step);
    void chooseAppendDrawing();
    void registerFileAssociation();
    void save(bool copy);
    QString savePath(bool copy);
    void storeDrawing(const QString &filename, SaveIntent intent, Step step, Completion done, bool interactive = false);
    std::shared_ptr<DocumentIo::NativeWrite> prepareNativeWrite(const QString &filename, SaveIntent intent, bool interactive);
    bool commitNativeWrite(DocumentIo::NativeWrite &transaction, SaveIntent intent, const QByteArray &bytes,
                           DocumentIo::Stamp *written = nullptr);
    void showPublicationBlock();
    void exportDrawing();
    void editPublicationScale();
    void editMathFont();
    void storeExportFile(const QString &filename, const QString &format,
                         const QJsonObject &options, Completion done);
    void printDrawing();

    Session session;
    const QJsonObject &document = session.document();
    std::unique_ptr<Autosave> autosave;
    std::optional<QString> recoveredFrom;
    QLabel *recoveryStatus;
    QPushButton *retryEngine;
    QPushButton *saveSnapshotButton;
    int pasteCount = 0;
    bool closing = false;
    bool closePending = false;
    QJsonArray diagnostics;
    QString publicationError;
    bool canUndo = false;
    bool canRedo = false;
    QJsonObject saved;
    QString path;
    std::optional<DocumentIo::Stamp> diskStamp;
    Canvas *canvas;
    Inspector *panel;
    SourceEditor *source;
    QLabel *title;
    QLabel *notice;
    QLabel *summary;
    Feedback *feedback = nullptr;
    QScrollArea *toolRail = nullptr;
    QList<QToolButton *> railButtons;
    QToolButton *snapControl = nullptr;
    QToolButton *paperControl = nullptr;
    QPushButton *fitControl = nullptr;
    bool compactRail = false;
    bool compactFooter = false;
    struct Commands {
        QAction *newFile, *open, *appendDrawing, *fileAssociation, *save, *saveAs, *exportDrawing, *print, *recover, *publicationScale, *mathFont;
        QAction *undo, *redo, *sidebar, *fit, *shortcuts, *restart, *openLogs, *exportLogs, *diagnosticCenter;
        QAction *palette, *examples, *math, *zoomIn, *zoomOut, *resetView, *resetLabel, *fitView, *paperPreview;
        QAction *rename, *color, *style, *addMeasurement, *locate, *apply, *restore;
        QAction *visibility, *pointLabel, *lock, *dependents, *deleteObject;
        QAction *copy, *paste, *selectAll;
        QAction *select, *cancel;
        QList<QAction *> tools, arrangements;
        QMap<QString,QAction*> selected;
        QAction *cleanupHelpers=nullptr;
        QMenu *constructions, *marks, *arrangeMenu;
    } commands;
};
