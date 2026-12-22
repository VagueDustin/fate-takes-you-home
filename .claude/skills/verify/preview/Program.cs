// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

using System.IO;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using FateTakesYouHome.HomeAssistant;
using FateTakesYouHome.Models;
using FateTakesYouHome.Services;
using FateTakesYouHome.Tests;
using FateTakesYouHome.Theming.Rendering;
using FateTakesYouHome.Views;

namespace FateTakesYouHome.Preview;

/// <summary>
/// Shows the app's real windows against the fake server and an invented house.
/// </summary>
/// <remarks>
/// <para>
/// Running the app itself is not safe on a machine that has it installed: it shares the settings
/// file, the autostart entry and the single-instance lock, and connects to the real house.
/// </para>
/// <para>
/// So this never creates <c>App</c>, whose startup does all of that. It builds the same services
/// and windows on a plain <see cref="Application"/>, in a process whose user profile is a
/// temporary folder, and refuses to run anywhere else.
/// </para>
/// </remarks>
internal static class Program
{
    private const string ProfileVariable = "FATE_PREVIEW_PROFILE";

    private const string Token = "a-preview-token-long-enough-to-pass-validation";

    [STAThread]
    private static int Main(string[] args)
    {
        // run.ps1 makes the folder, points this process at it and deletes it afterwards.
        string? profile = Environment.GetEnvironmentVariable(ProfileVariable);

        if (string.IsNullOrEmpty(profile)
            || !AppPaths.RoamingData.StartsWith(profile, StringComparison.OrdinalIgnoreCase)
            || !AppPaths.LocalData.StartsWith(profile, StringComparison.OrdinalIgnoreCase))
        {
            Console.Error.WriteLine(
                $"Refusing to run: settings would come from {AppPaths.RoamingData}. Use run.ps1.");
            return 2;
        }

        bool stay = args.Contains("--stay");
        string shots = Path.GetFullPath(args.FirstOrDefault(a => !a.StartsWith("--")) ?? "preview-shots");
        int exitCode = 0;

        var application = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };

        foreach (string name in new[] { "Icons", "Fate", "Tiles", "Widgets" })
        {
            application.Resources.MergedDictionaries.Add(new ResourceDictionary
            {
                Source = new Uri($"pack://application:,,,/FateTakesYouHome;component/Styles/{name}.xaml"),
            });
        }

        application.Dispatcher.InvokeAsync(async () =>
        {
            try
            {
                await RunAsync(application, shots, stay);
            }
            catch (Exception ex)
            {
                Console.Error.WriteLine(ex);
                exitCode = 1;
                application.Shutdown();
            }
        });

        application.Run();
        return exitCode;
    }

    private static async Task RunAsync(Application application, string shots, bool stay)
    {
        AppPaths.EnsureCreated();

        var log = new AppLog();
        var settings = new SettingsService(log);

        await using var server = new FakeHomeAssistantServer(Token)
        {
            States = House.States,
            Areas = House.Areas,
            EntityRegistry = House.Registry,
        };

        settings.Current.ServerUrl = server.BaseUrl;
        settings.Current.ProtectedToken = SecretProtector.Protect(Token);
        settings.Current.HasCompletedOnboarding = true;
        settings.Current.CheckForUpdates = false;
        settings.Current.PinFlyoutOpen = true;
        settings.Current.Pinned = [.. House.Pinned.Select(id => new PinnedEntity { EntityId = id })];

        ThemeResourceBuilder.EmbeddedFontBaseUri =
            new Uri("pack://application:,,,/FateTakesYouHome;component/Assets/Fonts/");

        var themes = new ThemeService(log, settings, application.Resources, application.Dispatcher);
        themes.Initialise();

        await using var home = new HomeAssistantService(log, application.Dispatcher);
        var loaded = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        home.SnapshotReloaded += (_, _) => loaded.TrySetResult();

        await home.ApplyConnectionAsync(new HaConnectionOptions
        {
            BaseUrl = server.BaseUrl,
            AccessToken = Token,
        });
        await loaded.Task.WaitAsync(TimeSpan.FromSeconds(10));

        // Neither is started, so there is no tray icon and nothing looks for updates.
        var updates = new UpdateService(log, settings);
        var tray = new TrayController(log, settings, themes, home, updates);

        var window = new MainWindow(log, settings, themes, home, tray, updates)
        {
            Title = "Fate Takes You Home (preview)",
            ShowActivated = stay,
        };

        if (stay)
        {
            window.Navigate(MainWindowSection.Dashboard);
            window.Show();
            window.IsVisibleChanged += (_, e) =>
            {
                if (!(bool)e.NewValue)
                {
                    application.Shutdown();
                }
            };

            Console.WriteLine($"READY pid {Environment.ProcessId}. Close the window to finish.");
            await House.AnswerServiceCallsAsync(server);
            return;
        }

        Directory.CreateDirectory(shots);

        // Off screen, so taking pictures neither covers what is open nor takes the focus.
        window.WindowStartupLocation = WindowStartupLocation.Manual;
        window.Left = -20000;
        window.Show();

        foreach (MainWindowSection section in Enum.GetValues<MainWindowSection>())
        {
            if (section == MainWindowSection.Welcome)
            {
                continue;
            }

            window.Navigate(section);
            await Task.Delay(900);
            Save((FrameworkElement)window.Content, Path.Combine(shots, $"{section}.png"));
        }

        Console.WriteLine($"Settings, logs and themes stayed under {AppPaths.RoamingData}");
        application.Shutdown();
    }

    private static void Save(FrameworkElement element, string path)
    {
        const double Scale = 1.25;

        var target = new RenderTargetBitmap(
            (int)(element.ActualWidth * Scale),
            (int)(element.ActualHeight * Scale),
            96 * Scale,
            96 * Scale,
            PixelFormats.Pbgra32);

        // The window is see-through so that Windows can blur the desktop behind it. A picture has no
        // desktop, so stand in a dark one.
        var backdrop = new DrawingVisual();

        using (DrawingContext context = backdrop.RenderOpen())
        {
            context.DrawRectangle(
                new SolidColorBrush(Color.FromRgb(0x0B, 0x10, 0x20)),
                null,
                new Rect(0, 0, element.ActualWidth, element.ActualHeight));
        }

        target.Render(backdrop);
        target.Render(element);

        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(target));

        using FileStream file = File.Create(path);
        encoder.Save(file);
        Console.WriteLine(path);
    }
}
