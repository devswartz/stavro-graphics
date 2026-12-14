// Accessibility STUB for the native hosts. The engine side is real: it
// returns text runs in reading order with logical bounds in view points
// (`ChartEngine.textElements()`). This file maps them to platform
// accessibility elements in the simplest way, as static text, rebuilt on
// every query. What is missing (caching, change notifications, actions for
// word selection, rotor/headings, zoom-aware focus) is planned in
// apple/ACCESSIBILITY.md. Not yet checked with VoiceOver.

import CoreGraphics
import Foundation

@MainActor
final class ChartAccessibility {
    private weak var host: AnyObject?

    init(view: AnyObject) {
        host = view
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
        return view.controller.textElements().filter(\.visible).map { e in
            let rect = NSAccessibility.screenRect(fromView: view, rect: Self.rect(e.bounds))
            let el = NSAccessibilityElement.element(
                withRole: .staticText,
                frame: rect,
                label: Self.label(for: e),
                parent: view
            )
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
        return view.controller.textElements().filter(\.visible).map { e in
            let el = UIAccessibilityElement(accessibilityContainer: view)
            el.accessibilityLabel = Self.label(for: e)
            el.accessibilityFrameInContainerSpace = Self.rect(e.bounds)
            el.accessibilityTraits = e.role == .title || e.role == .section ? .header : .staticText
            return el
        }
    }
}
#endif
