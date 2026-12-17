using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows.Forms;

public class ProbeSmoke
{
    [StructLayout(LayoutKind.Sequential)]
    struct KeyInput { public ushort key, scan; public uint flags, time; public UIntPtr extra; }
    [StructLayout(LayoutKind.Sequential)]
    struct MouseInput { public int x, y; public uint data, flags, time; public UIntPtr extra; }
    [StructLayout(LayoutKind.Explicit)]
    struct Payload {
        [FieldOffset(0)] public MouseInput mouse;
        [FieldOffset(0)] public KeyInput key;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct Input { public uint type; public Payload payload; }
    [StructLayout(LayoutKind.Sequential)]
    struct Rect { public int left, top, right, bottom; }
    [StructLayout(LayoutKind.Sequential)]
    struct GuiInfo {
        public int size, flags;
        public IntPtr active, focus, capture, menu, move, caret;
        public Rect bounds;
    }
    delegate void WinEvent(IntPtr hook, uint kind, IntPtr hwnd, int obj, int child, uint thread, uint time);

    [DllImport("kernel32.dll")] static extern void GetSystemTimePreciseAsFileTime(out long time);
    const string User = "user32.dll";
    [DllImport(User)] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr mode);
    [DllImport(User)] static extern IntPtr GetForegroundWindow();
    [DllImport(User)] static extern bool GetGUIThreadInfo(uint thread, ref GuiInfo info);
    [DllImport(User)] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport(User)] static extern bool IsChild(IntPtr parent, IntPtr child);
    [DllImport(User)] static extern bool GetClientRect(IntPtr hwnd, out Rect rect);
    [DllImport(User)] static extern bool ClientToScreen(IntPtr hwnd, ref Point point);
    [DllImport(User)] static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int w, int h, uint flags);
    [DllImport(User)] static extern IntPtr WindowFromPoint(Point point);
    [DllImport(User)] static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);
    [DllImport(User)] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport(User)] static extern uint MapVirtualKeyW(uint key, uint mode);
    [DllImport(User, SetLastError = true)] static extern uint SendInput(uint count, Input[] inputs, int size);
    [DllImport(User)] static extern IntPtr SendMessageTimeoutW(IntPtr hwnd, uint msg, UIntPtr wp, IntPtr lp, uint flags, uint ms, out UIntPtr value);
    [DllImport(User)] static extern IntPtr SetWinEventHook(uint first, uint last, IntPtr module, WinEvent callback, uint pid, uint thread, uint flags);
    [DllImport(User)] static extern bool UnhookWinEvent(IntPtr hook);
    [DllImport(User, CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int length);

    public class Entry { public string test, detail; public bool? ok; public long us, session; }
    public class Layout { public double[] row, image; }
    class RunnerLimit : Exception { public RunnerLimit(string message) : base(message) {} }

    readonly JavaScriptSerializer json = new JavaScriptSerializer();
    readonly List<string> results = new List<string>();
    readonly HashSet<string> popups = new HashSet<string>();
    readonly string output, report, exe, sample;
    Process app;
    Form target;
    TextBox edit;
    Panel drop;
    IntPtr panel;
    int failures, shots;
    long start;
    string leaked;
    bool lostFocus, uncertain;
    string received, dropError;
    Rectangle screen;

    ProbeSmoke(string root, string directory)
    {
        output = directory;
        report = Path.Combine(output, "report.jsonl");
        exe = Path.Combine(root, @"target\release\clipleaf-probe.exe");
        sample = Path.Combine(root, "sample.png");
    }

    static void Require(bool ok, string message)
    {
        if (!ok) throw new InvalidOperationException(message);
    }

    static void Available(bool ok, string message)
    {
        if (!ok) throw new RunnerLimit(message);
    }

    static void Pause(int ms)
    {
        var timer = Stopwatch.StartNew();
        do {
            Application.DoEvents();
            Thread.Sleep(5);
        } while (timer.ElapsedMilliseconds < ms);
    }

    bool Until(Func<bool> condition, int ms = 3000)
    {
        var timer = Stopwatch.StartNew();
        do {
            if (app.HasExited) throw new InvalidOperationException("验证程序意外退出，退出码 " + app.ExitCode);
            if (condition()) return true;
            Pause(15);
        } while (timer.ElapsedMilliseconds < ms);
        return condition();
    }

    List<Entry> Entries(long offset = 0)
    {
        var entries = new List<Entry>();
        if (!File.Exists(report)) return entries;
        using (var file = new FileStream(report, FileMode.Open, FileAccess.Read, FileShare.ReadWrite))
        using (var reader = new StreamReader(file, Encoding.UTF8)) {
            file.Position = offset;
            string data = reader.ReadToEnd();
            int end = data.LastIndexOf('\n');
            if (end < 0) return entries;
            foreach (string line in data.Substring(0, end).Split('\n'))
                entries.Add(json.Deserialize<Entry>(line));
        }
        return entries;
    }

    Entry Latest(string test)
    {
        return Entries(start).LastOrDefault(e => e.test == test);
    }

    void Result(string line, bool failed)
    {
        if (failed) failures++;
        results.Add(line);
        Console.WriteLine(line);
    }

    void Shot(string name)
    {
        try {
            var area = SystemInformation.VirtualScreen;
            using (var bitmap = new Bitmap(area.Width, area.Height))
            using (var graphics = Graphics.FromImage(bitmap)) {
                graphics.CopyFromScreen(area.Location, Point.Empty, area.Size);
                bitmap.Save(Path.Combine(output, (++shots).ToString("00") + "-" + name + ".png"), ImageFormat.Png);
                for (int x = 0; x < bitmap.Width; x += 32)
                    for (int y = 0; y < bitmap.Height; y += 32)
                        if ((bitmap.GetPixel(x, y).ToArgb() & 0xFFFFFF) != 0) return;
                throw new RunnerLimit("全屏截图为黑屏");
            }
        } catch (Exception ex) {
            Result("[环境或截图异常] " + name + "，" + ex.Message, true);
        }
    }

    static IntPtr Focus()
    {
        var info = new GuiInfo { size = Marshal.SizeOf(typeof(GuiInfo)) };
        Available(GetGUIThreadInfo(0, ref info), "无法读取前台线程焦点");
        return info.focus;
    }

    bool AtTarget()
    {
        return GetForegroundWindow() == target.Handle && Focus() == edit.Handle;
    }

    string Location()
    {
        return String.Format("前台 0x{0:X}，焦点 0x{1:X}", GetForegroundWindow().ToInt64(), Focus().ToInt64());
    }

    void Observe(IntPtr hook, uint kind, IntPtr hwnd, int obj, int child, uint thread, uint time)
    {
        if (hwnd == IntPtr.Zero || obj != 0 || child != 0 || GetAncestor(hwnd, 2) != hwnd) return;
        uint pid;
        GetWindowThreadProcessId(hwnd, out pid);
        if (pid == 0 || pid == app.Id || hwnd == target.Handle) return;
        string process;
        try {
            using (var owner = Process.GetProcessById((int)pid)) process = owner.ProcessName;
        } catch (ArgumentException) {
            uncertain = true;
            return;
        } catch (System.ComponentModel.Win32Exception) {
            uncertain = true;
            return;
        }
        var title = new StringBuilder(128);
        GetWindowText(hwnd, title, title.Capacity);
        string text = title.ToString();
        bool menu = process == "StartMenuExperienceHost" && (kind == 3 || text == "Start" || text == "开始");
        bool clipboard = (process == "TextInputHost" || process == "ShellExperienceHost" || process == "ApplicationFrameHost")
            && (text.IndexOf("Clipboard", StringComparison.OrdinalIgnoreCase) >= 0 || text.Contains("剪贴板"));
        if (menu || clipboard) popups.Add(process + " " + text);
        else if (kind == 3 || process == "TextInputHost" || process == "StartMenuExperienceHost") {
            uncertain = true;
            Console.WriteLine("待核实的系统窗口，{0}，{1}，事件 {2}", process, text, kind);
        }
    }

    static void Send(params Input[] inputs)
    {
        uint count = SendInput((uint)inputs.Length, inputs, Marshal.SizeOf(typeof(Input)));
        if (count == inputs.Length) return;
        int error = Marshal.GetLastWin32Error();
        for (int i = (int)count; i < inputs.Length; i++) {
            var key = inputs[i].payload.key;
            if (inputs[i].type == 1 && (key.flags & 2) != 0 &&
                inputs.Take((int)count).Any(item => item.payload.key.key == key.key))
                SendInput(1, new Input[] { inputs[i] }, Marshal.SizeOf(typeof(Input)));
        }
        throw new RunnerLimit("SendInput 未完整发送，系统错误 " + error);
    }

    static Input Key(int key, bool up)
    {
        uint flags = key == 0x5B || key == 0x28 ? 1u : 0u;
        var data = new KeyInput { key = (ushort)key, scan = (ushort)MapVirtualKeyW((uint)key, 0), flags = flags | (up ? 2u : 0u) };
        return new Input { type = 1, payload = new Payload { key = data } };
    }

    static void Tap(int key)
    {
        Send(Key(key, false), Key(key, true));
    }

    static void Chord(int modifier, int key)
    {
        Send(Key(modifier, false));
        try {
            Pause(20);
            Tap(key);
            Pause(65);
        } finally {
            Send(Key(modifier, true));
        }
    }

    void Move(Point p)
    {
        Available(screen.Contains(p), "鼠标坐标超出主屏幕 " + p);
        var data = new MouseInput {
            x = (int)((p.X - screen.Left + 0.5) * 65536 / screen.Width),
            y = (int)((p.Y - screen.Top + 0.5) * 65536 / screen.Height),
            flags = 0x8001
        };
        Send(new Input { payload = new Payload { mouse = data } });
    }

    static void Button(bool down)
    {
        Send(new Input { payload = new Payload { mouse = new MouseInput { flags = down ? 2u : 4u } } });
    }

    void Click(Point p, IntPtr owner)
    {
        Move(p);
        Pause(70);
        Available(GetAncestor(WindowFromPoint(p), 2) == owner, "单击位置被其他窗口遮挡 " + p);
        Button(true);
        try { Pause(75); }
        finally { Button(false); }
        Pause(100);
    }

    void CreateTarget()
    {
        Rect bounds;
        Available(GetClientRect(panel, out bounds), "不能读取小窗口尺寸");
        var area = Screen.PrimaryScreen.WorkingArea;
        int width = area.Width - bounds.right - 24;
        int height = Math.Min(350, area.Height - 16);
        if (width < 160) {
            width = Math.Min(360, area.Width - 16);
            height = area.Height - bounds.bottom - 24;
        }
        Available(width >= 160 && height >= 105, "桌面放不下小窗口和测试目标，工作区 " + area);
        Available(SetWindowPos(panel, IntPtr.Zero, area.Right - bounds.right - 8,
            area.Bottom - bounds.bottom - 8, 0, 0, 0x15), "无法定位小窗口");
        target = new Form {
            Text = "剪贴板测试目标", FormBorderStyle = FormBorderStyle.None,
            StartPosition = FormStartPosition.Manual, BackColor = Color.White, TopMost = true,
            Bounds = new Rectangle(area.Left + 8, area.Top + 8, Math.Min(380, width), height)
        };
        edit = new TextBox { Left = 8, Top = 8, Width = target.ClientSize.Width - 16 };
        edit.LostFocus += delegate { lostFocus = true; };
        edit.TextChanged += delegate {
            if (edit.TextLength != 0) leaked = edit.Text;
        };
        drop = new Panel {
            Left = 8, Top = edit.Bottom + 8, Width = edit.Width,
            Height = target.ClientSize.Height - edit.Bottom - 16, AllowDrop = true, BackColor = Color.LightBlue
        };
        drop.Paint += delegate(object sender, PaintEventArgs e) {
            e.Graphics.DrawString("PNG", drop.Font, Brushes.Black, 10, 10);
        };
        drop.DragEnter += delegate(object sender, DragEventArgs e) {
            e.Effect = e.Data.GetDataPresent(DataFormats.FileDrop) ? DragDropEffects.Copy : DragDropEffects.None;
        };
        drop.DragDrop += delegate(object sender, DragEventArgs e) {
            try {
                var paths = (string[])e.Data.GetData(DataFormats.FileDrop);
                received = paths.Single();
                e.Effect = DragDropEffects.Copy;
            } catch (Exception error) { dropError = error.Message; }
        };
        target.Controls.Add(edit);
        target.Controls.Add(drop);
        target.Show();
        Pause(250);
    }

    void Prepare()
    {
        if (IsWindowVisible(panel)) {
            Tap(0x1B);
            Require(Until(() => !IsWindowVisible(panel)), "上一轮小窗口未关闭");
        }
        target.Activate();
        edit.Focus();
        edit.Clear();
        Pause(100);
        Click(edit.PointToScreen(new Point(20, edit.Height / 2)), target.Handle);
        Available(Until(AtTarget, 1000), "无法激活标准输入框，" + Location());
        lostFocus = false;
        leaked = null;
        start = new FileInfo(report).Length;
        Console.WriteLine("测试前 " + Location());
    }

    void Calibrate()
    {
        Tap('X');
        Chord(0xA0, 'X');
        Available(Until(() => edit.Text == "xX", 1500), "标准输入框注入校验失败，请检查交互桌面、键盘布局及大小写锁定。实际为“" + edit.Text + "”");
        Console.WriteLine("标准输入框收到 xX，" + Location());
    }

    void Open()
    {
        Chord(0x5B, 'V');
        Require(Until(() => IsWindowVisible(panel) && Latest("小窗口布局") != null), "未观察到小窗口显示并完成布局，" + Location());
        Pause(200);
        Shot("panel");
        Console.WriteLine("打开后 " + Location());
        if (!AtTarget() || lostFocus) Result("[行为断言失败] Win+V 打开时目标输入框失焦", true);
    }

    Point PanelPoint(double[] position)
    {
        Rect client;
        Available(GetClientRect(panel, out client), "无法读取小窗口客户区");
        var p = new Point((int)(position[0] * client.right), (int)(position[1] * client.bottom));
        Require(p.X > 0 && p.Y > 0 && p.X < client.right && p.Y < client.bottom, "控件不在客户区 " + p);
        Available(ClientToScreen(panel, ref p), "无法换算屏幕坐标");
        return p;
    }

    Layout CurrentLayout()
    {
        return json.Deserialize<Layout>(Latest("小窗口布局").detail);
    }

    void Paste(string expected, Action select)
    {
        Open();
        select();
        bool pasted = Until(() => edit.Text == expected && !IsWindowVisible(panel));
        Pause(150);
        bool kept = !lostFocus && AtTarget();
        Console.WriteLine("焦点保持={0}，粘贴成功={1}，实际文字“{2}”，{3}", kept, pasted && edit.Text == expected, edit.Text, Location());
        Require(pasted && edit.Text == expected, "期望粘贴“" + expected + "”");
        Require(kept, "粘贴时焦点被抢走");
        Require(Latest("粘贴快捷键") != null, "缺少粘贴记录");
    }

    static long NowUs()
    {
        long ticks;
        GetSystemTimePreciseAsFileTime(out ticks);
        return (ticks - 116444736000000000L) / 10;
    }

    static Input[] Letter(char letter, uint tag)
    {
        int key = Char.ToUpperInvariant(letter);
        var inputs = Char.IsUpper(letter)
            ? new[] { Key(0xA0, false), Key(key, false), Key(key, true), Key(0xA0, true) }
            : new[] { Key(key, false), Key(key, true) };
        for (int i = 0; i < inputs.Length; i++)
            inputs[i].payload.key.extra = new UIntPtr(tag);
        return inputs;
    }

    void Search(string expected, int interval, int trial, bool capture)
    {
        uint tag = 0x53000000u + (uint)trial * 16;
        var keys = expected.Select((letter, index) => Letter(letter, tag + (uint)index)).ToArray();
        var batches = interval == 0 ? new[] { keys.SelectMany(k => k).ToArray() } : keys;
        var sent = new long[batches.Length];
        var returned = new long[batches.Length];
        var clock = new Stopwatch();
        Chord(0x5B, 'V');
        clock.Start();
        for (int i = 0; i < batches.Length; i++) {
            while (clock.Elapsed.TotalMilliseconds < i * interval) {
                Application.DoEvents();
                if (i * interval - clock.Elapsed.TotalMilliseconds > 16) Thread.Sleep(1);
                else Thread.Yield();
            }
            sent[i] = NowUs();
            Send(batches[i]);
            returned[i] = NowUs();
        }
        Console.WriteLine("注入标记起点 {0}，SendInput 调用和返回时间（Unix 微秒）{1}",
            tag, String.Join("，", sent.Select((us, index) => us + "→" + returned[index])));
        Until(() => {
            var observed = Latest("搜索框内容");
            return (observed != null && observed.detail.Length >= expected.Length) || Latest("英文输入结果") != null;
        }, 2000);
        Pause(180);
        bool focused = IsWindowVisible(panel) && GetForegroundWindow() == panel &&
            IsChild(panel, Focus()) && Latest("搜索框取得焦点") != null;
        var layout = Latest("小窗口布局");
        long session = layout == null ? -1 : layout.session;
        var values = Entries(start).Where(e => e.test == "搜索框内容" && e.session == session).OrderBy(e => e.us).ToArray();
        var prefixes = Enumerable.Range(1, expected.Length).Select(n => expected.Substring(0, n));
        bool ordered = values.All(e => e.ok == true) && values.Select(e => e.detail).SequenceEqual(prefixes);
        var latency = values.Length > 0 && values[0].detail == expected.Substring(0, 1)
            ? ((values[0].us - sent[0]) / 1000.0).ToString("F2") + " ms" : "未观察到首字";
        Console.WriteLine("窗口编号 {0}，首键注入到搜索框 input 事件 {1}，内容 {2}，焦点={3}",
            session, latency, String.Join(" → ", values.Select(e => e.detail)), focused);
        if (capture || !focused || !ordered || leaked != null) Shot("search-" + trial);
        if (IsWindowVisible(panel)) Tap(0x1B);
        bool restored = Until(() => !IsWindowVisible(panel) && AtTarget(), 2000);
        Until(() => Latest("英文输入结果") != null, 1000);
        Pause(80);
        var records = Entries(start);
        var final = records.LastOrDefault(e => e.test == "英文输入结果" && e.session == session);
        Console.WriteLine("Esc 后恢复={0}，原输入框漏入“{1}”，最终内容“{2}”", restored,
            leaked ?? "", final == null ? "无记录" : final.detail);
        Require(leaked == null && edit.TextLength == 0, "字符进入原输入框");
        Require(focused && restored, "搜索框未取得焦点或 Esc 未恢复原输入框");
        Require(ordered && final != null && final.detail == expected, "漏字、重复、乱序、大小写错误或输入记录不完整");
        Require(final.ok == true, "搜索框文字正确，但钩子记录的按键不一致");
        Require(!records.Any(e => e.ok == false), "本轮程序报告失败");
    }

    void SearchTrials()
    {
        int total = 0, passed = 0;
        foreach (int interval in new[] { 0, 15, 30, 80 }) {
            foreach (string expected in new[] { "nihao", "Nihao" }) {
                int successes = 0;
                for (int round = 1; round <= 10; round++) {
                    int before = failures;
                    total++;
                    string name = String.Format("{0}，间隔 {1} ms，第 {2}/10 次", expected, interval, round);
                    Step(name, "escape-" + total, () => Search(expected, interval, total, round == 1), round == 1);
                    if (before == failures) successes++;
                }
                passed += successes;
                Result(String.Format("{0}，间隔 {1} ms，成功率 {2}/10（{3:P1}）", expected, interval, successes, successes / 10.0), false);
            }
        }
        Result(String.Format("打字总成功率 {0}/{1}（{2:P1}）", passed, total, (double)passed / total), false);
    }

    void Drag()
    {
        Open();
        Point from = PanelPoint(CurrentLayout().image);
        Point to = drop.PointToScreen(new Point(drop.Width / 2, drop.Height / 2));
        Available(GetAncestor(WindowFromPoint(to), 2) == target.Handle, "文件接收区被遮挡");
        Move(from);
        Pause(120);
        Available(GetAncestor(WindowFromPoint(from), 2) == panel, "图片拖动起点被遮挡");
        Button(true);
        try {
            Pause(100);
            Move(new Point(from.X + 12, from.Y));
            Pause(350);
            for (int i = 1; i <= 30; i++) {
                Move(new Point(from.X + (to.X - from.X) * i / 30, from.Y + (to.Y - from.Y) * i / 30));
                Pause(20);
            }
            Pause(150);
            Shot("drag");
        } finally {
            Button(false);
        }
        bool finished = Until(() => Latest("拖出文件") != null && (received != null || dropError != null), 8500);
        UIntPtr value;
        bool responsive = SendMessageTimeoutW(panel, 0, UIntPtr.Zero, IntPtr.Zero, 2, 1000, out value) != IntPtr.Zero;
        bool rescued = Latest("拖动看护") != null;
        Console.WriteLine("收到文件={0}，拖动返回={1}，主线程响应={2}，看护触发={3}",
            received ?? dropError ?? "否", Latest("拖出文件") != null, responsive, rescued);
        Require(responsive && !rescued && Latest("拖出文件") != null, "拖动未正常返回或主线程卡住");
        Require(finished && received != null && File.ReadAllBytes(received).SequenceEqual(File.ReadAllBytes(sample)), "未收到与示例完全一致的 PNG 文件");
        Tap(0x1B);
        Require(Until(() => !IsWindowVisible(panel)), "拖动后小窗口无法响应 Esc");
    }

    void Step(string name, string shot, Action test, bool capture = true)
    {
        Console.WriteLine("\n开始 " + name);
        int before = failures;
        try {
            Prepare();
            test();
            if (before == failures) Result("[通过] " + name, false);
        } catch (RunnerLimit ex) {
            Result("[环境限制] " + name + "，" + ex.Message, true);
        } catch (InvalidOperationException ex) {
            Result("[行为断言失败] " + name + "，" + ex.Message, true);
        } catch (Exception ex) {
            Result("[测试异常] " + name + "，" + ex, true);
        } finally {
            if (capture || before != failures) Shot(shot);
        }
    }

    void RunSteps()
    {
        SetThreadDpiAwarenessContext(new IntPtr(-4));
        screen = Screen.PrimaryScreen.Bounds;
        Console.WriteLine("主屏幕 {0}，可交互={1}，输入语言={2}，STA={3}", screen, Environment.UserInteractive,
            InputLanguage.CurrentInputLanguage.LayoutName, Thread.CurrentThread.GetApartmentState());
        Console.WriteLine("[跳过] 微软拼音组字。此次只核对英文键盘输入，未安装或切换输入法。");
        Available(Environment.UserInteractive && Thread.CurrentThread.GetApartmentState() == ApartmentState.STA, "需要交互式桌面和 STA 线程");
        app = Process.Start(new ProcessStartInfo(exe, "--accept-injected --report \"" + report + "\"") { UseShellExecute = false });
        Require(Until(() => Latest("键盘钩子就绪") != null && Latest("小窗口就绪") != null && Latest("环境") != null, 30000),
            "程序、WebView2 或报告通道未就绪");
        panel = new IntPtr(long.Parse(Latest("键盘钩子就绪").detail));
        uint pid;
        GetWindowThreadProcessId(panel, out pid);
        Require(pid == app.Id, "小窗口不属于本次启动的进程");
        Shot("startup");
        CreateTarget();
        WinEvent callback = Observe;
        IntPtr foreground = SetWinEventHook(3, 3, IntPtr.Zero, callback, 0, 0, 0);
        IntPtr shown = SetWinEventHook(0x8002, 0x8002, IntPtr.Zero, callback, 0, 0, 0);
        try {
            Step("标准输入框与键盘校验", "target", Calibrate);
            Step("Win+V、下键、回车", "enter", () => Paste("https://clipleaf.app/", () => {
                Tap(0x28);
                Pause(150);
                Shot("selection");
                Tap(0x0D);
            }));
            SearchTrials();
            Step("Ctrl+3", "ctrl3", () => Paste("王小明", () => Chord(0xA2, '3')));
            Step("鼠标点选第 4 条", "click", () => Paste("20260001", () => Click(PanelPoint(CurrentLayout().row), panel)));
            Step("拖出图片", "drop", Drag);
            Pause(350);
            if (popups.Count > 0) Result("[行为断言失败] 检测到系统弹窗，" + String.Join("，", popups), true);
            else if (uncertain || foreground == IntPtr.Zero || shown == IntPtr.Zero)
                Result("[待核实] 无法完整判断系统剪贴板和开始菜单，请核对截图", false);
            else Result("[观察] 前台和窗口显示事件中未发现系统剪贴板或开始菜单，截图可供核对", false);
        } finally {
            if (foreground != IntPtr.Zero) UnhookWinEvent(foreground);
            if (shown != IntPtr.Zero) UnhookWinEvent(shown);
            GC.KeepAlive(callback);
        }
    }

    int Execute()
    {
        try {
            RunSteps();
        } catch (Exception ex) {
            Result((ex is RunnerLimit ? "[环境限制] " : "[运行异常] ") + ex, true);
            Shot("failure");
        }
        try {
            if (app != null && !app.HasExited) {
                app.CloseMainWindow();
                if (!app.WaitForExit(3000)) {
                    Result("[行为断言失败] 验证程序未正常退出", true);
                    app.Kill();
                    app.WaitForExit(2000);
                }
            }
            if (target != null) target.Dispose();
        } catch (Exception ex) {
            Result("[退出异常] " + ex.Message, true);
        }
        try {
            var entries = Entries();
            var errors = entries.Where(e => e.ok == false).Select(e => e.test).ToArray();
            if (errors.Length != 0) Result("[程序报告失败] " + String.Join("，", errors), true);
            if (entries.Count == 0) Result("[报告异常] 未收到任何结果", true);
            if (app != null && app.HasExited && app.ExitCode != 0)
                Result("[程序异常] 退出码 " + app.ExitCode, true);
        } catch (Exception ex) {
            Result("[报告异常] " + ex.Message, true);
        }
        Console.WriteLine("\n汇总，失败 {0} 项，行为断言失败仍需结合交互桌面和截图定位原因", failures);
        foreach (string line in results) Console.WriteLine(line);
        Console.WriteLine("\n--report 全文");
        if (File.Exists(report)) {
            foreach (string line in File.ReadLines(report, Encoding.UTF8)) Console.WriteLine(line);
        }
        return failures == 0 ? 0 : 1;
    }

    public static int Run(string root, string directory)
    {
        return new ProbeSmoke(root, directory).Execute();
    }
}
