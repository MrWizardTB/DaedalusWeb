//! PHP starters (the PHP edition): Symfony, a console tool, WordPress and
//! Laravel-style routing with plain PHP.

use super::Starter;

pub static STARTERS: &[Starter] = &[
    Starter {
        title: "Symfony Micro App",
        subtitle: "PHP 8.2 · Symfony 7 · MicroKernel",
        language: "PHP",
        build: "Composer",
        default_name: "symfony-app",
        files: &[
            (
                "composer.json",
                r##"{
    "name": "app/{{kebab}}",
    "type": "project",
    "require": {
        "php": ">=8.2",
        "symfony/framework-bundle": "^7.1",
        "symfony/runtime": "^7.1",
        "symfony/yaml": "^7.1"
    },
    "autoload": {
        "psr-4": { "App\\": "src/" }
    },
    "config": {
        "allow-plugins": { "symfony/runtime": true }
    }
}
"##,
            ),
            (
                "src/Kernel.php",
                r##"<?php

namespace App;

use Symfony\Bundle\FrameworkBundle\FrameworkBundle;
use Symfony\Bundle\FrameworkBundle\Kernel\MicroKernelTrait;
use Symfony\Component\DependencyInjection\Loader\Configurator\ContainerConfigurator;
use Symfony\Component\HttpFoundation\JsonResponse;
use Symfony\Component\HttpFoundation\Response;
use Symfony\Component\HttpKernel\Kernel as BaseKernel;
use Symfony\Component\Routing\Attribute\Route;

final class Kernel extends BaseKernel
{
    use MicroKernelTrait;

    public function registerBundles(): iterable
    {
        yield new FrameworkBundle();
    }

    protected function configureContainer(ContainerConfigurator $container): void
    {
        $container->extension('framework', ['secret' => 'dev-only-change-me']);
    }

    #[Route('/', name: 'home')]
    public function home(): Response
    {
        return new Response('<h1>Hello from {{name}}!</h1>');
    }

    #[Route('/hello/{name}', name: 'hello')]
    public function hello(string $name): JsonResponse
    {
        return new JsonResponse(['message' => "Hello, {$name}!"]);
    }
}
"##,
            ),
            (
                "public/index.php",
                "<?php\n\nuse App\\Kernel;\n\nrequire_once dirname(__DIR__).'/vendor/autoload_runtime.php';\n\nreturn static fn (array $context) => new Kernel($context['APP_ENV'] ?? 'dev', (bool) ($context['APP_DEBUG'] ?? true));\n",
            ),
        ],
        tests: &[],
        run: Some("sh -c \"composer install && php -S localhost:8000 -t public\""),
        test_run: None,
        gitignore: "/vendor/\n/var/\n",
        main: "src/Kernel.php",
    },
    Starter {
        title: "PHP Console App",
        subtitle: "PHP 8.2 · Symfony Console",
        language: "PHP",
        build: "Composer",
        default_name: "php-cli",
        files: &[
            (
                "composer.json",
                r##"{
    "name": "app/{{kebab}}",
    "type": "project",
    "require": {
        "php": ">=8.2",
        "symfony/console": "^7.1"
    },
    "autoload": {
        "psr-4": { "App\\": "src/" }
    },
    "bin": ["bin/console"]
}
"##,
            ),
            (
                "bin/console",
                "#!/usr/bin/env php\n<?php\n\nrequire __DIR__.'/../vendor/autoload.php';\n\nuse App\\GreetCommand;\nuse Symfony\\Component\\Console\\Application;\n\n$app = new Application('{{name}}', '0.1.0');\n$app->add(new GreetCommand());\n$app->run();\n",
            ),
            (
                "src/GreetCommand.php",
                r##"<?php

namespace App;

use Symfony\Component\Console\Attribute\AsCommand;
use Symfony\Component\Console\Command\Command;
use Symfony\Component\Console\Input\InputArgument;
use Symfony\Component\Console\Input\InputInterface;
use Symfony\Component\Console\Input\InputOption;
use Symfony\Component\Console\Output\OutputInterface;

#[AsCommand(name: 'greet', description: 'Greet someone')]
final class GreetCommand extends Command
{
    protected function configure(): void
    {
        $this
            ->addArgument('name', InputArgument::OPTIONAL, 'Who to greet', 'World')
            ->addOption('shout', 's', InputOption::VALUE_NONE, 'Greet loudly');
    }

    protected function execute(InputInterface $input, OutputInterface $output): int
    {
        $text = sprintf('Hello, %s!', $input->getArgument('name'));
        $output->writeln($input->getOption('shout') ? strtoupper($text) : $text);

        return Command::SUCCESS;
    }
}
"##,
            ),
        ],
        tests: &[],
        run: Some("sh -c \"composer install && php bin/console greet {{kebab}}\""),
        test_run: None,
        gitignore: "/vendor/\n",
        main: "src/GreetCommand.php",
    },
    Starter {
        title: "WordPress Plugin",
        subtitle: "PHP · WordPress 6 · shortcode & settings",
        language: "PHP",
        build: "None",
        default_name: "wp-plugin",
        files: &[
            (
                "{{kebab}}.php",
                r##"<?php
/**
 * Plugin Name: {{name}}
 * Description: A WordPress plugin made with Daedalus.
 * Version:     0.1.0
 * Requires PHP: 8.0
 * License:     GPL-2.0-or-later
 * Text Domain: {{kebab}}
 */

defined('ABSPATH') || exit;

/** [{{snake}}_greeting name="Ada"] prints a greeting. */
function {{snake}}_greeting_shortcode($atts): string
{
    $atts = shortcode_atts(['name' => get_option('{{snake}}_default_name', 'World')], $atts);
    return '<p class="{{kebab}}">' . esc_html(sprintf(__('Hello, %s!', '{{kebab}}'), $atts['name'])) . '</p>';
}
add_shortcode('{{snake}}_greeting', '{{snake}}_greeting_shortcode');

/** Settings → {{name}}: the default name. */
function {{snake}}_settings(): void
{
    register_setting('{{snake}}', '{{snake}}_default_name', ['sanitize_callback' => 'sanitize_text_field']);
    add_options_page('{{name}}', '{{name}}', 'manage_options', '{{kebab}}', '{{snake}}_settings_page');
}
add_action('admin_menu', '{{snake}}_settings');

function {{snake}}_settings_page(): void
{
    ?>
    <div class="wrap">
        <h1><?php echo esc_html(get_admin_page_title()); ?></h1>
        <form method="post" action="options.php">
            <?php settings_fields('{{snake}}'); ?>
            <label>Default name
                <input name="{{snake}}_default_name" value="<?php echo esc_attr(get_option('{{snake}}_default_name', 'World')); ?>">
            </label>
            <?php submit_button(); ?>
        </form>
    </div>
    <?php
}
"##,
            ),
            (
                "readme.txt",
                "=== {{name}} ===\nRequires at least: 6.0\nTested up to: 6.6\nStable tag: 0.1.0\nLicense: GPL-2.0-or-later\n\nAdds the [{{snake}}_greeting] shortcode.\n",
            ),
        ],
        tests: &[],
        run: Some("php -l {{kebab}}.php"),
        test_run: None,
        gitignore: "",
        main: "{{kebab}}.php",
    },
];
