# M11 Windows: drive the real shell window through UI Automation (the same
# API Narrator and NVDA read) with real keystrokes and real mouse input.
#   ./scripts/windows-uia.ps1 -Exe target/release/stavro-graphics-demo.exe -OutDir dist/windows/m11
# Writes <OutDir>/m11-windows-uia.json and exits 1 if any check fails.
# Every check is judged: the native menu bar and context menu are on by
# default (feature native-menu), so the menu tests are not optional.
# Windows PowerShell 5.1 (System.Windows.Automation ships with .NET
# Framework); needs an interactive desktop session, as hosted runners have.
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [Parameter(Mandatory = $true)][string]$OutDir
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class StavroUser32 {
  // Whether window h answers UI Automation's WM_GETOBJECT with a provider.
  [DllImport("uiautomationcore.dll")] public static extern bool UiaHasServerSideProvider(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
  [DllImport("user32.dll")] public static extern IntPtr GetMenu(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetMenuItemCount(IntPtr m);
  [DllImport("user32.dll")] public static extern IntPtr GetSubMenu(IntPtr m, int pos);
  [DllImport("user32.dll")] public static extern uint GetMenuState(IntPtr m, uint id, uint flags);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetMenuString(IntPtr m, uint id, StringBuilder s, int max, uint flags);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref GuiThreadInfo info);
  [StructLayout(LayoutKind.Sequential)] struct GuiThreadInfo {
    public int size; public uint flags;
    public IntPtr active, focus, capture, menuOwner, moveSize, caret;
    public int left, top, right, bottom;
  }
  // Whether the thread of window h is in a menu's modal loop, which takes
  // the next keys instead of the window: 1 yes, 0 no, -1 unknown.
  public static int MenuMode(IntPtr h) {
    uint pid;
    var info = new GuiThreadInfo();
    info.size = Marshal.SizeOf(typeof(GuiThreadInfo));
    uint thread = GetWindowThreadProcessId(h, out pid);
    if (thread == 0 || !GetGUIThreadInfo(thread, ref info)) return -1;
    return (info.flags & (0x4 | 0x8 | 0x10)) != 0 ? 1 : 0; // GUI_INMENUMODE, SYSTEMMENUMODE, POPUPMENUMODE
  }
  const uint MF_BYPOSITION = 0x400, MF_CHECKED = 0x8;
  static string Text(IntPtr m, int i) {
    var sb = new StringBuilder(256);
    GetMenuString(m, (uint)i, sb, 256, MF_BYPOSITION);
    return sb.ToString().Replace("&", "").Split('\t')[0];
  }
  // Checked state of menu/item read straight from the window's HMENU:
  // 1 checked, 0 unchecked, -1 not found.
  public static int Checked(IntPtr hwnd, string menu, string item) {
    IntPtr bar = GetMenu(hwnd);
    if (bar == IntPtr.Zero) return -1;
    for (int i = 0; i < GetMenuItemCount(bar); i++) {
      if (Text(bar, i) != menu) continue;
      IntPtr sub = GetSubMenu(bar, i);
      for (int j = 0; j < GetMenuItemCount(sub); j++)
        if (Text(sub, j) == item) return (GetMenuState(sub, (uint)j, MF_BYPOSITION) & MF_CHECKED) != 0 ? 1 : 0;
    }
    return -1;
  }
  public static bool HasMenu(IntPtr hwnd) { return GetMenu(hwnd) != IntPtr.Zero; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  const uint MF_SEPARATOR = 0x800, MF_HILITE = 0x80, MN_GETHMENU = 0x1E1, MF_GRAYED = 0x1, MF_DISABLED = 0x2;
  // Index of the top-level menu `menu` on hwnd's bar, -1 if none.
  public static int BarIndex(IntPtr hwnd, string menu) {
    IntPtr bar = GetMenu(hwnd);
    for (int i = 0; bar != IntPtr.Zero && i < GetMenuItemCount(bar); i++)
      if (Text(bar, i) == menu) return i;
    return -1;
  }
  // The highlighted top-level menu on hwnd's bar (keyboard menu mode), -1 if none.
  public static int BarHilite(IntPtr hwnd) {
    IntPtr bar = GetMenu(hwnd);
    for (int i = 0; bar != IntPtr.Zero && i < GetMenuItemCount(bar); i++)
      if ((GetMenuState(bar, (uint)i, MF_BYPOSITION) & MF_HILITE) != 0) return i;
    return -1;
  }
  // TEMPORARY: every popup menu window and the GUI state of h's thread.
  public static string[] MenuState(IntPtr h) {
    var all = new System.Collections.Generic.List<string>();
    uint pid; IntPtr w = IntPtr.Zero;
    while ((w = FindWindowEx(IntPtr.Zero, w, "#32768", null)) != IntPtr.Zero) {
      GetWindowThreadProcessId(w, out pid);
      all.Add("popup " + w.ToString("x") + " pid " + pid + " visible " + IsWindowVisible(w) + " menu " + SendMessage(w, MN_GETHMENU, IntPtr.Zero, IntPtr.Zero).ToString("x"));
    }
    foreach (uint thread in new uint[] { GetWindowThreadProcessId(h, out pid), 0 }) {
      var i = new GuiThreadInfo(); i.size = Marshal.SizeOf(typeof(GuiThreadInfo));
      bool ok = GetGUIThreadInfo(thread, ref i);
      all.Add("thread " + thread + " ok " + ok + " flags " + i.flags.ToString("x") + " active " + i.active.ToString("x") + " focus " + i.focus.ToString("x") + " capture " + i.capture.ToString("x") + " menuOwner " + i.menuOwner.ToString("x"));
    }
    all.Add("foreground " + GetForegroundWindow().ToString("x") + " main " + h.ToString("x"));
    return all.ToArray();
  }
  // The visible popup menu window (class #32768), or zero.
  public static IntPtr PopupWindow() {
    IntPtr w = IntPtr.Zero;
    while ((w = FindWindowEx(IntPtr.Zero, w, "#32768", null)) != IntPtr.Zero)
      if (IsWindowVisible(w) && SendMessage(w, MN_GETHMENU, IntPtr.Zero, IntPtr.Zero) != IntPtr.Zero) return w;
    return IntPtr.Zero;
  }
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int left, top, right, bottom; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out Rect r);
  // Whether the screen rectangle is a real one inside window h.
  public static bool Inside(IntPtr h, double x, double y, double width, double height) {
    Rect r;
    return GetWindowRect(h, out r) && width > 0 && height > 0 &&
      x >= r.left && y >= r.top && x + width <= r.right && y + height <= r.bottom;
  }
  // The HMENU of that popup, or zero.
  public static IntPtr OpenPopup() {
    IntPtr w = PopupWindow();
    return w == IntPtr.Zero ? IntPtr.Zero : SendMessage(w, MN_GETHMENU, IntPtr.Zero, IntPtr.Zero);
  }
  // Text of the highlighted row of popup `m`, null if none.
  public static string PopupHilite(IntPtr m) {
    for (int i = 0; i < GetMenuItemCount(m); i++) {
      uint st = GetMenuState(m, (uint)i, MF_BYPOSITION);
      if ((st & MF_SEPARATOR) == 0 && (st & MF_HILITE) != 0) return Text(m, i);
    }
    return null;
  }
  // Every row of top-level menu `i` of hwnd's bar, as "name|checked|enabled".
  public static string[] BarRows(IntPtr hwnd, int i) {
    IntPtr m = GetSubMenu(GetMenu(hwnd), i);
    var rows = new System.Collections.Generic.List<string>();
    for (int j = 0; j < GetMenuItemCount(m); j++) {
      uint st = GetMenuState(m, (uint)j, MF_BYPOSITION);
      if ((st & MF_SEPARATOR) == 0)
        rows.Add(Text(m, j) + "|" + ((st & MF_CHECKED) != 0 ? 1 : 0) + "|" + ((st & (MF_GRAYED | MF_DISABLED)) == 0 ? 1 : 0));
    }
    return rows.ToArray();
  }
  public static string[] PopupRows(IntPtr m) {
    var rows = new System.Collections.Generic.List<string>();
    for (int i = 0; i < GetMenuItemCount(m); i++)
      if ((GetMenuState(m, (uint)i, MF_BYPOSITION) & MF_SEPARATOR) == 0) rows.Add(Text(m, i));
    return rows.ToArray();
  }
}
'@

# MSAA view of the menu bar (OBJID_MENU), the path older screen readers
# use. Diagnostic only; if this fails to compile the probe says so.
$msaa = $true
try {
  Add-Type -ReferencedAssemblies Accessibility -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using Accessibility;
public static class StavroMsaa {
  [DllImport("oleacc.dll")] static extern int AccessibleObjectFromWindow(IntPtr h, uint id, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out IAccessible acc);
  // Role and names of the children of hwnd's OBJID_MENU (the menu bar),
  // as MSAA clients see them.
  public static string[] MenuBar(IntPtr hwnd) { return Children(hwnd, 0xFFFFFFFD); }
  // The same for OBJID_CLIENT of a popup menu window (#32768).
  public static string[] Popup(IntPtr hwnd) { return Children(hwnd, 0xFFFFFFFC); }
  static string[] Children(IntPtr hwnd, uint objid) {
    Guid iid = new Guid("618736E0-3C3D-11CF-810C-00AA00389B71");
    IAccessible acc;
    int hr = AccessibleObjectFromWindow(hwnd, objid, ref iid, out acc);
    if (hr != 0 || acc == null) return new string[] { "error 0x" + hr.ToString("X8") };
    int n = acc.accChildCount;
    var names = new string[n + 1];
    try { names[0] = "role " + acc.get_accRole(0); } catch (Exception e) { names[0] = "role ?" + e.Message; }
    for (int i = 0; i < n; i++) { try { names[i + 1] = acc.get_accName(i + 1); } catch (Exception e) { names[i + 1] = "?" + e.Message; } }
    return names;
  }
}
'@
} catch { $msaa = "probe did not compile: $($_.Exception.Message)" }

# The same popup through the COM UI Automation client (UIAutomationCore),
# the one Narrator uses. The managed System.Windows.Automation client
# above has its own, older proxies for system windows. Only the vtable
# slots up to the last one called are declared, in UIAutomationClient.idl
# order. If this fails to compile the probe says so.
$com = $true
try {
  Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
[ComImport, Guid("30cbe57d-d9d0-452a-ab13-7ac5ac4825ee"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IStavroUia {
  void CompareElements(); void CompareRuntimeIds(); void GetRootElement();
  [return: MarshalAs(UnmanagedType.Interface)] IStavroUiaElement ElementFromHandle(IntPtr hwnd);
  void ElementFromPoint();
  [return: MarshalAs(UnmanagedType.Interface)] IStavroUiaElement GetFocusedElement();
  void GetRootElementBuildCache(); void ElementFromHandleBuildCache(); void ElementFromPointBuildCache();
  void GetFocusedElementBuildCache(); void CreateTreeWalker(); void get_ControlViewWalker(); void get_ContentViewWalker();
  [return: MarshalAs(UnmanagedType.Interface)] IStavroUiaWalker get_RawViewWalker();
}
[ComImport, Guid("d22108aa-8ac5-49a5-837b-37bbb3d7591e"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IStavroUiaElement {
  void SetFocus(); void GetRuntimeId(); void FindFirst(); void FindAll(); void FindFirstBuildCache();
  void FindAllBuildCache(); void BuildUpdatedCache();
  [return: MarshalAs(UnmanagedType.Struct)] object GetCurrentPropertyValue(int id);
}
[ComImport, Guid("4042c624-389c-4afc-a630-9df854a541fc"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IStavroUiaWalker {
  void GetParentElement();
  [return: MarshalAs(UnmanagedType.Interface)] IStavroUiaElement GetFirstChildElement([MarshalAs(UnmanagedType.Interface)] IStavroUiaElement e);
  void GetLastChildElement();
  [return: MarshalAs(UnmanagedType.Interface)] IStavroUiaElement GetNextSiblingElement([MarshalAs(UnmanagedType.Interface)] IStavroUiaElement e);
}
public static class StavroUiaCom {
  static IStavroUia Client() {
    return (IStavroUia)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("ff48dba4-60ef-4201-aa87-54103eef594e")));
  }
  // "control type id|name" of one element (30003, 30005).
  static string Say(IStavroUiaElement e) {
    return e.GetCurrentPropertyValue(30003) + "|" + e.GetCurrentPropertyValue(30005);
  }
  // The element of hwnd, then its raw-view children.
  public static string[] Window(IntPtr hwnd) {
    var uia = Client();
    var top = uia.ElementFromHandle(hwnd);
    var walker = uia.get_RawViewWalker();
    var all = new List<string> { Say(top) };
    for (var c = walker.GetFirstChildElement(top); c != null && all.Count < 40; c = walker.GetNextSiblingElement(c))
      all.Add(Say(c));
    return all.ToArray();
  }
  // TEMPORARY: class, hwnd, pid, runtime framework and provider of the focus.
  public static string FocusedDetail() {
    var e = Client().GetFocusedElement(); string s = "";
    foreach (int id in new int[] { 30003, 30005, 30012, 30020, 30002, 30024, 30008, 30107 })
      s += id + "=" + e.GetCurrentPropertyValue(id) + " ";
    return s;
  }
  public static string Focused() { return Say(Client().GetFocusedElement()); }
}
'@
} catch { $com = "probe did not compile: $($_.Exception.Message)" }

# Every focus-changed event as "control type id|name", in order: what makes
# a screen reader speak. The handler runs on a UI Automation thread, which
# cannot run PowerShell, so it is C#.
Add-Type -ReferencedAssemblies UIAutomationClient, UIAutomationTypes, WindowsBase -TypeDefinition @'
using System.Collections.Generic;
using System.Windows.Automation;
public static class StavroFocusLog {
  static readonly List<string> said = new List<string>();
  static readonly AutomationFocusChangedEventHandler handler = OnFocus;
  static void OnFocus(object sender, AutomationFocusChangedEventArgs e) {
    string s;
    try { var c = ((AutomationElement)sender).Current; s = c.ControlType.Id + "|" + c.Name; }
    catch (System.Exception x) { s = "error: " + x.Message; }
    lock (said) said.Add(s);
  }
  public static void Start() { lock (said) said.Clear(); Automation.AddAutomationFocusChangedEventHandler(handler); }
  public static void Stop() { Automation.RemoveAutomationFocusChangedEventHandler(handler); }
  public static string[] Said() { lock (said) return said.ToArray(); }
}
'@

$A = [System.Windows.Automation.AutomationElement]
$CT = [System.Windows.Automation.ControlType]
$TS = [System.Windows.Automation.TreeScope]
$PC = [System.Windows.Automation.PropertyCondition]
$Title = 'Stavro Graphics M0'
$checks = New-Object System.Collections.Generic.List[object]
$script:menuModeDismissed = 0   # times Focus-Handle had to leave menu mode

function Add-Check([string]$name, [bool]$pass, $detail) {
  $checks.Add([ordered]@{ name = $name; pass = $pass; detail = $detail })
  Write-Host ("{0} {1}  {2}" -f $(if ($pass) { 'pass' } else { 'FAIL' }), $name, ($detail | ConvertTo-Json -Compress -Depth 4))
}

function Wait-For([scriptblock]$probe, [int]$ms = 10000) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.ElapsedMilliseconds -lt $ms) {
    try { $r = & $probe; if ($r) { return $r } } catch { }
    Start-Sleep -Milliseconds 100
  }
  return $null
}

function Get-Windows($proc) {
  $c = [System.Windows.Automation.AndCondition]::new(
    ($PC::new($A::ProcessIdProperty, $proc.Id)),
    ($PC::new($A::NameProperty, $Title)))
  return @($A::RootElement.FindAll($TS::Children, $c))
}

function Focus-Window($el) { return Focus-Handle ([IntPtr]$el.Current.NativeWindowHandle) }

function Focus-Handle([IntPtr]$h) {
  # Already in front: no Alt tap. With a native menu bar, winit gives
  # Alt-up to Windows, which would put the window into menu mode and
  # swallow the next keys.
  if ([StavroUser32]::GetForegroundWindow() -eq $h) { return $true }
  for ($i = 0; $i -lt 20; $i++) {
    # A tapped Alt lets a background process take the foreground. The check
    # above does not make it safe: when the window in front is closing,
    # Windows can bring $h forward before the tap is delivered, and $h gets
    # it. A bare tap then opens menu mode, and winit's WM_MENUCHAR answer
    # (MNC_CLOSE) swallows exactly one key. An unassigned key (0xE8) between
    # Alt down and up keeps the tap from opening the menu; the app ignores it.
    [StavroUser32]::keybd_event(0x12, 0, 0, [UIntPtr]::Zero)
    [StavroUser32]::keybd_event(0xE8, 0, 0, [UIntPtr]::Zero)
    [StavroUser32]::keybd_event(0xE8, 0, 2, [UIntPtr]::Zero)
    [StavroUser32]::keybd_event(0x12, 0, 2, [UIntPtr]::Zero)
    [StavroUser32]::ShowWindow($h, 9) | Out-Null
    [StavroUser32]::SetForegroundWindow($h) | Out-Null
    Start-Sleep -Milliseconds 150
    if ([StavroUser32]::GetForegroundWindow() -eq $h) {
      Start-Sleep -Milliseconds 200
      # Ready for keys means in front and not in menu mode. Should this
      # script's own tap still have opened it, close it and count that.
      if ([StavroUser32]::MenuMode($h) -eq 1) {
        $script:menuModeDismissed++
        [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
        if (-not (Wait-For { [StavroUser32]::MenuMode($h) -eq 0 } 2000)) { return $false }
      }
      return $true
    }
  }
  return $false
}

function Send([string]$keys) {
  [System.Windows.Forms.SendKeys]::SendWait($keys)
  Start-Sleep -Milliseconds 400
}

function Find-All($root, $type) {
  return @($root.FindAll($TS::Descendants, ($PC::new($A::ControlTypeProperty, $type))))
}

function Get-Word($win, [string]$name) {
  $c = [System.Windows.Automation.AndCondition]::new(
    ($PC::new($A::ControlTypeProperty, $CT::Button)),
    ($PC::new($A::NameProperty, $name)))
  return $win.FindFirst($TS::Descendants, $c)
}

function Width($el) { return [double]$el.Current.BoundingRectangle.Width }

function Toggle-State($el) {
  $p = $el.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
  return [string]$p.Current.ToggleState
}

function Key([string]$keys) {
  [System.Windows.Forms.SendKeys]::SendWait($keys)
  Start-Sleep -Milliseconds 150
}

# The UIA focused element while Windows highlights row `name` of the popup
# `pw`, through both clients. Waits up to 1.5 s for the row, then records
# what is there.
function Read-Step([IntPtr]$pw, [string]$name) {
  $s = [ordered]@{ row = $name; com = $null; managed = $null; inside_popup = $false }
  $sw = [Diagnostics.Stopwatch]::StartNew()
  do {
    try { $s.com = $(if ($com -eq $true) { [StavroUiaCom]::Focused() } else { $com }) } catch { $s.com = "error: $($_.Exception.Message)" }
    try {
      $f = $A::FocusedElement
      $s.managed = "$($f.Current.ControlType.Id)|$($f.Current.Name)"
      $b = $f.Current.BoundingRectangle
      $s.inside_popup = [StavroUser32]::Inside($pw, $b.X, $b.Y, $b.Width, $b.Height)
    } catch { $s.managed = "error: $($_.Exception.Message)" }
    if ("$($s.com)".EndsWith("|$name") -and "$($s.managed)".EndsWith("|$name")) { break }
    Start-Sleep -Milliseconds 50
  } while ($sw.ElapsedMilliseconds -lt 1500)
  return $s
}

# The steps of a walk where the focus was not the highlighted row: its name,
# its control type (`types`: row name to id) and a place inside the popup.
function Wrong-Steps($steps, $types) {
  return @($steps | Where-Object {
    $want = "$($types[$_.row])|$($_.row)"
    $_.com -cne $want -or $_.managed -cne $want -or -not $_.inside_popup })
}

# A walk is right when it saw every row of the popup, each one right.
function Add-WalkCheck([string]$name, $types) {
  $walk = $script:walk
  $steps = @(if ($walk) { $walk.steps })
  $rows = @(if ($walk) { $walk.rows })
  $wrong = @(Wrong-Steps $steps $types)
  $unseen = @($rows | Where-Object { @($steps | ForEach-Object { $_.row }) -cnotcontains $_ })
  Add-Check $name ($rows.Count -ge 3 -and $steps.Count -eq $rows.Count -and $unseen.Count -eq 0 -and $wrong.Count -eq 0) @{
    rows = $rows.Count; focused = @($steps | ForEach-Object { $_.com }); wrong = $wrong; unseen = $unseen }
}

# Choose `item` in the open popup menu with real arrow keys, reading the
# highlighted row from the popup's own HMENU, then Enter. Before that, Down
# goes once through every row and `$script:walk` keeps what UIA said had the
# focus at each.
function Choose-PopupItem([string]$item, [switch]$Probe) {
  $script:walk = $null
  $m = Wait-For { $x = [StavroUser32]::OpenPopup(); if ($x -ne [IntPtr]::Zero) { $x } } 5000
  if (-not $m) { throw "no popup menu opened" }
  if ($Probe) { $script:popupProbe = Probe-Popup }
  $rows = @([StavroUser32]::PopupRows($m))
  if ($rows -notcontains $item) { Key '{ESC}'; Key '{ESC}'; throw "no row '$item' in the open menu ($($rows -join ', '))" }
  $pw = [StavroUser32]::PopupWindow()
  # TEMPORARY: which element UIA calls focused, and which messages it sends.
  Key '{DOWN}'
  $say = { param($t) Add-Content $env:STAVRO_MENU_TRACE $t -ErrorAction SilentlyContinue }
  try {
    [StavroUser32]::MenuState($proc.MainWindowHandle) | ForEach-Object { & $say "state: $_" }
    & $say '-- com focused'
    & $say "com: $([StavroUiaCom]::FocusedDetail())"
    & $say '-- managed focused'
    $f = $A::FocusedElement; $c = $f.Current
    & $say "managed: $($c.ClassName) hwnd $($c.NativeWindowHandle.ToString('x')) pid $($c.ProcessId) $($c.FrameworkId) rect $($c.BoundingRectangle) id $($f.GetRuntimeId() -join '.')"
    $w = [System.Windows.Automation.TreeWalker]::RawViewWalker
    & $say "raw children: $(@(Raw-Children $f) -join '; ')"
    $u = $f; for ($k = 0; $k -lt 4 -and $u; $k++) { $u = $w.GetParent($u); if ($u) { & $say "parent: $($u.Current.ClassName) $($u.Current.Name) $($u.Current.ControlType.ProgrammaticName)" } }
    & $say '-- end'
  } catch { & $say "probe error: $($_.Exception.Message)" }
  $steps = @()
  if ($null -eq [StavroUser32]::PopupHilite($m)) { Key '{DOWN}' }
  for ($i = 0; $i -lt $rows.Count; $i++) {
    $steps += Read-Step $pw ([StavroUser32]::PopupHilite($m))
    Key '{DOWN}'
  }
  $script:walk = @{ rows = $rows; steps = $steps }
  for ($i = 0; $i -le $rows.Count; $i++) {
    if ([StavroUser32]::PopupHilite($m) -eq $item) {
      if ($Probe) {
        # What a screen reader announces now: the UIA focused element.
        $f = $null; try { $f = $A::FocusedElement } catch { }
        $script:popupProbe.focused_type = $(if ($f) { $f.Current.ControlType.ProgrammaticName } else { $null })
        $script:popupProbe.focused_name = $(if ($f) { $f.Current.Name } else { $null })
        if ($com -eq $true) {
          try { $script:popupProbe.com_focused = [StavroUiaCom]::Focused() } catch { $script:popupProbe.com_focused = "error: $($_.Exception.Message)" }
        }
      }
      Key '{ENTER}'; Start-Sleep -Milliseconds 350; return
    }
    Key '{DOWN}'
  }
  Key '{ESC}'; Key '{ESC}'
  throw "could not highlight '$item'"
}

# The control type id of every row of the UIA menus `names`, by row name,
# from the window's own tree (built from the command table, not from the
# native menus).
function Get-RowTypes($win, $names) {
  $types = @{}
  foreach ($name in $names) {
    $menu = Get-BarMenu $win $name
    if (-not $menu) { throw "no UIA menu '$name'" }
    (Get-Expander $menu).Expand()
    $els = Wait-For { $x = @(Get-Rows $menu); if ($x.Count) { ,$x } } 5000
    foreach ($e in @($els)) { $types[$e.Current.Name] = $e.Current.ControlType.Id }
    (Get-Expander $menu).Collapse()
    $null = Wait-For { (Expand-State $menu) -eq 'Collapsed' } 5000
  }
  return $types
}

# How UIA sees the open popup menu window: its control type and the
# names of its MenuItem rows (what Narrator and NVDA read).
function Probe-Popup {
  $out = [ordered]@{ uia_type = $null; uia_class = $null; uia_items = @(); uia_raw_children = @()
    msaa = $null; focused_type = $null; focused_name = $null; com = $null; com_focused = $null; has_provider = $null; }
  $pw = [StavroUser32]::PopupWindow()
  Start-Sleep -Milliseconds 300   # let the popup finish opening
  try {
    $pe = $A::FromHandle($pw)
    $out.uia_type = $pe.Current.ControlType.ProgrammaticName
    $out.uia_class = $pe.Current.ClassName
    $out.uia_items = @(Find-All $pe ($CT::MenuItem) | ForEach-Object { $_.Current.Name })
    $out.uia_raw_children = @(Raw-Children $pe)
  } catch { $out.uia_error = $_.Exception.Message }
  if ($msaa -eq $true) {
    try { $out.msaa = @([StavroMsaa]::Popup($pw)) } catch { $out.msaa = "error: $($_.Exception.Message)" }
  }
  if ($com -eq $true) {
    try { $out.com = @([StavroUiaCom]::Window($pw)) } catch { $out.com = "error: $($_.Exception.Message)" }
  } else { $out.com = $com }
  try { $out.has_provider = [StavroUser32]::UiaHasServerSideProvider($pw) } catch { $out.has_provider = "error: $($_.Exception.Message)" }
  return $out
}

# The menu `name` of the window's UIA menu bar (AccessKit's).
function Get-BarMenu($win, [string]$name) {
  $bar = $win.FindFirst($TS::Descendants, ($PC::new($A::ControlTypeProperty, $CT::MenuBar)))
  if (-not $bar) { return $null }
  return $bar.FindFirst($TS::Children, ($PC::new($A::NameProperty, $name)))
}

function Get-Expander($el) { return $el.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern) }

function Expand-State($el) { return [string](Get-Expander $el).Current.ExpandCollapseState }

# The rows of an expanded UIA menu.
function Get-Rows($menu) {
  return @($menu.FindAll($TS::Children, [System.Windows.Automation.Condition]::TrueCondition))
}

# Expand `name` through UIA and return its row `item`.
function Open-UiaRow($win, [string]$name, [string]$item) {
  $menu = Get-BarMenu $win $name
  if (-not $menu) { throw "no UIA menu '$name'" }
  if ((Expand-State $menu) -ne 'Expanded') { (Get-Expander $menu).Expand() }
  $row = Wait-For { $menu.FindFirst($TS::Children, ($PC::new($A::NameProperty, $item))) } 5000
  if (-not $row) { throw "no row '$item' in UIA menu '$name'" }
  return $row
}

# One UIA menu row in the form of StavroUser32.BarRows: "name|checked|enabled".
# A check box says its state through Toggle, a radio button through
# SelectionItem, and a plain menu item has none.
function Say-Row($el) {
  $type = $el.Current.ControlType.ProgrammaticName
  $on = 0
  if ($type -eq 'ControlType.CheckBox') {
    if ((Toggle-State $el) -eq 'On') { $on = 1 }
  } elseif ($type -eq 'ControlType.RadioButton') {
    if ($el.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Current.IsSelected) { $on = 1 }
  } elseif ($type -ne 'ControlType.MenuItem') { $on = $type }
  return "$($el.Current.Name)|$on|$([int]$el.Current.IsEnabled)"
}

# A dedicated arrow key, as a keyboard sends it (extended, with its scan
# code). SendKeys sends the numeric pad's, which types a digit with NumLock on.
function Tap-RightArrow {
  [StavroUser32]::keybd_event(0x27, 0x4D, 1, [UIntPtr]::Zero)
  [StavroUser32]::keybd_event(0x27, 0x4D, 3, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 150
}

# The one selection of a UIA Text pattern: the UTF-16 offset it starts at
# and its text (empty for a caret). $null if there is not exactly one.
function Get-Selection($pattern) {
  $sel = @($pattern.GetSelection())
  if ($sel.Count -ne 1) { return $null }
  $before = $pattern.DocumentRange.Clone()
  $before.MoveEndpointByRange([System.Windows.Automation.Text.TextPatternRangeEndpoint]::End,
    $sel[0], [System.Windows.Automation.Text.TextPatternRangeEndpoint]::Start)
  return [ordered]@{ at = $before.GetText(-1).Length; text = $sel[0].GetText(-1) }
}

# Children of the window in the UIA raw view (where a menu bar would sit).
function Raw-Children($el) {
  $w = [System.Windows.Automation.TreeWalker]::RawViewWalker
  $out = @(); $c = $w.GetFirstChild($el)
  while ($c -and $out.Count -lt 20) {
    $out += "$($c.Current.ControlType.ProgrammaticName) '$($c.Current.Name)'"
    $c = $w.GetNextSibling($c)
  }
  return $out
}

# Open `menu` on the window's menu bar from the keyboard (F10, arrows,
# Down) and choose `item`. The HMENU tells which menu and row are
# highlighted, independently of UIA; the keys and the menu itself are real.
function Invoke-MenuItem($hwnd, [string]$menu, [string]$item, [switch]$Probe) {
  $script:walk = $null
  $target = [StavroUser32]::BarIndex($hwnd, $menu)
  if ($target -lt 0) { throw "no menu '$menu' in the HMENU" }
  Key '{F10}'
  $on = Wait-For { $x = [StavroUser32]::BarHilite($hwnd); if ($x -ge 0) { "$x" } } 3000  # a string: index 0 is falsy
  if ($null -eq $on) { throw 'F10 did not enter menu mode' }
  for ($i = 0; $i -lt 16 -and [StavroUser32]::BarHilite($hwnd) -ne $target; $i++) { Key '{RIGHT}' }
  if ([StavroUser32]::BarHilite($hwnd) -ne $target) { Key '{ESC}'; throw "could not highlight menu '$menu'" }
  Key '{DOWN}'
  Choose-PopupItem $item -Probe:$Probe
}

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$exePath = (Resolve-Path $Exe).Path
# TEMPORARY: what edge/win-menu does while a menu is open.
$env:STAVRO_MENU_TRACE = Join-Path ([IO.Path]::GetTempPath()) 'stavro-menu-trace.txt'
Remove-Item $env:STAVRO_MENU_TRACE -ErrorAction SilentlyContinue
$proc = Start-Process -FilePath $exePath -PassThru
$null = $proc.Handle   # keeps ExitCode readable after exit
$decoy = $null
try {
  # 1. The window and its native menu bar.
  $win = Wait-For { (Get-Windows $proc)[0] } 20000
  Add-Check 'window "Stavro Graphics M0" appears' ($null -ne $win) @{ pid = $proc.Id }
  if (-not $win) { throw 'window not found' }
  $hwnd = [IntPtr]$win.Current.NativeWindowHandle
  Add-Check 'native menu bar attached (HMENU)' ([StavroUser32]::HasMenu($hwnd)) @{ hwnd = [int64]$hwnd }

  # 2. The tree: document, headings, lyric lines, word buttons.
  $doc = Wait-For { $win.FindFirst($TS::Descendants, ($PC::new($A::ControlTypeProperty, $CT::Document))) } 10000
  $texts = @(if ($doc) { Find-All $doc ($CT::Text) })
  $headings = @($texts | Where-Object { $_.Current.LocalizedControlType -eq 'heading' })
  $groups = @(if ($doc) { Find-All $doc ($CT::Group) | Where-Object { $_.Current.Name.Trim().Length -gt 0 } })
  $words = @()
  foreach ($g in $groups) { $words += @(Find-All $g ($CT::Button)) }
  Add-Check 'tree: document, headings, lyric lines, word buttons' (
    $null -ne $doc -and $headings.Count -ge 1 -and $groups.Count -ge 1 -and $words.Count -ge 2) @{
    document = $(if ($doc) { $doc.Current.Name } else { $null })
    headings = @($headings | Select-Object -First 4 | ForEach-Object { $_.Current.Name })
    lyric_lines = $groups.Count
    first_line = $(if ($groups.Count) { $groups[0].Current.Name } else { $null })
    words = $words.Count
  }
  if ($words.Count -lt 2) { throw 'no word buttons to drive' }
  $wordName = $words[1].Current.Name

  # 3. Activate a word: the area selects it and the tree says so (pressed).
  # A word is a toggle button (its selection is its state), so its UIA
  # activation is the Toggle pattern, which AccessKit sends as the same
  # Click action; AccessKit gives a stateful button no Invoke pattern.
  $before = Toggle-State $words[1]
  $words[1].GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
  $after = Wait-For { $w = Get-Word $win $wordName; if ($w -and (Toggle-State $w) -eq 'On') { 'On' } } 5000
  Add-Check 'activating a word (UIA Toggle) selects it' ($before -eq 'Off' -and $after -eq 'On') @{
    word = $wordName; before = $before; after = $after }

  # 4. Real keystrokes reach the area only while its window has focus. The
  # decoy is another process with its own message loop: SendKeys.SendWait
  # waits for the foreground window to take the key, so a form owned by
  # this (non-pumping) thread would deadlock it.
  $decoyCmd = "Add-Type -AssemblyName System.Windows.Forms; `$f = New-Object System.Windows.Forms.Form; `$f.Text = 'stavro-uia-decoy'; `$v = New-Object System.Windows.Forms.MenuItem 'View'; foreach (`$t in 'Zoom In', 'Zoom Out', 'Actual Size') { [void]`$v.MenuItems.Add(`$t) }; `$f.Menu = New-Object System.Windows.Forms.MainMenu; [void]`$f.Menu.MenuItems.Add(`$v); [System.Windows.Forms.Application]::Run(`$f)"
  $decoy = Start-Process -FilePath 'powershell' -ArgumentList @('-NoProfile', '-Command', $decoyCmd) -PassThru
  $decoyWin = Wait-For { $A::RootElement.FindFirst($TS::Children, ($PC::new($A::NameProperty, 'stavro-uia-decoy'))) } 20000
  $decoyFront = $false
  if ($decoyWin) { $decoyFront = Focus-Window $decoyWin }
  $w0 = Width (Get-Word $win $wordName)
  if ($decoyFront) { Send '=' }
  $w1 = Width (Get-Word $win $wordName)
  Add-Check 'a key sent while another window has focus does not reach the area' ($decoyFront -and $w1 -eq $w0) @{
    decoy_foreground = $decoyFront; width_before = $w0; width_after = $w1 }
  # Negative control for the menu walks below: the decoy has a native menu
  # with rows of the same names and no provider of its own, so every step of
  # the same walk has to be judged wrong.
  $err = $null; $script:walk = $null
  try {
    if (-not $decoyFront) { throw 'the decoy is not in front' }
    Invoke-MenuItem ([IntPtr]$decoyWin.Current.NativeWindowHandle) 'View' 'Zoom In'
  } catch { $err = $_.Exception.Message }
  $steps = @(if ($script:walk) { $script:walk.steps })
  $wrong = @(Wrong-Steps $steps @{ 'Zoom In' = $CT::MenuItem.Id; 'Zoom Out' = $CT::MenuItem.Id; 'Actual Size' = $CT::MenuItem.Id })
  Add-Check 'control: the walk finds no focused row in a native menu without a provider' (
    $null -eq $err -and $steps.Count -eq 3 -and $wrong.Count -eq 3) @{ error = $err; steps = $steps }
  Stop-Process -Id $decoy.Id -Force -ErrorAction SilentlyContinue; $decoy = $null

  $front = Focus-Window $win
  $menuMode = [StavroUser32]::MenuMode($hwnd)
  Send '='
  $w2 = Wait-For { $x = Width (Get-Word $win $wordName); if ($x -gt $w0 * 1.05) { $x } } 3000
  Add-Check 'a real "=" (zoom in) reaches the focused area' ($front -and $null -ne $w2) @{
    foreground = $front; width_before = $w0; width_after = $(Width (Get-Word $win $wordName))
    menu_mode_before_key = $menuMode; menu_mode_dismissed = $script:menuModeDismissed }
  Send 'p'
  $pen = [StavroUser32]::Checked($hwnd, 'Pen', 'Pen')
  Add-Check 'a real "p" picks the pen and the native menu follows' ($pen -eq 1) @{ pen_checked = $pen }

  # 5. Menu bar: View > Zoom In, Pen > Highlighter.
  Focus-Window $win | Out-Null
  $wa = Width (Get-Word $win $wordName)
  $err = $null
  $uiaBars = @(Find-All $win ($CT::MenuBar)).Count
  $script:popupProbe = $null; $script:walk = $null
  $want = @('File', 'Edit', 'View', 'Navigate', 'Pen')
  $rowTypes = Get-RowTypes $win $want
  [StavroFocusLog]::Start()
  try { Invoke-MenuItem $hwnd 'View' 'Zoom In' -Probe } catch { $err = $_.Exception.Message }
  $wb = Wait-For { $x = Width (Get-Word $win $wordName); if ($x -gt $wa * 1.05) { $x } } 3000
  Add-Check 'menu View > Zoom In zooms the area' ($null -eq $err -and $null -ne $wb) @{
    error = $err; path = 'keyboard F10/arrows/Enter'; uia_menubars_in_window = $uiaBars
    width_before = $wa; width_after = $(Width (Get-Word $win $wordName)) }

  # What a screen reader gets from the native menus. The drop-down is a
  # system popup window (#32768): edge/win-menu gives it a UIA provider and
  # leaves its MSAA object to Windows.
  Add-WalkCheck 'screen reader: the UIA focus is each highlighted row of the F10 drop-down (name, type, bounds)' $rowTypes
  $walked = @(if ($script:walk) { $script:walk.rows })
  $unsaid = @($walked | Where-Object { [StavroFocusLog]::Said() -cnotcontains "$($rowTypes[$_])|$_" })
  Add-Check 'screen reader: each row of the F10 drop-down raises a UIA focus event' (
    $walked.Count -ge 3 -and $unsaid.Count -eq 0) @{ events = @([StavroFocusLog]::Said()); unsaid = $unsaid }
  [StavroFocusLog]::Stop()
  $pp = $script:popupProbe
  $msaaBar = $(if ($msaa -eq $true) { try { @([StavroMsaa]::MenuBar($hwnd)) } catch { @("error: $($_.Exception.Message)") } } else { @($msaa) })
  $missing = @($want | Where-Object { $msaaBar -notcontains $_ })
  Add-Check 'screen reader: MSAA exposes the menu bar (OBJID_MENU) with every menu by name' (
    $msaaBar.Count -gt 0 -and $msaaBar[0] -eq 'role 2' -and $missing.Count -eq 0) @{ msaa_objid_menu = $msaaBar; missing = $missing }
  # The UIA menu bar is the window's own tree (AccessKit): UIA adds no
  # non-client bar to a window whose tree the application provides.
  $bars = @(Find-All $win ($CT::MenuBar))
  $tops = @(if ($bars.Count) {
    $bars[0].FindAll($TS::Children, ($PC::new($A::ControlTypeProperty, $CT::MenuItem))) |
      ForEach-Object { $_.Current.Name } })
  Add-Check 'screen reader: UIA has one MenuBar with every top-level menu by name' (
    $bars.Count -eq 1 -and ($tops -join '|') -ceq ($want -join '|')) @{ menubars = $bars.Count; items = $tops }
  $ppMsaa = @(if ($null -ne $pp -and $pp.msaa -is [array]) { $pp.msaa } else { })
  $missingRows = @('Zoom In', 'Zoom Out', 'Actual Size' | Where-Object { $n = $_; -not @($ppMsaa | Where-Object { $_ -is [string] -and $_.Split("`t")[0] -eq $n }) })
  Add-Check 'screen reader: MSAA exposes the F10 drop-down (MENUPOPUP) with its rows by name' (
    $ppMsaa.Count -gt 0 -and $ppMsaa[0] -eq 'role 11' -and $missingRows.Count -eq 0) @{ msaa_dropdown = $ppMsaa; missing = $missingRows }
  $missingRows = @('Zoom In', 'Zoom Out', 'Actual Size' | Where-Object { $null -eq $pp -or @($pp.uia_items) -cnotcontains $_ })
  $uiaPopupOk = $null -ne $pp -and $pp.uia_type -eq 'ControlType.Menu' -and $missingRows.Count -eq 0
  Add-Check 'screen reader: UIA exposes the F10 drop-down as a Menu with its rows by name' $uiaPopupOk @{
    type = $(if ($pp) { $pp.uia_type } else { $null }); items = $(if ($pp) { @($pp.uia_items) } else { @() }); missing = $missingRows }
  $screenReader = [ordered]@{
    gap_uia_menu_bar = ($uiaBars -eq 0)
    gap_uia_dropdown_items = (-not $uiaPopupOk)
    uia_menubars_in_window = $uiaBars
    uia_window_raw_children = @(Raw-Children $win)
    msaa_objid_menu = $msaaBar
    f10_dropdown = $pp
  }

  $err = $null
  try { Invoke-MenuItem $hwnd 'Pen' 'Highlighter' } catch { $err = $_.Exception.Message }
  $hi = Wait-For { if ([StavroUser32]::Checked($hwnd, 'Pen', 'Highlighter') -eq 1) { 1 } } 3000
  $penAfter = [StavroUser32]::Checked($hwnd, 'Pen', 'Pen')
  Add-Check 'menu Pen > Highlighter picks the highlighter (radio)' ($null -eq $err -and $hi -eq 1 -and $penAfter -eq 0) @{
    error = $err; highlighter_checked = $hi; pen_checked = $penAfter }
  Add-WalkCheck 'screen reader: the UIA focus is each highlighted row of the Pen menu (radio buttons)' $rowTypes

  # The menus of the window's UIA tree open and close through
  # ExpandCollapse, and their rows are read and run as a screen reader does
  # it. The HMENU is the reference for names, check marks and enabled rows.
  try {
    $seen = [ordered]@{}; $bad = @()
    for ($m = 0; $m -lt $want.Count; $m++) {
      $name = $want[$m]
      $menu = Get-BarMenu $win $name
      if (-not $menu) { throw "no UIA menu '$name'" }
      $before = Expand-State $menu
      (Get-Expander $menu).Expand()
      $rows = @([StavroUser32]::BarRows($hwnd, [StavroUser32]::BarIndex($hwnd, $name)))
      $els = Wait-For { $x = @(Get-Rows $menu); if ($x.Count -eq $rows.Count) { ,$x } } 5000
      $said = @(if ($els) { @($els) | ForEach-Object { Say-Row $_ } })
      $open = Expand-State $menu
      (Get-Expander $menu).Collapse()
      $closed = Wait-For { if ((Expand-State $menu) -eq 'Collapsed' -and @(Get-Rows $menu).Count -eq 0) { 'Collapsed' } } 5000
      $seen[$name] = $said
      if ($before -ne 'Collapsed' -or $open -ne 'Expanded' -or $closed -ne 'Collapsed' -or
          $rows.Count -eq 0 -or ($said -join "`n") -cne ($rows -join "`n")) {
        $bad += [ordered]@{ menu = $name; before = $before; open = $open; closed = $closed; hmenu = $rows; uia = $said }
      }
    }
    Add-Check 'screen reader: every UIA menu expands to its rows (names, check state, enabled) and collapses' (
      $bad.Count -eq 0) @{ rows = $seen; wrong = $bad }

    # Run rows by their patterns: Invoke, Toggle (twice, back to where it
    # was) and SelectionItem.Select.
    $wa = Width (Get-Word $win $wordName)
    (Open-UiaRow $win 'View' 'Zoom In').GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    $wb = Wait-For { $x = Width (Get-Word $win $wordName); if ($x -gt $wa * 1.05) { $x } } 3000
    $closedAfter = Wait-For { if ((Expand-State (Get-BarMenu $win 'View')) -eq 'Collapsed') { 'Collapsed' } } 3000
    $smooth = 'Smooth Zoom and Scroll'
    $was = [StavroUser32]::Checked($hwnd, 'View', $smooth)
    (Open-UiaRow $win 'View' $smooth).GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
    $flipped = Wait-For { if ([StavroUser32]::Checked($hwnd, 'View', $smooth) -eq 1 - $was) { 1 } } 3000
    (Open-UiaRow $win 'View' $smooth).GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
    $restored = Wait-For { if ([StavroUser32]::Checked($hwnd, 'View', $smooth) -eq $was) { 1 } } 3000
    (Open-UiaRow $win 'Pen' 'Pen').GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
    $picked = Wait-For { if ([StavroUser32]::Checked($hwnd, 'Pen', 'Pen') -eq 1 -and [StavroUser32]::Checked($hwnd, 'Pen', 'Highlighter') -eq 0) { 1 } } 3000
    Add-Check 'screen reader: UIA menu rows run through Invoke, Toggle and SelectionItem' (
      $null -ne $wb -and $null -ne $closedAfter -and $was -ge 0 -and $null -ne $flipped -and $null -ne $restored -and $null -ne $picked) @{
      zoom_before = $wa; zoom_after = $wb; menu_after_invoke = $closedAfter; smooth_was = $was
      toggled = $flipped; restored = $restored; pen_selected = $picked }
  } catch {
    Add-Check 'screen reader: the UIA menus expand and run their rows' $false @{
      error = $_.Exception.Message; at = $_.InvocationInfo.PositionMessage }
  }

  # 6. The context menu: a real right-click on the area, then Zoom Out.
  Focus-Window $win | Out-Null
  $r = $doc.Current.BoundingRectangle
  $wc = Width (Get-Word $win $wordName)
  [StavroUser32]::SetCursorPos([int]($r.X + $r.Width / 2), [int]($r.Y + [Math]::Min($r.Height / 2, 200))) | Out-Null
  Start-Sleep -Milliseconds 150
  [StavroUser32]::mouse_event(0x8, 0, 0, 0, [UIntPtr]::Zero)
  [StavroUser32]::mouse_event(0x10, 0, 0, 0, [UIntPtr]::Zero)
  $err = $null
  try { Choose-PopupItem 'Zoom Out' } catch { $err = $_.Exception.Message }
  $wd = Wait-For { $x = Width (Get-Word $win $wordName); if ($x -lt $wc * 0.95) { $x } } 3000
  Add-Check 'right-click context menu > Zoom Out zooms the area out' ($null -eq $err -and $null -ne $wd) @{
    error = $err; width_before = $wc; width_after = $(Width (Get-Word $win $wordName)) }
  Add-WalkCheck 'screen reader: the UIA focus is each highlighted row of the context menu (name, type, bounds)' $rowTypes

  # 7. A text block of the rich-text card: the UIA Text pattern gives its
  # text, and the caret and selection that real keys make.
  try {
    $c = [System.Windows.Automation.AndCondition]::new(
      ($PC::new($A::ControlTypeProperty, $CT::Edit)),
      ($PC::new($A::NameProperty, 'Text block 1')))
    $block = Wait-For { $win.FindFirst($TS::Descendants, $c) } 5000
    if (-not $block) { throw "no Edit element named 'Text block 1'" }
    $tp = $block.GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern)
    $value = $block.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value
    $text = $tp.DocumentRange.GetText(-1)
    Add-Check 'screen reader: a text block has the UIA Text pattern with its text' (
      $text -ceq $value -and $text.StartsWith('Find the official ', [StringComparison]::Ordinal)) @{
      text = $text; value = $value }

    $front = Focus-Window $win
    $block.SetFocus()
    $start = Wait-For { $s = Get-Selection $tp; if ($s -and $s.at -eq 0 -and $s.text -ceq '') { $s } } 5000
    $moved = $null; $all = $null
    if ($front -and $start) {
      Tap-RightArrow
      Tap-RightArrow
      $moved = Wait-For { $s = Get-Selection $tp; if ($s -and $s.at -eq 2 -and $s.text -ceq '') { $s } } 3000
      Send '^a'
      $all = Wait-For { $s = Get-Selection $tp; if ($s -and $s.at -eq 0 -and $s.text -ceq $value) { $s } } 3000
    }
    $last = $null; try { $last = Get-Selection $tp } catch { $last = "error: $($_.Exception.Message)" }
    Add-Check 'screen reader: the UIA Text pattern reads the caret and the selection' (
      $front -and $null -ne $start -and $null -ne $moved -and $null -ne $all) @{
      foreground = $front; focused_caret = $start; after_two_right = $moved; after_ctrl_a = $all; last = $last }
    if ($front -and $start) { Send '{ESC}' }   # leave the text: later keys are commands
  } catch {
    Add-Check 'screen reader: a text block is readable through the UIA Text pattern' $false @{
      error = $_.Exception.Message }
  }

  # 8. Ctrl+N opens a second window with its own tree; Ctrl+W closes it.
  Focus-Window $win | Out-Null
  Send '^n'
  $two = Wait-For { $w = @(Get-Windows $proc); if ($w.Count -eq 2) { ,$w } } 10000
  $secondDoc = $null
  if ($two) {
    $second = @(@($two) | Where-Object { $_.Current.NativeWindowHandle -ne [int]$hwnd })[0]
    $secondDoc = Wait-For { $second.FindFirst($TS::Descendants, ($PC::new($A::ControlTypeProperty, $CT::Document))) } 10000
  }
  Add-Check 'Ctrl+N opens a second window with its own tree' ($null -ne $two -and $null -ne $secondDoc) @{
    windows = $(if ($two) { @($two).Count } else { @(Get-Windows $proc).Count }) }
  if ($two) {
    Focus-Window $second | Out-Null
    Send '^w'
  }
  $one = Wait-For { if (@(Get-Windows $proc).Count -eq 1) { 1 } } 10000
  Add-Check 'Ctrl+W closes the focused window only' ($null -ne $two -and $one -eq 1 -and -not $proc.HasExited) @{
    windows = @(Get-Windows $proc).Count; running = -not $proc.HasExited }

  # 9. Closing the last window ends the process cleanly.
  $win = (Get-Windows $proc)[0]
  $win.GetCurrentPattern([System.Windows.Automation.WindowPattern]::Pattern).Close()
  $exited = $proc.WaitForExit(10000)
  Add-Check 'closing the last window exits with status 0' ($exited -and $proc.ExitCode -eq 0) @{
    exited = $exited; code = $(if ($exited) { $proc.ExitCode } else { $null }) }
} catch {
  Add-Check 'script ran to the end' $false @{ error = $_.Exception.Message; at = $_.InvocationInfo.PositionMessage }
} finally {
  if ($decoy) { Stop-Process -Id $decoy.Id -Force -ErrorAction SilentlyContinue }
  if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
}

$pass = @($checks | Where-Object { -not $_.pass }).Count -eq 0
$report = [ordered]@{ target = 'windows'; api = 'UI Automation (System.Windows.Automation)'; native_menu = $true; pass = $pass; checks = $checks; screen_reader = $(if (Test-Path variable:screenReader) { $screenReader } else { $null }) }
$out = Join-Path $OutDir 'm11-windows-uia.json'
[IO.File]::WriteAllText($out, ($report | ConvertTo-Json -Depth 6), (New-Object Text.UTF8Encoding($false)))
Get-Content $env:STAVRO_MENU_TRACE -ErrorAction SilentlyContinue | Select-Object -First 1500 | ForEach-Object { Write-Host "menu trace: $_" }
Write-Host "screen reader: $($report.screen_reader | ConvertTo-Json -Depth 5 -Compress)"
Write-Host "UIA report: $out ($(if ($pass) { 'pass' } else { 'FAIL' }))"
if (-not $pass) { exit 1 }
