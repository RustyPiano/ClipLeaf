using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Windows.Automation;
using System.Windows.Forms;

public static class Desktop
{
    [StructLayout(LayoutKind.Sequential)]
    struct Point32 { public int X, Y; }

    [StructLayout(LayoutKind.Sequential)]
    struct Rect32 { public int Left, Top, Right, Bottom; }

    [StructLayout(LayoutKind.Sequential)]
    struct GuiThreadInfo
    {
        public int Size, Flags;
        public IntPtr Active, Focus, Capture, MenuOwner, MoveSize, Caret;
        public Rect32 CaretRect;
    }

    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref GuiThreadInfo info);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr window, StringBuilder name, int size);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point32 point);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr window, uint flags);

    public static readonly List<string> Seen = new List<string>();

    delegate void EventProc(IntPtr hook, uint kind, IntPtr window, int target, int child, uint thread, uint time);
    [DllImport("user32.dll")] static extern IntPtr SetWinEventHook(uint first, uint last, IntPtr module, EventProc proc, uint process, uint thread, uint flags);
    static EventProc listener;

    static Desktop() { SetProcessDPIAware(); }

    public static void Listen()
    {
        listener = (hook, kind, window, target, child, thread, time) =>
        {
            var line = "event " + kind + " " + ClassOf(window) + " thread " + thread;
            lock (Seen) Seen.Add(line);
        };
        var pump = new Thread(() =>
        {
            SetWinEventHook(8, 15, IntPtr.Zero, listener, 0, 0, 0);
            Application.Run();
        });
        pump.IsBackground = true;
        pump.SetApartmentState(ApartmentState.STA);
        pump.Start();
        Thread.Sleep(300);
    }

    static void Drain(string label)
    {
        lock (Seen)
        {
            foreach (var line in Seen) Console.WriteLine(label + " " + line);
            Seen.Clear();
        }
    }

    static string ClassOf(IntPtr window)
    {
        if (window == IntPtr.Zero) return "none";
        var name = new StringBuilder(128);
        GetClassName(window, name, 128);
        return name.ToString();
    }

    static string Capture(uint thread)
    {
        var info = new GuiThreadInfo { Size = Marshal.SizeOf(typeof(GuiThreadInfo)) };
        return GetGUIThreadInfo(thread, ref info) ? ClassOf(info.Capture) : "error " + Marshal.GetLastWin32Error();
    }

    public static void Move(int x, int y)
    {
        SetCursorPos(x, y);
        mouse_event(1, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(12);
    }

    public static void Glide(int fromX, int fromY, int toX, int toY, int steps)
    {
        for (var i = 1; i <= steps; i++) Move(fromX + (toX - fromX) * i / steps, fromY + (toY - fromY) * i / steps);
    }

    public static void Press() { mouse_event(2, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(80); }
    public static void Release() { mouse_event(4, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(80); }

    public static void Probe(string label, int x, int y)
    {
        Move(x, y);
        var window = WindowFromPoint(new Point32 { X = x, Y = y });
        uint process;
        var under = GetWindowThreadProcessId(window, out process);
        var root = GetWindowThreadProcessId(GetAncestor(window, 2), out process);
        Press();
        for (var i = 1; i <= 12; i++)
        {
            Move(x + i * 8, y + i * 5);
            if (i % 4 != 0) continue;
            Console.WriteLine(label + " step " + i + " under=" + ClassOf(window) + " | under-thread " + Capture(under)
                + " | root-thread " + Capture(root) + " | foreground " + Capture(0));
        }
        Release();
        Thread.Sleep(400);
        Drain(label);
    }

    public static System.Windows.Rect Find(string name, int timeout)
    {
        var until = DateTime.UtcNow.AddMilliseconds(timeout);
        while (DateTime.UtcNow < until)
        {
            var found = AutomationElement.RootElement.FindFirst(TreeScope.Descendants, new PropertyCondition(AutomationElement.NameProperty, name));
            if (found != null && !found.Current.BoundingRectangle.IsEmpty) return found.Current.BoundingRectangle;
            Thread.Sleep(500);
        }
        throw new Exception("Not on screen: " + name);
    }

    public static void Shot(string path)
    {
        var area = Screen.PrimaryScreen.Bounds;
        using (var image = new Bitmap(area.Width, area.Height))
        using (var graphics = Graphics.FromImage(image))
        {
            graphics.CopyFromScreen(area.Location, System.Drawing.Point.Empty, area.Size);
            image.Save(path, ImageFormat.Png);
        }
    }
}
