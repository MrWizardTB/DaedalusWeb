//! Scripting starters (the Scripting edition): Ruby gems, CLIs, Rack and
//! ERB; Lua for Neovim; Luau and Fennel programs.

use super::Starter;

pub static STARTERS: &[Starter] = &[
    Starter {
        title: "Ruby Gem",
        subtitle: "Ruby · Bundler · Rake · Minitest",
        language: "Ruby",
        build: "Bundler",
        default_name: "ruby-gem",
        files: &[
            (
                "{{snake}}.gemspec",
                r##"# frozen_string_literal: true

require_relative "lib/{{snake}}/version"

Gem::Specification.new do |spec|
  spec.name = "{{snake}}"
  spec.version = {{Pascal}}::VERSION
  spec.summary = "{{name}}: a Ruby gem."
  spec.authors = ["You"]
  spec.license = "MIT"
  spec.required_ruby_version = ">= 3.0"
  spec.files = Dir["lib/**/*.rb"]
  spec.require_paths = ["lib"]
end
"##,
            ),
            (
                "Gemfile",
                "# frozen_string_literal: true\n\nsource \"https://rubygems.org\"\n\ngemspec\n\ngem \"minitest\", \"~> 5.0\"\ngem \"rake\", \"~> 13.0\"\n",
            ),
            (
                "Rakefile",
                "# frozen_string_literal: true\n\nrequire \"rake/testtask\"\n\nRake::TestTask.new(:test) do |t|\n  t.libs << \"lib\" << \"test\"\n  t.test_files = FileList[\"test/**/test_*.rb\"]\nend\n\ntask default: :test\n",
            ),
            (
                "lib/{{snake}}.rb",
                "# frozen_string_literal: true\n\nrequire_relative \"{{snake}}/version\"\n\n# {{name}}.\nmodule {{Pascal}}\n  def self.greeting(name)\n    \"Hello, #{name}!\"\n  end\nend\n",
            ),
            (
                "lib/{{snake}}/version.rb",
                "# frozen_string_literal: true\n\nmodule {{Pascal}}\n  VERSION = \"0.1.0\"\nend\n",
            ),
        ],
        tests: &[(
            "test/test_{{snake}}.rb",
            "# frozen_string_literal: true\n\nrequire \"minitest/autorun\"\nrequire \"{{snake}}\"\n\nclass Test{{Pascal}} < Minitest::Test\n  def test_greeting\n    assert_equal \"Hello, Ada!\", {{Pascal}}.greeting(\"Ada\")\n  end\nend\n",
        )],
        run: Some("sh -c \"bundle install && bundle exec rake build\""),
        test_run: Some("sh -c \"bundle install && bundle exec rake test\""),
        gitignore: "/pkg/\n/.bundle/\nGemfile.lock\n",
        main: "lib/{{snake}}.rb",
    },
    Starter {
        title: "Ruby CLI (Thor)",
        subtitle: "Ruby · Thor · Bundler",
        language: "Ruby",
        build: "Bundler",
        default_name: "ruby-cli",
        files: &[
            (
                "Gemfile",
                "# frozen_string_literal: true\n\nsource \"https://rubygems.org\"\n\ngem \"thor\", \"~> 1.3\"\n",
            ),
            (
                "bin/{{kebab}}",
                r##"#!/usr/bin/env ruby
# frozen_string_literal: true

require "bundler/setup"
require "thor"

# {{name}}: a command-line tool.
class CLI < Thor
  def self.exit_on_failure? = true

  desc "hello NAME", "Greet NAME"
  option :shout, type: :boolean, desc: "Greet loudly"
  def hello(name = "World")
    text = "Hello, #{name}!"
    puts options[:shout] ? text.upcase : text
  end

  desc "version", "Show the version"
  def version
    puts "{{kebab}} 0.1.0"
  end
end

CLI.start(ARGV)
"##,
            ),
        ],
        tests: &[],
        run: Some("sh -c \"bundle install && bundle exec ruby bin/{{kebab}} hello {{kebab}}\""),
        test_run: None,
        gitignore: "/.bundle/\n",
        main: "bin/{{kebab}}",
    },
    Starter {
        title: "Rack Web App",
        subtitle: "Ruby · Rack 3 · ERB views · Puma",
        language: "Ruby",
        build: "Bundler",
        default_name: "rack-app",
        files: &[
            (
                "Gemfile",
                "# frozen_string_literal: true\n\nsource \"https://rubygems.org\"\n\ngem \"rack\", \"~> 3.1\"\ngem \"rackup\", \"~> 2.1\"\ngem \"puma\", \"~> 6.4\"\n",
            ),
            (
                "config.ru",
                "# frozen_string_literal: true\n\nrequire_relative \"app\"\n\nrun App.new\n",
            ),
            (
                "app.rb",
                r##"# frozen_string_literal: true

require "erb"

# A tiny Rack app: routes by path, renders ERB from views/.
class App
  VIEWS = File.join(__dir__, "views")

  def call(env)
    req = Rack::Request.new(env)
    case req.path_info
    when "/" then html(render("index", name: "{{name}}"))
    when %r{\A/hello/(\w+)\z} then html(render("index", name: Regexp.last_match(1)))
    else [404, { "content-type" => "text/plain" }, ["Not found"]]
    end
  end

  private

  def render(view, **locals)
    ERB.new(File.read(File.join(VIEWS, "#{view}.html.erb"))).result_with_hash(locals)
  end

  def html(body) = [200, { "content-type" => "text/html; charset=utf-8" }, [body]]
end
"##,
            ),
            (
                "views/index.html.erb",
                "<!doctype html>\n<html lang=\"en\">\n<head><meta charset=\"utf-8\"><title><%= name %></title></head>\n<body>\n  <h1>Hello, <%= ERB::Util.html_escape(name) %>!</h1>\n  <p>Try <a href=\"/hello/Ada\">/hello/Ada</a>.</p>\n</body>\n</html>\n",
            ),
        ],
        tests: &[],
        run: Some("sh -c \"bundle install && bundle exec rackup -p 9292\""),
        test_run: None,
        gitignore: "/.bundle/\n",
        main: "app.rb",
    },
    Starter {
        title: "ERB Site Generator",
        subtitle: "Ruby · ERB templates · standard library only",
        language: "Ruby",
        build: "None",
        default_name: "erb-site",
        files: &[
            (
                "build.rb",
                r##"# frozen_string_literal: true

# Renders every templates/*.html.erb into public/ with the layout.
require "erb"
require "fileutils"

SITE = { name: "{{name}}", pages: %w[index about] }.freeze

layout = ERB.new(File.read("templates/layout.html.erb"))
FileUtils.mkdir_p("public")
SITE[:pages].each do |page|
  body = ERB.new(File.read("templates/#{page}.html.erb")).result_with_hash(site: SITE)
  html = layout.result_with_hash(site: SITE, title: page.capitalize, body: body)
  File.write("public/#{page}.html", html)
  puts "wrote public/#{page}.html"
end
"##,
            ),
            (
                "templates/layout.html.erb",
                "<!doctype html>\n<html lang=\"en\">\n<head><meta charset=\"utf-8\"><title><%= title %> · <%= site[:name] %></title></head>\n<body>\n  <nav><% site[:pages].each do |p| %><a href=\"<%= p %>.html\"><%= p.capitalize %></a> <% end %></nav>\n  <%= body %>\n</body>\n</html>\n",
            ),
            (
                "templates/index.html.erb",
                "<h1>Welcome to <%= site[:name] %></h1>\n<p>Built <%= Time.now.strftime(\"%Y-%m-%d\") %>.</p>\n",
            ),
            (
                "templates/about.html.erb",
                "<h1>About</h1>\n<p><%= site[:name] %> is generated from ERB templates.</p>\n",
            ),
        ],
        tests: &[],
        run: Some("ruby build.rb"),
        test_run: None,
        gitignore: "/public/\n",
        main: "build.rb",
    },
    Starter {
        title: "Neovim Plugin",
        subtitle: "Lua · Neovim 0.9+",
        language: "Lua",
        build: "None",
        default_name: "nvim-plugin",
        files: &[
            (
                "lua/{{snake}}/init.lua",
                r##"-- {{name}}: a Neovim plugin.
local M = {}

M.config = { greeting = "Hello" }

function M.greet(name)
  return string.format("%s, %s!", M.config.greeting, name or "World")
end

function M.setup(opts)
  M.config = vim.tbl_deep_extend("force", M.config, opts or {})
  vim.api.nvim_create_user_command("{{Pascal}}Greet", function(args)
    vim.notify(M.greet(args.args ~= "" and args.args or nil))
  end, { nargs = "?" })
end

return M
"##,
            ),
            (
                "plugin/{{snake}}.lua",
                "-- Loaded on startup: set the plugin up with defaults.\nrequire(\"{{snake}}\").setup()\n",
            ),
            (
                "README.md",
                "# {{name}}\n\nInstall with your plugin manager, e.g. lazy.nvim:\n\n```lua\n{ dir = \"/path/to/{{kebab}}\", config = function() require(\"{{snake}}\").setup({}) end }\n```\n\nThen run `:{{Pascal}}Greet Ada`.\n",
            ),
        ],
        tests: &[],
        run: Some(
            "nvim --headless -u NONE --cmd \"set rtp+=.\" -c \"lua print(require('{{snake}}').greet('{{kebab}}'))\" -c qa",
        ),
        test_run: None,
        gitignore: "",
        main: "lua/{{snake}}/init.lua",
    },
    Starter {
        title: "Luau Script",
        subtitle: "Luau · typed Lua · Lune runtime",
        language: "Luau",
        build: "lune",
        default_name: "luau-script",
        files: &[(
            "main.luau",
            r##"--!strict
type Shape = { kind: "circle", r: number } | { kind: "square", side: number }

local function area(s: Shape): number
	if s.kind == "circle" then
		return math.pi * s.r * s.r
	end
	return s.side * s.side
end

local function greeting(name: string): string
	return `Hello, {name}!`
end

print(greeting("{{name}}"))
for _, s: Shape in { { kind = "circle", r = 1 } :: Shape, { kind = "square", side = 2 } :: Shape } do
	print(s.kind, area(s))
end
"##,
        )],
        tests: &[],
        run: Some("lune run main.luau"),
        test_run: None,
        gitignore: "",
        main: "main.luau",
    },
    Starter {
        title: "Fennel Program",
        subtitle: "Fennel · Lisp on Lua",
        language: "Fennel",
        build: "None",
        default_name: "fennel-app",
        files: &[(
            "main.fnl",
            r##";; {{name}}: a Fennel program.
(fn greeting [name]
  (.. "Hello, " name "!"))

(fn squares [n]
  (icollect [i (fcollect [k 1 n] k)] (* i i)))

(print (greeting "{{name}}"))
(print (table.concat (squares 5) " "))
"##,
        )],
        tests: &[],
        run: Some("fennel main.fnl"),
        test_run: None,
        gitignore: "",
        main: "main.fnl",
    },
];
