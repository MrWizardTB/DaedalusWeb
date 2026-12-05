//! .NET starters (the C# edition): libraries, tests, web, desktop, services.

use super::Starter;

const WEB_CSPROJ: &str = r##"<Project Sdk="Microsoft.NET.Sdk.Web">

  <PropertyGroup>
    <TargetFramework>net8.0</TargetFramework>
    <Nullable>enable</Nullable>
    <ImplicitUsings>enable</ImplicitUsings>
    <RootNamespace>{{Pascal}}</RootNamespace>
  </PropertyGroup>

</Project>
"##;

const LAYOUT: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>@ViewData["Title"] · {{name}}</title>
    <link rel="stylesheet" href="~/css/site.css" />
</head>
<body>
    <header><strong>{{name}}</strong></header>
    <main>
        @RenderBody()
    </main>
</body>
</html>
"##;

const TESTS_CSPROJ: &str = r##"<Project Sdk="Microsoft.NET.Sdk">

  <PropertyGroup>
    <TargetFramework>net8.0</TargetFramework>
    <ImplicitUsings>enable</ImplicitUsings>
    <Nullable>enable</Nullable>
    <IsPackable>false</IsPackable>
  </PropertyGroup>

  <ItemGroup>
    <PackageReference Include="Microsoft.NET.Test.Sdk" Version="17.11.1" />
    <PackageReference Include="xunit" Version="2.9.2" />
    <PackageReference Include="xunit.runner.visualstudio" Version="2.8.2" />
  </ItemGroup>

  <ItemGroup>
    <Using Include="Xunit" />
  </ItemGroup>

</Project>
"##;

const SITE_CSS: &str = "body { font-family: system-ui, sans-serif; margin: 0; }\nheader { padding: 1rem 2rem; background: #1e1f22; color: #fff; }\nmain { padding: 2rem; max-width: 60rem; margin: auto; }\n";

pub static STARTERS: &[Starter] = &[
    Starter {
        title: "C# Class Library",
        subtitle: ".NET 8 · dotnet · xUnit",
        language: "C#",
        build: "dotnet",
        default_name: "class-library",
        files: &[
            (
                "src/{{Pascal}}/{{Pascal}}.csproj",
                r##"<Project Sdk="Microsoft.NET.Sdk">

  <PropertyGroup>
    <TargetFramework>net8.0</TargetFramework>
    <ImplicitUsings>enable</ImplicitUsings>
    <Nullable>enable</Nullable>
  </PropertyGroup>

</Project>
"##,
            ),
            (
                "src/{{Pascal}}/Greeter.cs",
                "namespace {{Pascal}};\n\npublic static class Greeter\n{\n    public static string Greeting(string name) => $\"Hello, {name}!\";\n}\n",
            ),
        ],
        tests: &[
            (
                "tests/{{Pascal}}.Tests/{{Pascal}}.Tests.csproj",
                r##"<Project Sdk="Microsoft.NET.Sdk">

  <PropertyGroup>
    <TargetFramework>net8.0</TargetFramework>
    <ImplicitUsings>enable</ImplicitUsings>
    <Nullable>enable</Nullable>
    <IsPackable>false</IsPackable>
  </PropertyGroup>

  <ItemGroup>
    <PackageReference Include="Microsoft.NET.Test.Sdk" Version="17.11.1" />
    <PackageReference Include="xunit" Version="2.9.2" />
    <PackageReference Include="xunit.runner.visualstudio" Version="2.8.2" />
  </ItemGroup>

  <ItemGroup>
    <Using Include="Xunit" />
    <ProjectReference Include="../../src/{{Pascal}}/{{Pascal}}.csproj" />
  </ItemGroup>

</Project>
"##,
            ),
            (
                "tests/{{Pascal}}.Tests/GreeterTests.cs",
                "namespace {{Pascal}}.Tests;\n\npublic class GreeterTests\n{\n    [Fact]\n    public void GreetsByName() => Assert.Equal(\"Hello, Ada!\", Greeter.Greeting(\"Ada\"));\n}\n",
            ),
        ],
        run: Some("dotnet build src/{{Pascal}}"),
        test_run: Some("dotnet test tests/{{Pascal}}.Tests"),
        gitignore: "bin/\nobj/\n",
        main: "src/{{Pascal}}/Greeter.cs",
    },
    Starter {
        title: "xUnit Test Project",
        subtitle: ".NET 8 · dotnet test",
        language: "C#",
        build: "dotnet",
        default_name: "unit-tests",
        files: &[
            ("{{Pascal}}.csproj", TESTS_CSPROJ),
            (
                "CalculatorTests.cs",
                "namespace {{Pascal}};\n\npublic class CalculatorTests\n{\n    static int Add(int a, int b) => a + b;\n\n    [Fact]\n    public void AddsTwoNumbers() => Assert.Equal(4, Add(2, 2));\n\n    [Theory]\n    [InlineData(1, 1, 2)]\n    [InlineData(-1, 1, 0)]\n    public void AddsMany(int a, int b, int sum) => Assert.Equal(sum, Add(a, b));\n}\n",
            ),
        ],
        tests: &[],
        run: Some("dotnet test"),
        test_run: None,
        gitignore: "bin/\nobj/\nTestResults/\n",
        main: "CalculatorTests.cs",
    },
    Starter {
        title: "ASP.NET Core MVC",
        subtitle: ".NET 8 · controllers & Razor views",
        language: "C#",
        build: "dotnet",
        default_name: "mvc-app",
        files: &[
            ("{{Pascal}}.csproj", WEB_CSPROJ),
            (
                "Program.cs",
                r##"var builder = WebApplication.CreateBuilder(args);
builder.Services.AddControllersWithViews();

var app = builder.Build();
app.UseStaticFiles();
app.UseRouting();
app.MapControllerRoute(name: "default", pattern: "{controller=Home}/{action=Index}/{id?}");
app.Run();
"##,
            ),
            (
                "Controllers/HomeController.cs",
                r##"using Microsoft.AspNetCore.Mvc;

namespace {{Pascal}}.Controllers;

public class HomeController : Controller
{
    public IActionResult Index()
    {
        ViewData["Title"] = "Home";
        ViewData["Message"] = "Hello from {{name}}!";
        return View();
    }
}
"##,
            ),
            (
                "Views/Home/Index.cshtml",
                "<h1>@ViewData[\"Message\"]</h1>\n<p>Edit <code>Views/Home/Index.cshtml</code> and reload.</p>\n",
            ),
            ("Views/Shared/_Layout.cshtml", LAYOUT),
            (
                "Views/_ViewStart.cshtml",
                "@{\n    Layout = \"_Layout\";\n}\n",
            ),
            (
                "Views/_ViewImports.cshtml",
                "@using {{Pascal}}\n@addTagHelper *, Microsoft.AspNetCore.Mvc.TagHelpers\n",
            ),
            ("wwwroot/css/site.css", SITE_CSS),
        ],
        tests: &[],
        run: Some("dotnet run"),
        test_run: None,
        gitignore: "bin/\nobj/\n",
        main: "Controllers/HomeController.cs",
    },
    Starter {
        title: "ASP.NET Core Razor Pages",
        subtitle: ".NET 8 · page-based web app",
        language: "C#",
        build: "dotnet",
        default_name: "razor-app",
        files: &[
            ("{{Pascal}}.csproj", WEB_CSPROJ),
            (
                "Program.cs",
                "var builder = WebApplication.CreateBuilder(args);\nbuilder.Services.AddRazorPages();\n\nvar app = builder.Build();\napp.UseStaticFiles();\napp.UseRouting();\napp.MapRazorPages();\napp.Run();\n",
            ),
            (
                "Pages/Index.cshtml",
                "@page\n@model IndexModel\n@{\n    ViewData[\"Title\"] = \"Home\";\n}\n\n<h1>@Model.Message</h1>\n<p>Edit <code>Pages/Index.cshtml</code> and reload.</p>\n",
            ),
            (
                "Pages/Index.cshtml.cs",
                r##"using Microsoft.AspNetCore.Mvc.RazorPages;

namespace {{Pascal}}.Pages;

public class IndexModel : PageModel
{
    public string Message { get; private set; } = "";

    public void OnGet() => Message = "Hello from {{name}}!";
}
"##,
            ),
            ("Pages/Shared/_Layout.cshtml", LAYOUT),
            (
                "Pages/_ViewStart.cshtml",
                "@{\n    Layout = \"_Layout\";\n}\n",
            ),
            (
                "Pages/_ViewImports.cshtml",
                "@using {{Pascal}}\n@namespace {{Pascal}}.Pages\n@addTagHelper *, Microsoft.AspNetCore.Mvc.TagHelpers\n",
            ),
            ("wwwroot/css/site.css", SITE_CSS),
        ],
        tests: &[],
        run: Some("dotnet run"),
        test_run: None,
        gitignore: "bin/\nobj/\n",
        main: "Pages/Index.cshtml",
    },
    Starter {
        title: "Blazor Web App",
        subtitle: ".NET 8 · interactive server components",
        language: "C#",
        build: "dotnet",
        default_name: "blazor-app",
        files: &[
            ("{{Pascal}}.csproj", WEB_CSPROJ),
            (
                "Program.cs",
                r##"using {{Pascal}}.Components;

var builder = WebApplication.CreateBuilder(args);
builder.Services.AddRazorComponents().AddInteractiveServerComponents();

var app = builder.Build();
app.UseStaticFiles();
app.UseAntiforgery();
app.MapRazorComponents<App>().AddInteractiveServerRenderMode();
app.Run();
"##,
            ),
            (
                "Components/App.razor",
                r##"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <base href="/" />
    <link rel="stylesheet" href="app.css" />
    <HeadOutlet />
</head>
<body>
    <Routes @rendermode="InteractiveServer" />
    <script src="_framework/blazor.web.js"></script>
</body>
</html>
"##,
            ),
            (
                "Components/Routes.razor",
                r##"<Router AppAssembly="typeof(Program).Assembly">
    <Found Context="routeData">
        <RouteView RouteData="routeData" DefaultLayout="typeof(Layout.MainLayout)" />
    </Found>
</Router>
"##,
            ),
            (
                "Components/_Imports.razor",
                "@using System.Net.Http\n@using Microsoft.AspNetCore.Components.Routing\n@using Microsoft.AspNetCore.Components.Web\n@using static Microsoft.AspNetCore.Components.Web.RenderMode\n@using {{Pascal}}\n@using {{Pascal}}.Components\n",
            ),
            (
                "Components/Layout/MainLayout.razor",
                "@inherits LayoutComponentBase\n\n<header><strong>{{name}}</strong> · <a href=\"/\">Home</a> · <a href=\"/counter\">Counter</a></header>\n<main>@Body</main>\n",
            ),
            (
                "Components/Pages/Home.razor",
                "@page \"/\"\n\n<PageTitle>{{name}}</PageTitle>\n\n<h1>Hello from {{name}}!</h1>\n<p>Edit <code>Components/Pages/Home.razor</code>.</p>\n",
            ),
            (
                "Components/Pages/Counter.razor",
                r##"@page "/counter"

<PageTitle>Counter</PageTitle>

<h1>Counter</h1>
<p>Current count: @count</p>
<button @onclick="() => count++">Click me</button>

@code {
    private int count;
}
"##,
            ),
            ("wwwroot/app.css", SITE_CSS),
        ],
        tests: &[],
        run: Some("dotnet run"),
        test_run: None,
        gitignore: "bin/\nobj/\n",
        main: "Components/Pages/Home.razor",
    },
    Starter {
        title: "Worker Service",
        subtitle: ".NET 8 · background service",
        language: "C#",
        build: "dotnet",
        default_name: "worker",
        files: &[
            (
                "{{Pascal}}.csproj",
                r##"<Project Sdk="Microsoft.NET.Sdk.Worker">

  <PropertyGroup>
    <TargetFramework>net8.0</TargetFramework>
    <Nullable>enable</Nullable>
    <ImplicitUsings>enable</ImplicitUsings>
    <RootNamespace>{{Pascal}}</RootNamespace>
  </PropertyGroup>

  <ItemGroup>
    <PackageReference Include="Microsoft.Extensions.Hosting" Version="8.0.1" />
  </ItemGroup>

</Project>
"##,
            ),
            (
                "Program.cs",
                "using {{Pascal}};\n\nvar builder = Host.CreateApplicationBuilder(args);\nbuilder.Services.AddHostedService<Worker>();\nbuilder.Build().Run();\n",
            ),
            (
                "Worker.cs",
                r##"namespace {{Pascal}};

public sealed class Worker(ILogger<Worker> logger) : BackgroundService
{
    protected override async Task ExecuteAsync(CancellationToken stoppingToken)
    {
        while (!stoppingToken.IsCancellationRequested)
        {
            logger.LogInformation("{{name}} running at {Time}", DateTimeOffset.Now);
            await Task.Delay(TimeSpan.FromSeconds(5), stoppingToken);
        }
    }
}
"##,
            ),
        ],
        tests: &[],
        run: Some("dotnet run"),
        test_run: None,
        gitignore: "bin/\nobj/\n",
        main: "Worker.cs",
    },
    Starter {
        title: "gRPC Service",
        subtitle: ".NET 8 · Grpc.AspNetCore",
        language: "C#",
        build: "dotnet",
        default_name: "grpc-service",
        files: &[
            (
                "{{Pascal}}.csproj",
                r##"<Project Sdk="Microsoft.NET.Sdk.Web">

  <PropertyGroup>
    <TargetFramework>net8.0</TargetFramework>
    <Nullable>enable</Nullable>
    <ImplicitUsings>enable</ImplicitUsings>
    <RootNamespace>{{Pascal}}</RootNamespace>
  </PropertyGroup>

  <ItemGroup>
    <Protobuf Include="Protos/greet.proto" GrpcServices="Server" />
  </ItemGroup>

  <ItemGroup>
    <PackageReference Include="Grpc.AspNetCore" Version="2.66.0" />
  </ItemGroup>

</Project>
"##,
            ),
            (
                "Protos/greet.proto",
                r##"syntax = "proto3";

option csharp_namespace = "{{Pascal}}";

package greet;

service Greeter {
  rpc SayHello (HelloRequest) returns (HelloReply);
}

message HelloRequest {
  string name = 1;
}

message HelloReply {
  string message = 1;
}
"##,
            ),
            (
                "Services/GreeterService.cs",
                r##"using Grpc.Core;

namespace {{Pascal}}.Services;

public class GreeterService : Greeter.GreeterBase
{
    public override Task<HelloReply> SayHello(HelloRequest request, ServerCallContext context) =>
        Task.FromResult(new HelloReply { Message = $"Hello, {request.Name}!" });
}
"##,
            ),
            (
                "Program.cs",
                "using {{Pascal}}.Services;\n\nvar builder = WebApplication.CreateBuilder(args);\nbuilder.Services.AddGrpc();\n\nvar app = builder.Build();\napp.MapGrpcService<GreeterService>();\napp.MapGet(\"/\", () => \"gRPC endpoint: use a gRPC client.\");\napp.Run();\n",
            ),
            (
                "appsettings.json",
                "{\n  \"Kestrel\": {\n    \"EndpointDefaults\": { \"Protocols\": \"Http2\" }\n  }\n}\n",
            ),
        ],
        tests: &[],
        run: Some("dotnet run"),
        test_run: None,
        gitignore: "bin/\nobj/\n",
        main: "Services/GreeterService.cs",
    },
    Starter {
        title: "Avalonia Desktop App",
        subtitle: ".NET 8 · cross-platform UI",
        language: "C#",
        build: "dotnet",
        default_name: "desktop-app",
        files: &[
            (
                "{{Pascal}}.csproj",
                r##"<Project Sdk="Microsoft.NET.Sdk">

  <PropertyGroup>
    <OutputType>WinExe</OutputType>
    <TargetFramework>net8.0</TargetFramework>
    <Nullable>enable</Nullable>
    <ImplicitUsings>enable</ImplicitUsings>
    <RootNamespace>{{Pascal}}</RootNamespace>
    <AvaloniaUseCompiledBindingsByDefault>true</AvaloniaUseCompiledBindingsByDefault>
  </PropertyGroup>

  <ItemGroup>
    <PackageReference Include="Avalonia" Version="11.1.3" />
    <PackageReference Include="Avalonia.Desktop" Version="11.1.3" />
    <PackageReference Include="Avalonia.Themes.Fluent" Version="11.1.3" />
  </ItemGroup>

</Project>
"##,
            ),
            (
                "Program.cs",
                r##"using Avalonia;

namespace {{Pascal}};

internal static class Program
{
    [STAThread]
    public static void Main(string[] args) =>
        BuildAvaloniaApp().StartWithClassicDesktopLifetime(args);

    public static AppBuilder BuildAvaloniaApp() =>
        AppBuilder.Configure<App>().UsePlatformDetect().LogToTrace();
}
"##,
            ),
            (
                "App.axaml",
                r##"<Application xmlns="https://github.com/avaloniaui"
             xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
             x:Class="{{Pascal}}.App"
             RequestedThemeVariant="Default">
    <Application.Styles>
        <FluentTheme />
    </Application.Styles>
</Application>
"##,
            ),
            (
                "App.axaml.cs",
                r##"using Avalonia;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;

namespace {{Pascal}};

public partial class App : Application
{
    public override void Initialize() => AvaloniaXamlLoader.Load(this);

    public override void OnFrameworkInitializationCompleted()
    {
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
            desktop.MainWindow = new MainWindow();
        base.OnFrameworkInitializationCompleted();
    }
}
"##,
            ),
            (
                "MainWindow.axaml",
                r##"<Window xmlns="https://github.com/avaloniaui"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        x:Class="{{Pascal}}.MainWindow"
        Title="{{name}}" Width="480" Height="320">
    <StackPanel Margin="24" Spacing="12">
        <TextBlock Text="Hello from {{name}}!" FontSize="22" />
        <Button x:Name="ClickButton" Content="Click me" />
        <TextBlock x:Name="Status" />
    </StackPanel>
</Window>
"##,
            ),
            (
                "MainWindow.axaml.cs",
                r##"using Avalonia.Controls;

namespace {{Pascal}};

public partial class MainWindow : Window
{
    private int clicks;

    public MainWindow()
    {
        InitializeComponent();
        ClickButton.Click += (_, _) => Status.Text = $"Clicked {++clicks} times";
    }
}
"##,
            ),
        ],
        tests: &[],
        run: Some("dotnet run"),
        test_run: None,
        gitignore: "bin/\nobj/\n",
        main: "MainWindow.axaml",
    },
    Starter {
        title: "F# Class Library",
        subtitle: ".NET 8 · dotnet",
        language: "F#",
        build: "dotnet",
        default_name: "fsharp-library",
        files: &[
            (
                "{{Pascal}}.fsproj",
                r##"<Project Sdk="Microsoft.NET.Sdk">

  <PropertyGroup>
    <TargetFramework>net8.0</TargetFramework>
    <GenerateDocumentationFile>true</GenerateDocumentationFile>
  </PropertyGroup>

  <ItemGroup>
    <Compile Include="Library.fs" />
  </ItemGroup>

</Project>
"##,
            ),
            (
                "Library.fs",
                "namespace {{Pascal}}\n\n/// Greetings.\nmodule Greeter =\n    /// A greeting for `name`.\n    let greeting name = sprintf \"Hello, %s!\" name\n",
            ),
        ],
        tests: &[],
        run: Some("dotnet build"),
        test_run: None,
        gitignore: "bin/\nobj/\n",
        main: "Library.fs",
    },
    Starter {
        title: "F# Web API",
        subtitle: ".NET 8 · ASP.NET Core minimal API",
        language: "F#",
        build: "dotnet",
        default_name: "fsharp-api",
        files: &[
            (
                "{{Pascal}}.fsproj",
                r##"<Project Sdk="Microsoft.NET.Sdk.Web">

  <PropertyGroup>
    <TargetFramework>net8.0</TargetFramework>
  </PropertyGroup>

  <ItemGroup>
    <Compile Include="Program.fs" />
  </ItemGroup>

</Project>
"##,
            ),
            (
                "Program.fs",
                r##"open System
open Microsoft.AspNetCore.Builder

[<EntryPoint>]
let main args =
    let app = WebApplication.CreateBuilder(args).Build()
    app.MapGet("/", Func<string>(fun () -> "Hello from {{name}}!")) |> ignore
    app.MapGet("/hello/{name}", Func<string, string>(fun name -> $"Hello, {name}!")) |> ignore
    app.Run()
    0
"##,
            ),
        ],
        tests: &[],
        run: Some("dotnet run"),
        test_run: None,
        gitignore: "bin/\nobj/\n",
        main: "Program.fs",
    },
];
