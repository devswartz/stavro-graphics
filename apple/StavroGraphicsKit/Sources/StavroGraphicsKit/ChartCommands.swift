// M11: the application shell's side of the engine, shared by AppKit and
// UIKit. The catalog (ids, labels, groups, kinds, shortcuts) comes from the
// demo's command table through the FFI; hosts build their menus, toolbars
// and key commands from it and never keep a second copy.

import Foundation

/// The demo's command catalog, read once.
public enum Catalog {
    /// Every command in menu order within its group.
    public static let commands: [CommandInfo] = commandCatalog()
    /// Further keys that run a catalog command (never shown in menus).
    public static let alternates: [AlternateShortcut] = alternateShortcuts()

    public static func info(_ id: String) -> CommandInfo? {
        commands.first { $0.id == id }
    }

    /// The commands of one group, in menu order.
    public static func group(_ g: StavroGraphicsFFI.CommandGroup) -> [CommandInfo] {
        commands.filter { $0.group == g }
    }

    /// The commands of one radio set ("card", "tool", "color", "width").
    public static func radio(_ set: String) -> [CommandInfo] {
        commands.filter { $0.radio == set }
    }

    /// The cards, as the navigate commands that show one: the id is
    /// "navigate.<card>", where <card> is `ControlState.card`.
    public static var cards: [CommandInfo] { radio("card") }

    /// The id of the command that shows `card`.
    public static func cardCommand(_ card: String) -> String { "navigate.\(card)" }

    /// The command a key runs, from the catalog or its alternates. `key` is
    /// the unmodified character, lowercased (or a named key).
    public static func command(key: String, shift: Bool, alt: Bool, command: Bool) -> String? {
        let match = { (s: Shortcut) in
            s.key == key && s.command == command && s.alt == alt && (s.shift == shift || !s.command && !s.shift)
        }
        if let c = commands.first(where: { $0.shortcut.map(match) ?? false }) { return c.id }
        return alternates.first { match($0.shortcut) }?.command
    }

    /// A menu title for a group.
    public static func title(_ g: StavroGraphicsFFI.CommandGroup) -> String {
        switch g {
        case .navigate: "Navigate"
        case .view: "View"
        case .pen: "Pen"
        case .edit: "Edit"
        }
    }
}

extension ControlState {
    /// The state of one command (enabled and checked), if it is known.
    public func command(_ id: String) -> CommandState? {
        commands.first { $0.id == id }
    }
}

extension ChartController {
    /// Run a catalog command (menu, toolbar, key command or accessibility).
    /// False `handled` for an unknown id or a disabled command.
    @discardableResult
    public func command(_ id: String, time: Double = ChartController.now()) -> Reply {
        let reply = handle(engine.command(id: id, time: time))
        inkChanged()
        return reply
    }

    /// Everything a menu or toolbar shows: the card, zoom, ink state, undo
    /// and redo, focus, and each command's enabled and checked state.
    public func controls() -> ControlState? {
        try? engine.controls()
    }

    /// The host view gained (true) or lost (false) keyboard focus. Losing it
    /// cancels open strokes and captures.
    @discardableResult
    public func focus(_ focused: Bool, time: Double = ChartController.now()) -> Reply {
        handle(engine.focus(focused: focused, time: time))
    }

    /// Whether the area itself takes this key before the host's menus (the
    /// focused text card takes Cmd+Z, Cmd+Shift+Z and Cmd+A).
    public func takesShortcut(_ key: String, shift: Bool, alt: Bool, command: Bool) -> Bool {
        engine.takesShortcut(key: key, shift: shift, alt: alt, command: command)
    }

    /// A key while the area has focus, routed as the area routes it: the
    /// text card, then the catalog shortcuts, then the cards' own keys.
    @discardableResult
    public func areaKey(_ key: String, shift: Bool, alt: Bool, command: Bool, time: Double) -> Reply {
        let reply = handle(engine.areaKey(key: key, shift: shift, alt: alt, command: command, time: time))
        if reply.handled { inkChanged() }
        return reply
    }

    /// The accessibility tree (bounds in view points, top-left origin).
    public func accessTree() -> AccessTree {
        engine.accessTree()
    }

    /// An assistive technology action on node `id`.
    @discardableResult
    public func accessAction(id: UInt64, action: AccessAction, time: Double = ChartController.now()) -> Reply {
        let reply = handle(engine.accessAction(id: id, action: action, time: time))
        if reply.handled { inkChanged() }
        return reply
    }

    /// The zoom as a whole percentage, for a toolbar readout.
    public var zoomPercent: Int {
        Int((controls()?.zoomPercent ?? 100).rounded())
    }
}
