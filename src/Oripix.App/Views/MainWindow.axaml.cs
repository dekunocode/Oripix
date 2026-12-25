using System.ComponentModel;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Platform.Storage;
using Oripix.App.Services;
using Oripix.App.ViewModels;
using Oripix.Core.Services;

namespace Oripix.App.Views;

public partial class MainWindow : Window
{
    private readonly MainWindowViewModel _viewModel;
    private IReadOnlyList<string>? _initialPaths;
    private readonly string? _simulatedUpdateVersion;
    private double _lastNormalWidth = AppSettingsService.DefaultWindowWidth;
    private double _lastNormalHeight = AppSettingsService.DefaultWindowHeight;
    private double _previewSplitRatio = AppSettingsService.DefaultPreviewSplitRatio;
    private bool _allowCloseWhileRunning;
    private bool _confirmingClose;

    public MainWindow() : this(null, null)
    {
    }

    public MainWindow(IReadOnlyList<string>? initialPaths, string? simulatedUpdateVersion = null)
    {
        InitializeComponent();

        _initialPaths = initialPaths;
        _simulatedUpdateVersion = simulatedUpdateVersion;
        _viewModel = new MainWindowViewModel(new AvaloniaPlatformInteractionService(this));
        DataContext = _viewModel;
        _viewModel.PropertyChanged += OnViewModelPropertyChanged;

        _previewSplitRatio = Math.Clamp(
            double.IsFinite(_viewModel.SavedPreviewSplitRatio) && _viewModel.SavedPreviewSplitRatio > 0
                ? _viewModel.SavedPreviewSplitRatio
                : AppSettingsService.DefaultPreviewSplitRatio,
            AppSettingsService.MinPreviewSplitRatio,
            AppSettingsService.MaxPreviewSplitRatio);
        UpdatePreviewRowHeight();

        PropertyChanged += OnWindowPropertyChanged;
        Deactivated += (_, _) => _viewModel.IsHoldingOriginalPreview = false;
        AddHandler(DragDrop.DragOverEvent, OnDragOver);
        AddHandler(DragDrop.DragLeaveEvent, OnDragLeave);
        AddHandler(DragDrop.DropEvent, OnDrop);
    }

    private void OnWindowPropertyChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
    {
        if (WindowState == WindowState.Normal
            && (e.Property == WidthProperty || e.Property == HeightProperty || e.Property == BoundsProperty))
        {
            if (double.IsFinite(Width) && Width >= MinWidth)
            {
                _lastNormalWidth = Width;
            }

            if (double.IsFinite(Height) && Height >= MinHeight)
            {
                _lastNormalHeight = Height;
            }
        }
    }

    private void OnViewModelPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(MainWindowViewModel.IsPreviewVisible))
        {
            if (!_viewModel.IsPreviewVisible)
            {
                CaptureCurrentPreviewSplitRatio();
            }

            UpdatePreviewRowHeight();
        }
    }

    private void UpdatePreviewRowHeight()
    {
        if (WorkspaceGrid.RowDefinitions.Count >= 5)
        {
            if (_viewModel.IsPreviewVisible)
            {
                WorkspaceGrid.RowDefinitions[2].Height = new GridLength(1.0, GridUnitType.Star);
                WorkspaceGrid.RowDefinitions[4].Height = new GridLength(_previewSplitRatio, GridUnitType.Star);
            }
            else
            {
                WorkspaceGrid.RowDefinitions[2].Height = new GridLength(1.0, GridUnitType.Star);
                WorkspaceGrid.RowDefinitions[4].Height = new GridLength(0);
            }
        }
    }

    private void CaptureCurrentPreviewSplitRatio()
    {
        if (WorkspaceGrid.RowDefinitions.Count >= 5 && _viewModel.IsPreviewVisible)
        {
            double queueH = WorkspaceGrid.RowDefinitions[2].ActualHeight;
            double previewH = WorkspaceGrid.RowDefinitions[4].ActualHeight;
            if (queueH > 40 && previewH > 40)
            {
                _previewSplitRatio = Math.Clamp(
                    previewH / queueH,
                    AppSettingsService.MinPreviewSplitRatio,
                    AppSettingsService.MaxPreviewSplitRatio);
            }
        }
    }

    protected override void OnOpened(EventArgs e)
    {
        base.OnOpened(e);

        var screen = Screens.ScreenFromWindow(this) ?? Screens.Primary;
        if (screen is not null)
        {
            double scale = screen.Scaling > 0 ? screen.Scaling : 1.0;
            double workW = screen.WorkingArea.Width / scale;
            double workH = screen.WorkingArea.Height / scale;

            var layout = AppSettingsService.NormalizeWindowLayout(
                new Core.Models.AppSettings
                {
                    WindowWidth = _viewModel.SavedWindowWidth,
                    WindowHeight = _viewModel.SavedWindowHeight,
                    WindowMaximized = _viewModel.SavedWindowMaximized,
                    RightPanelWidth = _viewModel.SavedRightPanelWidth,
                    PreviewSplitRatio = _viewModel.SavedPreviewSplitRatio,
                },
                workW,
                workH);

            Width = layout.Width;
            Height = layout.Height;
            _lastNormalWidth = layout.Width;
            _lastNormalHeight = layout.Height;
            _previewSplitRatio = layout.PreviewSplitRatio;

            if (MainLayoutGrid.ColumnDefinitions.Count >= 3)
            {
                MainLayoutGrid.ColumnDefinitions[2].Width = new GridLength(layout.RightPanelWidth, GridUnitType.Pixel);
            }

            UpdatePreviewRowHeight();

            int pxW = (int)Math.Round(Width * scale);
            int pxH = (int)Math.Round(Height * scale);
            int x = screen.WorkingArea.X + Math.Max(0, (screen.WorkingArea.Width - pxW) / 2);
            int y = screen.WorkingArea.Y + Math.Max(0, (screen.WorkingArea.Height - pxH) / 2);
            Position = new PixelPoint(x, y);

            if (layout.Maximized)
            {
                WindowState = WindowState.Maximized;
            }
        }

        if (_initialPaths is { Count: > 0 } paths)
        {
            _initialPaths = null;
            _viewModel.AddPaths(paths);
        }

        if (!string.IsNullOrWhiteSpace(_simulatedUpdateVersion))
        {
            _viewModel.SetSimulatedUpdateForQa(_simulatedUpdateVersion);
        }
        else
        {
            _viewModel.StartAutoUpdateCheckIfDue();
        }
    }

    protected override void OnClosing(WindowClosingEventArgs e)
    {
        if (_viewModel.IsRunning && !_allowCloseWhileRunning)
        {
            e.Cancel = true;
            if (!_confirmingClose)
            {
                _confirmingClose = true;
                _ = ConfirmCloseWhileRunningAsync();
            }

            return;
        }

        CaptureWindowLayoutToViewModel();
        _viewModel.SaveSettings();
        base.OnClosing(e);
    }

    private async Task ConfirmCloseWhileRunningAsync()
    {
        try
        {
            bool confirmed = await _viewModel.ConfirmCloseWhileRunningAsync();
            if (confirmed)
            {
                _viewModel.CancelCompressionCommand.Execute(null);
                _allowCloseWhileRunning = true;
                Close();
            }
        }
        finally
        {
            _confirmingClose = false;
        }
    }

    private void CaptureWindowLayoutToViewModel()
    {
        CaptureCurrentPreviewSplitRatio();

        bool isMax = WindowState == WindowState.Maximized;
        double normalW = isMax ? _lastNormalWidth : (double.IsFinite(Width) && Width >= MinWidth ? Width : _lastNormalWidth);
        double normalH = isMax ? _lastNormalHeight : (double.IsFinite(Height) && Height >= MinHeight ? Height : _lastNormalHeight);

        _viewModel.SavedWindowWidth = Math.Round(normalW);
        _viewModel.SavedWindowHeight = Math.Round(normalH);
        _viewModel.SavedWindowMaximized = isMax;
        _viewModel.SavedPreviewSplitRatio = Math.Round(_previewSplitRatio, 3);

        if (MainLayoutGrid.ColumnDefinitions.Count >= 3)
        {
            double rightW = MainLayoutGrid.ColumnDefinitions[2].ActualWidth;
            if (rightW <= 0)
            {
                rightW = MainLayoutGrid.ColumnDefinitions[2].Width.Value;
            }

            if (double.IsFinite(rightW) && rightW > 0)
            {
                _viewModel.SavedRightPanelWidth = Math.Clamp(
                    Math.Round(rightW),
                    AppSettingsService.MinRightPanelWidth,
                    AppSettingsService.MaxRightPanelWidth);
            }
        }
    }

    protected override void OnClosed(EventArgs e)
    {
        PropertyChanged -= OnWindowPropertyChanged;
        _viewModel.PropertyChanged -= OnViewModelPropertyChanged;
        _viewModel.Dispose();
        base.OnClosed(e);
    }

    protected override void OnKeyDown(KeyEventArgs e)
    {
        IInputElement? focused = TopLevel.GetTopLevel(this)?.FocusManager?.GetFocusedElement();

        if (e.Key == Key.Delete && _viewModel.SelectedItem is not null && focused is not TextBox)
        {
            _viewModel.RemoveItemCommand.Execute(_viewModel.SelectedItem);
            e.Handled = true;
            return;
        }

        if (e.Key == Key.C && e.KeyModifiers.HasFlag(KeyModifiers.Control) && focused is not TextBox)
        {
            if (_viewModel.CopyCompressedImageCommand.CanExecute(null))
            {
                _viewModel.CopyCompressedImageCommand.Execute(null);
                e.Handled = true;
                return;
            }
        }

        if (e.Key == Key.Space
            && e.KeyModifiers == KeyModifiers.None
            && _viewModel.IsPreviewVisible
            && focused is not (TextBox or Button or ComboBox or ToggleButton or CheckBox or Slider))
        {
            _viewModel.IsHoldingOriginalPreview = true;
            e.Handled = true;
            return;
        }

        base.OnKeyDown(e);
    }

    protected override void OnKeyUp(KeyEventArgs e)
    {
        if (e.Key == Key.Space && _viewModel.IsHoldingOriginalPreview)
        {
            _viewModel.IsHoldingOriginalPreview = false;
            e.Handled = true;
            return;
        }

        base.OnKeyUp(e);
    }

    private void OnDragOver(object? sender, DragEventArgs e)
    {
        bool hasFiles = e.DataTransfer.Formats.Contains(DataFormat.File);
        e.DragEffects = hasFiles ? DragDropEffects.Copy : DragDropEffects.None;
        _viewModel.IsDragOver = hasFiles;
    }

    private void OnDragLeave(object? sender, DragEventArgs e)
    {
        _viewModel.IsDragOver = false;
    }

    private void OnDrop(object? sender, DragEventArgs e)
    {
        _viewModel.IsDragOver = false;
        var items = e.DataTransfer.TryGetFiles();
        if (items is null)
        {
            return;
        }

        var paths = new List<string>();
        foreach (IStorageItem item in items)
        {
            string? local = item.TryGetLocalPath() ?? (item.Path.IsFile ? item.Path.LocalPath : null);
            if (!string.IsNullOrWhiteSpace(local))
            {
                paths.Add(local);
            }
        }

        if (paths.Count > 0)
        {
            _viewModel.AddPaths(paths);
        }
    }
}
