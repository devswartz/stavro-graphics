// M11 accessibility for the native hosts, from the engine's tree
// (`ChartEngine.accessTree()`: the area's nodes with roles, labels, actions,
// focus, text values and selections in UTF-16, and bounds in view points
// with a top-left origin). One platform element per node, kept by id so an
// assistive client keeps its place across updates; the tree is re-read
// lazily after each repaint, so frames follow zoom, pan and rewrap. See
// apple/ACCESSIBILITY.md for the role mapping and what is still pending
// hands-on (VoiceOver on Mac and iPad).

import CoreGraphics
import Foundation

@MainActor
final class ChartAccessibility {
    private weak var controller: ChartController?
    private(set) var tree = AccessTree(nodes: [], focus: nil)
    private var index: [UInt64: Int] = [:]
    private var children: [UInt64: [UInt64]] = [:]
    private var stale = true

    init(controller: ChartController) {
        self.controller = controller
    }

    /// The engine changed: read the tree again on the next query.
    func invalidate() { stale = true }

    /// The current tree, re-read when stale. Returns whether it changed.
    @discardableResult
    func refresh() -> Bool {
        guard stale, let controller else { return false }
        stale = false
        let fresh = controller.accessTree()
        guard fresh != tree else { return false }
        tree = fresh
        index = Dictionary(uniqueKeysWithValues: fresh.nodes.enumerated().map { ($1.id, $0) })
        var kids: [UInt64: [UInt64]] = [:]
        for n in fresh.nodes {
            if let p = n.parent { kids[p, default: []].append(n.id) }
        }
        children = kids
        return true
    }

    var root: AccessNode? {
        refresh()
        return tree.nodes.first { $0.parent == nil }
    }

    func node(_ id: UInt64) -> AccessNode? {
        refresh()
        return index[id].map { tree.nodes[$0] }
    }

    func childIds(_ id: UInt64) -> [UInt64] {
        refresh()
        return children[id] ?? []
    }

    nonisolated static func rect(_ b: Bounds) -> CGRect {
        CGRect(x: b.x, y: b.y, width: b.width, height: b.height)
    }

    /// A spoken name: the label, with a figure's or image's description.
    nonisolated static func name(_ n: AccessNode) -> String {
        n.description.isEmpty ? n.label : (n.label.isEmpty ? n.description : "\(n.label). \(n.description)")
    }
}

#if os(macOS)
import AppKit

/// One node of the engine's tree as an AppKit accessibility element. The
/// root (the document) is the `ChartNSView` itself.
final class ChartAccessElement: NSAccessibilityElement {
    let nodeId: UInt64
    private(set) var actions: [AccessAction] = []
    weak var chart: ChartNSView?

    init(id: UInt64, chart: ChartNSView) {
        nodeId = id
        self.chart = chart
        super.init()
    }

    static let heading = NSAccessibility.Role(rawValue: "AXHeading")

    static func role(_ r: AccessRole) -> NSAccessibility.Role {
        switch r {
        case .document, .group: .group
        case .heading: heading
        case .staticText: .staticText
        case .button: .button
        case .image, .figure: .image
        case .textInput: .textArea
        }
    }

    /// Copy the node's properties (not its frame: that is computed when
    /// asked, so it is right after the window moves).
    func update(_ n: AccessNode, parent: Any, children: [Any]) {
        actions = n.actions
        setAccessibilityRole(Self.role(n.role))
        switch n.role {
        case .heading:
            setAccessibilityRoleDescription(n.level > 0 ? "heading level \(n.level)" : "heading")
            setAccessibilityLabel(n.label)
            setAccessibilityValue(NSNumber(value: n.level))
        case .figure, .image:
            setAccessibilityRoleDescription(n.role == .figure ? "figure" : nil)
            setAccessibilityLabel(ChartAccessibility.name(n))
        case .textInput:
            setAccessibilityLabel(n.label)
            let value = n.value ?? ""
            setAccessibilityValue(value)
            let utf16 = value.utf16.count
            setAccessibilityNumberOfCharacters(utf16)
            let start = min(Int(n.selectionStart), utf16)
            let length = min(Int(n.selectionLength), utf16 - start)
            setAccessibilitySelectedTextRange(NSRange(location: start, length: length))
            setAccessibilityVisibleCharacterRange(NSRange(location: 0, length: utf16))
            setAccessibilitySelectedText(length > 0 ? (value as NSString).substring(with: NSRange(location: start, length: length)) : "")
        default:
            setAccessibilityLabel(n.label)
            setAccessibilityValue(n.value)
        }
        setAccessibilitySelected(n.selected)
        setAccessibilityParent(parent)
        setAccessibilityChildren(children.isEmpty ? nil : children)
        let scroll = n.actions.contains(.scrollIntoView)
        setAccessibilityCustomActions(scroll ? [
            NSAccessibilityCustomAction(name: "Scroll Into View") { [weak self] in
                self?.perform(.scrollIntoView) ?? false
            },
        ] : nil)
    }

    private func perform(_ action: AccessAction) -> Bool {
        let chart = chart
        let id = nodeId
        return MainActor.assumeIsolated { chart?.performAccess(id: id, action: action) ?? false }
    }

    override func accessibilityFrame() -> NSRect {
        let chart = chart
        let id = nodeId
        return MainActor.assumeIsolated { chart?.accessibilityScreenFrame(of: id) ?? .zero }
    }

    override func isAccessibilityElement() -> Bool { true }

    override func isAccessibilityFocused() -> Bool {
        let chart = chart
        let id = nodeId
        return MainActor.assumeIsolated { chart?.accessibilityNodeFocused(id) ?? false }
    }

    override func setAccessibilityFocused(_ focused: Bool) {
        if focused, actions.contains(.focus) { _ = perform(.focus) }
    }

    override func accessibilityPerformPress() -> Bool {
        actions.contains(.click) ? perform(.click) : false
    }

    override func accessibilityPerformIncrement() -> Bool {
        actions.contains(.increment) ? perform(.increment) : false
    }

    override func accessibilityPerformDecrement() -> Bool {
        actions.contains(.decrement) ? perform(.decrement) : false
    }

    override func isAccessibilitySelectorAllowed(_ selector: Selector) -> Bool {
        switch selector {
        case #selector(NSAccessibilityElement.accessibilityPerformPress): actions.contains(.click)
        case #selector(NSAccessibilityElement.accessibilityPerformIncrement): actions.contains(.increment)
        case #selector(NSAccessibilityElement.accessibilityPerformDecrement): actions.contains(.decrement)
        case #selector(NSAccessibilityElement.setAccessibilityFocused(_:)): actions.contains(.focus)
        default: super.isAccessibilitySelectorAllowed(selector)
        }
    }
}

extension ChartAccessibility {
    /// The kept elements, by node id (AppKit does not retain children).
    final class MacElements {
        var byId: [UInt64: ChartAccessElement] = [:]
    }

    /// Bring the kept elements in line with the tree: reuse by id, drop
    /// the ones whose node is gone. Returns the root's children.
    func syncMac(_ view: ChartNSView, into kept: MacElements) -> [Any] {
        refresh()
        guard let root = tree.nodes.first(where: { $0.parent == nil }) else {
            kept.byId.removeAll()
            return []
        }
        var live = Set<UInt64>()
        func element(_ id: UInt64) -> ChartAccessElement {
            if let e = kept.byId[id] { return e }
            let e = ChartAccessElement(id: id, chart: view)
            kept.byId[id] = e
            return e
        }
        // Parents before children: the tree lists nodes in document order
        // with each parent ahead of its children.
        for n in tree.nodes where n.id != root.id {
            live.insert(n.id)
            let e = element(n.id)
            let parent: Any = n.parent == root.id ? view : (n.parent.map { element($0) } ?? view)
            e.update(n, parent: parent, children: childIds(n.id).map { element($0) })
        }
        for id in kept.byId.keys where !live.contains(id) { kept.byId[id] = nil }
        return childIds(root.id).compactMap { kept.byId[$0] }
    }
}
#endif

#if os(iOS)
import UIKit

/// One node of the engine's tree as a UIKit accessibility element. UIKit
/// reads a flat list from the chart view (a container); the document root
/// is the last element, adjustable (swipe up/down zooms), so the words and
/// headings above it are found first.
final class ChartAccessElementIOS: UIAccessibilityElement {
    let nodeId: UInt64
    private(set) var actions: [AccessAction] = []
    weak var chart: ChartUIView?

    init(id: UInt64, chart: ChartUIView) {
        nodeId = id
        self.chart = chart
        super.init(accessibilityContainer: chart)
    }

    func update(_ n: AccessNode) {
        actions = n.actions
        accessibilityLabel = ChartAccessibility.name(n)
        accessibilityFrameInContainerSpace = ChartAccessibility.rect(n.bounds)
        var traits: UIAccessibilityTraits = []
        switch n.role {
        case .heading: traits.insert(.header)
        case .button: traits.insert(.button)
        case .image, .figure: traits.insert(.image)
        case .staticText: traits.insert(.staticText)
        case .textInput: break
        case .document, .group: break
        }
        if n.selected { traits.insert(.selected) }
        if n.actions.contains(.increment) { traits.insert(.adjustable) }
        accessibilityTraits = traits
        accessibilityValue = n.role == .heading ? nil : n.value
        if n.role == .textInput { accessibilityHint = "Activate to edit" }
    }

    private func perform(_ action: AccessAction) -> Bool {
        chart?.performAccess(id: nodeId, action: action) ?? false
    }

    override func accessibilityActivate() -> Bool {
        if actions.contains(.click) { return perform(.click) }
        if actions.contains(.focus) { return perform(.focus) }
        if actions.contains(.scrollIntoView) { return perform(.scrollIntoView) }
        return false
    }

    override func accessibilityIncrement() { _ = perform(.increment) }
    override func accessibilityDecrement() { _ = perform(.decrement) }
}

extension ChartAccessibility {
    final class IOSElements {
        var byId: [UInt64: ChartAccessElementIOS] = [:]
        var list: [Any] = []
        var builtFrom: AccessTree?
    }

    /// The flat element list for UIKit, in reading order with the document
    /// root last.
    func syncIOS(_ view: ChartUIView, into kept: IOSElements) -> [Any] {
        refresh()
        if kept.builtFrom == tree { return kept.list }
        var live = Set<UInt64>()
        var list: [Any] = []
        var rootElement: ChartAccessElementIOS?
        for n in tree.nodes {
            // Plain groups (lyric lines, swatch rows) only organise children.
            if n.role == .group, n.label.isEmpty { continue }
            live.insert(n.id)
            let e = kept.byId[n.id] ?? ChartAccessElementIOS(id: n.id, chart: view)
            kept.byId[n.id] = e
            e.update(n)
            if n.parent == nil { rootElement = e } else { list.append(e) }
        }
        if let rootElement { list.append(rootElement) }
        for id in kept.byId.keys where !live.contains(id) { kept.byId[id] = nil }
        kept.list = list
        kept.builtFrom = tree
        return list
    }
}
#endif
