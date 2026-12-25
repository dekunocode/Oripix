using Avalonia;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
using Oripix.App.Views;

namespace Oripix.App;

public partial class App : Application
{
    public override void Initialize()
    {
        AvaloniaXamlLoader.Load(this);
    }

    public override void OnFrameworkInitializationCompleted()
    {
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
        {
            List<string>? initialPaths = desktop.Args?
                .Where(a => !string.IsNullOrWhiteSpace(a) && !a.StartsWith("--", StringComparison.Ordinal))
                .Where(a => File.Exists(a) || Directory.Exists(a))
                .ToList();

            string? simulatedUpdateVersion = desktop.Args?
                .FirstOrDefault(a => a.StartsWith("--simulate-update=", StringComparison.OrdinalIgnoreCase))
                ?.Split('=', 2)[1]
                .Trim();

            desktop.MainWindow = new MainWindow(
                initialPaths is { Count: > 0 } ? initialPaths : null,
                string.IsNullOrWhiteSpace(simulatedUpdateVersion) ? null : simulatedUpdateVersion);
        }

        base.OnFrameworkInitializationCompleted();
    }
}
