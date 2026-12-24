// Text input for the native text systems: AppKit's NSTextInputClient (on
// ChartNSView) and UIKit's UITextInput (on a field ChartUIView keeps). Both
// talk to the engine's composition model; offsets are UTF-16 code units, as
// in an NSRange.

import CoreGraphics
import Foundation

extension TextSpan {
    /// Nil for `NSNotFound`, which the text systems use for "no range".
    init?(_ range: NSRange) {
        guard range.location != NSNotFound, range.location >= 0, range.length >= 0 else { return nil }
        self.init(start: UInt32(clamping: range.location), length: UInt32(clamping: range.length))
    }

    var range: NSRange { NSRange(location: Int(start), length: Int(length)) }
}

extension TextInputState {
    /// `range` cut to the text.
    func clamped(_ range: NSRange) -> NSRange {
        let count = value.utf16.count
        guard range.location != NSNotFound, range.location >= 0, range.length >= 0 else {
            return NSRange(location: count, length: 0)
        }
        let start = min(range.location, count)
        return NSRange(location: start, length: min(range.length, count - start))
    }

    func text(in range: NSRange) -> String {
        (value as NSString).substring(with: clamped(range))
    }
}

extension ChartController {
    /// The text being edited, or nil when keys are the chart's own.
    public func textInput() -> TextInputState? { engine.textInput() }

    /// Composed text: replaces the composition before it, or `replacing`,
    /// or the selection. `selected` is within `text`.
    @discardableResult
    public func textPreedit(
        _ text: String, selected: NSRange, replacing: NSRange? = nil, time: Double = ChartController.now()
    ) -> Reply {
        handle(engine.textPreedit(
            text: text, selected: TextSpan(selected), replace: replacing.flatMap { TextSpan($0) }, time: time
        ))
    }

    /// Final text: replaces `replacing`, else the composition, else the
    /// selection.
    @discardableResult
    public func textCommit(_ text: String, replacing: NSRange? = nil, time: Double = ChartController.now()) -> Reply {
        handle(engine.textCommit(text: text, replace: replacing.flatMap { TextSpan($0) }, time: time))
    }

    /// Keep the composed text as it stands.
    @discardableResult
    public func textFinish(time: Double = ChartController.now()) -> Reply {
        handle(engine.textFinish(time: time))
    }

    /// Move the selection: its fixed end and the caret.
    @discardableResult
    public func textSelect(anchor: Int, caret: Int, time: Double = ChartController.now()) -> Reply {
        handle(engine.textSelect(
            anchor: UInt32(clamping: anchor), caret: UInt32(clamping: caret), time: time
        ))
    }

    /// Boxes of a range in view points, one per run on each line; the
    /// caret's box for an empty range.
    public func textBoxes(_ range: NSRange) -> [CGRect] {
        guard let span = TextSpan(range) else { return [] }
        return engine.textBoxes(span: span).map(ChartAccessibility.rect)
    }

    /// The offset nearest a view point.
    public func textOffset(near p: CGPoint) -> Int? {
        engine.textOffsetNear(x: p.x, y: p.y).map { Int($0) }
    }
}

#if os(macOS)
import AppKit

// AppKit declares the protocol without an actor but calls it on the main
// thread only, where the view lives; @preconcurrency says so (an error without
// it in the Swift 6 language mode) and traps if that were ever broken.
extension ChartNSView: @preconcurrency NSTextInputClient {
    private func plain(_ string: Any) -> String {
        (string as? NSAttributedString)?.string ?? (string as? String) ?? ""
    }

    public func insertText(_ string: Any, replacementRange: NSRange) {
        textEvent.received = true
        guard let state = controller.textInput() else { return }
        let replacing = replacementRange.location == NSNotFound ? nil : replacementRange
        // A held key repeats navigation and deletion, never typing.
        if textEvent.isRepeat, state.marked == nil, replacing == nil { return }
        fromInputMethod { controller.textCommit(plain(string), replacing: replacing, time: textEvent.time ?? ChartController.now()) }
    }

    public func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) {
        textEvent.received = true
        guard controller.textInput() != nil else { return }
        let replacing = replacementRange.location == NSNotFound ? nil : replacementRange
        fromInputMethod {
            controller.textPreedit(plain(string), selected: selectedRange, replacing: replacing, time: textEvent.time ?? ChartController.now())
        }
    }

    public func unmarkText() {
        textEvent.received = true
        guard hasMarkedText() else { return }
        fromInputMethod { controller.textFinish(time: textEvent.time ?? ChartController.now()) }
    }

    public func hasMarkedText() -> Bool { controller.textInput()?.marked != nil }

    public func markedRange() -> NSRange {
        controller.textInput()?.marked?.range ?? NSRange(location: NSNotFound, length: 0)
    }

    public func selectedRange() -> NSRange {
        controller.textInput()?.selection.range ?? NSRange(location: NSNotFound, length: 0)
    }

    public func validAttributesForMarkedText() -> [NSAttributedString.Key] { [] }

    public func attributedSubstring(
        forProposedRange range: NSRange, actualRange: NSRangePointer?
    ) -> NSAttributedString? {
        guard let state = controller.textInput(), range.location != NSNotFound else { return nil }
        let actual = state.clamped(range)
        actualRange?.pointee = actual
        return NSAttributedString(string: state.text(in: actual))
    }

    /// The first line of `range` in screen coordinates: where the candidate
    /// window goes.
    public func firstRect(forCharacterRange range: NSRange, actualRange: NSRangePointer?) -> NSRect {
        guard let state = controller.textInput(), let window else { return .zero }
        let actual = state.clamped(range)
        actualRange?.pointee = actual
        let box = controller.textBoxes(actual).first ?? ChartAccessibility.rect(state.candidate)
        return window.convertToScreen(convert(box, to: nil))
    }

    public func characterIndex(for point: NSPoint) -> Int {
        guard let window else { return NSNotFound }
        return controller.textOffset(near: convert(window.convertPoint(fromScreen: point), from: nil)) ?? NSNotFound
    }
}
#endif

#if os(iOS)
import UIKit

private final class Position: UITextPosition {
    let offset: Int
    init(_ offset: Int) { self.offset = offset }
}

private final class Span: UITextRange {
    let range: NSRange
    init(_ range: NSRange) { self.range = range }
    override var start: UITextPosition { Position(range.location) }
    override var end: UITextPosition { Position(range.location + range.length) }
    override var isEmpty: Bool { range.length == 0 }
}

private final class SelectionBox: UITextSelectionRect {
    private let box: CGRect
    private let first: Bool
    private let last: Bool
    init(_ box: CGRect, first: Bool, last: Bool) {
        self.box = box
        self.first = first
        self.last = last
    }
    override var rect: CGRect { box }
    override var writingDirection: NSWritingDirection { .natural }
    override var containsStart: Bool { first }
    override var containsEnd: Bool { last }
    override var isVertical: Bool { false }
}

/// The chart's text field for UIKit. It draws nothing and takes no touches:
/// it lies over the chart and is first responder while a text block is being
/// edited, which is what shows the on-screen keyboard. The engine owns the
/// text, the caret and the selection.
@MainActor
final class ChartTextField: UIView, UITextInput {
    private let controller: ChartController
    /// The text as UIKit last saw it.
    private var state: TextInputState?
    /// UIKit itself is making the change, so it needs no notice of it.
    private var fromUIKit = false
    /// Hardware keys the shared key routing takes (true when it did).
    var onPress: (UIPress) -> Bool = { _ in false }
    /// The keyboard was dismissed, or focus moved out of the chart.
    var onResign: () -> Void = {}

    weak var inputDelegate: UITextInputDelegate?
    lazy var tokenizer: UITextInputTokenizer = UITextInputStringTokenizer(textInput: self)
    var markedTextStyle: [NSAttributedString.Key: Any]?
    // The chart draws no spelling marks.
    var spellCheckingType: UITextSpellCheckingType = .no

    init(controller: ChartController) {
        self.controller = controller
        super.init(frame: .zero)
        backgroundColor = .clear
        isAccessibilityElement = false
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }

    override var canBecomeFirstResponder: Bool { controller.textInput() != nil }

    override func point(inside point: CGPoint, with event: UIEvent?) -> Bool { false }

    override func resignFirstResponder() -> Bool {
        let ok = super.resignFirstResponder()
        if ok { onResign() }
        return ok
    }

    /// The engine has text to edit.
    var isEditing: Bool { state != nil }

    /// Follow the engine, telling UIKit about changes it did not make. True
    /// if the text or the selection changed.
    @discardableResult
    func sync() -> Bool {
        let now = controller.textInput()
        let was = state
        let text = now?.value != was?.value || now?.marked != was?.marked
        let selection = now?.selection != was?.selection || now?.caret != was?.caret
        guard !fromUIKit, isFirstResponder else {
            state = now
            return text || selection
        }
        if text { inputDelegate?.textWillChange(self) }
        if selection { inputDelegate?.selectionWillChange(self) }
        state = now
        if selection { inputDelegate?.selectionDidChange(self) }
        if text { inputDelegate?.textDidChange(self) }
        return text || selection
    }

    private func edit(_ change: () -> Void) {
        fromUIKit = true
        change()
        fromUIKit = false
    }

    private var count: Int { state?.value.utf16.count ?? 0 }

    private func offset(_ p: UITextPosition) -> Int { (p as? Position)?.offset ?? 0 }

    private func range(_ r: UITextRange) -> NSRange {
        (r as? Span)?.range ?? NSRange(location: 0, length: 0)
    }

    private func position(_ offset: Int) -> UITextPosition? {
        (0...count).contains(offset) ? Position(offset) : nil
    }

    // MARK: Text

    var hasText: Bool { count > 0 }

    func insertText(_ text: String) {
        edit { controller.textCommit(text) }
    }

    func deleteBackward() {
        edit { controller.textKey(TextKey.Press(key: "Backspace"), time: ChartController.now()) }
    }

    func text(in range: UITextRange) -> String? { state?.text(in: self.range(range)) }

    func replace(_ range: UITextRange, withText text: String) {
        edit { controller.textCommit(text, replacing: self.range(range)) }
    }

    var selectedTextRange: UITextRange? {
        get { state.map { Span($0.selection.range) } }
        set {
            guard let r = newValue.map(range) else { return }
            edit { controller.textSelect(anchor: r.location, caret: r.location + r.length) }
        }
    }

    // MARK: Composition

    var markedTextRange: UITextRange? { state?.marked.map { Span($0.range) } }

    func setMarkedText(_ markedText: String?, selectedRange: NSRange) {
        edit { controller.textPreedit(markedText ?? "", selected: selectedRange) }
    }

    func unmarkText() {
        guard state?.marked != nil else { return }
        edit { controller.textFinish() }
    }

    // MARK: Positions

    var beginningOfDocument: UITextPosition { Position(0) }
    var endOfDocument: UITextPosition { Position(count) }

    func textRange(from: UITextPosition, to: UITextPosition) -> UITextRange? {
        let a = offset(from), b = offset(to)
        return Span(NSRange(location: min(a, b), length: abs(b - a)))
    }

    func position(from position: UITextPosition, offset: Int) -> UITextPosition? {
        self.position(self.offset(position) + offset)
    }

    func position(
        from position: UITextPosition, in direction: UITextLayoutDirection, offset: Int
    ) -> UITextPosition? {
        switch direction {
        case .left: return self.position(from: position, offset: -offset)
        case .up, .down:
            let caret = caretRect(for: position)
            let dy = caret.height * CGFloat(direction == .up ? -offset : offset)
            return closestPosition(to: CGPoint(x: caret.midX, y: caret.midY + dy))
        default: return self.position(from: position, offset: offset)
        }
    }

    func compare(_ position: UITextPosition, to other: UITextPosition) -> ComparisonResult {
        let a = offset(position), b = offset(other)
        return a < b ? .orderedAscending : a > b ? .orderedDescending : .orderedSame
    }

    func offset(from: UITextPosition, to: UITextPosition) -> Int { offset(to) - offset(from) }

    func position(within range: UITextRange, farthestIn direction: UITextLayoutDirection) -> UITextPosition? {
        direction == .left || direction == .up ? range.start : range.end
    }

    func characterRange(
        byExtending position: UITextPosition, in direction: UITextLayoutDirection
    ) -> UITextRange? {
        let at = offset(position)
        return direction == .left || direction == .up
            ? Span(NSRange(location: 0, length: at))
            : Span(NSRange(location: at, length: max(0, count - at)))
    }

    // The shaping decides the direction of each run.
    func baseWritingDirection(
        for position: UITextPosition, in direction: UITextStorageDirection
    ) -> NSWritingDirection { .natural }

    func setBaseWritingDirection(_ writingDirection: NSWritingDirection, for range: UITextRange) {}

    // MARK: Geometry (view points; this view covers the chart)

    func firstRect(for range: UITextRange) -> CGRect {
        controller.textBoxes(self.range(range)).first ?? .zero
    }

    func caretRect(for position: UITextPosition) -> CGRect {
        controller.textBoxes(NSRange(location: offset(position), length: 0)).first ?? .zero
    }

    func selectionRects(for range: UITextRange) -> [UITextSelectionRect] {
        let boxes = controller.textBoxes(self.range(range))
        return boxes.indices.map { SelectionBox(boxes[$0], first: $0 == 0, last: $0 == boxes.count - 1) }
    }

    func closestPosition(to point: CGPoint) -> UITextPosition? {
        controller.textOffset(near: point).map { Position($0) }
    }

    func closestPosition(to point: CGPoint, within range: UITextRange) -> UITextPosition? {
        let r = self.range(range)
        return controller.textOffset(near: point).map {
            Position(min(max($0, r.location), r.location + r.length))
        }
    }

    func characterRange(at point: CGPoint) -> UITextRange? {
        guard let state, count > 0, let at = controller.textOffset(near: point) else { return nil }
        return Span((state.value as NSString).rangeOfComposedCharacterSequence(at: min(at, count - 1)))
    }

    // MARK: Hardware keyboard

    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        // While composing every key is the input method's.
        let rest = state?.marked != nil ? presses : presses.filter { !onPress($0) }
        if !rest.isEmpty { super.pressesBegan(rest, with: event) }
    }
}
#endif
