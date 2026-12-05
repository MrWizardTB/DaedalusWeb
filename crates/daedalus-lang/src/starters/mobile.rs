//! Mobile & Apple starters (the Mobile edition): Swift tools, libraries and
//! servers; Dart packages and servers; Flutter packages.

use super::Starter;

pub static STARTERS: &[Starter] = &[
    Starter {
        title: "Swift Command-Line Tool",
        subtitle: "Swift · SwiftPM · ArgumentParser",
        language: "Swift",
        build: "SwiftPM",
        default_name: "swift-cli",
        files: &[
            (
                "Package.swift",
                r##"// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "{{Pascal}}",
    platforms: [.macOS(.v13)],
    dependencies: [
        .package(url: "https://github.com/apple/swift-argument-parser", from: "1.5.0"),
    ],
    targets: [
        .executableTarget(
            name: "{{Pascal}}",
            dependencies: [.product(name: "ArgumentParser", package: "swift-argument-parser")]
        ),
    ]
)
"##,
            ),
            (
                "Sources/{{Pascal}}/{{Pascal}}.swift",
                r##"import ArgumentParser

@main
struct {{Pascal}}: ParsableCommand {
    static let configuration = CommandConfiguration(abstract: "{{name}}: a command-line tool.")

    @Argument(help: "Who to greet.")
    var name: String = "World"

    @Flag(help: "Greet loudly.")
    var shout = false

    mutating func run() throws {
        let text = "Hello, \(name)!"
        print(shout ? text.uppercased() : text)
    }
}
"##,
            ),
        ],
        tests: &[],
        run: Some("swift run {{Pascal}} {{kebab}}"),
        test_run: None,
        gitignore: ".build/\n.swiftpm/\n",
        main: "Sources/{{Pascal}}/{{Pascal}}.swift",
    },
    Starter {
        title: "Swift Library",
        subtitle: "Swift · SwiftPM · XCTest",
        language: "Swift",
        build: "SwiftPM",
        default_name: "swift-library",
        files: &[
            (
                "Package.swift",
                r##"// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "{{Pascal}}",
    products: [
        .library(name: "{{Pascal}}", targets: ["{{Pascal}}"]),
    ],
    targets: [
        .target(name: "{{Pascal}}"),
        .testTarget(name: "{{Pascal}}Tests", dependencies: ["{{Pascal}}"]),
    ]
)
"##,
            ),
            (
                "Sources/{{Pascal}}/Greeter.swift",
                "/// A greeting for `name`.\npublic func greeting(_ name: String) -> String {\n    \"Hello, \\(name)!\"\n}\n",
            ),
            (
                "Tests/{{Pascal}}Tests/GreeterTests.swift",
                "import XCTest\n@testable import {{Pascal}}\n\nfinal class GreeterTests: XCTestCase {\n    func testGreeting() {\n        XCTAssertEqual(greeting(\"Ada\"), \"Hello, Ada!\")\n    }\n}\n",
            ),
        ],
        tests: &[],
        run: Some("swift build"),
        test_run: None,
        gitignore: ".build/\n.swiftpm/\n",
        main: "Sources/{{Pascal}}/Greeter.swift",
    },
    Starter {
        title: "Vapor Web App",
        subtitle: "Swift · Vapor 4 · server-side Swift",
        language: "Swift",
        build: "SwiftPM",
        default_name: "vapor-app",
        files: &[
            (
                "Package.swift",
                r##"// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "{{Pascal}}",
    platforms: [.macOS(.v13)],
    dependencies: [
        .package(url: "https://github.com/vapor/vapor.git", from: "4.99.0"),
    ],
    targets: [
        .executableTarget(
            name: "App",
            dependencies: [.product(name: "Vapor", package: "vapor")]
        ),
    ]
)
"##,
            ),
            (
                "Sources/App/entrypoint.swift",
                r##"import Vapor

@main
enum Entrypoint {
    static func main() async throws {
        let app = try await Application.make(.detect())
        app.get { _ in "Hello from {{name}}!" }
        app.get("hello", ":name") { req -> String in
            let name = req.parameters.get("name") ?? "World"
            return "Hello, \(name)!"
        }
        try await app.execute()
        try await app.asyncShutdown()
    }
}
"##,
            ),
        ],
        tests: &[],
        run: Some("swift run App serve --hostname 127.0.0.1 --port 8080"),
        test_run: None,
        gitignore: ".build/\n.swiftpm/\n",
        main: "Sources/App/entrypoint.swift",
    },
    Starter {
        title: "Dart Package",
        subtitle: "Dart 3 · pub · package:test",
        language: "Dart",
        build: "pub",
        default_name: "dart_package",
        files: &[
            (
                "pubspec.yaml",
                "name: {{snake}}\ndescription: {{name}}, a Dart package.\nversion: 0.1.0\n\nenvironment:\n  sdk: ^3.4.0\n\ndev_dependencies:\n  lints: ^4.0.0\n  test: ^1.25.0\n",
            ),
            (
                "analysis_options.yaml",
                "include: package:lints/recommended.yaml\n",
            ),
            (
                "lib/{{snake}}.dart",
                "/// {{name}}.\nlibrary;\n\n/// A greeting for [name].\nString greeting(String name) => 'Hello, $name!';\n",
            ),
            (
                "example/main.dart",
                "import 'package:{{snake}}/{{snake}}.dart';\n\nvoid main() => print(greeting('{{name}}'));\n",
            ),
        ],
        tests: &[(
            "test/{{snake}}_test.dart",
            "import 'package:{{snake}}/{{snake}}.dart';\nimport 'package:test/test.dart';\n\nvoid main() {\n  test('greets by name', () => expect(greeting('Ada'), 'Hello, Ada!'));\n}\n",
        )],
        run: Some("sh -c \"dart pub get && dart run example/main.dart\""),
        test_run: Some("dart test"),
        gitignore: ".dart_tool/\npubspec.lock\n",
        main: "lib/{{snake}}.dart",
    },
    Starter {
        title: "Dart Shelf Server",
        subtitle: "Dart 3 · shelf · shelf_router",
        language: "Dart",
        build: "pub",
        default_name: "dart_server",
        files: &[
            (
                "pubspec.yaml",
                "name: {{snake}}\ndescription: {{name}}, a Dart HTTP server.\nversion: 0.1.0\npublish_to: none\n\nenvironment:\n  sdk: ^3.4.0\n\ndependencies:\n  shelf: ^1.4.0\n  shelf_router: ^1.1.0\n\ndev_dependencies:\n  lints: ^4.0.0\n",
            ),
            (
                "bin/server.dart",
                r##"import 'dart:io';

import 'package:shelf/shelf.dart';
import 'package:shelf/shelf_io.dart' as io;
import 'package:shelf_router/shelf_router.dart';

void main() async {
  final router = Router()
    ..get('/', (Request _) => Response.ok('Hello from {{name}}!'))
    ..get('/hello/<name>', (Request _, String name) => Response.ok('Hello, $name!'));
  final handler = const Pipeline().addMiddleware(logRequests()).addHandler(router.call);
  final server = await io.serve(handler, InternetAddress.loopbackIPv4, 8080);
  print('Listening on http://${server.address.host}:${server.port}');
}
"##,
            ),
        ],
        tests: &[],
        run: Some("sh -c \"dart pub get && dart run bin/server.dart\""),
        test_run: None,
        gitignore: ".dart_tool/\n",
        main: "bin/server.dart",
    },
    Starter {
        title: "Flutter Package",
        subtitle: "Flutter · reusable widgets · widget tests",
        language: "Dart",
        build: "flutter",
        default_name: "flutter_widgets",
        files: &[
            (
                "pubspec.yaml",
                "name: {{snake}}\ndescription: {{name}}, reusable Flutter widgets.\nversion: 0.1.0\npublish_to: none\n\nenvironment:\n  sdk: ^3.4.0\n  flutter: \">=3.22.0\"\n\ndependencies:\n  flutter:\n    sdk: flutter\n\ndev_dependencies:\n  flutter_test:\n    sdk: flutter\n  flutter_lints: ^4.0.0\n",
            ),
            (
                "analysis_options.yaml",
                "include: package:flutter_lints/flutter.yaml\n",
            ),
            (
                "lib/{{snake}}.dart",
                r##"import 'package:flutter/material.dart';

/// A card that greets [name].
class GreetingCard extends StatelessWidget {
  const GreetingCard({super.key, required this.name});

  final String name;

  @override
  Widget build(BuildContext context) => Card(
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Text('Hello, $name!', style: Theme.of(context).textTheme.headlineSmall),
        ),
      );
}
"##,
            ),
        ],
        tests: &[(
            "test/{{snake}}_test.dart",
            "import 'package:flutter/material.dart';\nimport 'package:flutter_test/flutter_test.dart';\nimport 'package:{{snake}}/{{snake}}.dart';\n\nvoid main() {\n  testWidgets('shows the greeting', (tester) async {\n    await tester.pumpWidget(const MaterialApp(home: GreetingCard(name: 'Ada')));\n    expect(find.text('Hello, Ada!'), findsOneWidget);\n  });\n}\n",
        )],
        run: Some("flutter analyze"),
        test_run: Some("flutter test"),
        gitignore: ".dart_tool/\nbuild/\npubspec.lock\n",
        main: "lib/{{snake}}.dart",
    },
];
