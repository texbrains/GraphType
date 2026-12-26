#include "studio.h"

#include "theme.h"
#include "translations.h"

int main(int argc, char **argv) {
    QApplication app(argc, argv);
    configureApplication(app);
    Translations translations(app);
    Studio studio;
    studio.show();
    return app.exec();
}
