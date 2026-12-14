// Accessibility STUB for the native hosts. The engine side is real: it
// returns text runs in reading order with logical bounds in view points
// (`ChartEngine.textElements()`). This file maps them to platform
// accessibility elements in the simplest way, as static text. Elements are
// kept (AppKit does not retain returned children) and rebuilt only when the
// engine's elements change. What is missing (change notifications, actions
// for word selection, rotor/headings, zoom-aware focus) is planned in
// apple/ACCESSIBILITY.md. Not yet checked with VoiceOver.

import CoreGraphics
import Foundation

@MainActor
final class ChartAccessibility {
    private weak var host: AnyObject?
    /// The engine elements the cached platform elements were built from.
    private var source: [TextElement]?
    /// Strong references: the accessibility system does not own them.
    private var cached: [Any] = []

    init(view: AnyObject) {
        host = view
    }

    /// The cached platform elements, rebuilt when the visible text changed.
    private func elements(_ current: [TextElement], build: (TextElement) -> Any) -> [Any] {
        let visible = current.filter(\.visible)
        if visible != source {
            source = visible
            cached = visible.map(build)
        }
        return cached
    }

    static func label(for e: TextElement) -> String {
        switch e.role {
        case .title: return e.text
        case .section: return "Section \(e.text)"
        case .chord: return "Chord \(e.text)"
        case .lyric: return e.text
        case .staff: return e.text
        }
    }

    static func rect(_ b: Bounds) -> CGRect {
        CGRect(x: b.x, y: b.y, width: b.width, height: b.height)
    }
}

#if os(macOS)
import AppKit

extension ChartAccessibility {
    func macElements() -> [Any]? {
        guard let view = host as? ChartNSView else { return nil }
        return elements(view.controller.textElements()) { e in
            // Frames are in parent space so they stay right when the window
            // moves. Parent space is bottom-up even though the view is
            // flipped (checked with the accessibility API), so flip here.
            var r = Self.rect(e.bounds)
            if view.isFlipped { r.origin.y = view.bounds.height - r.maxY }
            let el = NSAccessibilityElement()
            el.setAccessibilityRole(.staticText)
            el.setAccessibilityLabel(Self.label(for: e))
            el.setAccessibilityValue(e.text)
            el.setAccessibilityFrameInParentSpace(r)
            el.setAccessibilityParent(view)
            return el
        }
    }
}
#endif

#if os(iOS)
import UIKit

extension ChartAccessibility {
    func iosElements() -> [Any]? {
        guard let view = host as? ChartUIView else { return nil }
        return elements(view.controller.textElements()) { e in
            let el = UIAccessibilityElement(accessibilityContainer: view)
            el.accessibilityLabel = Self.label(for: e)
            el.accessibilityFrameInContainerSpace = Self.rect(e.bounds)
            el.accessibilityTraits = e.role == .title || e.role == .section ? .header : .staticText
            return el
        }
    }
}
#endif
