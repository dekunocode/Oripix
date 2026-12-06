using System.ComponentModel;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Platform.Storage;
using Oripix.App.Services;
using Oripix.App.ViewModels;

namespace Oripix.App.Views;

public partial class MainWindow : Window
{
    private readonly MainWindowViewModel _viewModel;
    private IReadOnlyList<string>? _initialPaths;

    public MainWindow() : this(null)
    {
    }

    public MainWindow(IReadOnlyList<string>? initialPaths)
    {
        InitializeComponent();

        _initialPaths = initialPaths;
        _viewModel = new MainWindowViewModel(new AvaloniaPlatformInteractionService(this));
        DataContext = _viewModel;
        _viewModel.PropertyChanged += OnViewModelPropertyChanged;
        UpdatePreviewRowHeight();

        Deactivated += (_, _) => _viewModel.IsHoldingOriginalPreview = false;
        AddHandler(DragDrop.DragOverEvent, OnDragOver);
        AddHandler(DragDrop.DragLeaveEvent, OnDragLeave);
        AddHandler(DragDrop.DropEvent, OnDrop);
    }

    private void OnViewModelPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(MainWindowViewModel.IsPreviewVisible))
        {
            UpdatePreviewRowHeight();
        }
    }

    private void UpdatePreviewRowHeight()
    {
        if (WorkspaceGrid.RowDefinitions.Count >= 5)
        {
            WorkspaceGrid.RowDefinitions[4].Height = _viewModel.IsPreviewVisible
                ? new GridLength(1.15, GridUnitType.Star)
                : new GridLength(0);
        }
    }

    protected override void OnOpened(EventArgs e)
    {
        base.OnOpened(e);

        var screen = Screens.ScreenFromWindow(this) ?? Screens.Primary;
        if (screen is null)
        {
            return;
        }

        double scale = screen.Scaling > 0 ? screen.Scaling : 1.0;
        double maxW = Math.Max(MinWidth, screen.WorkingArea.Width / scale - 24);
        double maxH = Math.Max(MinHeight, screen.WorkingArea.Height / scale - 24);
        bool clamped = false;

        if (Width > maxW)
        {
            Width = maxW;
            clamped = true;
        }

        if (Height > maxH)
        {
            Height = maxH;
            clamped = true;
        }

        if (clamped)
        {
            int pxW = (int)Math.Round(Width * scale);
            int pxH = (int)Math.Round(Height * scale);
            int x = screen.WorkingArea.X + Math.Max(0, (screen.WorkingArea.Width - pxW) / 2);
            int y = screen.WorkingArea.Y + Math.Max(0, (screen.WorkingArea.Height - pxH) / 2);
            Position = new Avalonia.PixelPoint(x, y);
        }

        if (_initialPaths is { Count: > 0 } paths)
        {
            _initialPaths = null;
            _viewModel.AddPaths(paths);
        }
    }

    protected override void OnClosing(WindowClosingEventArgs e)
    {
        _viewModel.SaveSettings();
        base.OnClosing(e);
    }

    protected override void OnClosed(EventArgs e)
    {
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
