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
    struct Rect32 { public int Left, Top, Right, Bottom; }

    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr window, StringBuilder name, int size);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out Rect32 rect);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr window, int command);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint flags);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int size);
    delegate bool EnumProc(IntPtr window, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc proc, IntPtr data);

    const int PocketWidth = 428, PocketHeight = 736;

    static Desktop() { SetProcessDPIAware(); }

    static List<IntPtr> Windows()
    {
        var found = new List<IntPtr>();
        EnumWindows((window, data) => { if (IsWindowVisible(window)) found.Add(window); return true; }, IntPtr.Zero);
        return found;
    }

    static string Title(IntPtr window)
    {
        var text = new StringBuilder(256);
        GetWindowText(window, text, 256);
        return text.ToString();
    }

    public static string Foreground() { return Title(GetForegroundWindow()); }

    static IntPtr Pocket(int process)
    {
        return Windows().FirstOrDefault(window =>
        {
            uint owner;
            Rect32 rect;
            GetWindowThreadProcessId(window, out owner);
            GetWindowRect(window, out rect);
            return owner == process && rect.Right > rect.Left && Math.Abs((rect.Bottom - rect.Top) * PocketWidth - (rect.Right - rect.Left) * PocketHeight) < PocketHeight;
        });
    }

    public static void List(int process)
    {
        EnumWindows((window, data) =>
        {
            uint owner;
            Rect32 rect;
            GetWindowThreadProcessId(window, out owner);
            GetWindowRect(window, out rect);
            if (owner == process)
                Console.WriteLine("window " + ClassOf(window) + " \"" + Title(window) + "\" visible=" + IsWindowVisible(window)
                    + " " + rect.Left + "," + rect.Top + " " + (rect.Right - rect.Left) + "x" + (rect.Bottom - rect.Top));
            return true;
        }, IntPtr.Zero);
    }

    static string ClassOf(IntPtr window)
    {
        var name = new StringBuilder(128);
        GetClassName(window, name, 128);
        return name.ToString();
    }

    public static bool PocketVisible(int process) { return Pocket(process) != IntPtr.Zero; }

    public static void HideOthers(int process)
    {
        foreach (var window in Windows())
        {
            uint owner;
            GetWindowThreadProcessId(window, out owner);
            if (owner == process) ShowWindow(window, 0);
        }
    }

    public static void Place(string title, int x, int y, int width, int height)
    {
        var until = DateTime.UtcNow.AddSeconds(20);
        while (DateTime.UtcNow < until)
        {
            var window = Windows().FirstOrDefault(candidate => Title(candidate).Contains(title));
            if (window != IntPtr.Zero)
            {
                ShowWindow(window, 9);
                SetWindowPos(window, IntPtr.Zero, x, y, width, height, 0x40);
                return;
            }
            Thread.Sleep(300);
        }
        throw new Exception("No window named " + title);
    }

    public static System.Windows.Rect Bounds(string title)
    {
        Rect32 rect;
        GetWindowRect(Windows().First(window => Title(window) == title), out rect);
        return new System.Windows.Rect(rect.Left, rect.Top, rect.Right - rect.Left, rect.Bottom - rect.Top);
    }

    static AutomationElement Named(AutomationElement root, Func<string, bool> matches)
    {
        foreach (AutomationElement element in root.FindAll(TreeScope.Descendants, Condition.TrueCondition))
        {
            try { if (matches(element.Current.Name) && !element.Current.BoundingRectangle.IsEmpty) return element; }
            catch (ElementNotAvailableException) { }
        }
        return null;
    }

    public static System.Windows.Rect InPocket(int process, string name, int timeout)
    {
        var until = DateTime.UtcNow.AddMilliseconds(timeout);
        var last = "Pocket is not open";
        while (DateTime.UtcNow < until)
        {
            var window = Pocket(process);
            if (window != IntPtr.Zero)
            {
                var root = AutomationElement.FromHandle(window);
                var found = Named(root, text => name.EndsWith("*") ? text.StartsWith(name.TrimEnd('*')) : text == name);
                if (found != null) return found.Current.BoundingRectangle;
                var card = Named(root, text => text.StartsWith("Pocket"));
                last = card == null ? "Pocket has no accessible content" : card.Current.Name;
            }
            Thread.Sleep(200);
        }
        throw new Exception("Expected " + name + " but found: " + last);
    }

    public static void Shake(int x, int y)
    {
        for (var i = 0; i < 3; i++)
        {
            Glide(x, y, x + 110, y, 5);
            Glide(x + 110, y, x, y, 5);
        }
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

    public static System.Windows.Rect Find(string name, int timeout)
    {
        var until = DateTime.UtcNow.AddMilliseconds(timeout);
        while (DateTime.UtcNow < until)
        {
            var found = AutomationElement.RootElement.FindAll(TreeScope.Descendants, new PropertyCondition(AutomationElement.NameProperty, name))
                .Cast<AutomationElement>().Select(element => element.Current.BoundingRectangle).Where(rect => !rect.IsEmpty)
                .OrderBy(rect => rect.X).ToList();
            if (found.Count > 0) return found[0];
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
