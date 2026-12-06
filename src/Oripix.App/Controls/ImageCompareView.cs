using System.Globalization;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Data;
using Avalonia.Input;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Oripix.Core.Localization;

namespace Oripix.App.Controls;

public enum CompareViewMode
{
    Split = 0,
    SideBySide = 1,
    Diff = 2,
}

public enum PreviewBackdropMode
{
    Checkerboard = 0,
    Light = 1,
    Dark = 2,
    GreenScreen = 3,
}

public sealed class ImageCompareView : Control
{
    public static readonly StyledProperty<Bitmap?> BeforeBitmapProperty =
        AvaloniaProperty.Register<ImageCompareView, Bitmap?>(nameof(BeforeBitmap));

    public static readonly StyledProperty<Bitmap?> AfterBitmapProperty =
        AvaloniaProperty.Register<ImageCompareView, Bitmap?>(nameof(AfterBitmap));

    public static readonly StyledProperty<Bitmap?> DiffBitmapProperty =
        AvaloniaProperty.Register<ImageCompareView, Bitmap?>(nameof(DiffBitmap));

    public static readonly StyledProperty<CompareViewMode> ViewModeProperty =
        AvaloniaProperty.Register<ImageCompareView, CompareViewMode>(nameof(ViewMode), CompareViewMode.Split);

    public static readonly StyledProperty<PreviewBackdropMode> BackdropModeProperty =
        AvaloniaProperty.Register<ImageCompareView, PreviewBackdropMode>(nameof(BackdropMode), PreviewBackdropMode.Checkerboard);

    public static readonly StyledProperty<double> SplitRatioProperty =
        AvaloniaProperty.Register<ImageCompareView, double>(
            nameof(SplitRatio),
            0.5,
            defaultBindingMode: BindingMode.TwoWay,
            coerce: (_, v) => Math.Clamp(v, 0.02, 0.98));

    public static readonly StyledProperty<double> ZoomFactorProperty =
        AvaloniaProperty.Register<ImageCompareView, double>(
            nameof(ZoomFactor),
            1.0,
            defaultBindingMode: BindingMode.TwoWay,
            coerce: (_, v) => Math.Clamp(v, 0.1, 16.0));

    public static readonly StyledProperty<bool> IsFitToViewProperty =
        AvaloniaProperty.Register<ImageCompareView, bool>(
            nameof(IsFitToView),
            true,
            defaultBindingMode: BindingMode.TwoWay);

    public static readonly StyledProperty<string> BeforeLabelProperty =
        AvaloniaProperty.Register<ImageCompareView, string>(nameof(BeforeLabel), "Before");

    public static readonly StyledProperty<string> AfterLabelProperty =
        AvaloniaProperty.Register<ImageCompareView, string>(nameof(AfterLabel), "After");

    public static readonly StyledProperty<bool> IsHoldingOriginalProperty =
        AvaloniaProperty.Register<ImageCompareView, bool>(nameof(IsHoldingOriginal));

    private static readonly IBrush LightBrush = new SolidColorBrush(Color.Parse("#F3F3F3"));
    private static readonly IBrush DarkBrush = new SolidColorBrush(Color.Parse("#191919"));
    private static readonly IBrush GreenBrush = new SolidColorBrush(Color.Parse("#00C853"));
    private static readonly IBrush CheckerLightBrush = new SolidColorBrush(Color.Parse("#E6E6E6"));
    private static readonly IBrush CheckerDarkBrush = new SolidColorBrush(Color.Parse("#C8C8C8"));
    private static readonly IBrush CheckerBrush = BuildCheckerBrush();

    private static readonly IBrush PillBackground = new SolidColorBrush(Color.Parse("#B8141418"));
    private static readonly IBrush PillTextBrush = Brushes.White;
    private static readonly IBrush EmptyTextBrush = new SolidColorBrush(Color.Parse("#B0FFFFFF"));
    private static readonly IPen DividerDarkPen = new Pen(new SolidColorBrush(Color.Parse("#AA000000")), 3.0);
    private static readonly IPen DividerLightPen = new Pen(Brushes.White, 1.5);
    private static readonly IPen SideSeparatorPen = new Pen(new SolidColorBrush(Color.Parse("#88FFFFFF")), 1.0);

    private Vector _panOffset;
    private bool _draggingDivider;
    private bool _draggingPan;
    private Point _lastPointerPos;

    static ImageCompareView()
    {
        AffectsRender<ImageCompareView>(
            BeforeBitmapProperty,
            AfterBitmapProperty,
            DiffBitmapProperty,
            ViewModeProperty,
            BackdropModeProperty,
            SplitRatioProperty,
            ZoomFactorProperty,
            IsFitToViewProperty,
            BeforeLabelProperty,
            AfterLabelProperty,
            IsHoldingOriginalProperty);
    }

    public ImageCompareView()
    {
        ClipToBounds = true;
    }

    protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
    {
        base.OnAttachedToVisualTree(e);
        AppStrings.Current.LanguageChanged += OnLanguageChanged;
    }

    protected override void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e)
    {
        AppStrings.Current.LanguageChanged -= OnLanguageChanged;
        base.OnDetachedFromVisualTree(e);
    }

    private void OnLanguageChanged(object? sender, EventArgs e) => InvalidateVisual();

    public Bitmap? BeforeBitmap
    {
        get => GetValue(BeforeBitmapProperty);
        set => SetValue(BeforeBitmapProperty, value);
    }

    public Bitmap? AfterBitmap
    {
        get => GetValue(AfterBitmapProperty);
        set => SetValue(AfterBitmapProperty, value);
    }

    public Bitmap? DiffBitmap
    {
        get => GetValue(DiffBitmapProperty);
        set => SetValue(DiffBitmapProperty, value);
    }

    public CompareViewMode ViewMode
    {
        get => GetValue(ViewModeProperty);
        set => SetValue(ViewModeProperty, value);
    }

    public PreviewBackdropMode BackdropMode
    {
        get => GetValue(BackdropModeProperty);
        set => SetValue(BackdropModeProperty, value);
    }

    public double SplitRatio
    {
        get => GetValue(SplitRatioProperty);
        set => SetValue(SplitRatioProperty, value);
    }

    public double ZoomFactor
    {
        get => GetValue(ZoomFactorProperty);
        set => SetValue(ZoomFactorProperty, value);
    }

    public bool IsFitToView
    {
        get => GetValue(IsFitToViewProperty);
        set => SetValue(IsFitToViewProperty, value);
    }

    public string BeforeLabel
    {
        get => GetValue(BeforeLabelProperty);
        set => SetValue(BeforeLabelProperty, value);
    }

    public string AfterLabel
    {
        get => GetValue(AfterLabelProperty);
        set => SetValue(AfterLabelProperty, value);
    }

    public bool IsHoldingOriginal
    {
        get => GetValue(IsHoldingOriginalProperty);
        set => SetValue(IsHoldingOriginalProperty, value);
    }

    public void SetFitToView()
    {
        _panOffset = default;
        IsFitToView = true;
        InvalidateVisual();
    }

    public void SetZoom(double factor)
    {
        IsFitToView = false;
        ZoomFactor = Math.Clamp(factor, 0.1, 16.0);
        InvalidateVisual();
    }

    protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
    {
        base.OnPropertyChanged(change);
        if (change.Property == BeforeBitmapProperty && change.OldValue is null && change.NewValue is not null)
        {
            _panOffset = default;
        }
        else if (change.Property == IsFitToViewProperty && change.NewValue is true)
        {
            _panOffset = default;
        }
    }

    protected override void OnPointerWheelChanged(PointerWheelEventArgs e)
    {
        base.OnPointerWheelChanged(e);
        if (BeforeBitmap is null || Bounds.Width <= 0 || Bounds.Height <= 0)
        {
            return;
        }

        double delta = e.Delta.Y;
        if (Math.Abs(delta) < 0.001)
        {
            return;
        }

        Point pos = e.GetPosition(this);
        Rect activeViewport = GetActiveViewportRect(pos);
        double oldScale = GetEffectiveScale(BeforeBitmap, activeViewport);

        double zoomStep = delta > 0 ? 1.15 : 1.0 / 1.15;
        double newScale = Math.Clamp(oldScale * zoomStep, 0.1, 16.0);

        Point viewCenter = activeViewport.Center;
        Vector fromCenter = pos - viewCenter - _panOffset;
        double ratio = newScale / oldScale;
        _panOffset = pos - viewCenter - fromCenter * ratio;

        IsFitToView = false;
        ZoomFactor = newScale;
        InvalidateVisual();
        e.Handled = true;
    }

    protected override void OnPointerPressed(PointerPressedEventArgs e)
    {
        base.OnPointerPressed(e);
        if (BeforeBitmap is null)
        {
            return;
        }

        PointerPoint point = e.GetCurrentPoint(this);
        if (!point.Properties.IsLeftButtonPressed)
        {
            return;
        }

        if (e.ClickCount == 2)
        {
            SetFitToView();
            e.Handled = true;
            return;
        }

        Point pos = point.Position;
        _lastPointerPos = pos;

        if (ViewMode == CompareViewMode.Split && IsNearDivider(pos.X))
        {
            _draggingDivider = true;
            e.Pointer.Capture(this);
            e.Handled = true;
            return;
        }

        _draggingPan = true;
        e.Pointer.Capture(this);
        e.Handled = true;
    }

    protected override void OnPointerMoved(PointerEventArgs e)
    {
        base.OnPointerMoved(e);
        Point pos = e.GetPosition(this);

        if (_draggingDivider && Bounds.Width > 0)
        {
            SplitRatio = Math.Clamp(pos.X / Bounds.Width, 0.02, 0.98);
            e.Handled = true;
            return;
        }

        if (_draggingPan)
        {
            _panOffset += pos - _lastPointerPos;
            _lastPointerPos = pos;
            InvalidateVisual();
            e.Handled = true;
            return;
        }

        if (BeforeBitmap is not null)
        {
            Cursor = ViewMode == CompareViewMode.Split && IsNearDivider(pos.X)
                ? new Cursor(StandardCursorType.SizeWestEast)
                : new Cursor(StandardCursorType.Hand);
        }
        else
        {
            Cursor = Cursor.Default;
        }
    }

    protected override void OnPointerReleased(PointerReleasedEventArgs e)
    {
        base.OnPointerReleased(e);
        EndDrag(e.Pointer);
    }

    protected override void OnPointerCaptureLost(PointerCaptureLostEventArgs e)
    {
        base.OnPointerCaptureLost(e);
        _draggingDivider = false;
        _draggingPan = false;
    }

    private void EndDrag(IPointer pointer)
    {
        if (_draggingDivider || _draggingPan)
        {
            _draggingDivider = false;
            _draggingPan = false;
            if (Equals(pointer.Captured, this))
            {
                pointer.Capture(null);
            }
        }
    }

    private bool IsNearDivider(double pointerX)
    {
        double splitX = Bounds.Width * SplitRatio;
        return Math.Abs(pointerX - splitX) <= 12.0;
    }

    private Rect GetActiveViewportRect(Point pos)
    {
        Rect full = new(0, 0, Bounds.Width, Bounds.Height);
        if (ViewMode != CompareViewMode.SideBySide)
        {
            return full;
        }

        double halfW = Bounds.Width * 0.5;
        return pos.X <= halfW
            ? new Rect(0, 0, halfW, Bounds.Height)
            : new Rect(halfW, 0, Bounds.Width - halfW, Bounds.Height);
    }

    private double GetEffectiveScale(Bitmap referenceBitmap, Rect viewport)
    {
        if (!IsFitToView)
        {
            return ZoomFactor;
        }

        double pad = 24.0;
        double availW = Math.Max(32.0, viewport.Width - pad);
        double availH = Math.Max(32.0, viewport.Height - pad);
        double sx = availW / Math.Max(1, referenceBitmap.PixelSize.Width);
        double sy = availH / Math.Max(1, referenceBitmap.PixelSize.Height);
        return Math.Clamp(Math.Min(sx, sy), 0.05, 8.0);
    }

    public override void Render(DrawingContext context)
    {
        base.Render(context);
        Rect bounds = new(0, 0, Bounds.Width, Bounds.Height);
        if (bounds.Width <= 0 || bounds.Height <= 0)
        {
            return;
        }

        DrawBackdrop(context, bounds);

        if (BeforeBitmap is null)
        {
            DrawEmptyMessage(context, bounds);
            return;
        }

        Bitmap before = BeforeBitmap;
        Bitmap after = AfterBitmap ?? before;

        if (IsHoldingOriginal)
        {
            RenderHoldOriginal(context, bounds, before);
            return;
        }

        switch (ViewMode)
        {
            case CompareViewMode.Split:
                RenderSplit(context, bounds, before, after);
                break;

            case CompareViewMode.SideBySide:
                RenderSideBySide(context, bounds, before, after);
                break;

            case CompareViewMode.Diff:
                RenderDiff(context, bounds, DiffBitmap ?? after);
                break;
        }
    }

    private void DrawBackdrop(DrawingContext context, Rect bounds)
    {
        IBrush brush = BackdropMode switch
        {
            PreviewBackdropMode.Light => LightBrush,
            PreviewBackdropMode.Dark => DarkBrush,
            PreviewBackdropMode.GreenScreen => GreenBrush,
            _ => CheckerBrush,
        };
        context.FillRectangle(brush, bounds);
    }

    private void RenderSplit(DrawingContext context, Rect bounds, Bitmap before, Bitmap after)
    {
        double scale = GetEffectiveScale(before, bounds);

        Rect destBefore = ComputeDestRect(before, bounds, scale);
        Rect destAfter = ComputeDestRect(after, bounds, scale);

        double splitX = Math.Clamp(bounds.Width * SplitRatio, 1, bounds.Width - 1);
        Rect leftClip = new(0, 0, splitX, bounds.Height);
        Rect rightClip = new(splitX, 0, bounds.Width - splitX, bounds.Height);

        using (context.PushRenderOptions(CreateBitmapRenderOptions(scale)))
        {
            using (context.PushClip(leftClip))
            {
                context.DrawImage(before, destBefore);
            }

            using (context.PushClip(rightClip))
            {
                context.DrawImage(after, destAfter);
            }
        }

        // Divider line + handle grip
        Point top = new(splitX, 0);
        Point bottom = new(splitX, bounds.Height);
        context.DrawLine(DividerDarkPen, top, bottom);
        context.DrawLine(DividerLightPen, top, bottom);

        double midY = bounds.Height * 0.5;
        Rect pillRect = new(splitX - 15, midY - 12, 30, 24);
        context.DrawRectangle(PillBackground, DividerLightPen, pillRect, 12, 12);
        DrawCenteredText(context, "◀ ▶", pillRect, 10, PillTextBrush);

        DrawCornerPill(context, BeforeLabel, new Point(10, 10), alignRight: false, bounds);
        DrawCornerPill(context, AfterLabel, new Point(bounds.Width - 10, 10), alignRight: true, bounds);
    }

    private void RenderSideBySide(DrawingContext context, Rect bounds, Bitmap before, Bitmap after)
    {
        double halfW = bounds.Width * 0.5;
        Rect leftHalf = new(0, 0, halfW, bounds.Height);
        Rect rightHalf = new(halfW, 0, bounds.Width - halfW, bounds.Height);

        double scale = GetEffectiveScale(before, leftHalf);

        Rect destLeft = ComputeDestRect(before, leftHalf, scale);
        Rect destRight = ComputeDestRect(after, rightHalf, scale);

        using (context.PushRenderOptions(CreateBitmapRenderOptions(scale)))
        {
            using (context.PushClip(leftHalf))
            {
                context.DrawImage(before, destLeft);
            }

            using (context.PushClip(rightHalf))
            {
                context.DrawImage(after, destRight);
            }
        }

        using (context.PushClip(leftHalf))
        {
            DrawCornerPill(context, BeforeLabel, new Point(10, 10), alignRight: false, leftHalf);
        }

        using (context.PushClip(rightHalf))
        {
            DrawCornerPill(context, AfterLabel, new Point(halfW + 10, 10), alignRight: false, rightHalf);
        }

        context.DrawLine(SideSeparatorPen, new Point(halfW, 0), new Point(halfW, bounds.Height));
    }

    private void RenderDiff(DrawingContext context, Rect bounds, Bitmap diff)
    {
        double scale = GetEffectiveScale(diff, bounds);
        Rect dest = ComputeDestRect(diff, bounds, scale);

        using (context.PushRenderOptions(CreateBitmapRenderOptions(scale)))
        {
            context.DrawImage(diff, dest);
        }

        DrawCornerPill(
            context,
            AppStrings.Current.T("差分ヒートマップ（暗いほど一致 / 明るいほど差あり）", "Diff Heatmap (darker = match / brighter = diff)"),
            new Point(10, 10),
            alignRight: false,
            bounds);
    }

    private void RenderHoldOriginal(DrawingContext context, Rect bounds, Bitmap before)
    {
        Rect refViewport = ViewMode == CompareViewMode.SideBySide
            ? new Rect(0, 0, bounds.Width * 0.5, bounds.Height)
            : bounds;
        double scale = GetEffectiveScale(before, refViewport);
        Rect dest = ComputeDestRect(before, bounds, scale);

        using (context.PushRenderOptions(CreateBitmapRenderOptions(scale)))
        {
            context.DrawImage(before, dest);
        }

        DrawCornerPill(
            context,
            AppStrings.Current.T("元画像（Space キー比較中）", "Original (holding Space)"),
            new Point(10, 10),
            alignRight: false,
            bounds);
    }

    private static RenderOptions CreateBitmapRenderOptions(double effectiveScale)
        => new()
        {
            BitmapInterpolationMode = effectiveScale >= 2.0
                ? BitmapInterpolationMode.None
                : BitmapInterpolationMode.HighQuality,
        };

    private Rect ComputeDestRect(Bitmap bmp, Rect viewport, double scale)
    {
        double w = bmp.PixelSize.Width * scale;
        double h = bmp.PixelSize.Height * scale;
        Point center = viewport.Center + _panOffset;
        return new Rect(center.X - w * 0.5, center.Y - h * 0.5, w, h);
    }

    private static void DrawCornerPill(DrawingContext context, string text, Point anchor, bool alignRight, Rect clipArea)
    {
        if (string.IsNullOrWhiteSpace(text))
        {
            return;
        }

        var ft = new FormattedText(
            text,
            CultureInfo.CurrentUICulture,
            FlowDirection.LeftToRight,
            Typeface.Default,
            11.5,
            PillTextBrush);

        double padX = 8;
        double padY = 4;
        double pillW = ft.Width + padX * 2;
        double pillH = ft.Height + padY * 2;
        double x = alignRight ? anchor.X - pillW : anchor.X;
        double y = anchor.Y;

        if (x + pillW > clipArea.Right - 4)
        {
            x = Math.Max(clipArea.Left + 4, clipArea.Right - pillW - 4);
        }

        var rect = new Rect(x, y, pillW, pillH);
        context.DrawRectangle(PillBackground, null, rect, 6, 6);
        context.DrawText(ft, new Point(x + padX, y + padY));
    }

    private static void DrawCenteredText(DrawingContext context, string text, Rect rect, double fontSize, IBrush brush)
    {
        var ft = new FormattedText(
            text,
            CultureInfo.CurrentUICulture,
            FlowDirection.LeftToRight,
            Typeface.Default,
            fontSize,
            brush);

        Point origin = new(
            rect.Center.X - ft.Width * 0.5,
            rect.Center.Y - ft.Height * 0.5);
        context.DrawText(ft, origin);
    }

    private static void DrawEmptyMessage(DrawingContext context, Rect bounds)
    {
        var bgRect = new Rect(bounds.Center.X - 210, bounds.Center.Y - 22, 420, 44);
        context.DrawRectangle(PillBackground, null, bgRect, 10, 10);
        DrawCenteredText(
            context,
            AppStrings.Current.T("キューから画像を選択すると前後比較プレビューを表示します", "Select an image from the queue for live comparison"),
            bgRect,
            13,
            EmptyTextBrush);
    }

    private static DrawingBrush BuildCheckerBrush()
    {
        var lightGeo = new GeometryGroup();
        lightGeo.Children.Add(new RectangleGeometry(new Rect(0, 0, 8, 8)));
        lightGeo.Children.Add(new RectangleGeometry(new Rect(8, 8, 8, 8)));

        var darkGeo = new GeometryGroup();
        darkGeo.Children.Add(new RectangleGeometry(new Rect(8, 0, 8, 8)));
        darkGeo.Children.Add(new RectangleGeometry(new Rect(0, 8, 8, 8)));

        var group = new DrawingGroup();
        group.Children.Add(new GeometryDrawing { Brush = CheckerLightBrush, Geometry = lightGeo });
        group.Children.Add(new GeometryDrawing { Brush = CheckerDarkBrush, Geometry = darkGeo });

        return new DrawingBrush(group)
        {
            TileMode = TileMode.Tile,
            SourceRect = new RelativeRect(0, 0, 16, 16, RelativeUnit.Absolute),
            DestinationRect = new RelativeRect(0, 0, 16, 16, RelativeUnit.Absolute),
        };
    }
}
