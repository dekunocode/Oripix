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

            desktop.MainWindow = new MainWindow(initialPaths is { Count: > 0 } ? initialPaths : null);
        }

        base.OnFrameworkInitializationCompleted();
    }
}
