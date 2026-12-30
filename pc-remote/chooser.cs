// 手元（0a・カードの言葉が「取りんでって送込」に化けて送られた）:
// スマホのカードの答えを、Claude のアプリの「そのカードの会話」で返す。サーバー（pc_remote.py）がカードを押されるたびに1回起こす。
// 外から何も落とさない: サーバーが Windows の .NET Framework 4 の csc で <置き場>/chooser.exe に組む（撮り手と同じ）。
//
// 守り（どれかが外れたら打たない・押さない・送らない）:
//  1. カードの会話（local_<id>）を claude://claude.ai/epitaxy/local_<id> で開き、アプリの画面の住所（UI Automation の Document の値）が
//     https://claude.ai/epitaxy/local_<id> になったのを確かめる（nosession）。
//  2. カードの問いの文が、その会話の画面のどこかに出ている（noq）。★会話の記録に残った問いでも通る＝古いカードの守りはサーバーが
//     担当を起こす直前の choices.json の読み直しと、送ったカードの番号を覚えて2度送らないこと（0a 再 軽A）。
//  3. 返事のボタン（言葉と同じ名前）が、問いの文を持つ入れ物（3 段以内・入力欄を含まない）の中にちょうど1つあれば、
//     打たずにそのボタンを押す（日本語入力に左右されない）。「button」を付けた時だけ（サーバーの config "choose_button": true）。
//  4. ボタンが無い時だけ打つ: 入力欄（ProseMirror）がちょうど1つ（nobox）・空（書きかけを壊さない＝draft）・指を置いて前のウィンドウが Claude の
//     アプリ・指の在り処がその欄（window）・日本語入力のウィンドウが分かって打つ間は切れている（ime）。1字ずつ Unicode で打つ。
//  5. 欄を読み返し、言葉と同じ時だけ送る。送る直前に、住所・欄（探し直して同じ物）・指の在り処・日本語入力が切れたままを確かめる。
//     違えば、住所と欄が同じで中身が打った字だけの時に限り空に戻す（diff）・そうでなければ触らない（dirty）。
//  6. 全体は 20 秒まで（サーバーは 30 秒で止める）＝日本語入力は必ず元に戻してから返す。
//  4択（ask）は会話を開いて確かめた後、以前の ask_pick.ps1 と同じ照らし（問いの文・ボタン・送信）で選ぶ。
//
// 使い方（最後の行に1語）:
//   chooser.exe answer <local_id> wrap_up|ask <言葉 b64> <問い b64> <送信のボタンの名 b64> ctrl_enter|enter [dry] [button]
//       → ok nowin nosession noq nobox draft window ime diff dirty nosent unsafe slow none many notoggle nosubmit dry error:…
//       押す・打つ直前に「acting」の行を出す（その後の error は送ったかもしれない＝サーバーは2度送らない）
//   chooser.exe say <local_id> <文 b64> <目印 b64> ctrl_enter|enter [dry]
//       会話を開いて確かめ（answer と同じ 1）、目印の字（問い・要約・本文の最初の行）がその会話の
//       画面にあり（noq）、入力欄が空の時だけ（4・5 と同じ）文を打つ。改行は Shift＋Enter（送らない改行）・64 字ずつ打つ。
//       読み返しは空白と改行を除いて比べる（欄の改行の読み方がアプリで違う）。返事のボタンは押さない（言葉を足した文のため）。
//   answer・say の後ろに「back」を付けると、開く前に前に出ていた会話を控え、送れた（ok）後だけその会話を claude:// で開き直す。
//       最後の語の前に「back: ok <ms> ms」「back: none nourl|notfront|notconv|same|notsent|unsure|moved|dry」「back: fail …」の1行を出す。
//   chooser.exe probe            → 読むだけ（住所・入力欄の形・中身・日本語入力）
//   chooser.exe agy-perm <sid> <会話の題 b64> <カードの題の toolSummary b64> y|n [dry]
//       Antigravity Desktop の許可待ちのカード（題「Allow …?」）に答える。y＝1「Yes, allow this time」・n＝4「No」を選んで「Submit」。
//       「いつも許す」は選ばない。→ ok nowin nosession switched notfound mismatch nooption nobutton unverified nosubmit slow dry error:…（押す直前に「acting」）
//   chooser.exe selftest         → 画面の要らない照らし（言葉の比べ方・住所の読み方・送ってよいか・消してよいか）
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows.Automation;
using Microsoft.Win32;

static class Chooser
{
    // ---- Win32 ----
    [StructLayout(LayoutKind.Sequential)]
    struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Sequential)]
    struct MOUSEINPUT { public int dx; public int dy; public uint mouseData; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Explicit)]
    struct INPUTU { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
    [StructLayout(LayoutKind.Sequential)]
    struct INPUT { public uint type; public INPUTU u; }
    [StructLayout(LayoutKind.Sequential)]
    struct RECT { public int l, t, r, b; }
    [StructLayout(LayoutKind.Sequential)]
    struct GUITHREADINFO { public int cbSize; public int flags; public IntPtr hwndActive, hwndFocus, hwndCapture, hwndMenuOwner, hwndMoveSize, hwndCaret; public RECT rcCaret; }

    [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint n, INPUT[] inputs, int size);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint tid, ref GUITHREADINFO info);
    [DllImport("imm32.dll")] static extern IntPtr ImmGetDefaultIMEWnd(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeout(IntPtr h, uint msg, IntPtr w, IntPtr l, uint flags, uint ms, out IntPtr result);
    [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, uint pid);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool QueryFullProcessImageName(IntPtr h, uint flags, StringBuilder buf, ref uint size);
    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
    // 4択は UIA の Toggle／Invoke をアプリが本当の押しとして扱わない＝見つけたボタンの真ん中を本物のマウスで押す
    [StructLayout(LayoutKind.Sequential)]
    struct POINT { public int x, y; }
    [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT p);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint flags);
    [DllImport("user32.dll")] static extern short GetAsyncKeyState(int vk);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
    [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr ctx);
    const uint MOUSEEVENTF_MOVE = 0x0001, MOUSEEVENTF_LEFTDOWN = 0x0002, MOUSEEVENTF_LEFTUP = 0x0004,
               MOUSEEVENTF_VIRTUALDESK = 0x4000, MOUSEEVENTF_ABSOLUTE = 0x8000;

    const uint KEYEVENTF_EXTENDEDKEY = 1, KEYEVENTF_KEYUP = 2, KEYEVENTF_UNICODE = 4;
    const ushort VK_CONTROL = 0x11, VK_RETURN = 0x0D, VK_BACK = 0x08, VK_A = 0x41, VK_SHIFT = 0x10, VK_RIGHT = 0x27;
    const uint WM_IME_CONTROL = 0x283;
    const int IMC_GETOPENSTATUS = 5, IMC_SETOPENSTATUS = 6;
    const uint SMTO_ABORTIFHUNG = 2;
    const long LIMIT_MS = 20000;   // 全体の持ち時間（サーバーは 30 秒で止める＝その前に自分で片付けて返す）

    static readonly Regex TargetRe = new Regex("^local_[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$");
    const string UrlHead = "https://claude.ai/epitaxy/";
    static readonly Stopwatch Clock = Stopwatch.StartNew();

    static void Say(string s) { Console.Out.WriteLine(s); Console.Out.Flush(); }
    static bool Late() { return Clock.ElapsedMilliseconds > LIMIT_MS; }

    // 送った後に前の会話へ戻す（「back」を付けた時だけ）。OpenTarget が開く前に控え、送れた（ok）後だけ GoBack が開き直す。
    // 戻しは始めてから 8 秒まで・全体で 24 秒まで（サーバーは 30 秒で止める＝見回り1回の遅れと起動の遅れの分を残す）
    const long BACK_LIMIT_MS = 24000, BACK_WAIT_MS = 8000;
    static bool WantBack;
    static string BackId, BackWhy = "nourl", BackFrom;   // BackFrom＝カードの会話（戻す前にまだそこにいるかを見る）
    // 開く前に前に出ていたのが Claude でないウィンドウ（別のアプリ）なら、
    // そのウィンドウと持ち主の pid を控え、送れた後にそのウィンドウを前へ戻す（最小化された Claude のウィンドウは MainWindow が数えない＝最小化し直す道は作らない）。
    static IntPtr BackHwnd = IntPtr.Zero;
    static uint BackPid;
    [DllImport("user32.dll")] static extern bool IsWindow(IntPtr h);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int attr, out int value, int size);

    /// <summary>: 送れた後に前のウィンドウ（Claude でない）へ戻すか。戻す時は "front"、戻さない時は訳:
    /// noprev＝控えが無い・prevclaude＝前のウィンドウが Claude・gone＝前のウィンドウが閉じた・見えない・隠された・最小化された・持ち主が替わった・
    /// moved＝今の前がカードの会話の Claude でない（人が替えた）・late＝持ち時間が足りない。</summary>
    public static string WindowBackPlan(bool hasPrev, bool prevAlive, bool prevIsClaude, bool frontIsClaudeNow, bool late)
    {
        if (!hasPrev) return "noprev";
        if (prevIsClaude) return "prevclaude";
        if (late) return "late";
        if (!prevAlive) return "gone";
        if (!frontIsClaudeNow) return "moved";
        return "front";
    }

    // ---- 言葉の比べ方（画面の要らない部分・selftest で確かめる）----

    /// <summary>欄の中身・カードの言葉をそろえる: 改行・タブ・連続の空白を1つの空白に、前後の空白と幅0の字を落とす。</summary>
    public static string Norm(string s)
    {
        if (s == null) return "";
        var b = new StringBuilder(s.Length);
        bool sp = false;
        foreach (char c in s)
        {
            if (c == '​' || c == '‌' || c == '‍' || c == '﻿' || c == '⁠') continue;
            bool ws = char.IsWhiteSpace(c) || c == ' ';
            if (ws) { sp = b.Length > 0; continue; }
            if (sp) { b.Append(' '); sp = false; }
            b.Append(c);
        }
        return b.ToString();
    }

    /// <summary>住所がカードの会話（https://claude.ai/epitaxy/&lt;local_id&gt; の後ろが無いか / ? #）か。</summary>
    public static bool IsTarget(string url, string target)
    {
        if (string.IsNullOrEmpty(url) || string.IsNullOrEmpty(target)) return false;
        string head = UrlHead + target;
        if (!url.StartsWith(head, StringComparison.Ordinal)) return false;
        if (url.Length == head.Length) return true;
        char c = url[head.Length];
        return c == '/' || c == '?' || c == '#';
    }

    /// <summary>: 住所 → 会話の local_id（https://claude.ai/epitaxy/local_&lt;id&gt; の後ろが無いか / ? #）。会話でなければ null。</summary>
    public static string ConvId(string url)
    {
        if (string.IsNullOrEmpty(url) || !url.StartsWith(UrlHead, StringComparison.Ordinal)) return null;
        string rest = url.Substring(UrlHead.Length);
        int cut = rest.IndexOfAny(new[] { '/', '?', '#' });
        string id = cut < 0 ? rest : rest.Substring(0, cut);
        return TargetRe.IsMatch(id) ? id : null;
    }

    /// <summary>（夕「送った後の画面を選択できるように」）: カードの会話を開く前の様子から、送った後に戻す会話を決める。
    /// 戻す時は (local_id, null)・戻さない時は (null, 訳): nourl＝控えが取れない（ウィンドウが1つに決まらない・住所が読めない）・
    /// notfront＝Claude のアプリ以外が前だった・notconv＝前の画面が会話でない・same＝前が同じ会話。</summary>
    public static string BackPlan(bool found, bool front, string url, string target, out string why)
    {
        why = null;
        if (!front) { why = "notfront"; return null; }
        if (!found || string.IsNullOrEmpty(url)) { why = "nourl"; return null; }
        string id = ConvId(url);
        if (id == null) { why = "notconv"; return null; }
        if (IsTarget(url, target)) { why = "same"; return null; }
        return id;
    }

    /// <summary>送ってよいか: 打つ前の欄が空（書きかけ・変換中の字が無い）・打つ間と送る直前に日本語入力が切れている
    /// （変換中の字が作られない・-1＝分からないも外す）・読み返しが言葉と同じ・言葉が空でない。</summary>
    public static bool SafeToSend(string before, int imeTyped, int imeBeforeSend, string now, string want)
    {
        return SafeToSend(before, imeTyped, imeBeforeSend, now, want, false);
    }

    /// <summary>: lines＝スマホの文（読み返しは空白と改行を除いて比べる）。</summary>
    public static bool SafeToSend(string before, int imeTyped, int imeBeforeSend, string now, string want, bool lines)
    {
        return Norm(before) == "" && imeTyped == 0 && imeBeforeSend == 0 && want != "" && SameText(now, want, lines);
    }

    /// <summary>: スマホの文の読み返しの形。行ごとに、空白・改行と、欄が書式に変えうる印（- * + > # `・行の頭の「1. 」）を除く
    /// （欄が「- 」を箇条書きに・「```」をコードの枠に変えると、印は字に残らない）。日本語の化け（抜け・入れ替わり）は今まで通り見分ける。</summary>
    public static string Loose(string s)
    {
        var b = new StringBuilder();
        foreach (string raw in (s ?? "").Split('\n', '\r', '\v', (char)0x2028, (char)0x2029))
        {
            string ln = Regex.Replace(Norm(raw), @"^\d{1,3}[.)]\s+", "");
            foreach (char c in ln)
            {
                if (char.IsWhiteSpace(c) || c == '-' || c == '*' || c == '+' || c == '>' || c == '#' || c == '`') continue;
                b.Append(c);
            }
        }
        return b.ToString();
    }

    /// <summary>: 読み返しが同じか（lines＝スマホの文＝Loose で比べる・want は元の文・言葉＝1行にそろえて比べる・want は Norm した物）。</summary>
    public static bool SameText(string now, string want, bool lines)
    {
        return lines ? Loose(now) == Loose(want) : Norm(now) == want;
    }

    /// <summary>: 打たない文（スマホで書いた文）: 改行（\n）の外の制御の字・空・頭が @ / ! （Unsafe と同じ）。</summary>
    public static bool UnsafeSay(string s)
    {
        if (s == null) return true;
        foreach (char c in s) if (c < 0x20 && c != '\n') return true;
        string n = Norm(s);
        return n.Length == 0 || n[0] == '@' || n[0] == '/' || n[0] == '!' || n[0] == '＠' || n[0] == '／' || n[0] == '！';
    }

    /// <summary>: say の slash（サーバーが「/」の一覧の名前と照らした文）の時の打たない文: 改行の外の制御の字・頭が「/名前」
    /// （名前＝英数字で始まる英数字と _ . : - の 64 字まで・続きは空白か終わり）でない物。@ ! と全角の ／ は通さない。</summary>
    public static bool UnsafeSlash(string s)
    {
        if (s == null) return true;
        foreach (char c in s) if (c < 0x20 && c != '\n') return true;
        if (!s.TrimStart().StartsWith("/")) return true;   // 見えない字（Norm が消す）を頭に隠した文は通さない
        return !Regex.IsMatch(Norm(s), @"^/[A-Za-z0-9][A-Za-z0-9_.:-]{0,63}(\s|$)");
    }

    /// <summary>: 「/名前」だけ（後ろに引数・改行の無い）の文は後ろに空白を 1 つ足す（候補ウィンドウを閉じる）。引数があればそのまま。</summary>
    public static string SlashText(string s)
    {
        string t = (s ?? "").Trim();
        return Regex.IsMatch(t, @"\s") ? s : t + " ";
    }

    /// <summary>: say に slash を付けた時だけ真（頭が / の文を UnsafeSlash で見る）。</summary>
    static bool SlashSay;

    /// <summary>消してよいか（0a）: 欄が打つ前は空だった＝今の中身が「打った字だけ」（字の数を超えない・打っていない字が無い）の時だけ。
    /// 化けても字は打った物の並べ替え・抜けだけ。別の書きかけが混ざれば外れる＝消さない。</summary>
    public static bool OnlyOurs(string now, string typed)
    {
        var left = new Dictionary<char, int>();
        foreach (char c in typed ?? "") { int n; left.TryGetValue(c, out n); left[c] = n + 1; }
        foreach (char c in now ?? "")
        {
            if (char.IsWhiteSpace(c) || c == ' ' || c == '​' || c == '﻿') continue;
            int n;
            if (!left.TryGetValue(c, out n) || n == 0) return false;
            left[c] = n - 1;
        }
        return true;
    }

    /// <summary>打たない言葉（0a）: 頭が @ / ! ＝アプリの欄では候補・命令になる。
    /// 0x20 未満の字（CR・LF・TAB 等）を含む言葉も＝打つと Enter で途中が送られる・TAB で指の在り処が移る。</summary>
    public static bool Unsafe(string label)
    {
        foreach (char c in label ?? "") if (c < 0x20) return true;
        string s = Norm(label);
        return s.Length == 0 || s[0] == '@' || s[0] == '/' || s[0] == '!' || s[0] == '＠' || s[0] == '／' || s[0] == '！';
    }

    static string LettersOnly(string s)
    {
        var b = new StringBuilder();
        foreach (char c in s ?? "") if (char.IsLetterOrDigit(c)) b.Append(c);
        return b.ToString();
    }

    static string B64(string s) { return Encoding.UTF8.GetString(Convert.FromBase64String(s)); }

    // ---- Claude のアプリのウィンドウ・住所・入力欄 ----

    static bool IsClaudeApp(int pid)
    {
        IntPtr h = OpenProcess(0x1000, false, (uint)pid);   // PROCESS_QUERY_LIMITED_INFORMATION
        if (h == IntPtr.Zero) return false;
        try
        {
            var sb = new StringBuilder(1024);
            uint n = (uint)sb.Capacity;
            if (!QueryFullProcessImageName(h, 0, sb, ref n)) return false;
            string p = sb.ToString().Replace('/', '\\').ToLowerInvariant();
            return p.EndsWith("\\claude.exe") && (p.Contains("\\windowsapps\\claude_") || p.Contains("\\anthropicclaude\\"));
        }
        finally { CloseHandle(h); }
    }

    /// <summary>: claude:// の関連付け（HKCR\claude）があるか。MSIX 版も HKCU\Software\Classes\claude（URL:claude）を持つ
    /// （PC で確かめた）。読めない時は今まで通り開く（true）。</summary>
    static bool HasClaudeProtocol()
    {
        try { using (var k = Registry.ClassesRoot.OpenSubKey("claude")) return k != null; }
        catch (Exception) { return true; }
    }

    static List<AutomationElement> ClaudeWindows()
    {
        var res = new List<AutomationElement>();
        var cond = new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Window);
        foreach (AutomationElement w in AutomationElement.RootElement.FindAll(TreeScope.Children, cond))
        {
            try { if (IsClaudeApp(w.Current.ProcessId)) res.Add(w); } catch (ElementNotAvailableException) { }
        }
        return res;
    }

    static string DocUrl(AutomationElement d)
    {
        try
        {
            object vp;
            if (d.Current.ControlType != ControlType.Document || !d.TryGetCurrentPattern(ValuePattern.Pattern, out vp)) return null;
            string v = ((ValuePattern)vp).Current.Value ?? "";
            return v.StartsWith("https://claude.ai/", StringComparison.Ordinal) ? v : null;
        }
        catch (ElementNotAvailableException) { return null; }
    }

    /// <summary>ウィンドウの中の claude.ai の Document（住所の値つき）。1回だけ探す（呼ぶ側が回して待つ＝開く回し・確かめ直し）。</summary>
    static AutomationElement Doc(AutomationElement w, out string url)
    {
        int depth, seen; string how;
        return Doc(w, out url, out depth, out seen, out how, 1);
    }

    /// <summary>上の段から順に見る（会話の中までは下りない＝0a : 長い会話で全部をたどると遅い）。
    /// 深さの上限を 24 段・見る数 4000・1 回 1.5 秒まで、それでも無ければ Document だけを Descendants で探す（PowerShell と同じ）。
    /// claude.ai でない Document の中へは下りない。claude.ai の Document が2つあればどちらか決められない＝null（how=ambiguous）。
    /// attempts＞1 なら見つからない時に 0.7 秒待って取り直す（Chromium は問い合わせで木を作る・probe だけ）。how＝bfs／findall・depth＝ウィンドウから何段目か。</summary>
    static AutomationElement Doc(AutomationElement w, out string url, out int foundDepth, out int seen, out string how, int attempts)
    {
        url = null; foundDepth = -1; seen = 0; how = "-";
        var walker = TreeWalker.ControlViewWalker;
        for (int attempt = 0; attempt < attempts; attempt++)
        {
            if (attempt > 0) Thread.Sleep(700);
            var sw = Stopwatch.StartNew();
            var level = new List<AutomationElement> { w };
            AutomationElement hit = null; string hitUrl = null; int hits = 0;
            for (int depth = 0; depth < 24 && level.Count > 0 && seen < 4000 && hits == 0 && sw.ElapsedMilliseconds < 1500; depth++)
            {
                var next = new List<AutomationElement>();
                foreach (var e in level)
                {
                    AutomationElement c;
                    try { c = walker.GetFirstChild(e); } catch (ElementNotAvailableException) { continue; }
                    for (int k = 0; c != null && k < 400 && seen < 4000; k++)
                    {
                        seen++;
                        bool isDoc = false;
                        try { isDoc = c.Current.ControlType == ControlType.Document; } catch (ElementNotAvailableException) { }
                        string u = isDoc ? DocUrl(c) : null;
                        if (u != null)
                        {
                            hits++;
                            if (hit == null) { hit = c; hitUrl = u; foundDepth = depth + 1; }
                        }
                        else if (!isDoc) next.Add(c);   // claude.ai でない Document の中（題の帯の画面など）へは下りない
                        try { c = walker.GetNextSibling(c); } catch (ElementNotAvailableException) { break; }
                    }
                }
                level = next;
            }
            if (hits == 1) { url = hitUrl; how = "bfs"; return hit; }
            if (hits > 1) { foundDepth = -1; how = "ambiguous"; return null; }
            try
            {
                var dcond = new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Document);
                AutomationElement one = null; string oneUrl = null; int n2 = 0;
                foreach (AutomationElement d in w.FindAll(TreeScope.Descendants, dcond))
                {
                    string u = DocUrl(d);
                    if (u == null) continue;
                    if (++n2 == 1) { one = d; oneUrl = u; }
                }
                if (n2 > 1) { how = "ambiguous"; return null; }
                if (one != null)
                {
                    url = oneUrl; how = "findall";
                    var p = one; int n = 0;
                    try { while (p != null && !Same(p, w) && n < 64) { p = walker.GetParent(p); n++; } } catch (ElementNotAvailableException) { }
                    foundDepth = n;
                    return one;
                }
            }
            catch (ElementNotAvailableException) { }
        }
        return null;
    }

    /// <summary>住所のある Claude のウィンドウ（1つに決まらなければ null＝どちらの会話か決められない）。</summary>
    static AutomationElement MainWindow(out AutomationElement doc, out string url)
    {
        doc = null; url = null;
        AutomationElement found = null, fd = null;
        string fu = null;
        int n = 0;
        foreach (var w in ClaudeWindows())
        {
            try
            {
                var r = w.Current.BoundingRectangle;   // 大きさの無い補助のウィンドウ（隠れたウィンドウ）は見ない（短い: 見回りが遅くなる）
                if (r.IsEmpty || r.Width < 100 || r.Height < 100) continue;
            }
            catch (ElementNotAvailableException) { continue; }
            string u; var d = Doc(w, out u);
            if (d == null) continue;
            n++;
            found = w; fd = d; fu = u;
        }
        if (n != 1) return null;
        doc = fd; url = fu;
        return found;
    }

    /// <summary>: 住所のあるウィンドウが見つからない時（w == null）の手の決め方（純粋な判定・selftest で照らす）。
    /// total＝Claude のウィンドウの数・visible＝大きさのある（最小化でない）ウィンドウの数・iconic＝最小化のウィンドウの数・protocol＝claude:// の関連付けがあるか。
    /// "nowin"＝Claude のウィンドウが無い・"none"＝今まで通り諦める（大きさのあるウィンドウがある＝2つ以上などの扱いは変えない・戻す手立てが無い）・
    /// "restore"＝最小化のウィンドウを戻す・"open"＝しまわれたウィンドウを claude:// で出す。</summary>
    static string RestorePlan(int total, int visible, int iconic, bool protocol)
    {
        // ウィンドウを閉じるでトレイにしまうとウィンドウが 1 つも数えられない＝claude:// で出す
        if (total <= 0) return protocol ? "open" : "nowin";
        if (visible > 0) return "none";
        if (iconic > 0) return "restore";
        return protocol ? "open" : "none";
    }

    /// <summary>: Claude のウィンドウを数える（total・visible＝最小化でなく 100px 以上・iconic）と、最小化のウィンドウの持ち手。</summary>
    static void CountWindows(out int total, out int visible, out List<IntPtr> iconicWins)
    {
        total = 0; visible = 0; iconicWins = new List<IntPtr>();
        foreach (var w in ClaudeWindows())
        {
            total++;
            try
            {
                IntPtr h = new IntPtr(w.Current.NativeWindowHandle);
                if (h != IntPtr.Zero && IsIconic(h)) { iconicWins.Add(h); continue; }
                var r = w.Current.BoundingRectangle;
                if (!(r.IsEmpty || r.Width < 100 || r.Height < 100)) visible++;
            }
            catch (ElementNotAvailableException) { }
        }
    }

    /// <summary>: 住所のある Claude のウィンドウを取る。出ていなければ（最小化・しまわれた）、dry でなければ戻す／出して数秒待つ
    /// （今までは即 nosession＝利用者 が一度アプリを前にしないと送れなかった）。ウィンドウが取れたら null（w・doc・url）、取れなければ語
    /// （nowin・nosession・dry の時は "dry: would restore" 等）。target が null（front）の時は戻すだけ（claude:// の住所が決まらない）。
    /// ウィンドウが2つ以上で決められない時（大きさのあるウィンドウがある）は今まで通り（戻さない）。</summary>
    static string EnsureMainWindow(string target, bool dry, out AutomationElement w, out AutomationElement doc, out string url)
    {
        w = MainWindow(out doc, out url);
        if (w != null) return null;
        int total, visible; List<IntPtr> icons;
        CountWindows(out total, out visible, out icons);
        string plan = RestorePlan(total, visible, icons.Count, target != null && HasClaudeProtocol());
        if (plan == "nowin") return "nowin";
        if (plan == "none") return "nosession";
        if (dry) return plan == "restore" ? "dry: would restore" : "dry: would open";
        var sw = Stopwatch.StartNew();
        if (plan == "restore") { foreach (var h in icons) ShowWindow(h, 9); }   // SW_RESTORE
        else Process.Start(new ProcessStartInfo("claude://claude.ai/epitaxy/" + target) { UseShellExecute = true });
        while (sw.ElapsedMilliseconds < 8000)
        {
            Thread.Sleep(100);
            w = MainWindow(out doc, out url);
            if (w != null)
            {
                Say((plan == "restore" ? "最小化の窓を戻した: " : "しまわれた窓を出した: ") + sw.ElapsedMilliseconds + " ms");
                if (plan == "restore") Thread.Sleep(200);   // 描き終わるのを待つ
                return null;
            }
        }
        return "nosession";
    }

    /// <summary>入力欄の候補（Document の中の Edit・指を置ける・見えている）。
    /// PC の確かめ: 欄は Edit（名前「プロンプト」・class に「tiptap ProseMirror」）・空の時の中身は改行1つ・
    /// 変換中（未確定）の字も中身に入る。ボタン・切り替えにも書ける値の印が付く（モード・Remote Control）＝Edit だけを見る。</summary>
    static List<AutomationElement> Boxes(AutomationElement doc)
    {
        var res = new List<AutomationElement>();
        var cond = new AndCondition(
            new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Edit),
            new PropertyCondition(AutomationElement.IsKeyboardFocusableProperty, true),
            new PropertyCondition(AutomationElement.IsEnabledProperty, true));
        AutomationElementCollection all;
        try { all = doc.FindAll(TreeScope.Descendants, cond); } catch (ElementNotAvailableException) { return res; }
        foreach (AutomationElement e in all)
        {
            try { if (!e.Current.IsOffscreen) res.Add(e); }
            catch (ElementNotAvailableException) { }
        }
        return res;
    }

    static bool IsProseMirror(AutomationElement e)
    {
        try { return (e.Current.ClassName ?? "").Contains("ProseMirror"); } catch (ElementNotAvailableException) { return false; }
    }

    /// <summary>入力欄: ProseMirror の欄がちょうど1つの時だけ（0a : 形で推して別の欄に打たない）。</summary>
    static AutomationElement PromptBox(AutomationElement doc)
    {
        var pm = Boxes(doc).FindAll(IsProseMirror);
        return pm.Count == 1 ? pm[0] : null;
    }

    static string BoxText(AutomationElement box)
    {
        try
        {
            object tp;
            if (box.TryGetCurrentPattern(TextPattern.Pattern, out tp)) return ((TextPattern)tp).DocumentRange.GetText(4000) ?? "";
            object vp;
            if (box.TryGetCurrentPattern(ValuePattern.Pattern, out vp)) return ((ValuePattern)vp).Current.Value ?? "";
        }
        catch (ElementNotAvailableException) { }
        catch (InvalidOperationException) { }
        return null;
    }

    static bool Same(AutomationElement a, AutomationElement b)
    {
        try { return a != null && b != null && Automation.Compare(a, b); } catch (Exception) { return false; }
    }

    static bool FocusIs(AutomationElement box)
    {
        AutomationElement f;
        try { f = AutomationElement.FocusedElement; } catch (Exception) { return false; }
        var walker = TreeWalker.ControlViewWalker;
        for (int i = 0; i < 6 && f != null; i++)
        {
            if (Same(f, box)) return true;
            try { f = walker.GetParent(f); } catch (Exception) { return false; }
        }
        return false;
    }

    static bool FrontIsClaude(AutomationElement w)
    {
        IntPtr fg = GetForegroundWindow();
        if (fg == IntPtr.Zero) return false;
        uint pid;
        GetWindowThreadProcessId(fg, out pid);
        try { return pid == (uint)w.Current.ProcessId; } catch (ElementNotAvailableException) { return false; }
    }

    /// <summary>: 前のウィンドウが Claude のアプリ（どのウィンドウでも）か（ウィンドウが2つの時も notfront と nourl を取り違えない）。</summary>
    static bool FrontIsClaudeApp()
    {
        IntPtr fg = GetForegroundWindow();
        if (fg == IntPtr.Zero) return false;
        uint pid;
        GetWindowThreadProcessId(fg, out pid);
        return pid != 0 && IsClaudeApp((int)pid);
    }

    static void BringFront(AutomationElement w)
    {
        IntPtr h;
        try { h = new IntPtr(w.Current.NativeWindowHandle); } catch (ElementNotAvailableException) { return; }
        if (h == IntPtr.Zero) return;
        if (IsIconic(h)) ShowWindow(h, 9);   // SW_RESTORE
        if (FrontIsClaude(w)) return;
        // 前に出すのは「最後に入力した物」だけに許される＝動かない入力（0 の動き）を1つ送ってから頼む
        var mv = new INPUT[1];
        mv[0].type = 0;
        mv[0].u.mi = new MOUSEINPUT { dwFlags = 0x0001 };   // MOUSEEVENTF_MOVE・0,0
        SendInput(1, mv, Marshal.SizeOf(typeof(INPUT)));
        SetForegroundWindow(h);
        Thread.Sleep(250);
    }

    /// <summary>今の Claude のウィンドウが1つで、カードの会話をまだ見ているか（1画面＝住所がカードの会話・2画面＝カードの会話の名前が頭にある画面がちょうど1つ）。</summary>
    static bool StillTarget(string target)
    {
        AutomationElement w;
        return TargetScope(target, out w) != null;
    }

    // ---- 分割ビュー（2画面）----
    // アプリが左右 2 つの画面（ペイン）に分けて出すと、住所（Document の値）は
    // 左（主の画面）の会話の番号のまま＝右の会話は住所で確かめられず、入力欄も 2 つで決まらない（どちらの会話へも送れなかった）。
    // 2画面の時は、カードの会話の名前（アプリの会話の記録 local_<id>.json の title）が頭の帯（ToolBar）にちょうど 1 つの画面にある時だけ、
    // その画面を以後の入れ物にする（入力欄・目印・返事のボタン・送る直前の確かめは、その画面の中だけ＝別の画面の会話へ打たない）。
    // 画面の名前（「プライマリペイン」等）は言語で変わる＝形で見る: 上の端に並ぶ会話の頭の帯（ToolBar）の数・帯の親＝その画面。
    // 住所は主の画面（左）の会話＝名前が合った画面と住所が食い違えば打たない。同じ名前の会話が記録に 2 つ以上あれば見分けない。

    /// <summary>カードの会話の名前の控え（番号ごと）: TitleOwn＝その会話の記録の title・TitleUnique＝同じ名前の別の会話が無い時だけ title。</summary>
    static string TitleFor, TitleOwn = "", TargetTitle = "";
    static bool UniqueLoaded;
    static readonly HashSet<string> SaidOnce = new HashSet<string>();
    /// <summary>同じ行は 1 回だけ出す（開く回しで 250 ms ごとに同じ訳を並べない）。</summary>
    static void SayOnce(string s) { if (SaidOnce.Add(s)) Say(s); }

    /// <summary>会話の記録の置き場（サーバーと同じ 3 つ）。</summary>
    static List<string> SessionRoots()
    {
        string la = Environment.GetEnvironmentVariable("LOCALAPPDATA") ?? "", ra = Environment.GetEnvironmentVariable("APPDATA") ?? "";
        var roots = new List<string>();
        if (la != "" && System.IO.Directory.Exists(System.IO.Path.Combine(la, "Claude-Data")))
            foreach (var d in System.IO.Directory.GetDirectories(System.IO.Path.Combine(la, "Claude-Data"), "claude_*"))
                roots.Add(System.IO.Path.Combine(d, "claude-code-sessions"));
        if (la != "" && System.IO.Directory.Exists(System.IO.Path.Combine(la, "Packages")))
            foreach (var d in System.IO.Directory.GetDirectories(System.IO.Path.Combine(la, "Packages"), "Claude_*"))
                roots.Add(System.IO.Path.Combine(d, "LocalCache", "Roaming", "Claude", "claude-code-sessions"));
        if (ra != "") roots.Add(System.IO.Path.Combine(ra, "Claude", "claude-code-sessions"));
        return roots;
    }

    /// <summary>その会話の記録の title（その 1 枚だけ読む・速い）。読めなければ ""。</summary>
    static string OwnTitle(string target)
    {
        if (TitleFor == target) return TitleOwn;
        TitleFor = target; TitleOwn = ""; TargetTitle = ""; UniqueLoaded = false;
        if (!TargetRe.IsMatch(target ?? "")) return "";
        try
        {
            foreach (var root in SessionRoots())
            {
                if (!System.IO.Directory.Exists(root)) continue;
                foreach (var f in System.IO.Directory.GetFiles(root, target + ".json", System.IO.SearchOption.AllDirectories))
                {
                    string t = TitleFromJson(System.IO.File.ReadAllText(f, Encoding.UTF8));
                    if (t != "") { TitleOwn = t; return t; }
                }
            }
        }
        catch (Exception) { }
        return "";
    }

    /// <summary>2画面で使う名前: その会話の title で、同じ名前の別の会話の記録（しまった物も）が無い時だけ。記録が 1 枚でも読めない・置き場を
    /// 数えられない時は ""（見分けない＝打たない）。</summary>
    static string UniqueTitle(string target)
    {
        string mine = OwnTitle(target);
        if (UniqueLoaded) return TargetTitle;
        UniqueLoaded = true;
        TargetTitle = "";
        if (mine == "") { Say("split: title none"); return ""; }
        try
        {
            foreach (var root in SessionRoots())
            {
                if (!System.IO.Directory.Exists(root)) continue;
                foreach (var f in System.IO.Directory.GetFiles(root, "local_*.json", System.IO.SearchOption.AllDirectories))
                {
                    if (System.IO.Path.GetFileNameWithoutExtension(f) == target) continue;
                    if (TitleFromJson(System.IO.File.ReadAllText(f, Encoding.UTF8)) == mine) { Say("split: title dup"); return ""; }
                }
            }
        }
        catch (Exception e) { Say("split: title unread " + e.GetType().Name); return ""; }
        TargetTitle = mine;
        return mine;
    }

    static readonly Regex TitleJsonRe = new Regex("\"title\"\\s*:\\s*\"((?:[^\"\\\\]|\\\\.)*)\"");

    /// <summary>会話の記録の JSON の一番上の "title" の字（JSON の逃がし字を戻す）。無ければ・壊れていれば ""。</summary>
    public static string TitleFromJson(string json)
    {
        var m = TitleJsonRe.Match(json ?? "");
        if (!m.Success) return "";
        string s = JsonUnescape(m.Groups[1].Value);
        return s == null ? "" : s.Trim();
    }

    /// <summary>JSON の字の逃がし（\" \\ \/ \b \f \n \r \t \uXXXX）を戻す。形の違う逃がしは null（2 : Regex.Unescape は JSON と違う）。</summary>
    public static string JsonUnescape(string s)
    {
        var sb = new StringBuilder(s.Length);
        for (int i = 0; i < s.Length; i++)
        {
            char c = s[i];
            if (c != '\\') { sb.Append(c); continue; }
            if (++i >= s.Length) return null;
            switch (s[i])
            {
                case '"': sb.Append('"'); break;
                case '\\': sb.Append('\\'); break;
                case '/': sb.Append('/'); break;
                case 'b': sb.Append('\b'); break;
                case 'f': sb.Append('\f'); break;
                case 'n': sb.Append('\n'); break;
                case 'r': sb.Append('\r'); break;
                case 't': sb.Append('\t'); break;
                case 'u':
                    if (i + 4 >= s.Length) return null;
                    int v;
                    if (!int.TryParse(s.Substring(i + 1, 4), System.Globalization.NumberStyles.AllowHexSpecifier, null, out v)) return null;
                    sb.Append((char)v);
                    i += 4;
                    break;
                default: return null;
            }
        }
        return sb.ToString();
    }

    /// <summary>会話の画面の頭の帯（ToolBar・画面の中・幅が Document の 2 割以上・上から Document の高さの 12% 以内）を左から順に。
    /// 1 つ＝1画面・2 つ以上＝2画面。入力欄の数で決めない（重大1）・字の有無と決まった px で決めない（読み込み中・画面の拡大で外れる＝2 重大2）。</summary>
    static List<AutomationElement> PaneHeaders(AutomationElement doc)
    {
        var res = new List<AutomationElement>();
        var d = doc.Current.BoundingRectangle;
        foreach (AutomationElement bar in doc.FindAll(TreeScope.Descendants, new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.ToolBar)))
        {
            var r = bar.Current.BoundingRectangle;
            // 会話の中の「メッセージアクション」の帯（スクロールの外＝上下にはみ出た位置・画面の外）・横の一覧の帯（細い）は数えない
            if (r.IsEmpty || bar.Current.IsOffscreen || r.Width < 250 || r.Top < d.Top - 5 || r.Top - d.Top > Math.Max(d.Height * 0.12, 150)) continue;
            res.Add(bar);
        }
        res.Sort((x, y) => x.Current.BoundingRectangle.Left.CompareTo(y.Current.BoundingRectangle.Left));
        return res;
    }

    /// <summary>横の一覧などの、名前が title（か「title 状態」）の Hyperlink の数（クラウド・Remote Control の会話も入る＝記録に無い同じ名前を数える）。</summary>
    static int TitleLinks(AutomationElement doc, string title)
    {
        int n = 0;
        foreach (AutomationElement h in doc.FindAll(TreeScope.Descendants, new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Hyperlink)))
        {
            string nm = (h.Current.Name ?? "").Trim();
            if (nm == title || nm.StartsWith(title + " ")) n++;
        }
        return n;
    }

    /// <summary>頭の帯 bar の字（Text）に、名前が title とちょうど同じ物があるか。</summary>
    static bool BarHasTitle(AutomationElement bar, string title)
    {
        if (string.IsNullOrEmpty(title)) return false;
        foreach (AutomationElement t in bar.FindAll(TreeScope.Descendants, new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Text)))
            if ((t.Current.Name ?? "").Trim() == title) return true;
        return false;
    }

    /// <summary>2画面の時の決め（試験できる形）: 画面ごと（左から・0＝主の画面）の「頭にカードの会話の名前があるか」と、住所（主の画面の会話）が
    /// カードの会話か、から使う画面の番号か -1。ちょうど 1 つの画面だけが合い、かつ住所と食い違わない時だけ（同じ名前の別の会話を取らない）:
    /// 合ったのが主の画面なら住所もカードの会話・ほかの画面なら住所はカードの会話でない（カードの会話が主の画面にあるのに右を選ばない）。</summary>
    public static int PickPane(List<bool> hasTitle, bool urlIsTarget)
    {
        int hit = -1, n = 0;
        for (int i = 0; i < hasTitle.Count; i++) if (hasTitle[i]) { hit = i; n++; }
        if (n != 1) return -1;
        if (hit == 0 && !urlIsTarget) return -1;
        if (hit != 0 && urlIsTarget) return -1;
        return hit;
    }

    /// <summary>カードの会話を見ている入れ物: 1画面（頭の帯が 1 つ以下）なら住所がカードの会話の時だけ doc（今まで通り）・2画面なら PickPane で
    /// 選んだ画面（頭の帯の親）の中に入力欄がちょうど 1 つある時だけその画面。見ていなければ null（split＝2画面だった）。
    /// UI の読み取りの例外は全部「見ていない」に倒す。</summary>
    static AutomationElement Scope(AutomationElement doc, string url, string target, out bool split)
    {
        split = false;
        if (doc == null) return null;
        try
        {
            var heads = PaneHeaders(doc);
            if (heads.Count <= 1)
            {
                if (!IsTarget(url, target)) return null;
                // 2・3 重大: 2画面の帯を取りこぼして 1 画面に見えても、別の画面の欄を掴まない:
                //   帯が無い・欄が 2 つ以上・欄が帯の真下に無い・帯の名前がその会話でない（名前が読める時）＝打たない
                if (heads.Count == 0) { SayOnce("single: no header"); return null; }
                var pm = Boxes(doc).FindAll(IsProseMirror);
                if (pm.Count >= 2) { SayOnce("single: boxes " + pm.Count); return null; }
                var hr0 = heads[0].Current.BoundingRectangle;
                foreach (var b in pm)
                {
                    var br = b.Current.BoundingRectangle;
                    double cx = br.Left + br.Width / 2;
                    if (cx < hr0.Left || cx > hr0.Right) { SayOnce("single: box not under header"); return null; }
                }
                string own = OwnTitle(target);
                if (own != "" && !BarHasTitle(heads[0], own)) { SayOnce("single: title differs"); return null; }
                return doc;
            }
            split = true;
            string title = UniqueTitle(target);   // 2画面と分かった時だけ同じ名前を数える
            if (title == "") return null;
            int links = TitleLinks(doc, title);
            if (links > 1) { SayOnce("split: title links " + links); return null; }   // 記録に無い会話（クラウド・Remote Control）にも同じ名前
            var has = new List<bool>();
            foreach (var h in heads) has.Add(BarHasTitle(h, title));
            int i = PickPane(has, IsTarget(url, target));
            string seen = "split: heads " + heads.Count + " match " + string.Join("", has.ConvertAll(x => x ? "1" : "0")) + " pick " + i;
            if (i < 0) { SayOnce(seen); return null; }
            // その画面＝頭の帯から上へたどって、入力欄（ProseMirror）をちょうど 1 つ含む一番近い入れ物。
            // 2 重大1: もう片方の頭の帯まで含む所（両方の画面を包む入れ物）に来たら打たない（片方の欄が無い時に隣の欄を掴まない）。
            var walker = TreeWalker.ControlViewWalker;
            // 3 : もう片方の帯の親（doc まで）を先に集め、同じ入れ物に来たら止める（座標でなく部品のつながりで見る）
            var otherAnc = new List<AutomationElement>();
            for (int j = 0; j < heads.Count; j++)
            {
                if (j == i) continue;
                var a = walker.GetParent(heads[j]);
                for (int k = 0; a != null && k < 40 && !Automation.Compare(a, doc); k++) { otherAnc.Add(a); a = walker.GetParent(a); }
            }
            AutomationElement cur = heads[i];
            for (int up = 0; up < 8; up++)
            {
                var parent = walker.GetParent(cur);
                if (parent == null || Automation.Compare(parent, doc)) break;
                foreach (var a in otherAnc)
                    if (Automation.Compare(parent, a)) { SayOnce(seen + " reached other pane"); return null; }
                int boxes = Boxes(parent).FindAll(IsProseMirror).Count;
                if (boxes == 1) return parent;
                if (boxes >= 2) { SayOnce(seen + " boxes " + boxes); return null; }
                cur = parent;
            }
            SayOnce(seen + " nobox");   // 欄がまだ無い（読み込み中）＝打たない
            return null;
        }
        catch (Exception e) { SayOnce("split: error " + e.GetType().Name); return null; }
    }

    /// <summary>今の Claude のウィンドウでカードの会話を見ている入れ物（Scope）。w＝そのウィンドウ。</summary>
    static AutomationElement TargetScope(string target, out AutomationElement w)
    {
        AutomationElement d; string u; bool split;
        w = MainWindow(out d, out u);
        return w == null ? null : Scope(d, u, target, out split);
    }

    // ---- カードの問い・返事のボタン ----

    /// <summary>問いの文（字と数字だけの頭 20 字）が、e の中の Text をつないだ物に入っているか。</summary>
    static bool HasQuestion(AutomationElement e, string qn)
    {
        int n; bool cached;
        return HasQuestion(e, qn, out n, out cached);
    }

    /// <summary>: Text の名前は CacheRequest でまとめて取る（FindAll の 1 往復＝長い会話でも Current.Name の
    /// 要素ごとの往復（数千回）にしない）。取れない・例外の時は今までの Current.Name の道（落とさない）。n＝Text の数・cached＝まとめて取れた。</summary>
    static bool HasQuestion(AutomationElement e, string qn, out int n, out bool cached)
    {
        string all = ScreenLetters(e, out n, out cached);
        return all != null && all.Contains(qn);
    }

    /// <summary>: e の中の Text の名前を全部つないだ字と数字だけ（読む途中で要素が消えた＝null）。n＝Text の数。</summary>
    static string ScreenLetters(AutomationElement e, out int n, out bool cached)
    {
        var tonly = new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Text);
        var sb = new StringBuilder();
        n = 0; cached = false;
        try
        {
            var cr = new CacheRequest();
            cr.Add(AutomationElement.NameProperty);
            cr.TreeScope = TreeScope.Element;
            AutomationElementCollection all;
            using (cr.Activate()) all = e.FindAll(TreeScope.Descendants, tonly);
            foreach (AutomationElement t in all) { sb.Append(t.Cached.Name); n++; }
            cached = true;
        }
        catch (ElementNotAvailableException) { return null; }
        catch (Exception) { sb.Length = 0; n = 0; }   // まとめて取れない＝下の道で
        if (!cached)
        {
            try { foreach (AutomationElement t in e.FindAll(TreeScope.Descendants, tonly)) { sb.Append(t.Current.Name); n++; } }
            catch (ElementNotAvailableException) { return null; }
        }
        return LettersOnly(sb.ToString());
    }

    /// <summary>（目印 1 つが画面の字に無く noq が 3 回）: 目印の候補
    /// （サーバーが \x1f で並べる・古いサーバーは 1 つ）→ 頭 20 字の並び（空・同じ物は除く）。</summary>
    public static List<string> CheckHeads(string check)
    {
        var res = new List<string>();
        foreach (var part in (check ?? "").Split('\x1f'))
        {
            string qn = Head20(part);
            if (qn.Length > 0 && !res.Contains(qn)) res.Add(qn);
        }
        return res;
    }

    /// <summary>: 目印の候補のどれかがその会話の画面に描かれるまで待つ（6 秒まで）。見つからなければ Text の数を行に出す
    /// （木が空＝読めない画面か、字はあるが目印が無いかを記録で分ける）。</summary>
    static bool SeeAnyCheck(AutomationElement doc, List<string> qns)
    {
        int n = 0;
        for (int i = 0; i < 20 && !Late(); i++)
        {
            bool cached;
            string all = ScreenLetters(doc, out n, out cached);
            if (all != null && qns.Exists(q => all.Contains(q))) return true;
            Thread.Sleep(300);
        }
        Say("texts: " + n + " / checks: " + qns.Count);
        return false;
    }

    /// <summary>e の中に入力欄（ProseMirror の Edit）があるか（会話の画面全体・下の欄までの大きな入れ物は返事の箱ではない）。</summary>
    static bool HasPromptBox(AutomationElement e)
    {
        var cond = new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Edit);
        try { foreach (AutomationElement x in e.FindAll(TreeScope.Descendants, cond)) if (IsProseMirror(x)) return true; }
        catch (ElementNotAvailableException) { return true; }   // 読めない＝箱と決めない
        return false;
    }

    /// <summary>言葉と同じ名前のボタン（名前が言葉・または言葉だけの Text を子に持つ・切り替えのボタンではない）で、問いの文を持つ一番近い入れ物が
    /// 3 段以内にあり、その入れ物が入力欄を含まない物（0a 再 重A: 画面のどこかの同じ名前のボタン＝許可・止める等を押さない）。
    /// 読めない所があれば null（呼ぶ側は「分からない」として扱う）。</summary>
    static List<AutomationElement> ReplyButtons(AutomationElement doc, string label, string qn)
    {
        var res = new List<AutomationElement>();
        var walker = TreeWalker.ControlViewWalker;
        var cands = new List<AutomationElement>();
        try
        {
            var bcond = new AndCondition(new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Button),
                                         new PropertyCondition(AutomationElement.NameProperty, label));
            foreach (AutomationElement b in doc.FindAll(TreeScope.Descendants, bcond)) cands.Add(b);
            var tcond = new AndCondition(new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Text),
                                         new PropertyCondition(AutomationElement.NameProperty, label));
            foreach (AutomationElement t in doc.FindAll(TreeScope.Descendants, tcond))
            {
                var p = walker.GetParent(t);
                if (p != null && p.Current.ControlType == ControlType.Button && !cands.Exists(x => Same(x, p))) cands.Add(p);
            }
        }
        catch (ElementNotAvailableException) { return null; }
        foreach (var b in cands)
        {
            object tp, ip;
            try
            {
                if (b.TryGetCurrentPattern(TogglePattern.Pattern, out tp)) continue;   // 4択の選択肢（切り替え）は別の作り
                if (!b.TryGetCurrentPattern(InvokePattern.Pattern, out ip) || b.Current.IsOffscreen || !b.Current.IsEnabled) continue;
                var anc = walker.GetParent(b);
                for (int i = 0; i < 3 && anc != null; i++)
                {
                    if (HasQuestion(anc, qn))
                    {
                        if (!HasPromptBox(anc)) res.Add(b);   // 一番近い問いの入れ物が下の欄まで含む＝返事の箱ではない
                        break;
                    }
                    anc = walker.GetParent(anc);
                }
            }
            catch (ElementNotAvailableException) { return null; }
        }
        return res;
    }

    // ---- 打つ・日本語入力 ----

    static bool Send(INPUT[] a)
    {
        return SendInput((uint)a.Length, a, Marshal.SizeOf(typeof(INPUT))) == (uint)a.Length;
    }

    static INPUT Key(ushort vk, ushort scan, uint flags)
    {
        var i = new INPUT { type = 1 };
        i.u.ki = new KEYBDINPUT { wVk = vk, wScan = scan, dwFlags = flags };
        return i;
    }

    static bool TypeText(string s)
    {
        var a = new List<INPUT>();
        foreach (char c in s)
        {
            a.Add(Key(0, c, KEYEVENTF_UNICODE));
            a.Add(Key(0, c, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        }
        return a.Count == 0 || Send(a.ToArray());
    }

    // ---- 貼って入れる----
    // 1 字ずつの Unicode の打鍵（KEYEVENTF_UNICODE）は、日本語入力が本当は入のまま（切ったと読めたのに TSF 側が入・切る前の変換中が残る等・推測）だと
    // 読みとして取り込まれ、確定し直されて化けうる。クリップボードに置いて Ctrl＋V で貼れば、日本語入力を通らない
    // （確定済みの字がそのまま入る）。前のクリップボードは全部の形を中身ごと写して控え、終わったら戻す（写せない形＝メタファイル・
    // DIB の無い画像・持ち主が描く形・私用の形の時だけ貼らずに今まで通り打つ・訳は「paste: no (…)」）。
    // 貼る字には履歴（Win＋V）・クラウドの同期・古い監視に残さない印を付ける（サーバーの paste と同じ）。
    [DllImport("user32.dll", SetLastError = true)] static extern bool OpenClipboard(IntPtr h);
    [DllImport("user32.dll")] static extern bool CloseClipboard();
    [DllImport("user32.dll")] static extern bool EmptyClipboard();
    [DllImport("user32.dll")] static extern IntPtr GetClipboardData(uint f);
    [DllImport("user32.dll")] static extern IntPtr SetClipboardData(uint f, IntPtr h);
    [DllImport("user32.dll")] static extern uint EnumClipboardFormats(uint f);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern uint RegisterClipboardFormat(string name);
    [DllImport("user32.dll")] static extern uint GetClipboardSequenceNumber();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr CreateWindowEx(uint ex, string cls, string name, uint style,
        int x, int y, int w, int h, IntPtr parent, IntPtr menu, IntPtr inst, IntPtr param);
    [DllImport("user32.dll")] static extern bool DestroyWindow(IntPtr h);
    [DllImport("kernel32.dll")] static extern IntPtr GlobalAlloc(uint flags, UIntPtr size);
    [DllImport("kernel32.dll")] static extern IntPtr GlobalLock(IntPtr h);
    [DllImport("kernel32.dll")] static extern bool GlobalUnlock(IntPtr h);
    [DllImport("kernel32.dll")] static extern IntPtr GlobalFree(IntPtr h);
    [DllImport("kernel32.dll")] static extern UIntPtr GlobalSize(IntPtr h);
    const uint CF_UNICODETEXT = 13, GMEM_MOVEABLE = 2;
    const ushort VK_V = 0x56;
    const long CLIP_SAVE_MAX = 64L * 1024 * 1024;   // 控える中身の上限（越えたら貼らずに打つ）
    static bool ClipHad;              // 貼る字を置いた（戻す物がある）
    static List<KeyValuePair<uint, byte[]>> ClipOld;   // 貼る前の中身（形ごとの中身・空の並び＝空だった）
    static uint ClipSeq;              // 貼る字を置いた後の番号（その後に誰かが替えていれば戻さない）

    /// <summary>: 中身を写して戻せない形があればその訳（無ければ null＝全部の形を HGLOBAL ごと写して戻す）。
    /// ブラウザ・Electron・Word で写した物（HTML Format・RTF・独自の形）は写せる。GDI の画像（CF_BITMAP 2・CF_PALETTE 9）は DIB（8・17）があれば
    /// Windows が作り直す＝控えない。DIB の無い画像・メタファイル（3・14）・持ち主が描く形（0x80〜0x8E）・私用の形（0x200〜0x3FF）は写せない。</summary>
    public static string ClipUnrestorable(uint[] formats)
    {
        bool dib = Array.IndexOf(formats, 8u) >= 0 || Array.IndexOf(formats, 17u) >= 0;
        foreach (uint f in formats)
        {
            if (f == 2 || f == 9) { if (!dib) return "bitmap"; continue; }
            if (f == 3 || f == 14) return "metafile";
            if (f >= 0x80 && f <= 0x8E) return "display";
            if (f >= 0x200 && f <= 0x3FF) return "private";
        }
        return null;
    }

    /// <summary>: 控えない形（DIB から Windows が作り直す GDI の画像）。</summary>
    public static bool ClipSkip(uint f) { return f == 2 || f == 9; }

    static IntPtr ClipOpen()
    {
        // 持ち主のウィンドウが無いと EmptyClipboard の後の SetClipboardData が断られる（サーバーの Clipboard と同じ・使い捨ての見えないウィンドウ）
        IntPtr w = CreateWindowEx(0, "STATIC", null, 0, 0, 0, 0, 0, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
        if (w == IntPtr.Zero) return IntPtr.Zero;
        for (int i = 0; i < 10; i++)
        {
            if (OpenClipboard(w)) return w;
            Thread.Sleep(20);
        }
        DestroyWindow(w);
        return IntPtr.Zero;
    }

    static void ClipClose(IntPtr w) { CloseClipboard(); DestroyWindow(w); }

    /// <summary>今の中身を形ごとに写して控える（ClipOld）。控えたら null・控えられない時はその訳（busy・戻せない形の訳・unreadable・handle・large）。</summary>
    static string ClipSave()
    {
        IntPtr w = ClipOpen();
        if (w == IntPtr.Zero) return "busy";
        try
        {
            var fs = new List<uint>();
            for (uint f = EnumClipboardFormats(0); f != 0; f = EnumClipboardFormats(f)) fs.Add(f);
            string why = ClipUnrestorable(fs.ToArray());
            if (why != null) return why;
            var saved = new List<KeyValuePair<uint, byte[]>>();
            long total = 0;
            foreach (uint f in fs)
            {
                if (ClipSkip(f)) continue;
                IntPtr h = GetClipboardData(f);   // 遅れて描く形はここで描かれる
                if (h == IntPtr.Zero) return "unreadable";
                long size = (long)GlobalSize(h).ToUInt64();
                if (size <= 0) return "handle";   // HGLOBAL でない（写せない）
                total += size;
                if (total > CLIP_SAVE_MAX) return "large";
                IntPtr p = GlobalLock(h);
                if (p == IntPtr.Zero) return "handle";
                try
                {
                    var b = new byte[size];
                    Marshal.Copy(p, b, 0, (int)size);
                    saved.Add(new KeyValuePair<uint, byte[]>(f, b));
                }
                finally { GlobalUnlock(h); }
            }
            ClipOld = saved;
            return null;
        }
        finally { ClipClose(w); }
    }

    /// <summary>控えた中身を全部の形ごと置き直す（空の並び＝空にする）。置けたら置いた後の番号・開けなければ 0。</summary>
    static uint ClipPutAll(List<KeyValuePair<uint, byte[]>> items)
    {
        IntPtr w = ClipOpen();
        if (w == IntPtr.Zero) return 0;
        bool bad = false;
        try
        {
            if (!EmptyClipboard()) return 0;
            foreach (var kv in items ?? new List<KeyValuePair<uint, byte[]>>())
            {
                IntPtr h = GlobalAlloc(GMEM_MOVEABLE, (UIntPtr)Math.Max(1, kv.Value.Length));
                if (h == IntPtr.Zero) { bad = true; continue; }
                IntPtr p = GlobalLock(h);
                if (p == IntPtr.Zero) { GlobalFree(h); bad = true; continue; }
                Marshal.Copy(kv.Value, 0, p, kv.Value.Length);
                GlobalUnlock(h);
                if (SetClipboardData(kv.Key, h) == IntPtr.Zero) { GlobalFree(h); bad = true; }
            }
        }
        finally { ClipClose(w); }
        if (bad) Say("paste: restore partly failed");
        return GetClipboardSequenceNumber();
    }

    /// <summary>文字を置く（null＝空にする）。置けたら置いた後の番号・置けなければ 0。</summary>
    static uint ClipPut(string text)
    {
        IntPtr w = ClipOpen();
        if (w == IntPtr.Zero) return 0;
        try
        {
            if (!EmptyClipboard()) return 0;
            if (text != null)
            {
                byte[] data = Encoding.Unicode.GetBytes(text + "\0");
                IntPtr h = GlobalAlloc(GMEM_MOVEABLE, (UIntPtr)data.Length);
                if (h == IntPtr.Zero) return 0;
                IntPtr p = GlobalLock(h);
                if (p == IntPtr.Zero) { GlobalFree(h); return 0; }
                Marshal.Copy(data, 0, p, data.Length);
                GlobalUnlock(h);
                if (SetClipboardData(CF_UNICODETEXT, h) == IntPtr.Zero) { GlobalFree(h); return 0; }
                // 履歴・クラウドの同期（Exclude…）と、古い監視（Clipboard Viewer Ignore）に拾わせない印（軽微）
                foreach (string mark in new[] { "ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore" })
                {
                    uint fm = RegisterClipboardFormat(mark);
                    if (fm == 0) continue;
                    IntPtr z = GlobalAlloc(GMEM_MOVEABLE, (UIntPtr)1);
                    if (z != IntPtr.Zero && SetClipboardData(fm, z) == IntPtr.Zero) GlobalFree(z);
                }
            }
        }
        finally { ClipClose(w); }
        return GetClipboardSequenceNumber();
    }

    /// <summary>: s をクリップボードに置いて Ctrl＋V（1 回の SendInput＝間にほかの入力が挟まらない）。
    /// 貼らなかった（使えない中身・置けない・キーを 1 つも入れられない）時は false＝呼ぶ側が今まで通り 1 字ずつ打つ。
    /// キーが途中までしか入らなかった時は残りの離す（V・Ctrl）を入れて true（貼れたかもしれない＝読み返しで決める・欄が空なら呼ぶ側が打つ）。
    /// 貼らない訳は「paste: no (<訳>)」の行に出す（なぜ type になったか）。</summary>
    static bool PasteText(string s)
    {
        string why = ClipSave();
        if (why != null) { Say("paste: no (" + why + ")"); return false; }
        uint seq = ClipPut(s);
        if (seq == 0)
        {
            Say("paste: no (set)");
            ClipPutAll(ClipOld);   // 空にした後で置けなかった＝元に戻す
            return false;
        }
        ClipHad = true;
        ClipSeq = seq;
        INPUT[] a = { Key(VK_CONTROL, 0, 0), Key(VK_V, 0, 0), Key(VK_V, 0, KEYEVENTF_KEYUP), Key(VK_CONTROL, 0, KEYEVENTF_KEYUP) };
        uint n = SendInput((uint)a.Length, a, Marshal.SizeOf(typeof(INPUT)));
        if (n == 0) { Say("paste: no (sendinput)"); ClipBack(0); return false; }
        if (n < a.Length)
        {
            // 軽微: 途中まで＝V と Ctrl の離すを入れ直す（押したままを残さない）。離せなければサーバーが 1 秒ごとに離し直す
            if (!Send(new[] { Key(VK_V, 0, KEYEVENTF_KEYUP), Key(VK_CONTROL, 0, KEYEVENTF_KEYUP) })) Say("stuck: ctrl");
        }
        return true;
    }

    /// <summary>: 貼った後の読み返しで、欄に何も入っていない（読めて空）＝貼れなかった（打つ道へ戻す）。読めない（null）は分からない＝戻さない。</summary>
    public static bool PasteMissed(string got)
    {
        return got != null && Norm(got) == "";
    }

    /// <summary>: 欄が want と同じになるまで（waits×0.1 秒まで）読み返す。最後に読んだ中身を返す。</summary>
    static string WaitSame(AutomationElement box, string cmp, bool lines, int waits)
    {
        string got = null;
        for (int i = 0; i < waits; i++)
        {
            Thread.Sleep(100);
            got = BoxText(box);
            if (SameText(got, cmp, lines)) break;
        }
        return got;
    }

    /// <summary>: 貼る前の中身に戻す（waitMs 待ってから・貼った後に誰かが替えていれば戻さない）。</summary>
    static void ClipBack(int waitMs)
    {
        if (!ClipHad) return;
        ClipHad = false;
        if (waitMs > 0) Thread.Sleep(waitMs);
        if (GetClipboardSequenceNumber() != ClipSeq) { Say("paste: clipboard changed (not restored)"); return; }
        if (ClipPutAll(ClipOld) == 0) Say("paste: restore failed");
    }

    /// <summary>: 送らない改行（Shift＋Enter・Claude のアプリの欄はどの送り方の設定でも改行）。
    /// Shift の押す・Enter・Shift の離すを1回の SendInput で（間にほかの入力＝スマホの離す命令・サーバーの離し直し・人の手が挟まらない＝
    /// 素の Enter で途中が送られない）。断られたら stuck: shift（サーバーが 1 秒ごとに離し直す）。</summary>
    static bool ShiftEnter()
    {
        bool ok = Send(new[] { Key(VK_SHIFT, 0, 0), Key(VK_RETURN, 0, 0), Key(VK_RETURN, 0, KEYEVENTF_KEYUP), Key(VK_SHIFT, 0, KEYEVENTF_KEYUP) });
        if (!ok) Say("stuck: shift");
        return ok;
    }

    /// <summary>: スマホの文を打つ（行の間は Shift＋Enter・64 字ずつ・サロゲートの対は分けない）。
    /// 改行の後に欄が空になっていたら（途中が送られた）sentEarly＝true で止める（呼ぶ側は nosent＝送ったかもしれない）。</summary>
    static bool TypeLines(string s, AutomationElement box, out bool sentEarly)
    {
        sentEarly = false;
        string[] lines = s.Replace("\r\n", "\n").Split('\n');
        for (int i = 0; i < lines.Length; i++)
        {
            if (i > 0)
            {
                if (!ShiftEnter()) return false;
                Thread.Sleep(40);
                string bt = BoxText(box);
                for (int tries = 0; tries < 3 && bt == null; tries++) { Thread.Sleep(30); bt = BoxText(box); }   // 読めない＝分からない（空と決めない）
                // 読み直しても読めない（欄が作り直された＝送られたかもしれない）も、空と同じく止める
                if ((bt == null || Norm(bt) == "") && LettersOnly(string.Join("", lines, 0, i)).Length > 0) { sentEarly = true; return false; }
            }
            string ln = lines[i];
            int k = 0;
            while (k < ln.Length)
            {
                int n = Math.Min(64, ln.Length - k);
                if (k + n < ln.Length && char.IsHighSurrogate(ln[k + n - 1])) n--;   // 対の前半で切らない
                if (!TypeText(ln.Substring(k, n))) return false;
                k += n;
                Thread.Sleep(10);
            }
        }
        return true;
    }

    static bool Combo(ushort mod, ushort vk, uint ext)
    {
        if (!Send(new[] { Key(mod, 0, 0) })) return false;
        Thread.Sleep(80);
        bool ok = Send(new[] { Key(vk, 0, ext), Key(vk, 0, ext | KEYEVENTF_KEYUP) });
        Thread.Sleep(80);
        bool up = Send(new[] { Key(mod, 0, KEYEVENTF_KEYUP) });
        if (!up) Say("stuck: ctrl");   // サーバーが 1 秒ごとに離し直す
        return ok && up;
    }

    /// <summary>指の在り処のウィンドウ（無ければ前のウィンドウ）。日本語入力の既定のウィンドウはこのウィンドウのスレッドの物。</summary>
    static IntPtr FocusHwnd()
    {
        IntPtr fg = GetForegroundWindow();
        uint pid;
        uint tid = GetWindowThreadProcessId(fg, out pid);
        var gi = new GUITHREADINFO { cbSize = Marshal.SizeOf(typeof(GUITHREADINFO)) };
        if (tid != 0 && GetGUIThreadInfo(tid, ref gi) && gi.hwndFocus != IntPtr.Zero) return gi.hwndFocus;
        return fg;
    }

    /// <summary>日本語入力の入切（-1＝読めない）。</summary>
    static int ImeOpen(IntPtr ime)
    {
        if (ime == IntPtr.Zero) return -1;
        IntPtr r;
        if (SendMessageTimeout(ime, WM_IME_CONTROL, new IntPtr(IMC_GETOPENSTATUS), IntPtr.Zero, SMTO_ABORTIFHUNG, 500, out r) == IntPtr.Zero) return -1;
        return r == IntPtr.Zero ? 0 : 1;
    }

    static bool ImeSet(IntPtr ime, bool open)
    {
        IntPtr r;
        if (SendMessageTimeout(ime, WM_IME_CONTROL, new IntPtr(IMC_SETOPENSTATUS), new IntPtr(open ? 1 : 0), SMTO_ABORTIFHUNG, 500, out r) == IntPtr.Zero) return false;
        for (int i = 0; i < 10; i++)
        {
            if (ImeOpen(ime) == (open ? 1 : 0)) return true;
            Thread.Sleep(30);
        }
        return false;
    }

    /// <summary>打った字を消す（0a）: 住所がカードの会話のまま・探し直した欄が同じ・指の在り処がその欄・中身が打った字だけ、の時だけ
    /// Ctrl＋A・Backspace（Delete はエクスプローラーでは消すになる）。消せたら true（diff）。条件が外れたら触らず false（dirty）。</summary>
    static bool Clear(AutomationElement box, string target, string typed)
    {
        AutomationElement w;
        var d = TargetScope(target, out w);   // 2画面はその会話の画面の中の欄
        if (d == null) return false;
        if (!Same(PromptBox(d), box) || !FocusIs(box)) return false;
        string now = BoxText(box);
        if (now == null) return false;
        if (Norm(now) == "") return true;
        if (!OnlyOurs(now, typed)) { Say("clear: not only ours"); return false; }
        Combo(VK_CONTROL, VK_A, 0);
        Thread.Sleep(80);
        if (!FocusIs(box)) return false;   // 全部選んだ後に指の在り処が移った＝消さない
        Send(new[] { Key(VK_BACK, 0, 0), Key(VK_BACK, 0, KEYEVENTF_KEYUP) });
        for (int i = 0; i < 10; i++)
        {
            Thread.Sleep(100);
            if (Norm(BoxText(box)) == "") return true;
        }
        return false;
    }

    // ---- 本体 ----

    /// <summary>字と数字だけの頭 20 字（問い・目印を会話の画面の字に探す形）。</summary>
    static string Head20(string s)
    {
        string qn = LettersOnly(s);
        return qn.Length > 20 ? qn.Substring(0, 20) : qn;
    }

    /// <summary>カードの会話を開いて前に出す（守りの 1）。開けたら null（w・doc にウィンドウと Document）、開けなければ語。answer と say で同じ。</summary>
    static string OpenTarget(string target, bool dry, out AutomationElement w, out AutomationElement doc)
    {
        string url;
        w = MainWindow(out doc, out url);
        if (WantBack)   // 開く前に、前に出ていた会話を控える（前のウィンドウが Claude のアプリの時だけ）
        {
            BackFrom = target;
            BackId = BackPlan(w != null, FrontIsClaudeApp(), url, target, out BackWhy);
            if (BackWhy == "notfront")   // 前は別のアプリ＝そのウィンドウと持ち主の pid を控える（番号の使い回しを見分ける）
            {
                BackHwnd = GetForegroundWindow();
                if (BackHwnd != IntPtr.Zero) GetWindowThreadProcessId(BackHwnd, out BackPid);
            }
        }
        if (w == null)   // 最小化・しまわれたウィンドウは戻して続ける（出なければ今まで通り）
        {
            string ens = EnsureMainWindow(target, dry, out w, out doc, out url);
            if (ens != null) return ens;
        }
        bool split;
        var scope = Scope(doc, url, target, out split);   // 2画面ならカードの会話の名前が頭にある画面
        Say("url: " + (IsTarget(url, target) ? "target" : "other") + (split ? " split" + (scope != null ? " pane" : " nopane") : ""));
        if (scope == null && split && UniqueLoaded && TargetTitle == "")
        {
            // 3 軽微: 2画面で名前が使えない（無い・同じ名前）＝開き直しても見分けられない＝左の画面を切り替えず、待たずに返す
            Say("split: notitle");
            return "split";
        }
        if (scope == null)
        {
            // claude:// の関連付けが無い端末で開くと「アプリを選ぶ」のウィンドウが机に残る＝開かない
            if (!HasClaudeProtocol()) { Say("claude:// の関連付けが無い"); return "nosession"; }
            if (dry) return "dry: would open";
            Process.Start(new ProcessStartInfo("claude://claude.ai/epitaxy/" + target) { UseShellExecute = true });
            var sw = Stopwatch.StartNew();
            while (sw.ElapsedMilliseconds < 8000)
            {
                Thread.Sleep(split ? 250 : 100);   // 250 → 100 ms ごとに見る（開いたらすぐ次へ）・2画面は見分けが重いので 250
                w = MainWindow(out doc, out url);
                if (w != null && (scope = Scope(doc, url, target, out split)) != null) break;
            }
            if (w == null) return "nosession";   // ウィンドウが消えた（split と言わない）
            if (scope == null)
            {
                if (split) Say("split: " + (TargetTitle == "" ? "notitle" : "nopane"));
                return split ? "split" : "nosession";   // 2画面でカードの会話の画面を見分けられない＝サーバーが「1画面にして」と出す
            }
            Say("opened: " + sw.ElapsedMilliseconds + " ms" + (split ? " pane" : ""));
            Thread.Sleep(200);   // 会話の画面が描き終わるのを待つ（この後の目印・ボタンの探しが描き終わるまで待ち直す）
        }
        doc = scope;   // 以後の入力欄・目印・返事のボタンはこの中だけ（1画面は Document のまま＝今まで通り）
        // 2画面では送った後に前の会話へ戻さない（戻し先は主の画面の住所だけで決まる＝開き直すと両方の画面が同じ会話になりうる）。
        //   前が別のアプリのウィンドウ（notfront）なら、そのウィンドウへ戻すのはそのまま
        if (split && BackWhy != "notfront") { BackId = null; BackWhy = "split"; }
        BringFront(w);
        if (!FrontIsClaude(w)) return "window";
        return null;
    }

    /// <summary>: 送った後の戻し。「back: ok」「back: none &lt;訳&gt;」「back: fail」の1行を出す（最後の行の語は変えない）。
    /// 送れた（ok）時だけ、控えた会話を claude:// で開き直し、住所がその会話になるまで待つ（日本語入力は送る側が元へ戻した後）。</summary>
    static void GoBack(string result, bool dry)
    {
        if (!WantBack) return;
        // 戻しの中の例外で最後の語（送れた ok）を error に変えない＝中身を全部包む
        try
        {
            if (dry) { Say("back: none dry"); return; }
            if (result == "nosent") { Say("back: none unsure"); return; }   // 入れたが送れたか分からない
            if (result != "ok") { Say("back: none notsent"); return; }
            if (BackId == null && BackWhy == "notfront") { WindowBack(); return; }   // 前は別のアプリ＝そのウィンドウへ戻す
            if (BackId == null) { Say("back: none " + (BackWhy ?? "nourl")); return; }
            Thread.Sleep(500);   // 送った文がアプリの会話に載るのを待ってから替える（送った直後に会話を替えない・縮める根拠が無い＝500 のまま）
            // 送った後に PC の前の人が別の会話へ移っていたら引き戻さない（カードの会話のままの時だけ戻す）
            if (!StillTarget(BackFrom)) { Say("back: none moved"); return; }
            // 戻しの持ち時間は始めてから BACK_WAIT_MS と全体の BACK_LIMIT_MS の早い方・足りなければ開かない
            long until = BackUntil(Clock.ElapsedMilliseconds);
            if (until < 0) { Say("back: fail late"); return; }
            var sw = Stopwatch.StartNew();
            Process.Start(new ProcessStartInfo("claude://claude.ai/epitaxy/" + BackId) { UseShellExecute = true });
            while (Clock.ElapsedMilliseconds < until)
            {
                Thread.Sleep(100);
                if (Clock.ElapsedMilliseconds >= until) break;
                AutomationElement d; string u;
                if (MainWindow(out d, out u) != null && IsTarget(u, BackId)) { Say("back: ok " + sw.ElapsedMilliseconds + " ms"); return; }
            }
            Say("back: fail late");
        }
        catch (Exception e) { Say("back: fail " + e.GetType().Name); }
    }

    /// <summary>: 送れた後、開く前に前に出ていた別のアプリのウィンドウへ戻す。送った後に人が Claude の別の会話・別のアプリへ移っていたら触らない。
    /// 持ち時間（BACK_LIMIT_MS の 1.5 秒前）を過ぎていたら戻さない（サーバーの 30 秒で止められて「送れた」が届かないのを避ける）。
    /// 「back: ok window N ms」「back: none 訳」「back: fail window」。</summary>
    static void WindowBack()
    {
        var sw = Stopwatch.StartNew();   // 時間は頭から測る
        bool late = Clock.ElapsedMilliseconds > BACK_LIMIT_MS - 1500;
        if (!late) Thread.Sleep(300);   // 送った文が載るのを待つ（ウィンドウを替えるだけ＝アプリの中は動かさない）
        AutomationElement d = null, w = null; string u = null;
        if (!late) w = MainWindow(out d, out u);
        late = late || Clock.ElapsedMilliseconds > BACK_LIMIT_MS - 1500;   // MainWindow の探しの後にも
        bool still = w != null && IsTarget(u, BackFrom);
        uint pid = 0;
        if (BackHwnd != IntPtr.Zero) GetWindowThreadProcessId(BackHwnd, out pid);
        int cloaked = 0;
        if (BackHwnd != IntPtr.Zero) { try { DwmGetWindowAttribute(BackHwnd, 14, out cloaked, 4); } catch (Exception) { cloaked = 0; } }   // 14＝DWMWA_CLOAKED
        // 閉じた・見えない・隠された（スタートメニュー等）・その後に最小化された・番号が別の持ち主に使い回されたウィンドウへは戻さない
        bool alive = BackHwnd != IntPtr.Zero && IsWindow(BackHwnd) && IsWindowVisible(BackHwnd) && cloaked == 0 && !IsIconic(BackHwnd)
                     && pid != 0 && pid == BackPid;
        bool prevClaude = pid != 0 && IsClaudeApp((int)pid);
        string plan = WindowBackPlan(BackHwnd != IntPtr.Zero, alive, prevClaude, still && FrontIsClaude(w), late);
        if (plan != "front") { Say(plan == "late" ? "back: fail late" : "back: none " + plan); return; }
        // 前に出すのは「最後に入力した物」だけに許される＝動かない入力（0 の動き）を1つ送ってから頼む（BringFront と同じ）
        var mv = new INPUT[1];
        mv[0].type = 0;
        mv[0].u.mi = new MOUSEINPUT { dwFlags = 0x0001 };
        SendInput(1, mv, Marshal.SizeOf(typeof(INPUT)));
        SetForegroundWindow(BackHwnd);
        for (int i = 0; i < 10; i++)
        {
            if (GetForegroundWindow() == BackHwnd) { Say("back: ok window " + sw.ElapsedMilliseconds + " ms"); return; }
            Thread.Sleep(50);
        }
        Say("back: fail window");
    }

    /// <summary>: 戻しを now（担当が起きてからの ms）に始める時、見回る締め切り。開く値打ちが無い（残り 1.5 秒未満）なら -1。</summary>
    public static long BackUntil(long now)
    {
        long until = Math.Min(now + BACK_WAIT_MS, BACK_LIMIT_MS);
        return until - now < 1500 ? -1 : until;
    }

    static string Answer(string target, string kind, string label, string question, string submit, string send, bool dry, bool useButton)
    {
        if (!TargetRe.IsMatch(target ?? "")) return "nosession";
        string qn = Head20(question);
        if (qn.Length == 0) return "noq";
        AutomationElement w, doc;
        string opened = OpenTarget(target, dry, out w, out doc);
        if (opened != null) return opened;
        if (kind == "ask") return AskPick(w, doc, label, qn, submit, dry, target);

        // カードの問いの文がその会話の画面に出ている（出たばかりは描き終わるまで少し待つ）。★会話の記録に残った問いでも通る（説明の 2）
        // 待つのを 0.3 秒×4 から 0.3 秒×20（6 秒・20 秒の持ち時間の内）に
        var btns = useButton ? ReplyButtons(doc, label, qn) : new List<AutomationElement>();
        bool qVisible = btns != null && btns.Count > 0;
        for (int i = 0; i < 20 && !qVisible && !Late(); i++)
        {
            if (HasQuestion(doc, qn)) { qVisible = true; break; }
            Thread.Sleep(300);
            btns = useButton ? ReplyButtons(doc, label, qn) : new List<AutomationElement>();
            qVisible = btns != null && btns.Count > 0;
        }
        if (!qVisible) return "noq";
        if (btns == null) return "nobox";   // 読めない所があった＝ボタンか欄か決められない
        if (btns.Count > 1) return "many";
        if (btns.Count == 1)
        {
            // 返事のボタンを押す（打たない＝日本語入力・読み返しの心配が無い）。押す直前にもう一度、住所がカードの会話か
            if (dry) return "dry: button";
            if (Late()) return "slow";
            if (!StillTarget(target)) return "nosession";
            bool wasOff = btns[0].Current.IsOffscreen;
            Say("acting");   // ここから先は送ったかもしれない
            ((InvokePattern)btns[0].GetCurrentPattern(InvokePattern.Pattern)).Invoke();
            // 押した後の確かめも持ち時間で切る（サーバーの 30 秒で止められず自分で終わる・切れたら nosent＝送ったかもしれない）
            for (int i = 0; i < 15 && !Late(); i++)
            {
                Thread.Sleep(200);
                try { if (!wasOff && btns[0].Current.IsOffscreen) return "ok"; }
                catch (ElementNotAvailableException) { return "ok"; }   // 押したボタンが消えた＝箱が閉じた＝送った
                var again = ReplyButtons(doc, label, qn);
                if (again != null && again.Count == 0) return "ok";   // 読めない時（null）は消えたと決めない（0a 再 軽E）
            }
            return "nosent";
        }
        if (Unsafe(label)) return "unsafe";
        return TypeAndSend(w, doc, target, label, send, dry, false);
    }

    /// <summary>: 会話を開いて前に出すだけ（answer・say の守りの 1 と同じ OpenTarget・何も打たない）。ok か OpenTarget の語。</summary>
    static string FrontOnly(string target, bool dry)
    {
        if (!TargetRe.IsMatch(target ?? "")) return "nosession";
        AutomationElement w, doc;
        string opened = OpenTarget(target, dry, out w, out doc);
        return opened ?? "ok";
    }

    /// <summary>: 問いが2つ以上の 4択で、今の画面に出ている問いが何問目か。
    /// 読むだけ（開かない・前に出さない・打たない）。今の Claude のウィンドウが 1 つで住所がその会話の時だけ。返すのは「0 始まりの番号」か
    /// 「none 訳」（nosession＝形の違う会話・nowin・notconv＝画面がその会話でない・stale＝読む途中で消えた・noq・many）。</summary>
    static string PageOf(string target, List<string> questions)
    {
        if (!TargetRe.IsMatch(target ?? "")) return "none nosession";
        AutomationElement doc; string url;
        if (MainWindow(out doc, out url) == null) return "none nowin";
        bool split;
        var scope = Scope(doc, url, target, out split);   // 2画面はその会話の画面の中だけ読む
        if (scope == null) return "none notconv";
        doc = scope;
        var heads = new List<string>();
        foreach (var q in questions) heads.Add(Head20(q));
        // 画面全体ではなく、問いの入れ物（選ぶボタン＝切り替えのボタンと「次へ」「送信」を含む所・Locate と同じ上り方）の中の、
        // ボタンの外の字だけで照らす（注釈＝ボタンの中の字や、上の Claude の文に別の問いの字があっても取り違えない）
        try
        {
            var walker = TreeWalker.ControlViewWalker;
            AutomationElement first = doc.FindFirst(TreeScope.Descendants, ToggleButtons);   // 1 往復（会話が長くてもボタンごとに聞かない）
            if (first == null) return "none nopage";
            AutomationElement anc = walker.GetParent(first);
            int subs = 0;
            for (int up = 0; up < 8 && anc != null; up++)
            {
                subs = CountSubmits(anc);
                if (subs > 0) break;
                anc = walker.GetParent(anc);
            }
            if (anc == null || subs != 1) return "none nosubmit";
            var q = anc;
            for (int k = 0; k < 4 && q != null; k++)
            {
                if (CountSubmits(q) > 1) break;
                string ql = QuestionLetters(q);
                if (ql == null) return "none stale";
                string r = PagePick(ql, heads);
                if (r != "none noq") return r;
                q = walker.GetParent(q);
            }
            return "none noq";
        }
        catch (ElementNotAvailableException) { return "none stale"; }
        catch (InvalidOperationException) { return "none stale"; }
    }

    static readonly string[] PageSubmits = { "次へ", "送信" };   // サーバーの ASK_NEXT・ASK_SUBMIT と同じ（アプリの日本語）
    // 選ぶボタン（切り替えのボタン）＝Button で Toggle の形を持つ物（Locate の「言葉の Text の親の切り替えのボタン」と同じ種類）
    static readonly Condition ToggleButtons = new AndCondition(
        new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Button),
        new PropertyCondition(AutomationElement.IsTogglePatternAvailableProperty, true));

    /// <summary>: e の中の「次へ」「送信」のボタンの数。</summary>
    static int CountSubmits(AutomationElement e)
    {
        int n = 0;
        foreach (string s in PageSubmits)
            n += e.FindAll(TreeScope.Descendants, new AndCondition(new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Button),
                                                                   new PropertyCondition(AutomationElement.NameProperty, s))).Count;
        return n;
    }

    /// <summary>: e の中の Text の名前のうち、選ぶボタン（切り替えのボタン）の中に無い物をつないだ字と数字だけ（言葉・注釈を除いた問いの字）。
    /// 読む途中で要素が消えた＝null。</summary>
    static string QuestionLetters(AutomationElement e)
    {
        var tonly = new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Text);
        try
        {
            var skip = new HashSet<string>();
            foreach (AutomationElement b in e.FindAll(TreeScope.Descendants, ToggleButtons))
                foreach (AutomationElement t in b.FindAll(TreeScope.Descendants, tonly)) skip.Add(string.Join(".", t.GetRuntimeId()));
            var sb = new StringBuilder();
            foreach (AutomationElement t in e.FindAll(TreeScope.Descendants, tonly))
                if (!skip.Contains(string.Join(".", t.GetRuntimeId()))) sb.Append(t.Current.Name);
            return LettersOnly(sb.ToString());
        }
        catch (ElementNotAvailableException) { return null; }
    }

    /// <summary>: 画面の字（字と数字だけ）に頭 20 字が出ている問い。いくつか出ていれば一番後ろ（下）に出ている物＝ページの問い
    /// （上の Claude の文に前の問いの字があっても下のページが勝つ）。同じ所なら many・無ければ noq。頭が 4 字未満の問いは照らさない。</summary>
    public static string PagePick(string screen, List<string> heads)
    {
        int best = -1, at = -1;
        bool tie = false;
        for (int i = 0; i < heads.Count; i++)
        {
            if (heads[i].Length < 4) continue;
            int k = screen.LastIndexOf(heads[i], StringComparison.Ordinal);
            if (k < 0) continue;
            if (k > at) { best = i; at = k; tie = false; }
            else if (k == at) tie = true;
        }
        if (best < 0) return "none noq";
        return tie ? "none many" : best.ToString();
    }

    /// <summary>: スマホで書いた文をカードの会話へ（返事のボタンは押さない＝言葉を足した文）。</summary>
    static string SayText(string target, string text, string check, string send, bool dry)
    {
        if (!TargetRe.IsMatch(target ?? "")) return "nosession";
        if (SlashSay ? UnsafeSlash(text) : UnsafeSay(text)) return "unsafe";   // slash＝サーバーが一覧と照らした「/名前」だけ
        // 「/名前」だけの文は後ろに空白を 1 つ足して打つ＝Claude のアプリの「/」の候補ウィンドウを閉じてから送る
        // （候補ウィンドウが開いたままだと送るキーで似た名前の別の命令（/left と /left-all）を選ぶ・名前が部品に変わる見込み）
        if (SlashSay) text = SlashText(text);
        var qns = CheckHeads(check);   // 目印の候補のどれか（カードの say は 1 つ・会話のパネルの csay は最大 4 つ）
        if (qns.Count == 0) return "noq";
        AutomationElement w, doc;
        string opened = OpenTarget(target, dry, out w, out doc);
        if (opened != null) return opened;
        if (!SeeAnyCheck(doc, qns)) return "noq";   // カードの目印の字が描かれるまで（6 秒まで・answer と同じ）
        return TypeAndSend(w, doc, target, text, send, dry, true);
    }

    /// <summary>: 灰色の候補が出ているか。
    /// PC の捨ての会話で確かめた: 候補は UIA に字として出ない（欄は空・別の層は中身なし）が、出ている間だけ
    /// 欄の案内の字（HelpText＝「/ でコマンド」「Enter で送信、…」）が空になる。欄が空で案内の字が空の時だけ「出ている」。
    /// 読めない（null）は出ていない扱い（押さない）。</summary>
    public static bool HintShown(string boxText, string help)
    {
        return boxText != null && Norm(boxText) == "" && help != null && help.Length == 0;
    }

    /// <summary>: hint の後に前の会話へ戻すか（GoBack に渡す語）。送れた時と、何も打たずに終えた時
    /// （nohint・draft・nobox・noq＝acting の前で終わる語）は戻す。送ったか分からない・打ったかもしれない語はそのまま（戻さない）。</summary>
    public static string HintBack(string r)
    {
        return r == "nohint" || r == "draft" || r == "nobox" || r == "noq" ? "ok" : r;
    }

    /// <summary>（利用者 選択 b）: 送った候補の頭 20 字（スマホの帯に出す）。改行・タブ・続く空白は 1 つの空白に（Norm）・
    /// 残る制御の字も空白に、UTF-16 の 20 字で切り（サロゲートの片割れで切らない＝19 字）、切った時だけ末尾に …。</summary>
    public static string SentHead(string s)
    {
        // 書式の字（Cf・右から左・方向を囲む・タグの字＝帯の字を偽れる）・片割れのサロゲート・U+FFFD も空白に
        // （サーバーの hint_head・スマホの Reply.hintText はこれらを断る＝ここで直した字だけが帯に出る）。続く空白は Norm でまとめる
        string n = Norm(s);
        var b = new StringBuilder();
        for (int i = 0; i < n.Length; i++)
        {
            char c = n[i];
            bool pair = char.IsHighSurrogate(c) && i + 1 < n.Length && char.IsLowSurrogate(n[i + 1]);
            if (pair)
            {
                if (System.Globalization.CharUnicodeInfo.GetUnicodeCategory(n, i) == System.Globalization.UnicodeCategory.Format) b.Append(' ');
                else b.Append(c).Append(n[i + 1]);
                i++;
            }
            else if (char.IsControl(c) || char.IsSurrogate(c) || c == (char)0xFFFD
                     || System.Globalization.CharUnicodeInfo.GetUnicodeCategory(c) == System.Globalization.UnicodeCategory.Format)
                b.Append(' ');
            else
                b.Append(c);
        }
        string t = Norm(b.ToString());
        if (t.Length <= 20) return t;
        return t.Substring(0, char.IsHighSurrogate(t[19]) ? 19 : 20) + "…";
    }

    static string HintSent;   // 送れた（ok）時の、→ で欄に入れて読み返した字（Main が sent: の行で出す）

    /// <summary>: 前のウィンドウ（の一番上）がこのウィンドウそのものか（処理の番号でなくウィンドウで見る＝同じアプリの設定などのウィンドウは外す）。</summary>
    static bool FrontIsTheWindow(AutomationElement w)
    {
        IntPtr fg = GetForegroundWindow();
        if (fg == IntPtr.Zero) return false;
        IntPtr root = GetAncestor(fg, 2);   // GA_ROOT
        try { return root != IntPtr.Zero && root == new IntPtr(w.Current.NativeWindowHandle); }
        catch (ElementNotAvailableException) { return false; }
    }

    static string HelpOf(AutomationElement box)
    {
        try { return box.Current.HelpText; }
        catch (ElementNotAvailableException) { return null; }
        catch (InvalidOperationException) { return null; }
        catch (System.Runtime.InteropServices.COMException) { return null; }   // 読めない＝出ていない扱い
    }

    /// <summary>: 空の「送る」＝灰色の候補を入れて送る。target＝カードの会話（check＝カードの目印の字）か、"front"＝今前に出ている会話（check なし）。
    /// 候補が出ていなければ nohint（何も打たない）。→ で入れ（Tab は候補が無い時に指の在り処を移す＝→ は欄の中で止まる）、
    /// 読み返して字が入った時だけ、入った字が命令（頭が / @ !）でなく、前のウィンドウ・指の在り処・住所・欄が同じなら今の送るキーで送る。</summary>
    static string HintSend(string target, string check, string send, bool dry)
    {
        AutomationElement w, doc;
        bool front = target == "front";
        if (front)
        {
            string url;
            w = MainWindow(out doc, out url);   // 「今前の会話」へ送る道は最小化のウィンドウを戻さない（見ていない会話へ送らない）
            if (w == null) return ClaudeWindows().Count == 0 ? "nowin" : "nosession";
            if (!FrontIsTheWindow(w)) return "notfront";   // 前がこの Claude の本ウィンドウでない（別のアプリ・Claude の別のウィンドウ）＝何もしない
            target = ConvId(url);
            if (target == null) return "nosession";     // 会話の画面でない（新規作成の画面など）
        }
        else
        {
            if (!TargetRe.IsMatch(target ?? "")) return "nosession";
            var qns = CheckHeads(check);   // 目印の候補のどれか（say と同じ）
            if (qns.Count == 0) return "noq";
            string opened = OpenTarget(target, dry, out w, out doc);
            if (opened != null) return opened;
            if (!SeeAnyCheck(doc, qns)) return "noq";
        }
        var box = PromptBox(doc);
        if (box == null) { Say("boxes: " + Boxes(doc).Count); return "nobox"; }
        string before = BoxText(box);
        if (before == null) return "nobox";
        if (Norm(before) != "") return "draft";
        // 会話を開いた直後・返事の直後は候補が描かれるまで1秒ほどかかる（返事の後に案内の字→約1秒で候補）
        bool shown = false;
        for (int i = 0; i < 8; i++)
        {
            if (HintShown(BoxText(box), HelpOf(box))) { shown = true; break; }
            if (Late()) return "slow";   // 時間切れは「候補が無い」でなく「遅い」
            Thread.Sleep(250);
        }
        if (!shown) return "nohint";
        // 書くパネルは待つ間に PC の人が別のウィンドウへ移っていたら、欄に指を置く（ウィンドウを前へ引き出しうる）前にやめる
        if (front && !FrontIsTheWindow(w)) return "notfront";
        try { box.SetFocus(); } catch (Exception e) { Say("setfocus: " + e.GetType().Name); }
        Thread.Sleep(150);
        if (!FrontIsClaude(w) || !FocusIs(box)) return "window";
        if (dry) return "dry";
        if (!StillTarget(target)) return "window";
        if (!HintShown(BoxText(box), HelpOf(box))) return "nohint";   // 指を置く間に候補が消えた（何も打っていない）
        if (Late()) return "slow";   // 入れる前に時間切れ（入れた後に消すより前でやめる・TypeAndSend と同じ）
        if (front && !FrontIsTheWindow(w)) return "notfront";   // 前のウィンドウがこの本ウィンドウか（同じアプリの別のウィンドウは外す）
        Say("acting");   // ここから先は欄に字が入る・送ったかもしれない
        if (!Send(new[] { Key(VK_RIGHT, 0, KEYEVENTF_EXTENDEDKEY), Key(VK_RIGHT, 0, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP) }))
            return "nohint";   // 断られた（画面のロック中など）＝何も入っていない
        string got = null;
        for (int i = 0; i < 15; i++)   // 欄が受けるまで（1.5 秒まで）
        {
            Thread.Sleep(100);
            got = BoxText(box);
            if (got != null && Norm(got) != "") break;
        }
        // 読めない（null）は入ったか分からない＝欄に字が残っているかも（dirty）。空と読めた時だけ「何も入っていない」
        if (got == null) return "dirty";
        // 押す間に候補が消えた＝何も入っていない。空と読めても案内の字が空のまま（候補がまだ出ている・入るのが遅れている
        // かもしれない）なら、後から字が入りうる＝dirty（戻さない・スマホは「字が残っているかも」）
        if (Norm(got) == "") { string hp = HelpOf(box); return hp != null && hp.Length > 0 ? "nohint" : "dirty"; }
        Say("hint: " + Norm(got).Length + " chars");
        if (UnsafeSay(got)) return Clear(box, target, Norm(got)) ? "unsafe" : "dirty";
        Thread.Sleep(150);
        // 送る直前: 住所・欄を探し直して同じ物・前のウィンドウ・指の在り処・中身が入れた字のまま
        AutomationElement w2;
        var doc2 = TargetScope(target, out w2);   // 2画面はその会話の画面の中の欄
        if (doc2 == null || !Same(PromptBox(doc2), box)) return Clear(box, target, Norm(got)) ? "diff" : "dirty";
        if (!FrontIsClaude(w) || !FocusIs(box)) return "dirty";
        string now = BoxText(box);
        if (now == null || Norm(now) != Norm(got) || Late()) return Clear(box, target, Norm(got)) ? "diff" : "dirty";
        bool pressed = send == "enter"
            ? Send(new[] { Key(VK_RETURN, 0, 0), Key(VK_RETURN, 0, KEYEVENTF_KEYUP) })
            : Combo(VK_CONTROL, VK_RETURN, 0);
        if (!pressed) return "nosent";
        for (int i = 0; i < 30; i++)   // 送られたら欄が空になる（3 秒まで）
        {
            Thread.Sleep(100);
            string t = BoxText(box);
            if (t == null || Norm(t) == "") { HintSent = got; return "ok"; }
        }
        return "nosent";
    }

    /// <summary>ボタンが無い時だけ: 空の欄に、日本語入力を切って打ち、読み返して同じ時だけ送る。
    /// lines＝以前のスマホの文（改行を Shift＋Enter で打ち、空白と改行を除いて読み返す）・偽＝カードの言葉（1行にそろえて打つ）。</summary>
    static string TypeAndSend(AutomationElement w, AutomationElement doc, string target, string label, string send, bool dry, bool lines)
    {
        var box = PromptBox(doc);
        if (box == null) { Say("boxes: " + Boxes(doc).Count); return "nobox"; }
        string before = BoxText(box);
        if (before == null) return "nobox";
        if (Norm(before) != "") return "draft";
        try { box.SetFocus(); } catch (Exception e) { Say("setfocus: " + e.GetType().Name); }
        Thread.Sleep(150);
        if (!FrontIsClaude(w) || !FocusIs(box)) return "window";
        if (dry) return "dry";

        // 日本語入力は打つ前に切り、送り終えるまで切ったまま（欄の Value・Text は変換中＝未確定の字も返す＝読み返しが同じでも
        // 確定していないことがある）。ウィンドウが分からない・読めない時は打たない（0a）。
        IntPtr ime = ImmGetDefaultIMEWnd(FocusHwnd());
        int wasOpen = ImeOpen(ime);
        if (wasOpen < 0) return "ime";
        if (wasOpen == 1 && !ImeSet(ime, false)) return "ime";
        try
        {
            int imeTyped = ImeOpen(ime);
            string want = Norm(label), got = null;
            string cmp = lines ? label : want;   // スマホの文は元の文（行の頭の印を行ごとに見る）と比べる
            if (imeTyped != 0) return "ime";
            // 打つ直前にもう一度: 前のウィンドウ・指の在り処・住所（日本語入力を切る間に移っていないか・0a）・持ち時間（再 軽B）
            if (Late()) return "slow";
            if (!FrontIsClaude(w) || !FocusIs(box) || !StillTarget(target)) return "window";
            Say("acting");   // ここから先は欄に字が入る・送ったかもしれない
            // 打つのも比べる物と同じ 1 行（Norm）＝元の言葉の改行・タブを打たない
            // スマホの文（lines）は改行を Shift＋Enter で打つ（送らない改行）
            bool early = false;
            // 先に貼る（日本語入力を通らない）。貼れない時だけ今まで通り 1 字ずつ打つ。「/名前」は打つ
            // （貼ると「/」の候補ウィンドウの出方が違いうる＝実機で確かめていない・送るキーで別の命令を選ばない）
            bool pasted = !SlashSay && PasteText(lines ? label.Replace("\r\n", "\n") : want);
            Say("how: " + (pasted ? "paste" : "type"));
            int waits = Math.Min(50, 15 + label.Length / 50);   // 欄が受け終わるまで（1.5 秒・長い文は 5 秒まで）
            bool typed = pasted || (lines ? TypeLines(label, box, out early) : TypeText(want));
            if (early) { Say("early send"); return "nosent"; }   // 改行で途中が送られた＝送ったかもしれない（サーバーは2度送らない）
            if (typed) got = WaitSame(box, cmp, lines, waits);
            // 貼ったのに欄に何も入らなかった（Ctrl＋V が届かない・貼り付けを受けない）＝前のクリップボードに戻してから打つ道へ
            if (pasted && !SameText(got, cmp, lines) && PasteMissed(got) && !Late())
            {
                Say("paste: nothing landed, typing");
                ClipBack(0);
                typed = lines ? TypeLines(label, box, out early) : TypeText(want);
                if (early) { Say("early send"); return "nosent"; }
                if (typed) got = WaitSame(box, cmp, lines, waits);
            }
            if (!typed) { got = BoxText(box); Say("sendinput refused"); }
            if (!SameText(got, cmp, lines) || Late())
            {
                Say("readback: " + Norm(got).Length + " / " + want.Length + " chars" + (Late() ? " (late)" : ""));
                return Clear(box, target, want) ? "diff" : "dirty";   // 打った字＝want
            }
            Thread.Sleep(300);
            // 送る直前（0a）: 住所・欄を探し直して同じ物・前のウィンドウ・指の在り処・中身・日本語入力が切れたまま
            AutomationElement w2;
            var doc2 = TargetScope(target, out w2);   // 2画面はその会話の画面の中の欄
            if (doc2 == null || !Same(PromptBox(doc2), box))
                return Clear(box, target, want) ? "diff" : "dirty";   // 打った字＝want
            if (!FrontIsClaude(w) || !FocusIs(box)) return "dirty";
            int imeNow = ImeOpen(ime);
            string now = BoxText(box);
            if (!SafeToSend(before, imeTyped, imeNow, now, cmp, lines) || Late())
            {
                Say("presend: ime " + imeNow + " / text " + (SameText(now, cmp, lines) ? "same" : "diff") + (Late() ? " / late" : ""));
                return Clear(box, target, want) ? "diff" : "dirty";   // 打った字＝want
            }
            bool pressed = send == "enter"
                ? Send(new[] { Key(VK_RETURN, 0, 0), Key(VK_RETURN, 0, KEYEVENTF_KEYUP) })
                : Combo(VK_CONTROL, VK_RETURN, 0);
            if (!pressed) return "nosent";
            for (int i = 0; i < 30; i++)   // 送られたら欄が空になる（3 秒まで）
            {
                Thread.Sleep(100);
                string t = BoxText(box);
                if (t == null || Norm(t) == "") return "ok";
            }
            return "nosent";
        }
        finally
        {
            ClipBack(300);   // 貼った時だけ、前のクリップボードに戻す（欄が貼った字を読み終える間を置く）
            if (wasOpen == 1) ImeSet(ime, true);   // 元の入切に戻す（送り終えた・やめた後）
        }
    }

    // ---- 4択（以前の ask_pick.ps1 と同じ照らし・会話を開いて確かめた後）----

    /// <summary>: 今の画面から、カードの問いの選ぶ画面（言葉と同じ名前の Text の親の切り替えのボタンがちょうど1つ・その近くの送信のボタンがちょうど1つ・
    /// その入れ物に問いの文）を探し直す。見つかれば null、無ければ訳（none・many・nosubmit・noq・stale＝読む途中で要素が消えた）。
    /// 押した後の見分けもこれで見る（古い要素の IsOffscreen・消えたを当てにしない）。</summary>
    static string Locate(AutomationElement doc, string label, string qn, string submit,
                         out AutomationElement btn, out AutomationElement sub, out AutomationElement qa)
    {
        btn = null; sub = null; qa = null;
        try
        {
            var tcond = new AndCondition(new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Text),
                                         new PropertyCondition(AutomationElement.NameProperty, label));
            var walker = TreeWalker.ControlViewWalker;
            var btns = new List<AutomationElement>();
            foreach (AutomationElement t in doc.FindAll(TreeScope.Descendants, tcond))
            {
                var p = walker.GetParent(t);
                object tp;
                if (p != null && p.Current.ControlType == ControlType.Button && p.TryGetCurrentPattern(TogglePattern.Pattern, out tp)) btns.Add(p);
            }
            if (btns.Count == 0) return "none";
            if (btns.Count > 1) return "many";
            var scond = new AndCondition(new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Button),
                                         new PropertyCondition(AutomationElement.NameProperty, submit));
            AutomationElementCollection subs = null;
            var anc = walker.GetParent(btns[0]);
            for (int up = 0; up < 8 && anc != null; up++)
            {
                subs = anc.FindAll(TreeScope.Descendants, scond);
                if (subs.Count > 0) break;
                anc = walker.GetParent(anc);
            }
            if (subs == null || subs.Count != 1) return "nosubmit";
            var q = anc;
            bool found = false;
            for (int k = 0; k < 4 && q != null && !found; k++)
            {
                if (q.FindAll(TreeScope.Descendants, scond).Count > 1) break;
                // 問いの字は選ぶボタンの外だけで照らす（ボタンの中の注釈に別の問いの頭があっても、その問いのボタンと取り違えない）
                string ql = QuestionLetters(q);
                if (ql != null && ql.Contains(qn)) found = true;
                else
                {
                    GC.KeepAlive(q.Current.ControlType);   // 新2: HasQuestion は古い要素も「無い」と返す＝古ければここで投げて stale にする
                    q = walker.GetParent(q);
                }
            }
            if (!found) return "noq";
            btn = btns[0]; sub = subs[0]; qa = q;
            return null;
        }
        catch (ElementNotAvailableException) { return "stale"; }
        catch (InvalidOperationException) { return "stale"; }
    }

    static bool IsOn(AutomationElement b)
    {
        try
        {
            object tp;
            return b.TryGetCurrentPattern(TogglePattern.Pattern, out tp) && ((TogglePattern)tp).Current.ToggleState == ToggleState.On;
        }
        catch (ElementNotAvailableException) { return false; }
        catch (InvalidOperationException) { return false; }
    }

    static string AskPick(AutomationElement w, AutomationElement doc, string label, string qn, string submit, bool dry, string target)
    {
        AutomationElement btn, sub, qa;
        string miss = Locate(doc, label, qn, submit, out btn, out sub, out qa);
        // 選ぶ画面は番が終わってから描かれる＝出るまで 0.4 秒ごとに 6 秒まで（20 秒の持ち時間の内）
        for (int i = 0; i < 15 && (miss == "none" || miss == "stale") && !Late(); i++)
        {
            Thread.Sleep(400);
            miss = Locate(doc, label, qn, submit, out btn, out sub, out qa);
        }
        if (miss == "stale") miss = "none";
        if (miss != null) return miss;
        if (dry)
        {
            // 押さずに、押す位置と守りの照らし（前のウィンドウ・その位置の要素がボタンか）だけを出す
            Say("plan: option " + PlanClick(btn, w, doc) + " / submit " + PlanClick(sub, w, doc) + " / on " + IsOn(btn));
            return "dry";
        }
        if (Late()) return "slow";   // 待ちを延ばした分、押す前にも持ち時間を見る
        if (!StillTarget(target)) return "nosession";   // 押す直前にもう一度、住所がカードの会話か
        // 選択肢も「次へ」「送信」も本物のマウスで押す。
        // 入（On）の印は当てにならない＝もう入でも押す（カードに出るのは1つだけ選ぶ問いだけ＝フックがいくつも選べる問いを出さない・押し直しても選んだまま）
        string why = ClickElement(btn, w, doc, "option", null);
        if (why != null) { Say("click: option " + why); return Acted ? "nosent" : "window"; }
        bool on = false;
        int gone = 0;
        for (int i = 0; i < 14 && !on; i++)
        {
            Thread.Sleep(150);
            AutomationElement b2, s2, q2;
            string m = Locate(doc, label, qn, submit, out b2, out s2, out q2);
            if (m == null) { gone = 0; btn = b2; sub = s2; qa = q2; on = IsOn(b2); }
            else if (m != "stale" && ++gone >= 2) { Say("after option: " + m); return "nosent"; }   // 選んだだけで画面が替わった（作りが違う）＝分からない
        }
        if (!on) { Say("after option: not on"); return "nosent"; }   // 押した後＝送ったかもしれない側（サーバーは2度送らない）
        // 押す直前（指を乗せた後）にもう一度、同じ問いの選ぶ画面で・選んだボタンが入・送信のボタンが同じで押せる
        Func<string> still = () =>
        {
            AutomationElement b3, s3, q3;
            string m = Locate(doc, label, qn, submit, out b3, out s3, out q3);
            if (m != null) return "changed: " + m;
            if (!Same(b3, btn)) return "changed: option";   // 新3
            if (!IsOn(b3)) return "changed: off";
            if (!Same(s3, sub)) return "changed: submit";
            try { if (!s3.Current.IsEnabled) return "changed: disabled"; } catch (ElementNotAvailableException) { return "changed: stale"; }
            return null;
        };
        // 「次へ」「送信」は選ぶまで押せない作りがある＝押せるようになるまで 1 秒待つ
        bool en = false;
        for (int i = 0; i < 7; i++)
        {
            try { en = sub.Current.IsEnabled; } catch (ElementNotAvailableException) { en = false; }
            if (en) break;
            Thread.Sleep(150);
        }
        if (!en) { Say("after option: submit disabled"); return "nosent"; }
        if (!StillTarget(target)) { Say("after option: moved"); return "nosent"; }
        string why2 = ClickElement(sub, w, doc, "submit", still);
        // 選択肢はもう押した（acting の後）。同じ画面だと確かめた直後に、送信を押す前に止まった訳（UnsentWhy）だけ unsent
        // （サーバーは「もう答えた」にしない＝スマホから押し直せる）。画面が替わった（次の問いへ進んだ・送られたかもしれない）・押すを断られた
        // （入ったかもしれない）・知らない訳は nosent＝PC で確かめて答える（押し直しが次の問いを前の問いの答えで押さない）
        if (why2 != null) { Say("click: submit " + why2); return UnsentWhy(why2) ? "unsent" : "nosent"; }
        // 押した後: 選ぶ画面を探し直して、この問いの物が 2 回続けて無ければ進んだ（ok）。少なくとも 1 秒は見る（持ち時間を過ぎても）
        gone = 0;
        int off = 0;
        for (int i = 0; i < 15 && (i < 5 || !Late()); i++)
        {
            Thread.Sleep(200);
            AutomationElement b4, s4, q4;
            string m = Locate(doc, label, qn, submit, out b4, out s4, out q4);
            if (m == "stale") { gone = 0; off = 0; continue; }
            if (m == null)
            {
                gone = 0;
                // 新5: 答えた後も記録に同じ画面が残る作りなら、送信のボタンが押せなくなる（2回続けて＝送った）
                bool en4 = true;
                try { en4 = s4.Current.IsEnabled; } catch (ElementNotAvailableException) { }
                off = en4 ? 0 : off + 1;
                if (off >= 2) { Say("after submit: disabled"); return "ok"; }
                continue;
            }
            off = 0;
            if (++gone >= 2) return "ok";
        }
        return "nosent";
    }

    /// <summary>: 送信の ClickElement の訳が「同じ画面だと確かめた直後に、押す前に止まった」物か（＝unsent・押し直せる）。
    /// 偽＝gone・changed: none／noq／many／stale／option／submit（画面が替わった）・refused（押す・離すを断られた）・知らない訳。</summary>
    public static bool UnsentWhy(string why)
    {
        if (why == null) return false;
        if (why.StartsWith("hand: ")) return true;
        switch (why)
        {
            case "nothit": case "nothit: window": case "offview": case "notfront": case "moved": case "slow":
            case "changed: off": case "changed: disabled": case "refused: move":
                return true;
            default:
                return false;
        }
    }

    // ---- 本物のマウスで押す（nosent）----
    // 守り（どれかが外れたら押さない）: ボタンの真ん中がウィンドウの見えている範囲の内・前のウィンドウが Claude のアプリのそのウィンドウ・その位置の一番上のウィンドウが
    // そのウィンドウ・その位置の UIA の要素が押すボタン（かその中）・マウスのボタンが押されていない・マウスが動いていない（PC の前の人の手と競らない）。
    // 指を動かした後にもう一度「指がその位置・その位置の要素がボタン・前のウィンドウ」を見てから、押す・離すを1回の SendInput で。押した後は指を元の位置へ。

    static bool Acted;   // 「acting」を出した（ここから先は送ったかもしれない）

    /// <summary>要素の四角（l,t,w,h）の真ん中の px。ウィンドウの見えている範囲（vl,vt,vw,vh）の内側（端から 2 px）で、要素が 4 px 以上の時だけ。</summary>
    public static bool ClickPoint(double l, double t, double w, double h, double vl, double vt, double vw, double vh, out int x, out int y)
    {
        x = 0; y = 0;
        if (double.IsNaN(l) || double.IsNaN(t) || double.IsInfinity(w) || double.IsInfinity(h) || w < 4 || h < 4 || vw < 4 || vh < 4) return false;
        x = (int)Math.Floor(l + w / 2); y = (int)Math.Floor(t + h / 2);
        return x >= vl + 2 && x < vl + vw - 2 && y >= vt + 2 && y < vt + vh - 2;
    }

    /// <summary>画面の px を SendInput の ABSOLUTE｜VIRTUALDESK の 0〜65535 へ（サーバー pc_remote.py の abs_norm と同じ式）。</summary>
    public static int AbsNorm(int p, int o, int n)
    {
        n = Math.Max(1, n);
        p = Math.Max(0, Math.Min(n - 1, p - o));
        return (int)Math.Max(0, Math.Min(65535, ((2L * p + 1) * 65536) / (2L * n)));
    }

    /// <summary>ウィンドウの見えている範囲＝Document（会話の画面）の四角とウィンドウの四角の重なり。取れなければ空。</summary>
    static System.Windows.Rect ViewRect(AutomationElement w, AutomationElement doc)
    {
        try
        {
            var a = w.Current.BoundingRectangle;
            var b = doc.Current.BoundingRectangle;
            a.Intersect(b);
            return a;
        }
        catch (ElementNotAvailableException) { return System.Windows.Rect.Empty; }
    }

    /// <summary>押す位置（見えていなければ1回だけ ScrollIntoView）。押せない時は訳（offview）。</summary>
    static string Where(AutomationElement el, AutomationElement w, AutomationElement doc, bool scroll, out int x, out int y)
    {
        x = 0; y = 0;
        for (int k = 0; k < 2; k++)
        {
            System.Windows.Rect r, v = ViewRect(w, doc);
            try { r = el.Current.BoundingRectangle; } catch (ElementNotAvailableException) { return "gone"; }
            if (!r.IsEmpty && !v.IsEmpty && ClickPoint(r.X, r.Y, r.Width, r.Height, v.X, v.Y, v.Width, v.Height, out x, out y)) return null;
            if (!scroll || k > 0) return "offview";
            object sp;
            try { if (el.TryGetCurrentPattern(ScrollItemPattern.Pattern, out sp)) ((ScrollItemPattern)sp).ScrollIntoView(); else return "offview"; }
            catch (Exception) { return "offview"; }
            WaitSteady(el);
        }
        return "offview";
    }

    /// <summary>（click: submit nothit）: ボタンの四角が 2 回続けて同じになるまで 100 ms ごとに最長 1.2 秒待つ
    /// （スクロール・次の問いの頁へ替わる動きの途中で位置を読まない）。</summary>
    static void WaitSteady(AutomationElement el)
    {
        System.Windows.Rect prev = System.Windows.Rect.Empty;
        for (int i = 0; i < 12; i++)
        {
            Thread.Sleep(100);
            System.Windows.Rect r;
            try { r = el.Current.BoundingRectangle; } catch (ElementNotAvailableException) { return; }
            if (i > 0 && r == prev) return;
            prev = r;
        }
    }

    /// <summary>: 押す点の候補（真ん中・上寄り 1/4・下寄り 3/4・左寄り 1/4・右寄り 3/4 の順）。どの点も見えている範囲の端から 2 px 内側の物だけ・
    /// 要素が 4 px 未満（形が読めない）なら空。1 つ目は（見えていれば）ClickPoint と同じ真ん中。</summary>
    public static List<int[]> ClickPoints(double l, double t, double w, double h, double vl, double vt, double vw, double vh)
    {
        var ps = new List<int[]>();
        if (double.IsNaN(l) || double.IsNaN(t) || double.IsInfinity(w) || double.IsInfinity(h) || w < 4 || h < 4 || vw < 4 || vh < 4) return ps;
        double[][] fs = { new[] { 0.5, 0.5 }, new[] { 0.5, 0.25 }, new[] { 0.5, 0.75 }, new[] { 0.25, 0.5 }, new[] { 0.75, 0.5 } };
        foreach (var f in fs)
        {
            int x = (int)Math.Floor(l + w * f[0]), y = (int)Math.Floor(t + h * f[1]);
            if (x < vl + 2 || x >= vl + vw - 2 || y < vt + 2 || y >= vt + vh - 2) continue;
            bool dup = false;
            foreach (var p in ps) if (p[0] == x && p[1] == y) dup = true;
            if (!dup) ps.Add(new[] { x, y });
        }
        return ps;
    }

    /// <summary>: ボタンの四角の中で HitIs が真の最初の点（ClickPoints の順）。無ければ false。</summary>
    static bool HitPoint(AutomationElement el, AutomationElement w, AutomationElement doc, out int x, out int y)
    {
        x = 0; y = 0;
        System.Windows.Rect r, v = ViewRect(w, doc);
        try { r = el.Current.BoundingRectangle; } catch (ElementNotAvailableException) { return false; }
        if (r.IsEmpty || v.IsEmpty) return false;
        foreach (var p in ClickPoints(r.X, r.Y, r.Width, r.Height, v.X, v.Y, v.Width, v.Height))
            if (HitIs(el, w, p[0], p[1])) { x = p[0]; y = p[1]; return true; }
        return false;
    }

    static string RectNote(System.Windows.Rect a)
    {
        return a.IsEmpty ? "-" : (int)a.X + "," + (int)a.Y + " " + (int)a.Width + "x" + (int)a.Height;
    }

    /// <summary>: nothit の手がかりの1行＝ボタンの四角・見えている範囲・(x,y) に実際にあった要素の型と ClassName・AutomationId
    /// （「下の欄に隠れた」か「動きの途中で読んだ」かを次の1回で見分ける）。名前・字は出さない（会話の中身を記録に書かない）。</summary>
    static string HitNote(AutomationElement el, AutomationElement w, AutomationElement doc, int x, int y)
    {
        string r = "-", what = "-";
        try { r = RectNote(el.Current.BoundingRectangle); } catch (ElementNotAvailableException) { }
        try
        {
            var h = AutomationElement.FromPoint(new System.Windows.Point(x, y));
            if (h != null)
                what = h.Current.ControlType.ProgrammaticName.Replace("ControlType.", "") + " class=" + Cut(h.Current.ClassName, 24)
                    + " id=" + Cut(h.Current.AutomationId, 16);
        }
        catch (Exception) { }
        return "hit: rect " + r + " view " + RectNote(ViewRect(w, doc)) + " at " + x + "," + y + " is " + what;
    }

    /// <summary>(x,y) の一番上のウィンドウが Claude のそのウィンドウで、そこの UIA の要素が el（かその中・8 段まで）か。</summary>
    static bool HitIs(AutomationElement el, AutomationElement w, int x, int y)
    {
        IntPtr hwnd; int pid;
        try { hwnd = new IntPtr(w.Current.NativeWindowHandle); pid = w.Current.ProcessId; } catch (ElementNotAvailableException) { return false; }
        IntPtr top = WindowFromPoint(new POINT { x = x, y = y });
        if (top == IntPtr.Zero) return false;
        IntPtr root = GetAncestor(top, 2);   // GA_ROOT
        uint rp;
        GetWindowThreadProcessId(root, out rp);
        if (rp != (uint)pid || (hwnd != IntPtr.Zero && root != hwnd)) return false;   // 別のウィンドウ（通知・別のアプリ）が上に被っている
        AutomationElement h;
        try { h = AutomationElement.FromPoint(new System.Windows.Point(x, y)); } catch (Exception) { return false; }
        var walker = TreeWalker.ControlViewWalker;
        for (int i = 0; i < 8 && h != null; i++)
        {
            if (Same(h, el)) return true;
            try { h = walker.GetParent(h); } catch (Exception) { return false; }
        }
        return false;
    }

    /// <summary>マウスのボタン（左・右・真ん中）か修飾のキー（Shift・Ctrl・Alt・左右の Win）が押されている（押すと修飾付きの押し・ドラッグになる）。</summary>
    static bool ButtonsDown()
    {
        return HeldWhy() != null;
    }

    /// <summary>押されている物の訳（hand: button＝マウスのボタン・hand: key＝修飾のキー・新6）・無ければ null。</summary>
    static string HeldWhy()
    {
        foreach (int vk in new[] { 0x01, 0x02, 0x04 })
            if ((GetAsyncKeyState(vk) & 0x8000) != 0) return "hand: button";
        foreach (int vk in new[] { 0x10, 0x11, 0x12, 0x5B, 0x5C })
            if ((GetAsyncKeyState(vk) & 0x8000) != 0) return "hand: key";
        return null;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct LASTINPUTINFO { public uint cbSize; public uint dwTime; }
    [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LASTINPUTINFO p);

    /// <summary>最後の入力の時刻（GetLastInputInfo の dwTime・読めなければ 0）。</summary>
    static uint LastInput()
    {
        var li = new LASTINPUTINFO { cbSize = (uint)Marshal.SizeOf(typeof(LASTINPUTINFO)) };
        return GetLastInputInfo(ref li) ? li.dwTime : 0;
    }

    /// <summary>(x,y) の一番上のウィンドウが Claude のそのウィンドウか。</summary>
    static bool RootIs(AutomationElement w, int x, int y)
    {
        IntPtr hwnd; int pid;
        try { hwnd = new IntPtr(w.Current.NativeWindowHandle); pid = w.Current.ProcessId; } catch (ElementNotAvailableException) { return false; }
        IntPtr top = WindowFromPoint(new POINT { x = x, y = y });
        if (top == IntPtr.Zero) return false;
        IntPtr root = GetAncestor(top, 2);   // GA_ROOT
        uint rp;
        GetWindowThreadProcessId(root, out rp);
        return rp == (uint)pid && (hwnd == IntPtr.Zero || root == hwnd);
    }

    /// <summary>最後の入力（キー・マウス・どこから来た物も）から何 ms か。読めなければ -1。</summary>
    static long IdleMs()
    {
        var li = new LASTINPUTINFO { cbSize = (uint)Marshal.SizeOf(typeof(LASTINPUTINFO)) };
        if (!GetLastInputInfo(ref li)) return -1;
        return (uint)Environment.TickCount - li.dwTime;   // 49 日で一周する数の差（uint の引き算で一周をまたいでも正しい）
    }

    /// <summary>PC の前の人が手を使っていないか（マウスのボタン・修飾のキーが押されていない・最後の入力から 0.8 秒たった）。
    /// 2 秒まで待つ（スマホからの入力はカードの担当の間はサーバーが止めている＝来るのは人の手）。使っていれば訳。キーボードもみる。</summary>
    static string HandBusy()
    {
        string why = null;
        for (int i = 0; i < 10; i++)
        {
            long idle = IdleMs();
            why = HeldWhy() ?? ((idle >= 0 && idle < 800) ? "hand: input" : null);
            if (why == null) return null;
            Thread.Sleep(200);
        }
        return why;
    }

    static INPUT Mouse(uint flags, int nx, int ny)
    {
        var i = new INPUT { type = 0 };
        i.u.mi = new MOUSEINPUT { dx = nx, dy = ny, dwFlags = flags };
        return i;
    }

    /// <summary>el の真ん中を本物のマウスで押す。押したら null・押さなかったら訳（offview・notfront・nothit・hand: …・moved・slow・changed: …）、
    /// 指を動かすだけを断られたら refused: move（押していない）、押す・離すを SendInput に断られたら refused（Acted＝送ったかもしれない）。
    /// ★押した後に返すのは null か refused だけ（AskPick の unsent が頼る・試験が縛る）。still＝押す直前（指を乗せた後）の追加の照らし（null で無し）。</summary>
    static string ClickElement(AutomationElement el, AutomationElement w, AutomationElement doc, string what, Func<string> still)
    {
        int x, y;
        string where = Where(el, w, doc, true, out x, out y);
        if (where != null) return where;
        if (!FrontIsClaude(w)) return "notfront";
        string busy = HandBusy();
        if (busy != null) return busy;
        if (!HitIs(el, w, x, y))
        {
            // まず動き（次の問いの頁へ替わる・高さが替わる）が止まるのを待って読み直す
            WaitSteady(el);
            where = Where(el, w, doc, true, out x, out y);
            if (where != null) return where;
        }
        if (!HitIs(el, w, x, y))
        {
            // 真ん中が見えている範囲の内でも、上に被さる物（下の入力欄・見出し）の下のことがある＝1回だけ送ってから見直す
            // 新4: 上のウィンドウが別（通知・別のアプリ）の時は送っても直らない＝会話を回さない
            if (!RootIs(w, x, y)) { Say(HitNote(el, w, doc, x, y)); return "nothit: window"; }
            object sp;
            try { if (el.TryGetCurrentPattern(ScrollItemPattern.Pattern, out sp)) ((ScrollItemPattern)sp).ScrollIntoView(); } catch (Exception) { }
            WaitSteady(el);
            where = Where(el, w, doc, false, out x, out y);
            if (where != null) return where;
            // 真ん中が当たらなければボタンの四角の中の別の点（上寄り・下寄り・左寄り・右寄り）＝以後の見直しはその点で
            int hx, hy;
            if (!HitPoint(el, w, doc, out hx, out hy)) { Say(HitNote(el, w, doc, x, y)); return "nothit"; }
            x = hx; y = hy;
        }
        // 新1: 遅い照らし（Locate＝会話全体を読む）は指を乗せる前に。乗せた後は速い照らしだけ（80 ms の間に人の入力が無いかも見る）
        if (still != null)
        {
            string ch = still();
            if (ch != null) return ch;
            busy = HandBusy();   // still（会話全体を読む）の間に人が打っていたら待つ
            if (busy != null) return busy;
            if (!HitIs(el, w, x, y)) { Say(HitNote(el, w, doc, x, y)); return "nothit"; }
        }
        POINT orig;
        GetCursorPos(out orig);
        int vx = GetSystemMetrics(76), vy = GetSystemMetrics(77), vw = GetSystemMetrics(78), vh = GetSystemMetrics(79);
        int nx = AbsNorm(x, vx, vw), ny = AbsNorm(y, vy, vh);
        uint mv = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
        uint pre = LastInput();
        if (!Send(new[] { Mouse(mv, nx, ny) })) return "refused: move";   // 指を動かすだけを断られた＝押していない（選択肢の側は Acted がまだ偽＝window）
        // 自分の動きが入力の時刻に載る（前と違う値になる）まで 100 ms まで待ってから控える（重い時に自分の動きを人の手と取り違えない）
        uint mark = LastInput();
        for (int i = 0; i < 10 && mark == pre; i++) { Thread.Sleep(10); mark = LastInput(); }
        Thread.Sleep(80);   // 指が乗った後の形（ホバー）で、もう一度見る
        POINT now;
        GetCursorPos(out now);
        string back = null;
        if (now.x != x || now.y != y) back = "moved";
        else if (ButtonsDown()) back = HeldWhy() ?? "hand: button";
        else if (!FrontIsClaude(w)) back = "notfront";
        else if (!HitIs(el, w, x, y)) back = "nothit";
        else if (Late()) back = "slow";   // 持ち時間は押す直前に見る
        else if (mark == 0 || LastInput() != mark) back = "hand: input";   // 読めない時（0）も押さない   //新1: 乗せた後に人がホイール・キーを使った
        if (back != null)
        {
            if (back == "nothit") Say(HitNote(el, w, doc, x, y));   // 指を戻す前（ホバーの形のまま）に読む
            if (now.x == x && now.y == y) SetCursorPos(orig.x, orig.y);   // 指を戻す（人が動かした後なら触らない）
            return back;
        }
        Say("click: " + what + " " + x + "," + y);
        if (!Acted) { Say("acting"); Acted = true; }   // ここから先は送ったかもしれない（サーバーはこの後の error も2度送らない）
        // 左右のボタンを入れ替えた PC では主のボタン＝右（SendInput の LEFT は実際の左のボタン）
        bool swap = GetSystemMetrics(23) != 0;   // SM_SWAPBUTTON
        uint dn = swap ? 0x0008u : MOUSEEVENTF_LEFTDOWN, upf = swap ? 0x0010u : MOUSEEVENTF_LEFTUP;
        bool ok = Send(new[] { Mouse(mv | dn, nx, ny), Mouse(mv | upf, nx, ny) });
        if (!ok) Send(new[] { Mouse(mv | upf, nx, ny) });   // 押すだけ入って離すが入らなかった時に押したままを残さない
        Thread.Sleep(60);
        POINT after;
        GetCursorPos(out after);
        if (after.x == x && after.y == y) SetCursorPos(orig.x, orig.y);
        return ok ? null : "refused";
    }

    /// <summary>dry の確かめ: 押す位置と、守りの照らしの結果（押さない・スクロールしない）。</summary>
    static string PlanClick(AutomationElement el, AutomationElement w, AutomationElement doc)
    {
        int x, y;
        string where = Where(el, w, doc, false, out x, out y);
        if (where != null) return where;
        bool hit = HitIs(el, w, x, y);
        string s = x + "," + y + " front=" + FrontIsClaude(w) + " hit=" + hit;
        if (hit) return s;
        // 真ん中が当たらない時に押す点（ClickElement と同じ別の点）・どれも当たらなければ手がかり
        int hx, hy;
        return s + (HitPoint(el, w, doc, out hx, out hy) ? " use " + hx + "," + hy + " hit=True" : " use none " + HitNote(el, w, doc, x, y));
    }

    // ---- 読むだけ----

    static bool IsAntigravityPath(string p)
    {
        if (string.IsNullOrEmpty(p)) return false;
        string s = p.Replace('/', '\\').ToLowerInvariant();
        return s.EndsWith("\\antigravity.exe");
    }

    static bool IsAntigravityApp(int pid)
    {
        IntPtr h = OpenProcess(0x1000, false, (uint)pid);
        if (h == IntPtr.Zero) return false;
        try
        {
            var sb = new StringBuilder(1024);
            uint n = (uint)sb.Capacity;
            if (!QueryFullProcessImageName(h, 0, sb, ref n)) return false;
            return IsAntigravityPath(sb.ToString());
        }
        finally { CloseHandle(h); }
    }

    static List<AutomationElement> AntigravityWindows()
    {
        var res = new List<AutomationElement>();
        var cond = new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Window);
        foreach (AutomationElement w in AutomationElement.RootElement.FindAll(TreeScope.Children, cond))
        {
            try { if (IsAntigravityApp(w.Current.ProcessId)) res.Add(w); } catch (ElementNotAvailableException) { }
        }
        return res;
    }

    /// <summary>: Antigravity Desktop のウィンドウ構造を読むだけ（UIA の Document / Edit を実測・Chromium の初回木生成に備え3回まで待つ）。</summary>
    static void AgyProbe()
    {
        var ws = AntigravityWindows();
        Say("agy-windows: " + ws.Count);
        foreach (var w in ws)
        {
            string wname = "", wcls = "";
            try { wname = w.Current.Name ?? ""; wcls = w.Current.ClassName ?? ""; } catch (ElementNotAvailableException) { }
            Say("agy-window: [" + Cut(wname, 60) + "] class=" + wcls);
            int nd = 0, ne = 0;
            for (int attempt = 0; attempt < 3; attempt++)
            {
                if (attempt > 0) Thread.Sleep(700);
                nd = 0; ne = 0;
                try
                {
                    var dcond = new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Document);
                    foreach (AutomationElement d in w.FindAll(TreeScope.Descendants, dcond))
                    {
                        if (++nd > 15) break;
                        try
                        {
                            string dn = d.Current.Name ?? "", dc = d.Current.ClassName ?? "", da = d.Current.AutomationId ?? "";
                            var dr = d.Current.BoundingRectangle;
                            Say("  doc(" + attempt + "): name=[" + Cut(dn, 40) + "] class=" + dc + " aid=" + da + " rect=" + dr);
                        }
                        catch (ElementNotAvailableException) { }
                    }
                }
                catch (Exception) { }
                try
                {
                    var econd = new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Edit);
                    foreach (AutomationElement e in w.FindAll(TreeScope.Descendants, econd))
                    {
                        if (++ne > 30) break;
                        try
                        {
                            string en = e.Current.Name ?? "", ec = e.Current.ClassName ?? "", ea = e.Current.AutomationId ?? "";
                            var er = e.Current.BoundingRectangle;
                            string t = BoxText(e);
                            Say("  edit(" + attempt + "): name=[" + Cut(en, 40) + "] class=" + ec + " aid=" + ea + " rect=" + er
                                + " text=" + (t == null ? "-" : "[" + Cut(Norm(t), 20) + "] len " + Norm(t).Length));
                        }
                        catch (ElementNotAvailableException) { }
                    }
                }
                catch (Exception) { }
                int nf = 0;
                try
                {
                    var fcond = new PropertyCondition(AutomationElement.IsKeyboardFocusableProperty, true);
                    foreach (AutomationElement f in w.FindAll(TreeScope.Descendants, fcond))
                    {
                        try
                        {
                            if (f.Current.IsOffscreen) continue;
                            string ct = f.Current.ControlType.ProgrammaticName ?? "";
                            string fn = f.Current.Name ?? "", fc = f.Current.ClassName ?? "", fa = f.Current.AutomationId ?? "";
                            object tp, vp;
                            bool hasT = f.TryGetCurrentPattern(TextPattern.Pattern, out tp);
                            bool hasV = f.TryGetCurrentPattern(ValuePattern.Pattern, out vp);
                            bool interesting = hasT || hasV || ct.Contains("Edit") || ct.Contains("Document")
                                || fn.IndexOf("Send", StringComparison.OrdinalIgnoreCase) >= 0
                                || fn.IndexOf("Ask", StringComparison.OrdinalIgnoreCase) >= 0
                                || fn.IndexOf("送信", StringComparison.Ordinal) >= 0
                                || fc.IndexOf("editor", StringComparison.OrdinalIgnoreCase) >= 0
                                || fc.IndexOf("lexical", StringComparison.OrdinalIgnoreCase) >= 0
                                || fc.IndexOf("input", StringComparison.OrdinalIgnoreCase) >= 0;
                            if (!interesting) continue;
                            if (++nf > 30) break;
                            var fr = f.Current.BoundingRectangle;
                            string t = BoxText(f);
                            Say("  focus(" + attempt + "): type=" + ct + " name=[" + Cut(fn, 40) + "] class=" + Cut(fc, 40)
                                + " aid=" + Cut(fa, 30) + " T=" + hasT + " V=" + hasV + " rect=" + fr
                                + " text=" + (t == null ? "-" : "[" + Cut(Norm(t), 20) + "] len " + Norm(t).Length));
                        }
                        catch (ElementNotAvailableException) { }
                    }
                }
                catch (Exception) { }
                if (nd > 0 || ne > 0 || nf > 0) break;
            }
            if (nd == 0 && ne == 0)
            {
                Say("  fallback shape & raw:");
                Shape(w, 0, 5, new int[] { 0 });
                RawDocs(w);
            }
        }
    }

    // ---- Antigravity Desktop の既存会話へ送る（agy-say） ----

    /// <summary>: Antigravity Desktop の Document.Name が会話タイトルと厳密一致（または 8 文字以上の "…" 省略接頭辞一致）するか。</summary>
    public static bool AgyTitleMatch(string docName, string title)
    {
        string dn = Norm(docName);
        string t = Norm(title);
        if (string.IsNullOrEmpty(dn) || string.IsNullOrEmpty(t)) return false;
        if (dn == t || dn.StartsWith(t + " - ", StringComparison.Ordinal) || dn.StartsWith(t + " — ", StringComparison.Ordinal))
            return true;
        if (t.EndsWith("…", StringComparison.Ordinal))
        {
            string prefix = t.Substring(0, t.Length - 1).TrimEnd();
            if (prefix.Length >= 8)
            {
                int sep = dn.IndexOf(" - ", StringComparison.Ordinal);
                int sepEm = dn.IndexOf(" — ", StringComparison.Ordinal);
                int cut = sep >= 0 && sepEm >= 0 ? Math.Min(sep, sepEm) : Math.Max(sep, sepEm);
                string head = cut >= 0 ? dn.Substring(0, cut) : dn;
                return head.StartsWith(prefix, StringComparison.Ordinal);
            }
        }
        return false;
    }

    /// <summary>: Antigravity Desktop の入力欄（ComboBox "Message input"）が空か（"" またはプレースホルダ "Message input"）。</summary>
    public static bool AgyIsEmpty(string raw)
    {
        if (raw == null) return false;
        string n = Norm(raw);
        return n == "" || AgyBoxName(n);
    }

    // アプリ 2.43 から画面が端末の言葉になった（入力欄の名前も訳される）＝アプリの辞書（/i18n/<言葉>.json の 8149804412433629664）から写した
    static readonly HashSet<string> AgyBoxNames = new HashSet<string> {
        "Message input", "メッセージ入力欄", "Nachrichteneingabe", "Saisie de message", "Entrada de mensaje", "메시지 입력란", "消息输入框", "訊息輸入框",
        "Entrada de mensagem", "Input del messaggio", "Поле ввода сообщения", "Ô nhập tin nhắn", "Input pesan", "Mesaj girişi",
        "Pole wprowadzania wiadomości", "Berichtinvoer", "ช่องป้อนข้อความ", "मैसेज इनपुट" };

    /// <summary>Antigravity の入力欄の名前か（どの言葉の画面でも）。</summary>
    public static bool AgyBoxName(string name) { return name != null && AgyBoxNames.Contains(Norm(name)); }

    static bool FrontIsAntigravity(AutomationElement w)
    {
        return FrontIsTheWindow(w);
    }

    static void BringFrontAgy(AutomationElement w)
    {
        IntPtr h;
        try { h = new IntPtr(w.Current.NativeWindowHandle); } catch (ElementNotAvailableException) { return; }
        if (h == IntPtr.Zero) return;
        if (IsIconic(h)) ShowWindow(h, 9);   // SW_RESTORE
        if (FrontIsAntigravity(w)) return;
        var mv = new INPUT[1];
        mv[0].type = 0;
        mv[0].u.mi = new MOUSEINPUT { dwFlags = 0x0001 };   // MOUSEEVENTF_MOVE・0,0
        SendInput(1, mv, Marshal.SizeOf(typeof(INPUT)));
        SetForegroundWindow(h);
        Thread.Sleep(250);
    }

    static AutomationElement AgyDocOnce(AutomationElement w)
    {
        try
        {
            var dcond = new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Document);
            var hits = new List<AutomationElement>();
            foreach (AutomationElement d in w.FindAll(TreeScope.Descendants, dcond))
            {
                try
                {
                    if (d.Current.AutomationId == "RootWebArea" && !string.IsNullOrEmpty(Norm(d.Current.Name)))
                        hits.Add(d);
                }
                catch (ElementNotAvailableException) { }
            }
            return hits.Count == 1 ? hits[0] : null;
        }
        catch (ElementNotAvailableException) { return null; }
        catch (InvalidOperationException) { return null; }
    }

    static AutomationElement AgyDoc(AutomationElement w)
    {
        for (int attempt = 0; attempt < 3; attempt++)
        {
            if (attempt > 0) Thread.Sleep(700);
            var d = AgyDocOnce(w);
            if (d != null) return d;
        }
        return null;
    }

    static AutomationElement AgyPromptBox(AutomationElement doc)
    {
        var cond = new AndCondition(
            new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.ComboBox),
            new PropertyCondition(AutomationElement.IsKeyboardFocusableProperty, true),
            new PropertyCondition(AutomationElement.IsEnabledProperty, true));
        var res = new List<AutomationElement>();
        try
        {
            foreach (AutomationElement e in doc.FindAll(TreeScope.Descendants, cond))
            {
                try { if (!e.Current.IsOffscreen && AgyBoxName(e.Current.Name)) res.Add(e); }
                catch (ElementNotAvailableException) { }
            }
        }
        catch (ElementNotAvailableException) { return null; }
        return res.Count == 1 ? res[0] : null;
    }

    static string AgyClickCenter(AutomationElement el, AutomationElement w, AutomationElement doc)
    {
        int x, y;
        string where = Where(el, w, doc, false, out x, out y);
        if (where != null) return where;
        if (!FrontIsAntigravity(w)) return "notfront";
        if (!HitIs(el, w, x, y)) return "nothit";
        POINT orig;
        GetCursorPos(out orig);
        int vx = GetSystemMetrics(76), vy = GetSystemMetrics(77), vw = GetSystemMetrics(78), vh = GetSystemMetrics(79);
        int nx = AbsNorm(x, vx, vw), ny = AbsNorm(y, vy, vh);
        uint mv = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
        bool swap = GetSystemMetrics(23) != 0;
        uint dn = swap ? 0x0008u : MOUSEEVENTF_LEFTDOWN, upf = swap ? 0x0010u : MOUSEEVENTF_LEFTUP;
        bool ok = Send(new[] { Mouse(mv | dn, nx, ny), Mouse(mv | upf, nx, ny) });
        if (!ok) Send(new[] { Mouse(mv | upf, nx, ny) });
        Thread.Sleep(60);
        POINT after;
        GetCursorPos(out after);
        if (after.x == x && after.y == y) SetCursorPos(orig.x, orig.y);
        return ok ? null : "refused";
    }

    static bool AgyClear(AutomationElement w, AutomationElement doc, AutomationElement box, string wantText)
    {
        if (!FrontIsAntigravity(w) || !Same(AgyPromptBox(doc), box) || !FocusIs(box)) return false;
        string now = BoxText(box);
        if (now == null) return false;
        if (AgyIsEmpty(now)) return true;
        if (!OnlyOurs(now, Norm(wantText))) { Say("clear: not only ours"); return false; }
        Combo(VK_CONTROL, VK_A, 0);
        Thread.Sleep(80);
        if (!FocusIs(box)) return false;
        Send(new[] { Key(VK_BACK, 0, 0), Key(VK_BACK, 0, KEYEVENTF_KEYUP) });
        for (int i = 0; i < 10; i++)
        {
            Thread.Sleep(100);
            string t = BoxText(box);
            if (t != null && AgyIsEmpty(t)) return true;
        }
        return false;
    }

    static readonly Regex AgySidRe = new Regex("^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$", RegexOptions.Compiled);

    /// <summary>開いている画面の住所がその会話の番号を含むか（住所が読めない・番号の形でない＝偽）。</summary>
    public static bool AgyUrlHasSid(string url, string sid)
    {
        return !string.IsNullOrEmpty(url) && sid != null && AgySidRe.IsMatch(sid) && url.IndexOf(sid, StringComparison.OrdinalIgnoreCase) >= 0;
    }

    /// <summary>開いている画面が相手の会話か。bysid＝同じ題（前方一致）の会話が他にある（サーバーが言う）＝題では決めず住所の番号だけ。ほかは今まで通り題。</summary>
    public static bool AgyIsConv(bool bysid, string url, string docName, string sid, string title)
    {
        return bysid ? AgyUrlHasSid(url, sid) : AgyTitleMatch(docName, title);
    }

    /// <summary>左の一覧のどのリンクを押すか（番号の合うリンクの数・題の合うリンクの数 → 1＝番号の方・2＝題の方・0＝押さない）。bysid は題で選ばない。</summary>
    public static int AgyLinkPick(bool bysid, int sidLinks, int nameLinks)
    {
        if (sidLinks > 0) return sidLinks == 1 ? 1 : 0;
        return !bysid && nameLinks == 1 ? 2 : 0;
    }

    static string AgyDocUrl(AutomationElement d)
    {
        try
        {
            object vp;
            return d.TryGetCurrentPattern(ValuePattern.Pattern, out vp) ? ((ValuePattern)vp).Current.Value : null;
        }
        catch (ElementNotAvailableException) { return null; }
        catch (InvalidOperationException) { return null; }
        catch (COMException) { return null; }   // アプリが固まっている・描き直しの最中＝読めない（相手の会話と見ない）
    }

    static bool AgyOnConv(AutomationElement doc, bool bysid, string sid, string title)
    {
        string name = "";
        try { name = doc.Current.Name ?? ""; } catch (Exception) { return false; }
        return AgyIsConv(bysid, bysid ? AgyDocUrl(doc) : null, name, sid, title);
    }

    static bool AgySwitchSession(AutomationElement w, ref AutomationElement doc, string sid, string title, bool uiaOnly = false, bool bysid = false)
    {
        System.Windows.Rect wr;
        try { wr = w.Current.BoundingRectangle; } catch (ElementNotAvailableException) { return false; }
        if (wr.IsEmpty || wr.Width <= 0) return false;
        double sidebarMaxX = wr.Left + wr.Width * 0.45;

        var sidLinks = new List<AutomationElement>();
        var nameLinks = new List<AutomationElement>();
        string nt = Norm(title);
        try
        {
            var hcond = new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Hyperlink);
            foreach (AutomationElement h in w.FindAll(TreeScope.Descendants, hcond))
            {
                try
                {
                    if (!h.Current.IsEnabled) continue;
                    var r = h.Current.BoundingRectangle;
                    if (r.IsEmpty || r.Left >= sidebarMaxX) continue;

                    bool sidMatch = false;
                    if (!string.IsNullOrEmpty(sid))
                    {
                        object vp;
                        if (h.TryGetCurrentPattern(ValuePattern.Pattern, out vp))
                        {
                            string val = ((ValuePattern)vp).Current.Value ?? "";
                            if (val.IndexOf(sid, StringComparison.OrdinalIgnoreCase) >= 0) sidMatch = true;
                        }
                    }
                    if (sidMatch) { sidLinks.Add(h); continue; }

                    if (!string.IsNullOrEmpty(nt) && Norm(h.Current.Name) == nt) nameLinks.Add(h);
                }
                catch (ElementNotAvailableException) { }
            }
        }
        catch (ElementNotAvailableException) { return false; }

        int pick = AgyLinkPick(bysid, sidLinks.Count, nameLinks.Count);
        if (pick == 0) return false;
        AutomationElement link = pick == 1 ? sidLinks[0] : nameLinks[0];
        bool invoked = false;
        try
        {
            object ip;
            if (link.TryGetCurrentPattern(InvokePattern.Pattern, out ip))
            {
                ((InvokePattern)ip).Invoke();
                invoked = true;
            }
        }
        catch (Exception) { invoked = false; }
        if (!invoked)
        {
            if (uiaOnly) return false;   // 押せる部品が無ければ諦める（前に出す・座標で押す道へ落ちない）
            BringFrontAgy(w);
            if (!FrontIsAntigravity(w)) return false;
            if (AgyClickCenter(link, w, doc) != null) return false;
        }
        for (int i = 0; i < 15 && !Late(); i++)
        {
            Thread.Sleep(200);
            string docName = null;
            try { docName = doc.Current.Name; }
            catch (Exception)
            {
                var d2 = AgyDocOnce(w);
                if (d2 != null)
                {
                    doc = d2;
                    try { docName = doc.Current.Name; } catch (Exception) { }
                }
            }
            if (docName != null && AgyIsConv(bysid, bysid ? AgyDocUrl(doc) : null, docName, sid, title))
            {
                if (bysid) Thread.Sleep(300);   // 住所が先に変わる＝中身が描き直されるのを待つ
                return true;
            }
        }
        return false;
    }

    // slash＝サーバーが agy acp の「/」の一覧と照らした文（頭の「/名前」だけ通す＝UnsafeSlash・Claude の say の slash と同じ関所）
    static string AgySay(string sid, string text, string title, string send, bool dry, bool slash = false, bool bysid = false)
    {
        if (slash ? UnsafeSlash(text) : UnsafeSay(text)) return "unsafe";
        if (string.IsNullOrEmpty(Norm(title))) return "nosession";
        var ws = AntigravityWindows();
        if (ws.Count == 0) return "nowin";
        if (!dry && ws.Count == 1)
        {   // しまってあるウィンドウは、会話の切り替えも入力欄も使えない（本物で nosession）＝先に開く（送る時はどのみち前に出す）
            try
            {
                IntPtr h = new IntPtr(ws[0].Current.NativeWindowHandle);
                if (h != IntPtr.Zero && IsIconic(h)) { ShowWindow(h, 9); Thread.Sleep(900); }   // SW_RESTORE
            }
            catch (ElementNotAvailableException) { }
        }

        var cands = new List<AutomationElement>();
        var cdocs = new List<AutomationElement>();
        foreach (var candW in ws)
        {
            if (ws.Count > 1)
            {
                try
                {
                    IntPtr h = new IntPtr(candW.Current.NativeWindowHandle);
                    var r = candW.Current.BoundingRectangle;
                    if (!IsIconic(h) && (r.IsEmpty || r.Width < 100 || r.Height < 100)) continue;
                }
                catch (ElementNotAvailableException) { continue; }
            }
            var d = AgyDoc(candW);
            if (d != null) { cands.Add(candW); cdocs.Add(d); }
        }
        if (cands.Count == 0) return "nosession";

        AutomationElement w = null, doc = null;
        if (cands.Count == 1)
        {
            w = cands[0]; doc = cdocs[0];
        }
        else
        {
            int matched = 0;
            for (int i = 0; i < cands.Count; i++)
                if (AgyOnConv(cdocs[i], bysid, sid, title)) { w = cands[i]; doc = cdocs[i]; matched++; }
            if (matched == 0 && bysid)   // 番号の会話がどのウィンドウにも開いていない＝題の合うウィンドウ（1 つだけ）で番号のリンクから切り替える
                for (int i = 0; i < cands.Count; i++)
                    if (AgyOnConv(cdocs[i], false, sid, title)) { w = cands[i]; doc = cdocs[i]; matched++; }
            if (matched != 1) return "nosession";
        }

        try { var n = doc.Current.Name; } catch (ElementNotAvailableException) { return "nosession"; }
        if (!AgyOnConv(doc, bysid, sid, title))
        {
            if (!AgySwitchSession(w, ref doc, sid, title, false, bysid)) return "nosession";
        }

        var box = AgyPromptBox(doc);
        if (box == null) return "nobox";
        string before = BoxText(box);
        if (before == null) return "nobox";
        if (!AgyIsEmpty(before)) return "draft";
        if (dry) return "dry";

        BringFrontAgy(w);
        if (!FrontIsAntigravity(w)) return "window";
        try { box.SetFocus(); } catch (Exception e) { Say("setfocus: " + e.GetType().Name); }
        Thread.Sleep(150);
        if (!FocusIs(box))
        {
            if (AgyClickCenter(box, w, doc) == null) Thread.Sleep(150);
        }
        if (!FrontIsAntigravity(w) || !FocusIs(box)) return "window";

        IntPtr ime = ImmGetDefaultIMEWnd(FocusHwnd());
        int wasOpen = ImeOpen(ime);
        if (wasOpen < 0) return "ime";
        try
        {
            if (wasOpen == 1 && !ImeSet(ime, false)) return "ime";
            int imeTyped = ImeOpen(ime);
            if (imeTyped != 0) return "ime";
            if (Late()) return "slow";
            if (!FrontIsAntigravity(w) || !FocusIs(box)) return "window";
            if (!AgyOnConv(doc, bysid, sid, title)) return "nosession";

            Say("acting");
            bool early = false;
            bool pasted = PasteText(text.Replace("\r\n", "\n"));
            Say("how: " + (pasted ? "paste" : "type"));
            int waits = Math.Min(50, 15 + text.Length / 50);
            bool typed = pasted || TypeLines(text, box, out early);
            if (early) { Say("early send"); return "nosent"; }
            string got = typed ? WaitSame(box, text, true, waits) : BoxText(box);
            if (pasted && !SameText(got, text, true) && got != null && AgyIsEmpty(got) && !Late())
            {
                Say("paste: nothing landed, typing");
                ClipBack(0);
                typed = TypeLines(text, box, out early);
                if (early) { Say("early send"); return "nosent"; }
                if (typed) got = WaitSame(box, text, true, waits);
            }
            if (!typed) { got = BoxText(box); Say("sendinput refused"); }
            if (!SameText(got, text, true) || Late())
            {
                Say("readback: " + Norm(got).Length + " / " + Norm(text).Length + " chars" + (Late() ? " (late)" : ""));
                return AgyClear(w, doc, box, text) ? "diff" : "dirty";
            }
            Thread.Sleep(300);
            if (!AgyOnConv(doc, bysid, sid, title) || !Same(AgyPromptBox(doc), box) || !FrontIsAntigravity(w) || !FocusIs(box))
                return AgyClear(w, doc, box, text) ? "diff" : "dirty";
            int imeNow = ImeOpen(ime);
            string now = BoxText(box);
            if (imeTyped != 0 || imeNow != 0 || !SameText(now, text, true) || Late())
            {
                Say("presend: ime " + imeNow + " / text " + (SameText(now, text, true) ? "same" : "diff") + (Late() ? " / late" : ""));
                return AgyClear(w, doc, box, text) ? "diff" : "dirty";
            }
            bool pressed = send == "enter"
                ? Send(new[] { Key(VK_RETURN, 0, 0), Key(VK_RETURN, 0, KEYEVENTF_KEYUP) })
                : Combo(VK_CONTROL, VK_RETURN, 0);
            if (!pressed) return "nosent";
            for (int i = 0; i < 30; i++)
            {
                Thread.Sleep(100);
                string t = BoxText(box);
                if (t == null || AgyIsEmpty(t)) return "ok";
            }
            return "nosent";
        }
        finally
        {
            ClipBack(300);
            if (wasOpen == 1) ImeSet(ime, true);
        }
    }

    // ---- Antigravity Desktop の許可待ちのカードに答える（agy-perm） ----
    // カード＝題「Allow <toolSummary>?」・選び肢 1「Yes, allow this time」・2 3「Yes, and always allow …」・4「No (tell the agent what to do instead)」・ボタン「Skip」「Submit」。
    // 押すのは 1（y）か 4（n）だけ＝「いつも許す」（2・3）は名前の照らしで通さない。UI Automation の名前とパターンで押す（座標・キーは使わない）。
    // 守り（どれかが外れたら押さない）: ウィンドウ・会話の題が合う（nosession）・カードの題が今の許可待ちの toolSummary と合う（mismatch・無ければ notfound）・
    // 題を持つ入れ物の中に選び肢がちょうど 1 つ（nooption）・押せる部品がある（nobutton）・選んだ印が読み返せる（unverified）・「Submit」がちょうど 1 つ（nosubmit）。
    // 本物のボタンの名前・部品の種類はカードが出た時に dry（押さずに照らして Say に出す）で確かめる。

    static readonly Regex AgyNumLead = new Regex(@"^\d{1,2}[.)]?\s*", RegexOptions.Compiled);

    /// <summary>カードの題（要素の名前）が「Allow <今の許可待ちの toolSummary>?」か。厳密一致か、16 文字以上の省略（…）の頭一致。</summary>
    public static bool AgyPermTitleMatch(string name, string summary)
    {
        string n = Norm(name), s = Norm(summary);
        if (n.Length == 0 || s.Length == 0 || !n.StartsWith("Allow ", StringComparison.Ordinal)) return false;
        if (n == "Allow " + s + "?") return true;
        string body = n.Substring(6);
        if (body.EndsWith("?", StringComparison.Ordinal)) body = body.Substring(0, body.Length - 1);
        if (!body.EndsWith("…", StringComparison.Ordinal)) return false;
        string head = body.Substring(0, body.Length - 1).TrimEnd();
        return head.Length >= 16 && s.StartsWith(head, StringComparison.Ordinal);
    }

    /// <summary>選び肢の名前が y＝1「Yes, allow this time」・n＝4「No (tell the agent what to do instead)」か（頭の番号は読み飛ばす・「always」の肢は通さない）。</summary>
    public static bool AgyPermOption(string name, bool yes)
    {
        string n = AgyNumLead.Replace(Norm(name), "");
        if (yes) return n == "Yes, allow this time";
        return n == "No (tell the agent what to do instead)" || n == "No";
    }

    public static bool AgyPermSubmit(string name) { return Norm(name) == "Submit"; }

    /// <summary>選び肢の名前 → 1「Yes, allow this time」・2「Yes, and always allow '…' in this conversation」・3「Yes, and always allow '…'」・4「No (…)」・0＝肢でない。</summary>
    public static int AgyPermOptionKind(string name)
    {
        string n = AgyNumLead.Replace(Norm(name), "");
        if (n == "Yes, allow this time") return 1;
        if (n == "No (tell the agent what to do instead)" || n == "No") return 4;
        if (n.StartsWith("Yes, and always allow ", StringComparison.Ordinal))
            return n.EndsWith(" in this conversation", StringComparison.Ordinal) ? 2 : 3;
        return 0;
    }

    /// <summary>入れ物の中の「Allow …?」の題の数（カードの入れ物は題がちょうど 1 つ＝2 つ以上は別のカードを巻き込んだ入れ物）。</summary>
    public static int AgyPermAllowCount(IList<string> names)
    {
        int c = 0;
        if (names == null) return 0;
        foreach (string nm in names)
        {
            string n = Norm(nm);
            if (n.Length <= 600 && n.StartsWith("Allow ", StringComparison.Ordinal) && n.EndsWith("?", StringComparison.Ordinal)) c++;
        }
        return c;
    }

    /// <summary>Submit の前の読み返し: 肢の種類 kinds（1〜4）と状態 states（1 入・0 切・-1 読めない）。want（1 か 4）の肢がちょうど 1 つで入、
    /// ほか（特に「いつも許す」の 2・3）が全部切の時だけ true。読めない肢が 1 つでもあれば false。</summary>
    public static bool AgyPermVerdict(int want, int[] kinds, int[] states)
    {
        if ((want != 1 && want != 4) || kinds == null || states == null || kinds.Length != states.Length) return false;
        int own = 0;
        for (int i = 0; i < kinds.Length; i++)
        {
            if (kinds[i] < 1 || kinds[i] > 4) return false;
            if (kinds[i] == want) { own++; if (states[i] != 1) return false; }
            else if (states[i] != 0) return false;
        }
        return own == 1;
    }

    /// <summary>: カードのウィンドウを探す（agy-say と同じ選び方・会話が違えば同じ手で切り替える＝dry は切り替えない）。見つからなければ訳の語、見つかれば null。</summary>
    static string AgyPermWindow(string sid, string title, bool dry, out AutomationElement w, out AutomationElement doc, bool bysid = false)
    {
        w = null; doc = null;
        var ws = AntigravityWindows();
        if (ws.Count == 0) return "nowin";
        var cands = new List<AutomationElement>();
        var cdocs = new List<AutomationElement>();
        foreach (var candW in ws)
        {
            if (ws.Count > 1)
            {
                try
                {
                    IntPtr h = new IntPtr(candW.Current.NativeWindowHandle);
                    var r = candW.Current.BoundingRectangle;
                    if (!IsIconic(h) && (r.IsEmpty || r.Width < 100 || r.Height < 100)) continue;
                }
                catch (ElementNotAvailableException) { continue; }
            }
            var d = AgyDoc(candW);
            if (d != null) { cands.Add(candW); cdocs.Add(d); }
        }
        if (cands.Count == 0) return "nosession";
        if (cands.Count == 1) { w = cands[0]; doc = cdocs[0]; }
        else
        {
            int matched = 0;
            for (int i = 0; i < cands.Count; i++)
                if (AgyOnConv(cdocs[i], bysid, sid, title)) { w = cands[i]; doc = cdocs[i]; matched++; }
            if (matched == 0 && bysid)
                for (int i = 0; i < cands.Count; i++)
                    if (AgyOnConv(cdocs[i], false, sid, title)) { w = cands[i]; doc = cdocs[i]; matched++; }
            if (matched != 1) return "nosession";
        }
        try { var n = doc.Current.Name; } catch (ElementNotAvailableException) { return "nosession"; }
        if (!AgyOnConv(doc, bysid, sid, title))
        {
            if (dry) return "nosession";   // dry は画面を替えない（会話の切り替えは押す時だけ）
            if (!AgySwitchSession(w, ref doc, sid, title, true, bysid)) return "nosession";   // UIA の押すだけ（座標・前に出す道は使わない）
            return "switched";   // 会話を切り替えた回は押さない（カードが描かれ直す＝スマホから押し直してもらう）
        }
        return null;
    }

    /// <summary>root の下の名前を一度にまとめて読む（要素 1 つずつの Current.Name はウィンドウをまたぐ呼びで遅い）。</summary>
    static List<KeyValuePair<AutomationElement, string>> AgyNames(AutomationElement root, int cap)
    {
        var res = new List<KeyValuePair<AutomationElement, string>>();
        var cr = new CacheRequest();
        cr.Add(AutomationElement.NameProperty);
        cr.TreeScope = TreeScope.Element;
        try
        {
            using (cr.Activate())
            {
                var all = root.FindAll(TreeScope.Descendants, Condition.TrueCondition);
                int k = 0;
                foreach (AutomationElement e in all)
                {
                    if (++k > cap) break;
                    string nm = null;
                    try { nm = e.Cached.Name; } catch (Exception) { }
                    if (!string.IsNullOrEmpty(nm)) res.Add(new KeyValuePair<AutomationElement, string>(e, nm));
                }
            }
        }
        catch (ElementNotAvailableException) { }
        catch (InvalidOperationException) { }
        return res;
    }

    /// <summary>: e か 3 段上までの親から、選ぶ（select）・切り替える（toggle）・押す（invoke）ことのできる部品を探す。
    /// 親は名前が空か ok を満たす時だけ（別の名前の入れ物を押さない）。</summary>
    static AutomationElement AgyPressable(AutomationElement e, Func<string, bool> ok, out string kind)
    {
        kind = null;
        var walker = TreeWalker.ControlViewWalker;
        AutomationElement cur = e;
        for (int i = 0; i < 4 && cur != null; i++)
        {
            try
            {
                if (i > 0)
                {
                    string an = cur.Current.Name;
                    if (!string.IsNullOrEmpty(Norm(an)) && !ok(an)) return null;
                }
                object p;
                if (cur.TryGetCurrentPattern(SelectionItemPattern.Pattern, out p)) { kind = "select"; return cur; }
                if (cur.TryGetCurrentPattern(TogglePattern.Pattern, out p)) { kind = "toggle"; return cur; }
                if (cur.TryGetCurrentPattern(InvokePattern.Pattern, out p)) { kind = "invoke"; return cur; }
                cur = walker.GetParent(cur);
            }
            catch (ElementNotAvailableException) { return null; }
            catch (InvalidOperationException) { return null; }
        }
        return null;
    }

    /// <summary>同じ名前の候補を、押せる部品に直して重なりを 1 つにまとめる。null＝ちょうど 1 つ・none＝名前の物が無い・nobutton＝押せる部品が無い・many＝2 つ以上。</summary>
    static string AgyResolve(List<AutomationElement> cands, Func<string, bool> ok, out AutomationElement el, out string kind)
    {
        el = null; kind = null;
        if (cands.Count == 0) return "none";
        var got = new List<AutomationElement>();
        var kinds = new List<string>();
        foreach (var c in cands)
        {
            string k;
            var p = AgyPressable(c, ok, out k);
            if (p == null) continue;
            bool dup = false;
            foreach (var g in got) { if (Same(g, p)) { dup = true; break; } }
            if (!dup) { got.Add(p); kinds.Add(k); }
        }
        if (got.Count == 0) return "nobutton";
        if (got.Count > 1) return "many";
        el = got[0]; kind = kinds[0];
        return null;
    }

    /// <summary>1 入・0 切・-1 読めない（押すだけの部品・消えた部品）。</summary>
    static int AgyPermState(AutomationElement e, string kind)
    {
        try
        {
            object p;
            if (kind == "select" && e.TryGetCurrentPattern(SelectionItemPattern.Pattern, out p)) return ((SelectionItemPattern)p).Current.IsSelected ? 1 : 0;
            if (kind == "toggle" && e.TryGetCurrentPattern(TogglePattern.Pattern, out p)) return ((TogglePattern)p).Current.ToggleState == ToggleState.On ? 1 : 0;
        }
        catch (ElementNotAvailableException) { }
        catch (InvalidOperationException) { }
        return -1;
    }

    /// <summary>入れ物 root の中の肢（1〜4）を押せる部品に直して（重なりは 1 つ・直せない肢は -1）状態を読む。肢の並びは「種類:状態」を list に。</summary>
    static bool AgyPermCheck(AutomationElement root, int want, List<string> list)
    {
        var kinds = new List<int>();
        var states = new List<int>();
        var seen = new List<AutomationElement>();
        foreach (var kv in AgyNames(root, 3000))
        {
            int k = AgyPermOptionKind(kv.Value);
            if (k == 0) continue;
            int kk = k;
            string pk;
            AutomationElement p = AgyPressable(kv.Key, delegate (string nm) { return AgyPermOptionKind(nm) == kk; }, out pk);
            if (p == null) { kinds.Add(k); states.Add(-1); continue; }
            bool dup = false;
            foreach (var g in seen) { if (Same(g, p)) { dup = true; break; } }
            if (dup) continue;
            seen.Add(p);
            kinds.Add(k);
            states.Add(AgyPermState(p, pk));
        }
        if (list != null) for (int i = 0; i < kinds.Count; i++) list.Add(kinds[i] + ":" + states[i]);
        return AgyPermVerdict(want, kinds.ToArray(), states.ToArray());
    }

    /// <summary>list の中のどの要素も、他の要素の 3 段以内の子でない物だけ残す（同じ題が外の入れ物と中の字の両方に出ても 1 つと数える）。</summary>
    static List<AutomationElement> AgyOutermost(List<AutomationElement> list)
    {
        var res = new List<AutomationElement>();
        var walker = TreeWalker.ControlViewWalker;
        foreach (var e in list)
        {
            bool nested = false;
            AutomationElement cur = e;
            for (int i = 0; i < 3 && cur != null && !nested; i++)
            {
                try { cur = walker.GetParent(cur); } catch (ElementNotAvailableException) { cur = null; }
                if (cur == null) break;
                foreach (var o in list) { if (!ReferenceEquals(o, e) && Same(cur, o)) { nested = true; break; } }
            }
            if (!nested) res.Add(e);
        }
        return res;
    }

    static bool AgyPermChosen(AutomationElement e, string kind)
    {
        try
        {
            object p;
            if (kind == "select" && e.TryGetCurrentPattern(SelectionItemPattern.Pattern, out p)) return ((SelectionItemPattern)p).Current.IsSelected;
            if (kind == "toggle" && e.TryGetCurrentPattern(TogglePattern.Pattern, out p)) return ((TogglePattern)p).Current.ToggleState == ToggleState.On;
        }
        catch (ElementNotAvailableException) { }
        catch (InvalidOperationException) { }
        return false;
    }

    static bool AgyPermPress(AutomationElement e, string kind)
    {
        try
        {
            object p;
            if (kind == "select" && e.TryGetCurrentPattern(SelectionItemPattern.Pattern, out p)) { ((SelectionItemPattern)p).Select(); return true; }
            if (kind == "toggle" && e.TryGetCurrentPattern(TogglePattern.Pattern, out p))
            {
                if (((TogglePattern)p).Current.ToggleState != ToggleState.On) ((TogglePattern)p).Toggle();   // 入っていれば触らない（切って外さない）
                return true;
            }
            if (kind == "invoke" && e.TryGetCurrentPattern(InvokePattern.Pattern, out p)) { ((InvokePattern)p).Invoke(); return true; }
        }
        catch (Exception) { }
        return false;
    }

    /// <summary>agy-perm＝許可待ちのカードの選び肢 1（y）か 4（n）を選んで「Submit」を押す。dry は押さずにウィンドウ・題・選び肢・部品の種類まで照らす。</summary>
    static string AgyPerm(string sid, string title, string summary, bool yes, bool dry, bool bysid = false)
    {
        if (string.IsNullOrEmpty(Norm(title))) return "nosession";
        if (string.IsNullOrEmpty(Norm(summary))) return "mismatch";
        AutomationElement w, doc;
        string miss = AgyPermWindow(sid, title, dry, out w, out doc, bysid);
        if (miss != null) return miss;

        // 1. カードの題（「Allow …?」）。今の許可待ちの題と合う物だけ。「Allow …?」の形で合わない物しか無ければ mismatch・何も無ければ notfound
        var heads = new List<AutomationElement>();
        int allows = 0;
        foreach (var kv in AgyNames(doc, 30000))
        {
            string n = Norm(kv.Value);
            if (n.Length > 600 || !n.StartsWith("Allow ", StringComparison.Ordinal) || !n.EndsWith("?", StringComparison.Ordinal)) continue;
            allows++;
            if (AgyPermTitleMatch(kv.Value, summary)) heads.Add(kv.Key);
        }
        if (heads.Count == 0) return allows > 0 ? "mismatch" : "notfound";
        heads = AgyOutermost(heads);   // 同じ題が入れ物と中の字の両方に出る形は 1 つ

        // 2. 題を持つ入れ物（8 段まで上がる）。選び肢が y・n の両方ある一番内側の入れ物がカード。その中の「Allow …?」の題が
        //    たどり始めた 1 つだけの時に限る（2 つ以上＝別のカードを巻き込んだ入れ物＝mismatch）
        AutomationElement opt = null, sub = null, cardRoot = null;
        string okind = null, skind = null, why = "nooption";
        int hits = 0;
        Func<string, bool> okOpt = delegate (string nm) { return AgyPermOption(nm, yes); };
        Func<string, bool> okSub = delegate (string nm) { return AgyPermSubmit(nm); };
        foreach (var head in heads)
        {
            AutomationElement root = head;
            var walker = TreeWalker.ControlViewWalker;
            for (int up = 0; up < 8 && !Late(); up++)
            {
                try { root = walker.GetParent(root); } catch (ElementNotAvailableException) { root = null; }
                if (root == null || Same(root, doc)) break;
                var ys = new List<AutomationElement>();
                var ns = new List<AutomationElement>();
                var ss = new List<AutomationElement>();
                var als = new List<AutomationElement>();
                foreach (var kv in AgyNames(root, 3000))
                {
                    if (AgyPermOption(kv.Value, true)) ys.Add(kv.Key);
                    else if (AgyPermOption(kv.Value, false)) ns.Add(kv.Key);
                    else if (AgyPermSubmit(kv.Value)) ss.Add(kv.Key);
                    else if (AgyPermAllowCount(new string[] { kv.Value }) == 1) als.Add(kv.Key);
                }
                if (ys.Count == 0 || ns.Count == 0) continue;   // まだカードの入れ物ではない（肢が両方そろうまで上がる）
                var allowNames = new List<string>();
                foreach (var a in AgyOutermost(als)) { try { allowNames.Add(a.Current.Name); } catch (ElementNotAvailableException) { } }
                if (AgyPermAllowCount(allowNames) != 1) { why = "mismatch"; break; }
                AutomationElement o, s;
                string ko, ks;
                string r1 = AgyResolve(yes ? ys : ns, okOpt, out o, out ko);
                if (r1 != null) { why = r1 == "nobutton" ? "nobutton" : "nooption"; break; }
                string r2 = AgyResolve(ss, okSub, out s, out ks);
                if (r2 != null) { why = "nosubmit"; break; }
                if (opt != null && Same(opt, o)) break;   // 同じカード（別の題の要素から同じ入れ物に着いた）
                hits++;
                opt = o; okind = ko; sub = s; skind = ks; cardRoot = root;
                break;
            }
        }
        if (hits > 1) return "mismatch";   // 同じ題のカードが 2 つ（どちらか分からない）
        if (hits == 0) return why;

        if (dry)
        {
            var lst = new List<string>();
            bool v = AgyPermCheck(cardRoot, yes ? 1 : 4, lst);
            Say("perm: card ok / option " + okind + " on=" + AgyPermChosen(opt, okind) + " / submit " + skind + " / options " + string.Join(" ", lst.ToArray()) + " / verdict(before press) " + v);
            return "dry";
        }
        if (Late()) return "slow";
        if (!AgyOnConv(doc, bysid, sid, title)) return "nosession";   // 押す直前にもう一度、ウィンドウがカードの会話か

        // 3. 選ぶ→選んだ印を読み返す→（自分の肢が入・ほか 3 肢が全部切を読み返す）→Submit。読めない部品（押すだけ）は選んだか分からない＝Submit を押さない
        Say("acting");
        if (!AgyPermPress(opt, okind)) return "nobutton";
        bool on = false;
        for (int i = 0; i < 10 && !on && !Late(); i++)
        {
            Thread.Sleep(150);
            on = AgyPermChosen(opt, okind);
        }
        if (!on) { Say("option: not confirmed (" + okind + ")"); return "unverified"; }
        var after = new List<string>();
        if (!AgyPermCheck(cardRoot, yes ? 1 : 4, after)) { Say("options after press: " + string.Join(" ", after.ToArray())); return "unverified"; }
        if (Late()) return "slow";
        if (!AgyPermPress(sub, skind)) return "nosubmit";
        return "ok";
    }

    // ---- 2026-12-30Antigravity Desktop の選ぶ形の問い（ask_question）に答える（agy-ask） ----
    // 選び肢の入力（ラジオ・チェック）の id は「ask-opt-<組の番号>-<肢の番号 1〜>」・自由記述は「…-__write_in__」（アプリ 2.43 の画面の作り）＝画面の言葉に依らない。
    // 1 問ずつ出る: 1 つ選ぶ問いは選ぶと次の問いへ自分で進む（最後の問いは進まない）・それ以外は「続行」「送信」（スキップの後ろの最後のボタン）を押す。
    // 守り: 出ている問いの肢の数と言葉が、サーバーの知っている問いと全部合う時だけ押す（mismatch）。座標・キーは使わない。

    static readonly Regex AgyOptId = new Regex(@"^ask-opt-(.+)-(\d{1,2}|__write_in__)$", RegexOptions.Compiled);

    static string AgyPlain(string s) { return Norm(Regex.Replace(s ?? "", @"[*_`~#\\]", "")); }

    /// <summary>画面の肢の名前が、i 番目（1〜）の肢 want か（頭に番号のカードが付く・Markdown の印は画面では消える）。</summary>
    public static bool AgyAskOption(string name, int i, string want)
    {
        string n = AgyPlain(name), w = AgyPlain(want);
        if (w.Length == 0) return false;
        return n == w || n == i + " " + w || n == i + w;
    }

    public class AgyQ { public int N; public List<int> Pick = new List<int>(); public string Write; public List<string> Opts = new List<string>(); }

    /// <summary>問いの答え（1 行 1 問・欄はタブ区切り: 選ぶ番号 1〜 のカンマ区切りか -・自由記述の b64 か -・肢の b64 のカンマ区切り）。形が違えば null。</summary>
    public static List<AgyQ> AgyAskSpec(string spec)
    {
        var res = new List<AgyQ>();
        foreach (string line in (spec ?? "").Split('\n'))
        {
            string[] f = line.Split('\t');
            if (f.Length != 3) return null;
            var q = new AgyQ();
            foreach (string o in f[2].Split(',')) q.Opts.Add(B64(o));
            q.N = q.Opts.Count;
            if (f[0] != "-")
                foreach (string p in f[0].Split(','))
                {
                    int k;
                    if (!int.TryParse(p, out k) || k < 1 || k > q.N || q.Pick.Contains(k)) return null;
                    q.Pick.Add(k);
                }
            if (f[1] != "-") q.Write = B64(f[1]);
            if ((q.Pick.Count == 0) == (q.Write == null)) return null;   // どちらか一方
            res.Add(q);
        }
        return res.Count >= 1 && res.Count <= 8 ? res : null;
    }

    /// <summary>今出ている問いの入力（番号 → 部品・自由記述は 0）と組の番号。出ていない・2 組以上なら false。</summary>
    static bool AgyAskNow(AutomationElement doc, out string group, out Dictionary<int, AutomationElement> els)
    {
        group = null; els = new Dictionary<int, AutomationElement>();
        var cond = new OrCondition(new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.RadioButton),
                                   new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.CheckBox));
        foreach (AutomationElement e in AgyCached(doc, cond))
        {
            Match m = AgyOptId.Match(e.Cached.AutomationId ?? "");
            if (!m.Success) continue;
            if (group != null && group != m.Groups[1].Value) return false;
            group = m.Groups[1].Value;
            els[m.Groups[2].Value == "__write_in__" ? 0 : int.Parse(m.Groups[2].Value)] = e;
        }
        return group != null;
    }

    /// <summary>1 入・0 切・-1 読めない。</summary>
    static int AgyAskOn(AutomationElement e)
    {
        int s = AgyPermState(e, "select");
        return s >= 0 ? s : AgyPermState(e, "toggle");
    }

    static bool AgyAskSet(AutomationElement e, bool on)
    {
        try
        {
            object p;
            int now = AgyAskOn(e);
            if (now == (on ? 1 : 0)) return true;
            if (on && e.TryGetCurrentPattern(SelectionItemPattern.Pattern, out p)) { ((SelectionItemPattern)p).Select(); return true; }
            if (e.TryGetCurrentPattern(TogglePattern.Pattern, out p)) { ((TogglePattern)p).Toggle(); return true; }
        }
        catch (Exception) { }
        return false;
    }

    // 「スキップ」の名前（アプリの辞書の 2073993552455528047 から写した）
    static readonly HashSet<string> AgySkipNames = new HashSet<string> {
        "Skip", "スキップ", "Überspringen", "Ignorer", "Omitir", "건너뛰기", "跳过", "略過", "Pular", "Salta", "Пропустить", "Bỏ qua", "Lewati", "Atla",
        "Pomiń", "Overslaan", "ข้าม", "छोड़ें" };

    /// <summary>問いのカードの「続行」か「送信」＝画面の並び順で、自由記述の入力の後ろの「スキップ」のすぐ次のボタン。edit＝自由記述の欄。
    /// 複数選ぶ問いのカードには囲みの部品が無い（親をたどれない）ので並び順で見る。</summary>
    static AutomationElement AgyAskGo(AutomationElement doc, string group, out AutomationElement edit)
    {
        edit = null;
        bool after = false, skip = false;
        foreach (AutomationElement e in AgyCached(doc, new OrCondition(
            new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.RadioButton), new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.CheckBox),
            new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Edit), new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.ComboBox),
            new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Button))))
        {
            if (!after) { after = e.Cached.AutomationId == "ask-opt-" + group + "-__write_in__"; continue; }
            var t = e.Cached.ControlType;
            if (t == ControlType.Edit && edit == null && !skip) edit = e;   // 自由記述の欄は「スキップ」より前だけ
            else if (t == ControlType.ComboBox) return null;   // カードを過ぎて、メッセージの入力欄まで来た
            else if (t == ControlType.Button)
            {
                if (skip) return e;
                skip = AgySkipNames.Contains(Norm(e.Cached.Name));
            }
        }
        return null;
    }

    /// <summary>doc の下の cond の部品を画面の並び順で（名前・id・種類をまとめて読む＝1 つずつウィンドウをまたいで聞くと数秒かかる）。消えた時は空。</summary>
    static List<AutomationElement> AgyCached(AutomationElement doc, Condition cond)
    {
        var res = new List<AutomationElement>();
        var cr = new CacheRequest();
        cr.Add(AutomationElement.NameProperty);
        cr.Add(AutomationElement.AutomationIdProperty);
        cr.Add(AutomationElement.ControlTypeProperty);
        try
        {
            using (cr.Activate())
                foreach (AutomationElement e in doc.FindAll(TreeScope.Descendants, cond)) res.Add(e);
        }
        catch (ElementNotAvailableException) { res.Clear(); }
        catch (InvalidOperationException) { res.Clear(); }
        return res;
    }

    static string AgyAsk(string sid, string title, List<AgyQ> qs, bool dry, bool bysid)
    {
        if (string.IsNullOrEmpty(Norm(title))) return "nosession";
        IntPtr small = IntPtr.Zero;   // しまってあるウィンドウは、前に出さずに開いて答え、終わったらしまい直す（しまったままだと画面の中身が更新されない）
        var ws = AntigravityWindows();
        foreach (var cw in ws)
        {
            if (dry || small != IntPtr.Zero) break;
            try
            {
                IntPtr h = new IntPtr(cw.Current.NativeWindowHandle);
                if (h == IntPtr.Zero || !IsIconic(h)) continue;
                if (ws.Count > 1)
                {   // ウィンドウが 2 つ以上ある時は、その会話が開いているウィンドウだけ
                    var d = AgyDocOnce(cw);
                    if (d == null || !AgyOnConv(d, bysid, sid, title)) continue;
                }
                ShowWindow(h, 4);   // SW_SHOWNOACTIVATE
                small = h;
                Thread.Sleep(900);
            }
            catch (ElementNotAvailableException) { }
        }
        try { return AgyAskIn(sid, title, qs, dry, bysid); }
        finally { if (small != IntPtr.Zero) ShowWindow(small, 7); }   // SW_SHOWMINNOACTIVE
    }

    static string AgyAskIn(string sid, string title, List<AgyQ> qs, bool dry, bool bysid)
    {
        AutomationElement w, doc;
        string miss = AgyPermWindow(sid, title, dry, out w, out doc, bysid);
        if (miss == "switched") { Thread.Sleep(800); miss = AgyPermWindow(sid, title, true, out w, out doc, bysid); }
        if (miss != null) return miss;
        string last = null;
        for (int qi = 0; qi < qs.Count; qi++)
        {
            AgyQ q = qs[qi];
            string group = null;
            Dictionary<int, AutomationElement> els = null;
            bool have = false;
            for (int i = 0; i < 20 && !Late(); i++)
            {
                have = AgyAskNow(doc, out group, out els) && group != last;
                if (have) break;
                Thread.Sleep(150);
            }
            if (!have) return qi == 0 ? "notfound" : "unverified";
            // 出ている問いが、答える問いか（肢の数と言葉が全部合う）
            int n = 0;
            foreach (int k in els.Keys) if (k > 0) n++;
            if (n != q.N) return "mismatch";
            for (int k = 1; k <= q.N; k++)
            {
                string nm = null;
                if (els.ContainsKey(k)) nm = els[k].Cached.Name;
                if (!AgyAskOption(nm, k, q.Opts[k - 1])) { Say("ask: option " + k + " differs"); return "mismatch"; }
            }
            if (q.Write != null && !els.ContainsKey(0)) return "nooption";
            AutomationElement edit;
            if (dry) { Say("ask: card ok / options " + n + " / go " + (AgyAskGo(doc, group, out edit) != null)); return "dry"; }
            if (Late()) return "slow";
            if (!AgyOnConv(doc, bysid, sid, title)) return "nosession";
            if (qi == 0) Say("acting");
            bool isLast = qi == qs.Count - 1;
            bool radio = false;
            radio = els[1].Cached.ControlType == ControlType.RadioButton;
            if (radio && q.Pick.Count > 1) return "mismatch";
            if (!radio) foreach (var kv in els)
            {
                if (kv.Key == 0 ? q.Write != null : q.Pick.Contains(kv.Key)) continue;
                if (!AgyAskSet(kv.Value, false)) return "unverified";   // アプリの画面で先に付けた印は外す
            }
            if (q.Write != null)
            {
                if (AgyAskGo(doc, group, out edit) == null) return "nosubmit";
                object vp;
                if (edit == null || !edit.TryGetCurrentPattern(ValuePattern.Pattern, out vp)) return "nobox";
                if (!AgyAskSet(els[0], true)) return "nobutton";
                Thread.Sleep(150);
                try
                {
                    ((ValuePattern)vp).SetValue(q.Write);
                    Thread.Sleep(250);
                    if (Norm(((ValuePattern)vp).Current.Value) != Norm(q.Write)) return "diff";
                }
                catch (ElementNotAvailableException) { return "unverified"; }
                catch (InvalidOperationException) { return "nobox"; }
            }
            else foreach (int k in q.Pick) if (!AgyAskSet(els[k], true)) return "nobutton";
            last = group;
            if (radio && q.Write == null && !isLast)
            {   // 自分で次の問いへ進む（進まなければ下で「続行」を押す）
                bool moved = false;
                for (int i = 0; i < 20 && !moved && !Late(); i++)   // 隠れていたウィンドウはタイマーが遅い（1 秒ごと）
                {
                    Thread.Sleep(150);
                    string g2; Dictionary<int, AutomationElement> e2;
                    moved = AgyAskNow(doc, out g2, out e2) && g2 != group;
                }
                if (moved) continue;
            }
            // 選んだ物だけが入っているかを読み返してから押す
            bool same = false;
            for (int i = 0; i < 10 && !same && !Late(); i++)
            {
                Thread.Sleep(150);
                same = true;
                foreach (var kv in els)
                {
                    bool want = kv.Key == 0 ? q.Write != null : q.Pick.Contains(kv.Key);
                    if (AgyAskOn(kv.Value) != (want ? 1 : 0)) { same = false; break; }
                }
            }
            string gn; Dictionary<int, AutomationElement> en2;
            if (!isLast && AgyAskNow(doc, out gn, out en2) && gn != group) continue;   // 待ちを抜けた後に、自分で次の問いへ進んだ
            if (!same)
            {
                var st = new List<string>();
                foreach (var kv in els) st.Add(kv.Key + ":" + AgyAskOn(kv.Value));
                string g3; Dictionary<int, AutomationElement> e3;
                Say("ask: question " + (qi + 1) + " / states " + string.Join(" ", st.ToArray()) + " / still " + (AgyAskNow(doc, out g3, out e3) && g3 == group));
                return "unverified";
            }
            var go = AgyAskGo(doc, group, out edit);
            if (go == null) { Say("ask: question " + (qi + 1) + " / no button"); return "nosubmit"; }
            bool en = false;
            for (int i = 0; i < 10 && !en && !Late(); i++)
            {
                try { en = go.Current.IsEnabled; } catch (ElementNotAvailableException) { return "unverified"; }
                if (!en) Thread.Sleep(100);
            }
            if (!AgyOnConv(doc, bysid, sid, title)) return "nosession";   // 押す直前にもう一度
            if (!en || !AgyPermPress(go, "invoke")) { Say("ask: question " + (qi + 1) + " / button " + (en ? "not pressed" : "disabled")); return "nosubmit"; }
        }
        return "ok";
    }

    static void Probe()
    {
        var ws = ClaudeWindows();
        Say("windows: " + ws.Count);
        foreach (var w in ws)
        {
            string url, how; int depth, seen;
            var sw = Stopwatch.StartNew();
            var d = Doc(w, out url, out depth, out seen, out how, 3);
            string name = "", wname = "", wcls = "";
            try { if (d != null) name = d.Current.Name; } catch (ElementNotAvailableException) { }
            try { wname = w.Current.Name; wcls = w.Current.ClassName; } catch (ElementNotAvailableException) { }
            Say("window: [" + Cut(wname, 30) + "] class=" + wcls + " front=" + FrontIsClaude(w) + " doc=" + (d != null)
                + " how=" + how + " depth=" + depth + " seen=" + seen + " ms=" + sw.ElapsedMilliseconds
                + " url=" + (url == null ? "-" : Regex.Replace(url, "local_[0-9a-f-]+", "local_…")) + " name=[" + Cut(name, 40) + "]");
            if (d == null)
            {
                Shape(w, 0, 4, new int[] { 0 });   // 見つからない訳を探す手がかり（上の4段の形・名前は短く）
                RawDocs(w);                         // Control view で外されている線を潰す（Raw view でも数える）
                continue;
            }
            var bs = Boxes(d);
            Say("boxes: " + bs.Count);
            foreach (var b in bs)
            {
                var r = b.Current.BoundingRectangle;
                string t = BoxText(b);
                Say("  box: type=" + b.Current.ControlType.ProgrammaticName + " name=[" + Cut(b.Current.Name, 40) + "] pm=" + IsProseMirror(b) + " rect=" + r
                    + " text=" + (t == null ? "-" : "[" + Cut(Norm(t), 30) + "] len " + Norm(t).Length) + " focus=" + FocusIs(b));
            }
            var pb = PromptBox(d);
            Say("prompt: " + (pb == null ? "-" : "[" + Cut(pb.Current.Name, 40) + "]"));
            // 問いの確かめ（会話全体の Text）の時間＝長い会話で測る。比べに今までの道（1 個ずつ Current.Name）も
            var hq = Stopwatch.StartNew(); int nt; bool cachedOk;
            HasQuestion(d, "probe", out nt, out cachedOk);
            Say("HasQuestion: " + hq.ElapsedMilliseconds + " ms（要素 " + nt + "・" + (cachedOk ? "まとめて" : "1 個ずつ") + "）");
            hq = Stopwatch.StartNew(); int nt2 = 0;
            try
            {
                foreach (AutomationElement t in d.FindAll(TreeScope.Descendants, new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Text)))
                {
                    if (t.Current.Name != null) nt2++;
                }
            }
            catch (ElementNotAvailableException) { }
            Say("  今までの道（1 個ずつ）: " + hq.ElapsedMilliseconds + " ms（要素 " + nt2 + "）");
            var bcond = new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Button);
            // 選ぶ画面のボタン（切り替えのボタン・次へ・送信・戻る）を先に全部（40 個の枠をサイドバーのボタンが埋めて出なかった）。
            // 押す位置と守りの照らし（front・hit）も出す（押さない）
            // 次へ・送信・戻るを先に（切り替えのボタンがサイドバーに多くても枠を埋められない）・1個ずつ包む（描き替えの最中でも落ちない）
            int np = 0;
            var picks = new List<AutomationElement>();
            var togs = new List<AutomationElement>();
            foreach (AutomationElement b in d.FindAll(TreeScope.Descendants, bcond))
            {
                try
                {
                    object tp;
                    string bn = b.Current.Name ?? "";
                    if (bn == "次へ" || bn == "送信" || bn == "戻る") picks.Add(b);
                    else if (b.TryGetCurrentPattern(TogglePattern.Pattern, out tp)) togs.Add(b);
                }
                catch (Exception) { }
            }
            picks.AddRange(togs);
            foreach (var b in picks)
            {
                if (++np > 40) break;
                try
                {
                    object tp;
                    bool tog = b.TryGetCurrentPattern(TogglePattern.Pattern, out tp);
                    string st = tog ? ((TogglePattern)tp).Current.ToggleState.ToString() : "-";
                    Say("  pick: [" + Cut(b.Current.Name, 30) + "] toggle=" + st + " enabled=" + b.Current.IsEnabled + " off=" + b.Current.IsOffscreen
                        + " rect=" + b.Current.BoundingRectangle + " at " + PlanClick(b, w, d));
                }
                catch (Exception e) { Say("  pick: (" + e.GetType().Name + ")"); }
            }
            Say("picks: " + picks.Count);
            int nb = 0;
            foreach (AutomationElement b in d.FindAll(TreeScope.Descendants, bcond))
            {
                object tp, ip;
                bool tog = b.TryGetCurrentPattern(TogglePattern.Pattern, out tp), inv = b.TryGetCurrentPattern(InvokePattern.Pattern, out ip);
                string bn = b.Current.Name ?? "";
                if (bn.Length == 0 || b.Current.IsOffscreen) continue;
                if (++nb > 40) break;
                Say("  button: [" + Cut(bn, 30) + "] toggle=" + tog + " invoke=" + inv);
            }
        }
        IntPtr ime = ImmGetDefaultIMEWnd(FocusHwnd());
        Say("ime: " + (ime == IntPtr.Zero ? "none" : ImeOpen(ime).ToString()));
        Say("hand: idle " + IdleMs() + " ms / held " + (HeldWhy() ?? "none") + " / swap " + (GetSystemMetrics(23) != 0));   // （新6）
        Say("claude://: " + (HasClaudeProtocol() ? "関連付けあり" : "関連付けなし"));
    }

    static string Cut(string s, int n) { s = s ?? ""; return s.Length > n ? s.Substring(0, n) + "…" : s; }

    /// <summary>probe の手がかり: Raw view（Control view で外される要素も見る）で Document を数え、claude.ai の物の段を出す（30 段・4000 個まで）。</summary>
    static void RawDocs(AutomationElement w)
    {
        var walker = TreeWalker.RawViewWalker;
        var level = new List<AutomationElement> { w };
        int seen = 0, docs = 0, claude = 0, at = -1;
        for (int depth = 0; depth < 30 && level.Count > 0 && seen < 4000; depth++)
        {
            var next = new List<AutomationElement>();
            foreach (var e in level)
            {
                AutomationElement c;
                try { c = walker.GetFirstChild(e); } catch (ElementNotAvailableException) { continue; }
                for (int k = 0; c != null && k < 400 && seen < 4000; k++)
                {
                    seen++;
                    try
                    {
                        if (c.Current.ControlType == ControlType.Document)
                        {
                            docs++;
                            if (DocUrl(c) != null) { claude++; if (at < 0) at = depth + 1; }
                        }
                    }
                    catch (ElementNotAvailableException) { }
                    next.Add(c);
                    try { c = walker.GetNextSibling(c); } catch (ElementNotAvailableException) { break; }
                }
            }
            level = next;
        }
        Say("  raw: seen=" + seen + " documents=" + docs + " claude.ai=" + claude + " depth=" + at);
    }

    /// <summary>probe の手がかり: e の下の木の形（種類・class・名前の頭・子の数）を max 段まで、全部で 60 行まで。</summary>
    static void Shape(AutomationElement e, int depth, int max, int[] lines)
    {
        if (depth >= max || lines[0] >= 60) return;
        var walker = TreeWalker.ControlViewWalker;
        AutomationElement c;
        try { c = walker.GetFirstChild(e); } catch (ElementNotAvailableException) { return; }
        for (int k = 0; c != null && k < 12 && lines[0] < 60; k++)
        {
            try
            {
                var cur = c.Current;
                lines[0]++;
                Say("  " + new string(' ', depth * 2) + cur.ControlType.ProgrammaticName.Replace("ControlType.", "") + " class=" + Cut(cur.ClassName, 30)
                    + " name=[" + Cut(cur.Name, 20) + "]" + (DocUrl(c) != null ? " ← claude.ai" : ""));
            }
            catch (ElementNotAvailableException) { }
            Shape(c, depth + 1, max, lines);
            try { c = walker.GetNextSibling(c); } catch (ElementNotAvailableException) { break; }
        }
    }

    static int SelfTest()
    {
        int bad = 0;
        Action<bool, string> ok = (c, what) => { if (!c) { bad++; Say("NG " + what); } };
        ok(Norm("  取り込んで 送って \r\n") == "取り込んで 送って", "norm spaces");
        ok(Norm("​") == "", "norm zero width");
        ok(Norm("取りんでって送込") != Norm("取り込んで送って"), "garbled differs");
        ok(Norm("今週だけ緩る") != Norm("今週だけ緩める"), "dropped char differs");
        string id = "local_0123abcd-0000-4000-8000-0123456789ab";
        ok(TargetRe.IsMatch(id), "target ok");
        ok(!TargetRe.IsMatch("local_x; calc"), "target injection");
        ok(IsTarget(UrlHead + id, id), "url exact");
        ok(IsTarget(UrlHead + id + "?x=1", id), "url query");
        ok(!IsTarget(UrlHead + id + "0", id), "url longer id");
        ok(!IsTarget("https://claude.ai/epitaxy/local_other", id), "url other");
        ok(FrontOnly("local_x; calc", true) == "nosession" && FrontOnly(null, true) == "nosession", "front: 形の違う会話は開かない");
        // ウィンドウが出ていない時の手（最小化は戻す・しまわれたら claude:// で出す・ウィンドウが2つ以上などは今まで通り諦める）
        ok(RestorePlan(0, 0, 0, true) == "open", "restore plan: no Claude window (tray) = open by claude://");
        ok(RestorePlan(0, 0, 0, false) == "nowin", "restore plan: no Claude window and no claude:// = nowin");
        ok(RestorePlan(1, 0, 1, true) == "restore" && RestorePlan(1, 0, 1, false) == "restore", "restore plan: minimized -> restore");
        ok(RestorePlan(2, 0, 2, true) == "restore", "restore plan: all minimized -> restore");
        ok(RestorePlan(1, 0, 0, true) == "open", "restore plan: hidden -> open claude://");
        ok(RestorePlan(1, 0, 0, false) == "none", "restore plan: hidden, no claude:// -> give up");
        ok(RestorePlan(3, 1, 1, true) == "none" && RestorePlan(2, 2, 0, true) == "none", "restore plan: a visible window exists -> unchanged");
        ok(!IsTarget("https://evil.example/epitaxy/" + id, id), "url host");
        // 2画面（分割ビュー）の見分け
        ok(TitleFromJson("{\"recordKind\":\"ccd\",\"title\":\"2画面の明るさ連動＠自\",\"previousTitles\":[\"x\"]}") == "2画面の明るさ連動＠自", "title json");
        ok(TitleFromJson("{\"title\":\"a \\\"q\\\" \\u30c6\"}") == "a \"q\" テ", "title json escapes");
        ok(TitleFromJson("{\"sessionId\":\"local_x\"}") == "", "title json none");
        ok(TitleFromJson("{\"title\":\"a\\/b\"}") == "a/b", "title json slash");
        ok(TitleFromJson("{\"title\":\"a\\\\/b\"}") == "a\\/b", "title json backslash then slash");
        ok(TitleFromJson("{\"title\":\"bad \\x\"}") == "", "title json bad escape = none");
        ok(JsonUnescape("\\u004") == null, "json short unicode = null");
        ok(PickPane(new List<bool> { false, true }, false) == 1, "pane right");
        ok(PickPane(new List<bool> { true, false }, true) == 0, "pane left (url agrees)");
        ok(PickPane(new List<bool> { true, false }, false) == -1, "pane left but url is another chat = none");
        ok(PickPane(new List<bool> { false, true }, true) == -1, "pane right but url says target is left = none");
        ok(PickPane(new List<bool> { true, true }, false) == -1, "pane same title both = none");
        ok(PickPane(new List<bool> { false, false }, false) == -1, "pane not shown = none");
        ok(Marshal.SizeOf(typeof(INPUT)) == (IntPtr.Size == 8 ? 40 : 28), "INPUT size");
        // 灰色の候補（捨ての会話: 出ている間だけ欄の案内の字が空）
        ok(HintShown("\n", ""), "hint: empty box, empty help");
        ok(!HintShown("\n", "/ でコマンド"), "no hint: placeholder shown");
        ok(!HintShown("\n", "Enter で送信、Ctrl+Enter でキューに追加して後で送信"), "no hint: running placeholder");
        ok(!HintShown("書きかけ", ""), "no hint: draft in box");
        ok(!HintShown(null, ""), "no hint: box unreadable");
        ok(!HintShown("\n", null), "no hint: help unreadable");
        ok(HintBack("nohint") == "ok" && HintBack("draft") == "ok" && HintBack("noq") == "ok", "hint back: nothing typed");
        ok(HintBack("nosent") == "nosent" && HintBack("dirty") == "dirty" && HintBack("ok") == "ok", "hint back: maybe typed stays");
        // 目印の候補（\x1f で並ぶ・頭 20 字・空と同じ物は除く・1 つだけの古い形もそのまま）
        var ch = CheckHeads("安全：設定を書き換える台本は、控えの名前に時刻まで\x1f手元の3台で入れました\x1f\x1f手元の3台で入れました");
        ok(ch.Count == 2 && ch[0] == "安全設定を書き換える台本は控えの名前に時" && ch[1] == "手元の3台で入れました", "check heads: split, head20, dedupe");
        ok(CheckHeads("Aの会話の最後の返事です").Count == 1 && CheckHeads("").Count == 0 && CheckHeads(null).Count == 0, "check heads: single / empty");
        // 送った候補の頭 20 字（スマホの帯に出す・切った時だけ …）
        string d20 = "一二三四五六七八九十一二三四五六七八九十", emo = "😀";
        ok(SentHead("はい、数えて") == "はい、数えて" && SentHead(d20) == d20, "sent head: 20 or less as is");
        ok(SentHead(d20 + "x") == d20 + "…", "sent head: cut at 20 with ellipsis");
        ok(SentHead(" はい\n進めて\tね\r\n") == "はい 進めて ね" && SentHead("a\u0001b") == "a b", "sent head: breaks and controls to space");
        ok(SentHead(d20.Substring(0, 19) + emo + "x") == d20.Substring(0, 19) + "…", "sent head: no half surrogate");
        ok(SentHead(d20.Substring(0, 18) + emo + "xy") == d20.Substring(0, 18) + emo + "…", "sent head: whole pair kept");
        // 書式の字（右から左・方向を囲む・幅 0 以外の Cf・タグの字）・片割れのサロゲート・U+FFFD も空白に（サーバー・スマホは断る＝担当が直した字は通る）
        string rlo = ((char)0x202E).ToString(), lri = ((char)0x2066).ToString(), pdi = ((char)0x2069).ToString(), rlm = ((char)0x200F).ToString();
        string tag = char.ConvertFromUtf32(0xE0067), rep = ((char)0xFFFD).ToString(), hi = ((char)0xD83D).ToString(), lo = ((char)0xDE00).ToString();
        ok(SentHead("はい" + rlo + "えいい") == "はい えいい" && SentHead(lri + "はい" + pdi + " ね") == "はい ね" && SentHead("a" + rlm + "b") == "a b",
           "sent head: format chars to space");
        ok(SentHead("a" + tag + "b") == "a b", "sent head: format char outside BMP");
        ok(SentHead("a" + hi + "b") == "a b" && SentHead("a" + lo) == "a" && SentHead("a" + rep + "b") == "a b", "sent head: lone surrogate and U+FFFD");
        // 送ってよいか（「変換中の字が残っている時は送らない」）
        string w = Norm("取り込んで送って");
        ok(SafeToSend("\n", 0, 0, "取り込んで送って\n", w), "send: empty before, ime off, same");
        ok(!SafeToSend("てすと", 0, 0, "取り込んで送って", w), "no send: composition/draft before typing");
        ok(!SafeToSend("", 0, 1, "取り込んで送って", w), "no send: ime turned on before send (composition possible)");
        ok(!SafeToSend("", 1, 0, "取り込んで送って", w), "no send: ime was on while typing");
        ok(!SafeToSend("", -1, 0, "取り込んで送って", w), "no send: ime state unknown");
        ok(!SafeToSend("", 0, -1, "取り込んで送って", w), "no send: ime unknown before send");
        ok(!SafeToSend("", 0, 0, "取りんでって送込", w), "no send: garbled readback");
        ok(!SafeToSend("", 0, 0, "", ""), "no send: empty word");
        ok(SafeToSend("", 0, 0, "Ａｂｃ　かな・漢字（記号）!?", Norm("Ａｂｃ　かな・漢字（記号）!?")), "send: mixed scripts (full-width space folds)");
        // 消してよいか（0a : 打った字だけなら消す・別の書きかけが混ざれば消さない）
        ok(OnlyOurs("取りんでって送込", "取り込んで送って"), "clear: garbled (reordered/dropped) is ours");
        ok(OnlyOurs("取り込んで", "取り込んで送って"), "clear: partly typed is ours");
        ok(!OnlyOurs("下書き取り込んで送って", "取り込んで送って"), "no clear: someone's draft mixed in");
        ok(!OnlyOurs("取り込んで送って送って", "取り込んで送って"), "no clear: more chars than typed");
        ok(Unsafe("@claude 見て") && Unsafe("/clear") && Unsafe("!ls") && Unsafe("  ") && !Unsafe("はい、進めて"), "unsafe words");
        // 改行・タブ等の制御文字を含む言葉は打たない（Enter で途中が送られる・TAB で指の在り処が移る）
        ok(Unsafe("はい\n進めて") && Unsafe("はい\r進めて") && Unsafe("はい\t進めて") && Unsafe("はい\u0001") && !Unsafe("はい 進めて　全角"), "unsafe control chars");
        // スマホで書いた文（改行は打つ・ほかの制御の字と頭の @ / ! は打たない）・読み返しは空白と改行を除いて比べる
        ok(!UnsafeSay("はい、進めて\nついでに直して") && UnsafeSay("はい\r\n進めて") && UnsafeSay("はい\t進めて") && UnsafeSay("/halt")
           && UnsafeSay("\n＠claude") && UnsafeSay(" \n ") && UnsafeSay(null), "say unsafe");
        // slash の文（サーバーが一覧と照らした「/名前」）だけ頭の / を通す（@ ! ／・名前の形の外・制御の字は打たない）
        ok(!UnsafeSlash("/handoff") && !UnsafeSlash("/left-all 一覧だけ") && !UnsafeSlash("/anthropic-skills:docx\n続き")
           && UnsafeSlash("@claude") && UnsafeSlash("!ls") && UnsafeSlash("／halt") && UnsafeSlash("/") && UnsafeSlash("/-x")
           && UnsafeSlash("/a\tb") && UnsafeSlash("はい") && UnsafeSlash(null) && UnsafeSlash("/日本語")
           && UnsafeSlash("​/halt") && !UnsafeSlash("/handoff　一覧だけ"), "slash unsafe");
        ok(SlashText("/left") == "/left " && SlashText(" /left \n") == "/left " && SlashText("/left 一覧") == "/left 一覧"
           && SlashText("/left\n続き") == "/left\n続き", "slash text: trailing space closes the popup");
        string raw = "はい、進めて\nついでに直して", sw = Norm(raw);
        ok(SameText("はい、進めて\n\nついでに直して\n", raw, true) && SameText("はい、進めてついでに直して", raw, true), "say readback: line breaks ignored");
        ok(!SameText("はい、進めてついでに直", raw, true) && !SameText("はい、進めてつでいに直して", raw, true), "say readback: dropped/swapped differs");
        ok(SafeToSend("", 0, 0, "はい、進めて\r\nついでに直して", raw, true) && !SafeToSend("下書き", 0, 0, raw, raw, true)
           && !SafeToSend("", 1, 0, raw, raw, true), "say presend");
        // 欄が「- 」「1. 」「```」を書式に変えても（印が字に残らなくても）同じと見る
        ok(SameText("直す点\n一つ目\n二つ目\nコード", "直す点\n- 一つ目\n1. 二つ目\n```\nコード\n```", true), "say readback: markdown shortcuts");
        ok(!SameText("直す点\n一つ\n二つ目", "直す点\n- 一つ目\n1. 二つ目", true), "say readback: markdown + dropped char differs");
        ok(OnlyOurs("はい、進めて\nついでに直して", sw) && !OnlyOurs("下書きはい、進めて", sw), "say clear: only ours");
        // 送った後に戻す会話（開く前の様子から）
        string other = "local_99999999-0000-4000-8000-0123456789ab";
        ok(ConvId(UrlHead + other) == other && ConvId(UrlHead + other + "?x=1") == other && ConvId(UrlHead + other + "0") == null
           && ConvId("https://claude.ai/new") == null && ConvId(null) == null && ConvId("https://evil.example/epitaxy/" + other) == null, "conv id");
        string why;
        ok(BackPlan(true, true, UrlHead + other, id, out why) == other && why == null, "back: other conversation");
        ok(BackPlan(true, true, UrlHead + id + "#x", id, out why) == null && why == "same", "back: same conversation");
        ok(BackPlan(true, false, UrlHead + other, id, out why) == null && why == "notfront", "back: other app was front");
        ok(BackPlan(false, true, null, id, out why) == null && why == "nourl", "back: no window/url");
        ok(BackPlan(false, false, null, id, out why) == null && why == "notfront", "back: two windows but other app front");
        ok(BackUntil(9000) == 17000 && BackUntil(20000) == 24000 && BackUntil(22600) == -1 && BackUntil(30000) == -1, "back: time left");
        ok(BackPlan(true, true, "https://claude.ai/settings", id, out why) == null && why == "notconv", "back: not a conversation");
        // 前は別のアプリのウィンドウ＝送れた後にそのウィンドウへ戻す
        ok(WindowBackPlan(true, true, false, true, false) == "front", "winback: other app");
        ok(WindowBackPlan(true, true, false, true, true) == "late", "winback: no time left");
        ok(WindowBackPlan(false, false, false, true, false) == "noprev", "winback: no prev");
        ok(WindowBackPlan(true, false, false, true, false) == "gone", "winback: prev closed");
        ok(WindowBackPlan(true, true, true, true, false) == "prevclaude", "winback: prev is claude");
        ok(WindowBackPlan(true, true, false, false, false) == "moved", "winback: person moved away");
        ok(Head20("フックを入れた・試験164件通過") == "フックを入れた試験164件通過" && Head20("**太字**の問い？ `x`") == "太字の問いx", "head20");
        // 本物のマウスで押す位置（真ん中・見えている範囲の内だけ）と SendInput の 0〜65535（サーバーの abs_norm と同じ値）
        int cx, cy;
        ok(ClickPoint(100, 200, 80, 30, 0, 0, 1920, 1080, out cx, out cy) && cx == 140 && cy == 215, "click: center");
        ok(ClickPoint(100.5, 200.5, 81, 31, 0, 0, 1920, 1080, out cx, out cy) && cx == 141 && cy == 216, "click: center rounds down");
        ok(!ClickPoint(100, 1070, 80, 30, 0, 0, 1920, 1080, out cx, out cy), "click: center below view");
        ok(!ClickPoint(-200, 10, 80, 30, 0, 0, 1920, 1080, out cx, out cy), "click: left of view");
        ok(!ClickPoint(100, 200, 2, 30, 0, 0, 1920, 1080, out cx, out cy), "click: too small");
        ok(!ClickPoint(double.NaN, 0, 80, 30, 0, 0, 1920, 1080, out cx, out cy) && !ClickPoint(0, 0, double.PositiveInfinity, 30, 0, 0, 1920, 1080, out cx, out cy), "click: empty rect");
        ok(ClickPoint(-1800, 300, 100, 40, -1920, 0, 1920, 1080, out cx, out cy) && cx == -1750 && cy == 320, "click: left monitor");
        // 真ん中が当たらない時の別の点（真ん中・上寄り・下寄り・左寄り・右寄り・見えている範囲の端から 2 px 内側だけ）
        var cp = ClickPoints(100, 200, 80, 30, 0, 0, 1920, 1080);
        ok(cp.Count == 5 && cp[0][0] == 140 && cp[0][1] == 215 && cp[1][0] == 140 && cp[1][1] == 207 && cp[2][0] == 140 && cp[2][1] == 222
           && cp[3][0] == 120 && cp[3][1] == 215 && cp[4][0] == 160 && cp[4][1] == 215, "points: center first, then quarters");
        cp = ClickPoints(100, 1050, 80, 60, 0, 0, 1920, 1080);
        ok(cp.Count == 1 && cp[0][0] == 140 && cp[0][1] == 1065, "points: center below view, upper quarter only");
        ok(ClickPoints(100, 200, 2, 30, 0, 0, 1920, 1080).Count == 0 && ClickPoints(double.NaN, 0, 80, 30, 0, 0, 1920, 1080).Count == 0
           && ClickPoints(-200, 10, 80, 30, 0, 0, 1920, 1080).Count == 0, "points: too small / empty / off view");
        cp = ClickPoints(100.5, 200.5, 81, 31, 0, 0, 1920, 1080);
        ok(ClickPoint(100.5, 200.5, 81, 31, 0, 0, 1920, 1080, out cx, out cy) && cp[0][0] == cx && cp[0][1] == cy, "points: first is ClickPoint");
        // 送信を押す前に止まった訳だけ unsent・画面が替わった・押したかもしれない・知らない訳は nosent
        foreach (var u in new[] { "nothit", "nothit: window", "offview", "notfront", "hand: button", "hand: key", "hand: input", "moved", "slow",
                                  "changed: off", "changed: disabled", "refused: move" })
            ok(UnsentWhy(u), "unsent: " + u);
        foreach (var u in new[] { "gone", "changed: none", "changed: noq", "changed: many", "changed: stale", "changed: option", "changed: submit",
                                  "changed: nosubmit", "refused", "refused: x", "zzz", "", null, "hand:", "nothit:window" })
            ok(!UnsentWhy(u), "nosent: " + (u ?? "null"));
        ok(AbsNorm(0, 0, 1920) == 17 && AbsNorm(1919, 0, 1920) == 65518 && AbsNorm(960, 0, 1920) == 32785, "abs: like abs_norm");
        ok(AbsNorm(-1920, -1920, 3840) == 8 && AbsNorm(5000, 0, 1920) == 65518 && AbsNorm(-5, 0, 1920) == 17, "abs: virtual desk / clamp");
        // 問いが2つ以上の 4択の今のページ（頭 20 字が一番下に出ている問い・前の問いが上の文にあっても下が勝つ）
        var hs = new List<string> { Head20("どの色にしますか（一つ目）"), Head20("いつ届けますか（二つ目）"), Head20("ab") };
        ok(PagePick("前置きどの色にしますか一つ目赤青", hs) == "0", "page: first");
        ok(PagePick("どの色にしますか一つ目は赤いつ届けますか二つ目今日明日", hs) == "1", "page: lower wins");
        ok(PagePick("いつ届けますか二つ目今日どの色にしますか一つ目赤", hs) == "0", "page: last occurrence");
        ok(PagePick("関係ない字ab", hs) == "none noq", "page: none / short head ignored");
        ok(PagePick("x", new List<string>()) == "none noq", "page: no questions");
        var dup = new List<string> { "同じ頭の問いです", "同じ頭の問いです" };
        ok(PagePick("同じ頭の問いです", dup) == "none many", "page: tie");
        // 貼る前のクリップボード＝写して戻せる形（文字・HTML Format・RTF 等の登録した形・ファイル・DIB の付いた画像）なら貼る
        ok(ClipUnrestorable(new uint[] { 13, 16, 1, 7 }) == null && ClipUnrestorable(new uint[0]) == null, "clip: text / empty");
        ok(ClipUnrestorable(new uint[] { 49161, 49330, 13, 16 }) == null, "clip: browser html / rtf (registered formats)");
        ok(ClipUnrestorable(new uint[] { 15, 49158 }) == null && ClipUnrestorable(new uint[] { 8, 2, 17 }) == null, "clip: files / dib + bitmap");
        ok(ClipUnrestorable(new uint[] { 2 }) == "bitmap" && ClipUnrestorable(new uint[] { 13, 14 }) == "metafile"
           && ClipUnrestorable(new uint[] { 3 }) == "metafile", "clip: bitmap without dib / metafile");
        ok(ClipUnrestorable(new uint[] { 0x80 }) == "display" && ClipUnrestorable(new uint[] { 0x200 }) == "private"
           && ClipUnrestorable(new uint[] { 0x3FF }) == "private", "clip: owner display / private");
        ok(ClipSkip(2) && ClipSkip(9) && !ClipSkip(8) && !ClipSkip(13), "clip: skip gdi bitmap (rebuilt from dib)");
        // 貼った後に欄が読めて空＝貼れなかった（打つ道へ）・読めない（null）は分からない（戻さない）
        ok(PasteMissed("\n") && PasteMissed("") && PasteMissed(" ​ "), "paste missed: empty box");
        ok(!PasteMissed(null) && !PasteMissed("取り込"), "paste missed: unreadable / something landed");
        // Antigravity Desktop（agy-say）
        ok(AgyTitleMatch("アプリUIの点検と改良案 - own-tools - Antigravity", "アプリUIの点検と改良案"), "agy title: hyphen");
        ok(AgyTitleMatch("アプリUIの点検と改良案 — own-tools - Antigravity", "アプリUIの点検と改良案"), "agy title: em-dash");
        ok(AgyTitleMatch("アプリUIの点検と改良案", "アプリUIの点検と改良案"), "agy title: exact");
        ok(AgyTitleMatch("アプリUIの点検と改良案の詳しい手順 - own-tools - Antigravity", "アプリUIの点検と改良案…"), "agy title: ellipsis prefix >=8");
        ok(!AgyTitleMatch("1234567890 - ws - Antigravity", "1234567…"), "agy title: ellipsis prefix <8");
        ok(!AgyTitleMatch("アプリUIの点検と改良案 - own-tools - Antigravity", "own-tools"), "agy title: workspace only false");
        ok(!AgyTitleMatch("アプリUIの点検と改良案 - own-tools - Antigravity", "点検"), "agy title: short substring false");
        ok(!AgyTitleMatch("別の会話 - アプリUIの点検と改良案 - Antigravity", "アプリUIの点検と改良案"), "agy title: non-leading false");
        ok(!AgyTitleMatch("別の会話 - own-tools - Antigravity", "アプリUIの点検と改良案"), "agy title: mismatch");
        ok(!AgyTitleMatch("アプリUIの点検と改良案 - Antigravity", ""), "agy title: empty title");
        ok(!AgyTitleMatch("", "アプリUIの点検と改良案"), "agy title: empty doc");
        ok(!AgyTitleMatch(null, null), "agy title: nulls");
        // 同じ題の会話が他にある（bysid）＝題が合っても住所の番号が違えば相手でない・左の一覧も番号のリンクだけ
        string asid = "12345678-1234-4321-8765-123456789abc";
        ok(AgyUrlHasSid("https://127.0.0.1:5000/c/" + asid, asid) && AgyUrlHasSid("https://x/c/" + asid.ToUpperInvariant() + "?a=1", asid), "agy url: has sid");
        ok(!AgyUrlHasSid("https://x/c/99999999-1234-4321-8765-123456789abc", asid) && !AgyUrlHasSid("", asid) && !AgyUrlHasSid(null, asid)
           && !AgyUrlHasSid("https://x/c/local_x", "local_x") && !AgyUrlHasSid("https://x/", null), "agy url: other / unreadable / not a sid");
        ok(AgyIsConv(false, null, "同じ題の会話です - ws - Antigravity", asid, "同じ題の会話です"), "agy conv: title when no twin");
        ok(!AgyIsConv(true, "https://x/c/99999999-1234-4321-8765-123456789abc", "同じ題の会話です - ws - Antigravity", asid, "同じ題の会話です"), "agy conv: twin needs sid");
        ok(!AgyIsConv(true, null, "同じ題の会話です", asid, "同じ題の会話です"), "agy conv: twin and unreadable url");
        ok(AgyIsConv(true, "https://x/c/" + asid, "同じ題の会話です", asid, "同じ題の会話です"), "agy conv: twin with sid url");
        ok(AgyLinkPick(false, 1, 3) == 1 && AgyLinkPick(false, 0, 1) == 2 && AgyLinkPick(false, 0, 2) == 0 && AgyLinkPick(false, 2, 1) == 0, "agy link: as before");
        ok(AgyLinkPick(true, 1, 3) == 1 && AgyLinkPick(true, 0, 1) == 0 && AgyLinkPick(true, 2, 0) == 0, "agy link: twin never by name");
        ok(AgyIsEmpty("") && AgyIsEmpty("  \n ") && AgyIsEmpty("Message input") && AgyIsEmpty(" Message input "), "agy empty: empty or placeholder");
        ok(!AgyIsEmpty("下書き") && !AgyIsEmpty("Message input の続き") && !AgyIsEmpty(null), "agy empty: draft or null");
        ok(IsAntigravityPath(@"C:\Users\user\AppData\Local\Programs\Antigravity\Antigravity.exe"), "agy path: win");
        ok(IsAntigravityPath("C:/Programs/antigravity.exe"), "agy path: forward slash");
        ok(!IsAntigravityPath(@"C:\Program Files\Other\Code.exe") && !IsAntigravityPath("") && !IsAntigravityPath(null), "agy path: other / empty");
        // Antigravity Desktop の許可待ちのカード（agy-perm）＝題・選び肢・Submit の名前の照らし（「いつも許す」を通さない）
        string psum = "Check Android SDK availability on a server via SSH";
        ok(AgyPermTitleMatch("Allow " + psum + "?", psum), "agy perm title: exact");
        ok(AgyPermTitleMatch("  Allow   " + psum + "?", psum), "agy perm title: extra spaces");
        ok(AgyPermTitleMatch("Allow Check Android SDK availability…?", psum), "agy perm title: ellipsis prefix");
        ok(AgyPermTitleMatch("Allow Check Android SDK availability…", psum), "agy perm title: ellipsis without ?");
        ok(!AgyPermTitleMatch("Allow Check A…?", psum), "agy perm title: ellipsis prefix <8");
        ok(!AgyPermTitleMatch("Allow Check Android S…?", psum), "agy perm title: ellipsis prefix <16");
        ok(AgyPermTitleMatch("Allow Check Android SDK…?", psum), "agy perm title: ellipsis prefix >=16");
        ok(!AgyPermTitleMatch("Allow Check Android SDK on another host?", psum), "agy perm title: other summary");
        ok(!AgyPermTitleMatch("Allow " + psum, psum), "agy perm title: no question mark");
        ok(!AgyPermTitleMatch("Deny " + psum + "?", psum) && !AgyPermTitleMatch("", psum) && !AgyPermTitleMatch("Allow x?", "") && !AgyPermTitleMatch(null, null), "agy perm title: not allow / empty");
        ok(!AgyPermTitleMatch("Allow " + psum + " and more?", psum), "agy perm title: longer than summary");
        ok(AgyPermOption("Yes, allow this time", true) && AgyPermOption("1 Yes, allow this time", true) && AgyPermOption("1. Yes, allow this time", true)
           && AgyPermOption(" Yes,  allow this time ", true), "agy perm option: yes");
        ok(!AgyPermOption("Yes, and always allow 'ssh' in this conversation", true) && !AgyPermOption("2 Yes, and always allow 'ssh' in this conversation", true)
           && !AgyPermOption("Yes, and always allow 'ssh'", true) && !AgyPermOption("3 Yes, and always allow 'ssh'", true), "agy perm option: never always-allow (y)");
        ok(!AgyPermOption("Yes, and always allow 'ssh' in this conversation", false) && !AgyPermOption("Yes, allow this time", false), "agy perm option: yes is not no");
        ok(AgyPermOption("No (tell the agent what to do instead)", false) && AgyPermOption("4 No (tell the agent what to do instead)", false)
           && AgyPermOption("No", false), "agy perm option: no");
        ok(!AgyPermOption("No (tell the agent what to do instead)", true) && !AgyPermOption("Skip", false) && !AgyPermOption("", true) && !AgyPermOption(null, false), "agy perm option: other / empty");
        ok(AgyPermOptionKind("Yes, allow this time") == 1 && AgyPermOptionKind("1 Yes, allow this time") == 1, "agy perm kind: 1");
        ok(AgyPermOptionKind("Yes, and always allow 'ssh' in this conversation") == 2 && AgyPermOptionKind("2. Yes, and always allow 'ssh' in this conversation") == 2, "agy perm kind: 2");
        ok(AgyPermOptionKind("Yes, and always allow 'ssh'") == 3 && AgyPermOptionKind("3 Yes, and always allow 'ssh'") == 3, "agy perm kind: 3");
        ok(AgyPermOptionKind("No (tell the agent what to do instead)") == 4 && AgyPermOptionKind("4 No") == 4, "agy perm kind: 4");
        ok(AgyPermOptionKind("Submit") == 0 && AgyPermOptionKind("Skip") == 0 && AgyPermOptionKind("") == 0 && AgyPermOptionKind(null) == 0
           && AgyPermOptionKind("Yes, and then something") == 0, "agy perm kind: not an option");
        ok(AgyPermAllowCount(new string[] { "Allow a b?", "Submit" }) == 1 && AgyPermAllowCount(new string[] { "Allow a b?", "Allow c d?" }) == 2
           && AgyPermAllowCount(new string[] { "Submit", "Allow x" }) == 0 && AgyPermAllowCount(null) == 0 && AgyPermAllowCount(new string[0]) == 0, "agy perm allow count");
        ok(AgyPermVerdict(1, new int[] { 1, 2, 3, 4 }, new int[] { 1, 0, 0, 0 }), "agy perm verdict: yes only");
        ok(AgyPermVerdict(4, new int[] { 1, 2, 3, 4 }, new int[] { 0, 0, 0, 1 }), "agy perm verdict: no only");
        ok(AgyPermVerdict(1, new int[] { 1, 3, 4 }, new int[] { 1, 0, 0 }), "agy perm verdict: option 2 absent is fine");
        ok(!AgyPermVerdict(1, new int[] { 1, 2, 3, 4 }, new int[] { 1, 1, 0, 0 }) && !AgyPermVerdict(1, new int[] { 1, 2, 3, 4 }, new int[] { 1, 0, 1, 0 }), "agy perm verdict: always-allow on");
        ok(!AgyPermVerdict(1, new int[] { 1, 2, 3, 4 }, new int[] { 0, 0, 0, 1 }) && !AgyPermVerdict(4, new int[] { 1, 2, 3, 4 }, new int[] { 1, 0, 0, 0 }), "agy perm verdict: wrong one on");
        ok(!AgyPermVerdict(1, new int[] { 1, 2, 3, 4 }, new int[] { 1, 0, -1, 0 }) && !AgyPermVerdict(1, new int[] { 1, 2, 3, 4 }, new int[] { -1, 0, 0, 0 }), "agy perm verdict: unreadable");
        ok(!AgyPermVerdict(1, new int[] { 2, 3, 4 }, new int[] { 0, 0, 0 }) && !AgyPermVerdict(1, new int[] { 1, 1 }, new int[] { 1, 1 }) && !AgyPermVerdict(2, new int[] { 2 }, new int[] { 1 })
           && !AgyPermVerdict(1, null, null) && !AgyPermVerdict(1, new int[] { 1 }, new int[0]) && !AgyPermVerdict(1, new int[] { 9, 1 }, new int[] { 0, 1 }), "agy perm verdict: missing / duplicate / bad input");
        ok(AgyPermSubmit("Submit") && AgyPermSubmit(" Submit ") && !AgyPermSubmit("Skip") && !AgyPermSubmit("Submit feedback") && !AgyPermSubmit(null), "agy perm submit");
        // 画面の言葉が日本語の Antigravity・選ぶ形の問い（agy-ask）
        ok(AgyBoxName("Message input") && AgyBoxName(" メッセージ入力欄 ") && !AgyBoxName("検索") && !AgyBoxName(null), "agy box name: any language");
        ok(AgyIsEmpty("メッセージ入力欄") && !AgyIsEmpty("メッセージ入力欄 の続き"), "agy empty: localized placeholder");
        ok(AgyAskOption("1 Red (Recommended)", 1, "Red (Recommended)") && AgyAskOption("Red", 1, "Red") && AgyAskOption("2 `a.py` を直す", 2, "`a.py` を直す")
           && AgyAskOption("2a.py を直す", 2, "**a.py** を直す"), "agy ask option: badge and markdown");
        ok(!AgyAskOption("2 Red", 1, "Red") && !AgyAskOption("1 Reddish", 1, "Red") && !AgyAskOption(null, 1, "Red") && !AgyAskOption("1", 1, ""), "agy ask option: others");
        Func<string, string> eb = delegate (string s) { return Convert.ToBase64String(Encoding.UTF8.GetBytes(s)); };
        var sp = AgyAskSpec("2\t-\t" + eb("A") + "," + eb("B") + "\n1,3\t-\t" + eb("x") + "," + eb("y") + "," + eb("z") + "\n-\t" + eb("自由") + "\t" + eb("p"));
        ok(sp != null && sp.Count == 3 && sp[0].Pick.Count == 1 && sp[0].Pick[0] == 2 && sp[1].Pick.Count == 2 && sp[1].Opts[2] == "z" && sp[2].Write == "自由", "agy ask spec");
        ok(AgyAskSpec("") == null && AgyAskSpec("3\t-\t" + eb("A")) == null && AgyAskSpec("-\t-\t" + eb("A")) == null && AgyAskSpec("1\t" + eb("w") + "\t" + eb("A")) == null
           && AgyAskSpec("1,1\t-\t" + eb("A")) == null, "agy ask spec: bad");
        Say(bad == 0 ? "selftest ok" : "selftest NG " + bad);
        return bad == 0 ? 0 : 1;
    }

    [STAThread]
    static int Main(string[] a)
    {
        // 画面ごとの DPI を知る形（UIA の位置・指の在り処・SendInput を同じ本当の px で揃える）・古い Windows は今までの形
        bool pm = false;
        try { pm = SetProcessDpiAwarenessContext(new IntPtr(-4)); } catch { }   // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
        if (!pm) { try { SetProcessDPIAware(); } catch { } }
        try { Console.OutputEncoding = new UTF8Encoding(false); } catch { }   // サーバーは UTF-8 で読む（会話の名前・欄の名前）
        try
        {
            if (a.Length == 1 && a[0] == "selftest") return SelfTest();
            if (a.Length == 1 && a[0] == "probe") { Probe(); return 0; }
            if (a.Length == 1 && a[0] == "agy-probe") { AgyProbe(); return 0; }
            if (a.Length >= 7 && a[0] == "answer" && (a[2] == "wrap_up" || a[2] == "ask") && (a[6] == "ctrl_enter" || a[6] == "enter"))
            {
                // 返事のボタンを押す道は「button」を付けた時だけ（既定は打つ道だけ＝手で回しても形を確かめていない道に入らない）
                bool dry = false, useButton = false;
                for (int i = 7; i < a.Length; i++)
                {
                    if (a[i] == "dry") dry = true;
                    else if (a[i] == "button") useButton = true;   // サーバーの config "choose_button": true
                    else if (a[i] == "nobutton") useButton = false;
                    else if (a[i] == "back") WantBack = true;   // 送れた後に前の会話へ戻す
                    else { Say("error:usage"); return 2; }
                }
                string r = Answer(a[1], a[2], B64(a[3]), B64(a[4]), B64(a[5]), a[6], dry, useButton);
                if (Late() && r != "ok") Say("late: " + Clock.ElapsedMilliseconds + " ms");
                GoBack(r, dry);
                Say(r);
                return 0;
            }
            if (a.Length >= 5 && a[0] == "say" && (a[4] == "ctrl_enter" || a[4] == "enter"))
            {
                bool dry = false;
                for (int i = 5; i < a.Length; i++)
                {
                    if (a[i] == "dry" && !dry) dry = true;
                    else if (a[i] == "back" && !WantBack) WantBack = true;
                    else if (a[i] == "slash" && !SlashSay) SlashSay = true;   // 「/」の一覧から選んだ文
                    else { Say("error:usage"); return 2; }
                }
                string r = SayText(a[1], B64(a[2]), B64(a[3]), a[4], dry);   // スマホで書いた文
                if (Late() && r != "ok") Say("late: " + Clock.ElapsedMilliseconds + " ms");
                GoBack(r, dry);
                Say(r);
                return 0;
            }
            // page <会話> <問い base64>…＝問いが2つ以上の 4択の今のページ（読むだけ）。最後の行「page <n>」か「page none <訳>」
            if (a.Length >= 4 && a.Length <= 2 + 4 && a[0] == "page")
            {
                var qs = new List<string>();
                for (int i = 2; i < a.Length; i++) qs.Add(B64(a[i]));
                Say("page " + PageOf(a[1], qs));
                return 0;
            }
            // front <会話> [dry]＝会話のパネルの「PC で前に出す」（開いて住所で確かめて前へ・何も打たない）
            if ((a.Length == 2 || (a.Length == 3 && a[2] == "dry")) && a[0] == "front")
            {
                Say(FrontOnly(a[1], a.Length == 3));
                return 0;
            }
            // hint <カードの会話|front> <目印 base64|-> <送り方> [dry] [back]＝空の「送る」で灰色の候補を入れて送る
            if (a.Length >= 4 && a[0] == "hint" && (a[3] == "ctrl_enter" || a[3] == "enter")
                && (a[1] == "front") == (a[2] == "-"))
            {
                bool dry = false;
                for (int i = 4; i < a.Length; i++)
                {
                    if (a[i] == "dry" && !dry) dry = true;
                    else if (a[i] == "back" && !WantBack && a[1] != "front") WantBack = true;
                    else { Say("error:usage"); return 2; }
                }
                string r = HintSend(a[1], a[2] == "-" ? "" : B64(a[2]), a[3], dry);
                if (Late() && r != "ok") Say("late: " + Clock.ElapsedMilliseconds + " ms");
                // 送れた時だけ、送った字の頭 20 字（行ごとに読むサーバーへ base64 で＝字に改行・記号があっても行が壊れない）
                if (r == "ok" && !dry && HintSent != null)
                    Say("sent: " + Convert.ToBase64String(Encoding.UTF8.GetBytes(SentHead(HintSent))));
                // カードの会話を開いただけで何も打っていない語（候補が無い等）も前の会話へ戻す（hint では普通に起きる）
                GoBack(HintBack(r), dry);
                Say(r);
                return 0;
            }
            // agy-say <sid> <text_b64> <title_b64> ctrl_enter|enter [dry] [slash] [bysid]（slash＝サーバーが「/」の一覧と照らした文・bysid＝同じ題の会話が他にある＝番号で決める）
            if (a.Length >= 5 && a.Length <= 8 && a[0] == "agy-say" && (a[4] == "ctrl_enter" || a[4] == "enter"))
            {
                bool dry = false, slash = false, bysid = false;
                for (int i = 5; i < a.Length; i++)
                {
                    if (a[i] == "dry" && !dry) dry = true;
                    else if (a[i] == "slash" && !slash) slash = true;
                    else if (a[i] == "bysid" && !bysid) bysid = true;
                    else { Say("error:usage"); return 2; }
                }
                string r = AgySay(a[1], B64(a[2]), B64(a[3]), a[4], dry, slash, bysid);
                if (Late() && r != "ok") Say("late: " + Clock.ElapsedMilliseconds + " ms");
                Say(r);
                return 0;
            }
            // agy-perm <sid> <会話の題 b64> <カードの題の toolSummary b64> y|n [dry] [bysid]＝Antigravity Desktop の許可待ちのカード（y＝1「Yes, allow this time」・n＝4「No」・Submit）
            if (a.Length >= 5 && a.Length <= 7 && a[0] == "agy-perm" && (a[4] == "y" || a[4] == "n")
                && Regex.IsMatch(a[1], "^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$"))
            {
                bool dry = false, bysid = false;
                for (int i = 5; i < a.Length; i++)
                {
                    if (a[i] == "dry" && !dry) dry = true;
                    else if (a[i] == "bysid" && !bysid) bysid = true;
                    else { Say("error:usage"); return 2; }
                }
                string r = AgyPerm(a[1], B64(a[2]), B64(a[3]), a[4] == "y", dry, bysid);
                if (Late() && r != "ok") Say("late: " + Clock.ElapsedMilliseconds + " ms");
                Say(r);
                return 0;
            }
            // agy-ask <sid> <会話の題 b64> <答えの b64〈AgyAskSpec〉> [dry] [bysid]＝Antigravity Desktop の選ぶ形の問いに答える
            if (a.Length >= 4 && a.Length <= 6 && a[0] == "agy-ask"
                && Regex.IsMatch(a[1], "^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$"))
            {
                bool dry = false, bysid = false;
                for (int i = 4; i < a.Length; i++)
                {
                    if (a[i] == "dry" && !dry) dry = true;
                    else if (a[i] == "bysid" && !bysid) bysid = true;
                    else { Say("error:usage"); return 2; }
                }
                var qs = AgyAskSpec(B64(a[3]));
                if (qs == null) { Say("error:usage"); return 2; }
                string r = AgyAsk(a[1], B64(a[2]), qs, dry, bysid);
                if (Late() && r != "ok") Say("late: " + Clock.ElapsedMilliseconds + " ms");
                Say(r);
                return 0;
            }
            Say("error:usage");
            return 2;
        }
        catch (Exception e)
        {
            Say("error:" + e.GetType().Name + " " + Cut(e.Message, 120));
            return 1;
        }
    }
}
