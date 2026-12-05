//! Go starters (the Go edition): a library, Echo and Fiber services, and a
//! Bubble Tea terminal app. `go mod tidy` runs first so go.sum is written.

use super::Starter;

pub static STARTERS: &[Starter] = &[
    Starter {
        title: "Go Library",
        subtitle: "Go modules · testing",
        language: "Go",
        build: "Go modules",
        default_name: "go-library",
        files: &[
            ("go.mod", "module example.com/{{kebab}}\n\ngo 1.22\n"),
            (
                "{{snake}}.go",
                "// Package {{snake}} greets people.\npackage {{snake}}\n\nimport \"fmt\"\n\n// Greeting returns a greeting for name.\nfunc Greeting(name string) string {\n\treturn fmt.Sprintf(\"Hello, %s!\", name)\n}\n",
            ),
            (
                "example_test.go",
                "package {{snake}}_test\n\nimport (\n\t\"fmt\"\n\n\t\"example.com/{{kebab}}\"\n)\n\nfunc ExampleGreeting() {\n\tfmt.Println({{snake}}.Greeting(\"Ada\"))\n\t// Output: Hello, Ada!\n}\n",
            ),
        ],
        tests: &[(
            "{{snake}}_test.go",
            "package {{snake}}\n\nimport \"testing\"\n\nfunc TestGreeting(t *testing.T) {\n\tif got := Greeting(\"Ada\"); got != \"Hello, Ada!\" {\n\t\tt.Fatalf(\"Greeting = %q\", got)\n\t}\n}\n",
        )],
        run: Some("go vet ./..."),
        test_run: Some("go test ./..."),
        gitignore: "",
        main: "{{snake}}.go",
    },
    Starter {
        title: "Echo Web Service",
        subtitle: "Go · Echo v4",
        language: "Go",
        build: "Go modules",
        default_name: "echo-service",
        files: &[
            (
                "go.mod",
                "module example.com/{{kebab}}\n\ngo 1.22\n\nrequire github.com/labstack/echo/v4 v4.12.0\n",
            ),
            (
                "main.go",
                r##"package main

import (
	"net/http"

	"github.com/labstack/echo/v4"
	"github.com/labstack/echo/v4/middleware"
)

func main() {
	e := echo.New()
	e.Use(middleware.Logger(), middleware.Recover())
	e.GET("/", func(c echo.Context) error {
		return c.String(http.StatusOK, "Hello from {{name}}!")
	})
	e.GET("/hello/:name", func(c echo.Context) error {
		return c.JSON(http.StatusOK, map[string]string{"message": "Hello, " + c.Param("name") + "!"})
	})
	e.Logger.Fatal(e.Start("127.0.0.1:8080"))
}
"##,
            ),
        ],
        tests: &[],
        run: Some("sh -c \"go mod tidy && go run .\""),
        test_run: None,
        gitignore: "",
        main: "main.go",
    },
    Starter {
        title: "Fiber Web Service",
        subtitle: "Go · Fiber v2 · Express-style",
        language: "Go",
        build: "Go modules",
        default_name: "fiber-service",
        files: &[
            (
                "go.mod",
                "module example.com/{{kebab}}\n\ngo 1.22\n\nrequire github.com/gofiber/fiber/v2 v2.52.5\n",
            ),
            (
                "main.go",
                r##"package main

import (
	"log"

	"github.com/gofiber/fiber/v2"
)

func main() {
	app := fiber.New()
	app.Get("/", func(c *fiber.Ctx) error {
		return c.SendString("Hello from {{name}}!")
	})
	app.Get("/hello/:name", func(c *fiber.Ctx) error {
		return c.JSON(fiber.Map{"message": "Hello, " + c.Params("name") + "!"})
	})
	log.Fatal(app.Listen("127.0.0.1:3000"))
}
"##,
            ),
        ],
        tests: &[],
        run: Some("sh -c \"go mod tidy && go run .\""),
        test_run: None,
        gitignore: "",
        main: "main.go",
    },
    Starter {
        title: "Bubble Tea TUI",
        subtitle: "Go · Bubble Tea · terminal UI",
        language: "Go",
        build: "Go modules",
        default_name: "go-tui",
        files: &[
            (
                "go.mod",
                "module example.com/{{kebab}}\n\ngo 1.22\n\nrequire github.com/charmbracelet/bubbletea v1.1.1\n",
            ),
            (
                "main.go",
                r##"package main

import (
	"fmt"
	"os"

	tea "github.com/charmbracelet/bubbletea"
)

type model struct {
	choices  []string
	cursor   int
	selected map[int]bool
}

func (m model) Init() tea.Cmd { return nil }

func (m model) Update(msg tea.Msg) (tea.Model, tea.Cmd) {
	if k, ok := msg.(tea.KeyMsg); ok {
		switch k.String() {
		case "ctrl+c", "q":
			return m, tea.Quit
		case "up", "k":
			if m.cursor > 0 {
				m.cursor--
			}
		case "down", "j":
			if m.cursor < len(m.choices)-1 {
				m.cursor++
			}
		case "enter", " ":
			m.selected[m.cursor] = !m.selected[m.cursor]
		}
	}
	return m, nil
}

func (m model) View() string {
	s := "{{name}}: what should we build?\n\n"
	for i, c := range m.choices {
		cursor, mark := " ", " "
		if m.cursor == i {
			cursor = ">"
		}
		if m.selected[i] {
			mark = "x"
		}
		s += fmt.Sprintf("%s [%s] %s\n", cursor, mark, c)
	}
	return s + "\n↑/↓ move · space select · q quit\n"
}

func main() {
	m := model{choices: []string{"A web service", "A CLI", "A game"}, selected: map[int]bool{}}
	if _, err := tea.NewProgram(m).Run(); err != nil {
		fmt.Println("error:", err)
		os.Exit(1)
	}
}
"##,
            ),
        ],
        tests: &[],
        run: Some(
            "sh -c \"go mod tidy && go build -o {{kebab}} . && echo built ./{{kebab}}: run it in the Terminal\"",
        ),
        test_run: None,
        gitignore: "/{{kebab}}\n",
        main: "main.go",
    },
];
