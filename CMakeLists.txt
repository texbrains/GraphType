cmake_minimum_required(VERSION 3.24)
project(GraphType LANGUAGES CXX)

find_package(Qt6 6.12...<6.13 REQUIRED COMPONENTS Widgets Svg LinguistTools PrintSupport)
message(STATUS "GraphType desktop Qt ${Qt6_VERSION}")
if(DEFINED GRAPHTYPE_CI_QT AND NOT Qt6_VERSION VERSION_EQUAL GRAPHTYPE_CI_QT)
    message(FATAL_ERROR "CI requires Qt ${GRAPHTYPE_CI_QT}, found ${Qt6_VERSION}")
endif()
find_program(CARGO cargo REQUIRED)
include(CTest)
set(CMAKE_AUTOMOC ON)
set(CMAKE_CXX_EXTENSIONS OFF)

# Put the CLI and the desktop executable side by side on every platform.
set(profile "$<IF:$<CONFIG:Debug>,debug,release>")
set(CMAKE_RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/rust/${profile}")
add_custom_target(GraphTypeEngine
    COMMAND "${CARGO}" build --locked --target-dir "${CMAKE_BINARY_DIR}/rust"
            "$<$<NOT:$<CONFIG:Debug>>:--release>"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    COMMAND_EXPAND_LISTS VERBATIM
)

add_library(GraphTypeUi STATIC
    ui/layout.cpp ui/commands.cpp ui/palette.cpp ui/files.cpp ui/theme.h ui/translations.h
    ui/icons/icons.cpp ui/icons/icons.h ui/inspector.cpp ui/inspector.h
    ui/style_editor.cpp ui/style_editor.h
    ui/editor/source_editor.cpp ui/editor/source_editor.h
    ui/canvas/canvas.cpp ui/canvas/canvas.h ui/canvas/painting.cpp ui/canvas/interaction.cpp
    ui/session.cpp ui/session.h
    ui/studio.cpp ui/studio.h ui/deletion.cpp
)
qt_add_lrelease(GraphTypeUi
    TS_FILES ui/i18n/graphtype_zh_CN.ts
    QM_FILES_OUTPUT_VARIABLE catalogs)
qt_add_resources(GraphTypeUi "graphtype_languages"
    PREFIX "/i18n" BASE "${CMAKE_CURRENT_BINARY_DIR}" FILES ${catalogs})

qt_add_resources(GraphTypeUi "graphtype_brand"
    PREFIX "/" BASE "ui/icons" FILES ui/icons/texbrains.svg ui/icons/wordmark.svg ui/icons/down.svg ui/icons/up.svg)

qt_add_resources(GraphTypeUi "graphtype_examples"
    PREFIX "/examples" BASE "examples" FILES
    examples/midline.txt examples/similar.txt examples/inscribed.txt
    examples/tangents.txt examples/orthocenter.txt
    examples/triangle.txt examples/circles.txt examples/incline.txt examples/axes.txt)

target_compile_features(GraphTypeUi PUBLIC cxx_std_23)
target_include_directories(GraphTypeUi PUBLIC ui)
target_link_libraries(GraphTypeUi PUBLIC Qt6::Widgets Qt6::Svg Qt6::PrintSupport)
if(MSVC)
    target_compile_options(GraphTypeUi PUBLIC /utf-8 /W4 /permissive-)
else()
    target_compile_options(GraphTypeUi PUBLIC -Wall -Wextra -Wpedantic)
endif()

add_executable(GraphTypeStudio WIN32 ui/main.cpp)
target_link_libraries(GraphTypeStudio PRIVATE GraphTypeUi)
add_dependencies(GraphTypeStudio GraphTypeEngine)

add_executable(GraphTypeBenchmark EXCLUDE_FROM_ALL benchmarks/drag.cpp)
target_include_directories(GraphTypeBenchmark PRIVATE tests/ui)
target_link_libraries(GraphTypeBenchmark PRIVATE GraphTypeUi)
add_dependencies(GraphTypeBenchmark GraphTypeEngine)

if(BUILD_TESTING)
    find_package(Qt6 REQUIRED COMPONENTS Test)
    add_executable(GraphTypeSmoke
        tests/ui/smoke.cpp tests/ui/interaction_tests.cpp tests/ui/object_tests.cpp
        tests/ui/construction_tests.cpp tests/ui/style_tests.cpp tests/ui/test_helpers.h)
    target_link_libraries(GraphTypeSmoke PRIVATE GraphTypeUi Qt6::Test)
    add_dependencies(GraphTypeSmoke GraphTypeEngine)
    add_test(NAME desktop COMMAND GraphTypeSmoke --language en)
    add_test(NAME desktop_zh COMMAND GraphTypeSmoke --language zh_CN)
    # Keep keyboard and popup focus inside the test process on unattended runners.
    set_tests_properties(desktop desktop_zh PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    if(WIN32)
        set_tests_properties(desktop desktop_zh PROPERTIES ENVIRONMENT_MODIFICATION
            "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>;QT_QPA_FONTDIR=set:$ENV{WINDIR}/Fonts")
    endif()
endif()
