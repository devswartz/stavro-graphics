// The COM UI Automation client (UIAutomationCore), the one Narrator uses.
// Only the vtable slots up to the last one called are declared, in
// UIAutomationClient.idl order. Compiled by windows-uia.ps1.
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
  void get_RawViewCondition(); void get_ControlViewCondition(); void get_ContentViewCondition(); void CreateCacheRequest();
  void CreateTrueCondition(); void CreateFalseCondition(); void CreatePropertyCondition(); void CreatePropertyConditionEx();
  void CreateAndCondition(); void CreateAndConditionFromArray(); void CreateAndConditionFromNativeArray();
  void CreateOrCondition(); void CreateOrConditionFromArray(); void CreateOrConditionFromNativeArray(); void CreateNotCondition();
  void AddAutomationEventHandler(); void RemoveAutomationEventHandler();
  void AddPropertyChangedEventHandlerNativeArray(); void AddPropertyChangedEventHandler(); void RemovePropertyChangedEventHandler();
  void AddStructureChangedEventHandler(); void RemoveStructureChangedEventHandler();
  void AddFocusChangedEventHandler(IntPtr cacheRequest, [MarshalAs(UnmanagedType.Interface)] IStavroFocusHandler handler);
}
[ComImport, Guid("c270f6b5-5c69-4290-9745-7a7f97169468"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IStavroFocusHandler {
  void HandleFocusChangedEvent([MarshalAs(UnmanagedType.Interface)] IStavroUiaElement e);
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
  // The focused element: "control type id|name|left|top|width|height".
  public static string Focused() {
    var e = Client().GetFocusedElement();
    var r = e.GetCurrentPropertyValue(30001) as double[];
    return Say(e) + "|" + (r == null ? "|||" : string.Join("|", Array.ConvertAll(r, x => x.ToString(System.Globalization.CultureInfo.InvariantCulture))));
  }
  // What gave the focused element: class, HWND and provider.
  public static string FocusedSource() {
    var e = Client().GetFocusedElement();
    return e.GetCurrentPropertyValue(30012) + "|" + e.GetCurrentPropertyValue(30020) + "|" + e.GetCurrentPropertyValue(30107);
  }
  // Every focus-changed event since Listen, in order: what makes a screen
  // reader speak.
  static readonly List<string> said = new List<string>();
  static IStavroUia listening;
  sealed class Handler : IStavroFocusHandler {
    public void HandleFocusChangedEvent(IStavroUiaElement e) {
      string s;
      try { s = Say(e); } catch (Exception x) { s = "error: " + x.Message; }
      lock (said) said.Add(s);
    }
  }
  static readonly Handler handler = new Handler();
  public static void Listen() {
    listening = Client();
    listening.AddFocusChangedEventHandler(IntPtr.Zero, handler);
  }
  // The events so far, and forget them.
  public static string[] TakeSaid() { lock (said) { var all = said.ToArray(); said.Clear(); return all; } }
}
